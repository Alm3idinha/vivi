use rspolib::pofile;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use crate::{record_entry, rel_forward_slash, EntryKey, ExtractedEntry, TEMP_SEQ};

// ---------------------------------------------------------------------------
// Slint `@tr(...)` extractor (with optional `slint-tr-extractor` integration)
// ---------------------------------------------------------------------------

struct SlintCursor<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
}

impl<'a> SlintCursor<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_str(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_whitespace() {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.peek_str("//") {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek_str("/*") {
                self.bump();
                self.bump();
                while let Some(ch) = self.bump() {
                    if ch == '*' && self.peek() == Some('/') {
                        self.bump();
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.bump() != Some('"') {
            return None;
        }
        let mut out = String::new();
        while let Some(ch) = self.bump() {
            match ch {
                '"' => return Some(out),
                '\\' => {
                    let esc = self.bump()?;
                    match esc {
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            if self.bump()? != '{' {
                                return None;
                            }
                            let mut val = 0u32;
                            let mut any = false;
                            while let Some(c) = self.bump() {
                                if c == '}' {
                                    break;
                                }
                                let d = c.to_digit(16)?;
                                val = (val << 4) | d;
                                any = true;
                            }
                            if any {
                                if let Some(decoded) = char::from_u32(val) {
                                    out.push(decoded);
                                }
                            }
                        }
                        '\n' => {}
                        '\r' => {
                            if self.peek() == Some('\n') {
                                self.bump();
                            }
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        None
    }
}

pub(crate) fn extract_slint_source(
    source: &str,
    rel_path: &str,
    entries: &mut BTreeMap<EntryKey, ExtractedEntry>,
) {
    let mut cur = SlintCursor::new(source);
    loop {
        cur.skip_ws_and_comments();
        let Some(ch) = cur.peek() else {
            break;
        };
        if ch == '"' {
            let _ = cur.parse_string();
            continue;
        }
        if ch == '@' && cur.peek_str("@tr") {
            let call_line = cur.line;
            let after_tr = cur.pos + 3;
            let next_after_tr = cur.src[after_tr..].chars().next();
            let valid_boundary = !matches!(
                next_after_tr,
                Some(c) if c.is_ascii_alphanumeric() || c == '_' || c == '-'
            );
            if valid_boundary {
                let mut probe = SlintCursor {
                    src: cur.src,
                    pos: after_tr,
                    line: cur.line,
                };
                probe.skip_ws_and_comments();
                if probe.peek() == Some('(') {
                    probe.bump();
                    probe.skip_ws_and_comments();
                    if let Some(first) = probe.parse_string() {
                        probe.skip_ws_and_comments();
                        let (msgctxt, msgid) = if probe.peek_str("=>") {
                            probe.bump();
                            probe.bump();
                            probe.skip_ws_and_comments();
                            if let Some(second) = probe.parse_string() {
                                (Some(first), second)
                            } else {
                                cur.pos = probe.pos;
                                cur.line = probe.line;
                                continue;
                            }
                        } else {
                            (None, first)
                        };
                        probe.skip_ws_and_comments();
                        let msgid_plural = if probe.peek() == Some('|') {
                            probe.bump();
                            probe.skip_ws_and_comments();
                            probe.parse_string()
                        } else {
                            None
                        };
                        record_entry(entries, msgctxt, msgid, msgid_plural, rel_path, call_line);
                        cur.pos = probe.pos;
                        cur.line = probe.line;
                        continue;
                    }
                }
            }
        }
        cur.bump();
    }
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) fn try_slint_tr_extractor(
    root: &Path,
    slint_rel_files: &[String],
    entries: &mut BTreeMap<EntryKey, ExtractedEntry>,
) -> Result<bool, String> {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = std::env::temp_dir().join(format!(
        "vivi_slint_extract_{}_{}.pot",
        std::process::id(),
        seq
    ));
    let _guard = TempFileGuard(tmp_path.clone());

    let output = match Command::new("slint-tr-extractor")
        .current_dir(root)
        .arg("--no-default-translation-context")
        .arg("-o")
        .arg(&tmp_path)
        .args(slint_rel_files)
        .output()
    {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("failed to execute slint-tr-extractor: {e}")),
    };

    if !output.status.success() {
        return Err(format!(
            "slint-tr-extractor failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let _ = std::fs::read_to_string(&tmp_path)
        .map_err(|e| format!("failed to read slint-tr-extractor output: {e}"))?;
    let po = pofile(tmp_path.as_path())
        .map_err(|e| format!("failed to parse slint-tr-extractor output: {e}"))?;

    for entry in po.entries {
        if entry.obsolete || entry.msgid.is_empty() {
            continue;
        }
        if entry.occurrences.is_empty() {
            record_entry(
                entries,
                entry.msgctxt,
                entry.msgid,
                entry.msgid_plural,
                "",
                0,
            );
        } else {
            for (path, line_str) in entry.occurrences {
                let line = line_str.parse::<usize>().unwrap_or(0);
                let normalized = rel_forward_slash(root, Path::new(&path));
                record_entry(
                    entries,
                    entry.msgctxt.clone(),
                    entry.msgid.clone(),
                    entry.msgid_plural.clone(),
                    &normalized,
                    line,
                );
            }
        }
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ctx: Option<&str>, msgid: &str) -> EntryKey {
        EntryKey {
            msgctxt: ctx.map(str::to_string),
            msgid: msgid.to_string(),
        }
    }

    #[test]
    fn extract_slint_calls() {
        let slint_src = r#"
// @tr("ignored line comment")
/* @tr("ignored block comment") */
export component Demo {
    text: @tr("Close");
    t2: @tr("menu" => "Open");
    t3: @tr("{n} item" | "{n} items" % c);
    t4: @tr("ctx" => "{n} file" | "{n} files" % c);
    t5: @tr("Version {} available", About.latest);
    t6: @tr("Close"); // duplicate
    t7: "@tr(\"ignored in string\")";
    t8: @tr("Quote \"hi\"\nline");
    t9: @tr(
        "Multi-line"
    );
}
"#;

        let mut entries = BTreeMap::new();
        extract_slint_source(slint_src, "ui/demo.slint", &mut entries);

        let close = entries.get(&key(None, "Close")).expect("Close");
        assert_eq!(close.msgid_plural, None);
        assert_eq!(close.occurrences.len(), 2);

        let open = entries.get(&key(Some("menu"), "Open")).expect("menu/Open");
        assert_eq!(open.msgid_plural, None);

        let item = entries.get(&key(None, "{n} item")).expect("{n} item");
        assert_eq!(item.msgid_plural.as_deref(), Some("{n} items"));

        let file = entries
            .get(&key(Some("ctx"), "{n} file"))
            .expect("ctx/{n} file");
        assert_eq!(file.msgid_plural.as_deref(), Some("{n} files"));

        assert!(entries.contains_key(&key(None, "Version {} available")));
        assert!(entries.contains_key(&key(None, "Quote \"hi\"\nline")));
        assert!(entries.contains_key(&key(None, "Multi-line")));

        // Verify ignored items did NOT leak.
        for bad in [
            "ignored line comment",
            "ignored block comment",
            "@tr(\"ignored in string\")",
            "ignored in string",
        ] {
            assert!(
                !entries.keys().any(|k| k.msgid == bad),
                "unexpectedly extracted {bad:?}"
            );
        }
    }
}
