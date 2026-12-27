use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::i18n_po;
use crate::po::parse_po_path;
use crate::{extract_from_dir, EntryKey, ExtractedEntry};

// ---------------------------------------------------------------------------
// Validation (`check`)
// ---------------------------------------------------------------------------

fn extract_placeholders(s: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                continue;
            }
            let mut key = String::new();
            let mut closed = false;
            while let Some(inner) = chars.next() {
                if inner == '}' {
                    closed = true;
                    break;
                }
                if inner == '{' {
                    key.clear();
                    if chars.peek() == Some(&'{') {
                        chars.next();
                        break;
                    }
                    continue;
                }
                key.push(inner);
            }
            if closed
                && (key.is_empty() || key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            {
                *counts.entry(key).or_insert(0) += 1;
            }
        } else if ch == '}' && chars.peek() == Some(&'}') {
            chars.next();
        }
    }
    counts
}

fn format_placeholder_map(map: &BTreeMap<String, usize>) -> String {
    if map.is_empty() {
        return "(none)".to_string();
    }
    let mut items = Vec::new();
    for (k, count) in map {
        for _ in 0..*count {
            items.push(format!("{{{k}}}"));
        }
    }
    items.join(", ")
}

fn check_po_file(po_dir: &str, po: &rspolib::POFile) -> Result<(usize, usize), Vec<String>> {
    let mut errors = Vec::new();
    let plural_header = match po.metadata.get("Plural-Forms") {
        Some(h) => h.as_str(),
        None => {
            errors.push(format!("{po_dir}: missing Plural-Forms header"));
            return Err(errors);
        }
    };
    let (nplurals, _) = match i18n_po::parse_plural_expr(plural_header) {
        Ok(parsed) => parsed,
        Err(e) => {
            errors.push(format!("{po_dir}: invalid Plural-Forms header: {e}"));
            return Err(errors);
        }
    };

    let mut seen_keys = BTreeSet::new();
    let mut total = 0usize;
    let mut translated = 0usize;

    for entry in &po.entries {
        if entry.obsolete || entry.msgid.is_empty() {
            continue;
        }
        let key = EntryKey::new(entry.msgctxt.clone(), entry.msgid.clone());
        if !seen_keys.insert(key) {
            errors.push(format!(
                "{po_dir}: duplicate active entry {:?} (ctx={:?})",
                entry.msgid, entry.msgctxt
            ));
        }

        total += 1;
        let fuzzy = entry.fuzzy();
        let msgid_ph = extract_placeholders(&entry.msgid);

        if let Some(plural) = &entry.msgid_plural {
            if entry.msgstr_plural.len() != nplurals {
                errors.push(format!(
                    "{po_dir}: entry {:?} has {} plural forms, expected {nplurals}",
                    entry.msgid,
                    entry.msgstr_plural.len()
                ));
            }
            let plural_ph = extract_placeholders(plural);
            if !fuzzy {
                for (idx, form) in entry.msgstr_plural.iter().enumerate() {
                    if form.is_empty() {
                        continue;
                    }
                    let expected = if idx == 0 && nplurals > 1 {
                        &msgid_ph
                    } else {
                        &plural_ph
                    };
                    let actual = extract_placeholders(form);
                    if actual != *expected {
                        errors.push(format!(
                            "{po_dir}: placeholder mismatch in {:?} msgstr[{idx}]: expected {}, found {}",
                            entry.msgid,
                            format_placeholder_map(expected),
                            format_placeholder_map(&actual)
                        ));
                    }
                }
                if entry.msgstr_plural.len() == nplurals
                    && entry.msgstr_plural.iter().all(|s| !s.is_empty())
                {
                    translated += 1;
                }
            }
        } else if !fuzzy {
            if let Some(msgstr) = &entry.msgstr {
                if !msgstr.is_empty() {
                    let actual = extract_placeholders(msgstr);
                    if actual != msgid_ph {
                        errors.push(format!(
                            "{po_dir}: placeholder mismatch in {:?}: expected {}, found {}",
                            entry.msgid,
                            format_placeholder_map(&msgid_ph),
                            format_placeholder_map(&actual)
                        ));
                    }
                    translated += 1;
                }
            }
        }
    }

    if errors.is_empty() {
        Ok((translated, total))
    } else {
        Err(errors)
    }
}

/// Report active `.po` entries missing from the sources (stale) and source strings
/// missing from the `.po` file.
fn check_against_sources(
    po_dir: &str,
    po: &rspolib::POFile,
    entries: &BTreeMap<EntryKey, ExtractedEntry>,
) -> Vec<String> {
    let mut errors = Vec::new();
    let mut present = BTreeSet::new();
    for entry in &po.entries {
        if entry.obsolete || entry.msgid.is_empty() {
            continue;
        }
        let key = EntryKey::new(entry.msgctxt.clone(), entry.msgid.clone());
        match entries.get(&key) {
            Some(src) => {
                if src.msgid_plural.is_some() != entry.msgid_plural.is_some() {
                    errors.push(format!(
                        "{po_dir}: plural form of {:?} differs from the sources",
                        entry.msgid
                    ));
                }
            }
            None => errors.push(format!(
                "{po_dir}: stale entry {:?} (ctx={:?}) is no longer in the sources",
                entry.msgid, entry.msgctxt
            )),
        }
        present.insert(key);
    }
    for key in entries.keys() {
        if !present.contains(key) {
            errors.push(format!(
                "{po_dir}: missing entry {:?} (ctx={:?}); run `vivi-i18n update`",
                key.msgid, key.msgctxt
            ));
        }
    }
    errors
}

pub(crate) fn check_locales(
    locales_dir: &Path,
    requires: &[(String, f64)],
) -> Result<Vec<String>, Vec<String>> {
    let mut errors = Vec::new();
    let mut reports = Vec::new();

    // Compare catalogs against the strings currently in the sources, so no committed
    // `locales/vivi.pot` is needed. Skipped when `locales_dir` has no source tree beside it.
    let source_root = locales_dir.parent().map(|p| {
        if p.as_os_str().is_empty() {
            Path::new(".")
        } else {
            p
        }
    });
    let extracted = match source_root {
        Some(root) if root.join("src").is_dir() || root.join("ui").is_dir() => {
            match extract_from_dir(root) {
                Ok(entries) => Some(entries),
                Err(e) => {
                    errors.push(e);
                    None
                }
            }
        }
        _ => None,
    };

    let po_files = match i18n_po::discover_po_files(locales_dir) {
        Ok(list) => list,
        Err(e) => {
            errors.push(e);
            return Err(errors);
        }
    };

    let mut coverage: BTreeMap<String, f64> = BTreeMap::new();
    for (po_dir, po_path) in po_files {
        let (_, po) = match parse_po_path(&po_path) {
            Ok(parsed) => parsed,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        if let Some(entries) = &extracted {
            errors.extend(check_against_sources(&po_dir, &po, entries));
        }
        match check_po_file(&po_dir, &po) {
            Ok((translated, total)) => {
                let pct = if total == 0 {
                    100.0
                } else {
                    (translated as f64 / total as f64) * 100.0
                };
                coverage.insert(po_dir.clone(), pct);
                reports.push(format!("{po_dir}: {translated}/{total} ({pct:.1}%)"));
            }
            Err(mut file_errors) => {
                errors.append(&mut file_errors);
            }
        }
    }

    for (req_lang, min_pct) in requires {
        let normalized = req_lang.replace('-', "_");
        match coverage
            .iter()
            .find(|(po_dir, _)| po_dir.replace('-', "_").eq_ignore_ascii_case(&normalized))
        {
            Some((po_dir, pct)) => {
                if *pct + 1e-9 < *min_pct {
                    errors.push(format!(
                        "{po_dir}: coverage {pct:.1}% is below required {min_pct:.1}%"
                    ));
                }
            }
            None => {
                errors.push(format!(
                    "required locale {req_lang:?} not found under {}",
                    locales_dir.display()
                ));
            }
        }
    }

    if errors.is_empty() {
        Ok(reports)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TEMP_SEQ;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vivi_i18n_cli_test_{}_{}_{}",
                label,
                std::process::id(),
                seq
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_po(dir: &Path, lang: &str, content: &str) {
        let po_dir = dir.join(lang).join("LC_MESSAGES");
        std::fs::create_dir_all(&po_dir).unwrap();
        std::fs::write(po_dir.join("vivi.po"), content).unwrap();
    }

    #[test]
    fn check_catches_placeholder_mismatch() {
        let header = r#"msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=1; plural=0;\n"
"#;

        // Wrong named placeholder.
        let d1 = TempDir::new("ph_rename");
        write_po(
            d1.path(),
            "zh_CN",
            &format!(
                "{header}\nmsgid \"Version {{ver}} available\"\nmsgstr \"有新版本 {{version}}\"\n"
            ),
        );
        assert!(
            check_locales(d1.path(), &[]).is_err(),
            "expected mismatch error for {{ver}} vs {{version}}"
        );

        // Dropped {n} in plural entry.
        let d2 = TempDir::new("ph_drop_plural");
        write_po(
            d2.path(),
            "zh_CN",
            &format!(
                "{header}\nmsgid \"{{n}} item\"\nmsgid_plural \"{{n}} items\"\nmsgstr[0] \"个项目\"\n"
            ),
        );
        assert!(
            check_locales(d2.path(), &[]).is_err(),
            "expected mismatch error when {{n}} is dropped"
        );

        // Reordered placeholders and escaped braces must pass.
        let d3 = TempDir::new("ph_reordered");
        write_po(
            d3.path(),
            "zh_CN",
            &format!(
                "{header}\nmsgid \"{{a}} {{b}} {{{{lit}}}}\"\nmsgstr \"{{b}} {{a}} {{{{other}}}}\"\n"
            ),
        );
        assert!(
            check_locales(d3.path(), &[]).is_ok(),
            "reordered placeholders with escaped braces should pass"
        );

        // Wrong positional count must fail.
        let d4 = TempDir::new("ph_dup");
        write_po(
            d4.path(),
            "zh_CN",
            &format!("{header}\nmsgid \"{{}} and {{}}\"\nmsgstr \"只有 {{}}\"\n"),
        );
        assert!(
            check_locales(d4.path(), &[]).is_err(),
            "expected mismatch error for placeholder count"
        );

        // Fuzzy entry with mismatched placeholders is ignored until reviewed.
        let d5 = TempDir::new("ph_fuzzy");
        write_po(
            d5.path(),
            "zh_CN",
            &format!("{header}\n#, fuzzy\nmsgid \"Hello {{name}}\"\nmsgstr \"你好\"\n"),
        );
        assert!(check_locales(d5.path(), &[]).is_ok());

        // Invalid UTF-8 and wrong plural form count must fail.
        let d6 = TempDir::new("bad_utf8");
        let po_dir = d6.path().join("zh_CN").join("LC_MESSAGES");
        std::fs::create_dir_all(&po_dir).unwrap();
        std::fs::write(po_dir.join("vivi.po"), [0xffu8, 0xfe, 0x00]).unwrap();
        assert!(check_locales(d6.path(), &[]).is_err());

        let d7 = TempDir::new("bad_nplurals");
        write_po(
            d7.path(),
            "zh_CN",
            &format!(
                "{header}\nmsgid \"{{n}} item\"\nmsgid_plural \"{{n}} items\"\nmsgstr[0] \"{{n}} 项\"\nmsgstr[1] \"{{n}} 项\"\n"
            ),
        );
        assert!(check_locales(d7.path(), &[]).is_err());
    }

    #[test]
    fn check_enforces_coverage_threshold() {
        let header = r#"msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=1; plural=0;\n"
"#;

        let half = TempDir::new("cov_half");
        write_po(
            half.path(),
            "zh_CN",
            &format!("{header}\nmsgid \"One\"\nmsgstr \"一\"\n\nmsgid \"Two\"\nmsgstr \"\"\n"),
        );
        assert!(
            check_locales(half.path(), &[]).is_ok(),
            "bare check should pass at 50%"
        );
        assert!(
            check_locales(half.path(), &[("zh_CN".into(), 100.0)]).is_err(),
            "--require zh_CN:100 should fail at 50%"
        );
        assert!(
            check_locales(half.path(), &[("zh-CN".into(), 100.0)]).is_err(),
            "--require zh-CN:100 should match zh_CN"
        );
        assert!(
            check_locales(half.path(), &[("fr_FR".into(), 50.0)]).is_err(),
            "missing required locale should fail"
        );

        let full = TempDir::new("cov_full");
        write_po(
            full.path(),
            "zh_CN",
            &format!("{header}\nmsgid \"One\"\nmsgstr \"一\"\n\nmsgid \"Two\"\nmsgstr \"二\"\n"),
        );
        assert!(
            check_locales(full.path(), &[("zh_CN".into(), 100.0)]).is_ok(),
            "--require zh_CN:100 should pass at 100%"
        );
    }
}
