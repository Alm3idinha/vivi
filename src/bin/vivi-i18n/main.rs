#[allow(dead_code)]
#[path = "../../i18n_po.rs"]
mod i18n_po;

mod check;
mod po;
mod rust_extract;
mod slint_extract;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use walkdir::WalkDir;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct EntryKey {
    msgctxt: Option<String>,
    msgid: String,
}

impl EntryKey {
    fn new(msgctxt: Option<String>, msgid: String) -> Self {
        let msgctxt = msgctxt.filter(|c| !c.is_empty());
        Self { msgctxt, msgid }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExtractedEntry {
    msgctxt: Option<String>,
    msgid: String,
    msgid_plural: Option<String>,
    occurrences: Vec<(String, usize)>,
}

fn record_entry(
    entries: &mut BTreeMap<EntryKey, ExtractedEntry>,
    msgctxt: Option<String>,
    msgid: String,
    msgid_plural: Option<String>,
    rel_path: &str,
    line: usize,
) {
    if msgid.is_empty() {
        return;
    }
    let msgctxt = msgctxt.filter(|c| !c.is_empty());
    let key = EntryKey::new(msgctxt.clone(), msgid.clone());
    let occ = (normalize_slashes(rel_path), line);
    let slot = entries.entry(key).or_insert_with(|| ExtractedEntry {
        msgctxt,
        msgid,
        msgid_plural: msgid_plural.clone(),
        occurrences: Vec::new(),
    });
    if slot.msgid_plural.is_none() && msgid_plural.is_some() {
        slot.msgid_plural = msgid_plural;
    }
    if !slot.occurrences.contains(&occ) {
        slot.occurrences.push(occ);
    }
}

fn normalize_slashes(path: &str) -> String {
    path.replace('\\', "/")
}

fn rel_forward_slash(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    normalize_slashes(&rel.to_string_lossy())
}

fn collect_files_with_ext(root: &Path, subdir: &str, ext: &str) -> Result<Vec<PathBuf>, String> {
    let base = root.join(subdir);
    if !base.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(&base) {
        let entry = entry.map_err(|e| format!("walk error under {}: {e}", base.display()))?;
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e == ext)
        {
            files.push(entry.into_path());
        }
    }
    files.sort_by_key(|p| rel_forward_slash(root, p));
    Ok(files)
}

fn extract_from_dir(root: &Path) -> Result<BTreeMap<EntryKey, ExtractedEntry>, String> {
    let mut entries = BTreeMap::new();

    let slint_files = collect_files_with_ext(root, "ui", "slint")?;
    if !slint_files.is_empty() {
        let slint_rels: Vec<String> = slint_files
            .iter()
            .map(|p| rel_forward_slash(root, p))
            .collect();
        if !slint_extract::try_slint_tr_extractor(root, &slint_rels, &mut entries)? {
            for (path, rel) in slint_files.iter().zip(slint_rels.iter()) {
                let src = std::fs::read_to_string(path)
                    .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
                slint_extract::extract_slint_source(&src, rel, &mut entries);
            }
        }
    }

    let rust_files = collect_files_with_ext(root, "src", "rs")?;
    for path in rust_files {
        let rel = rel_forward_slash(root, &path);
        let src = std::fs::read_to_string(&path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        rust_extract::extract_rust_source(&src, &rel, &mut entries);
    }

    for entry in entries.values_mut() {
        entry.occurrences.sort();
        entry.occurrences.dedup();
    }

    Ok(entries)
}

// ---------------------------------------------------------------------------
// CLI entry point
// ---------------------------------------------------------------------------

fn parse_require_spec(spec: &str) -> Result<(String, f64), String> {
    let (lang, pct_str) = spec
        .split_once(':')
        .ok_or_else(|| format!("invalid --require value {spec:?}; expected <lang>:<pct>"))?;
    let lang = lang.trim();
    if lang.is_empty() {
        return Err(format!("empty language in --require value {spec:?}"));
    }
    let pct = pct_str
        .trim()
        .parse::<f64>()
        .map_err(|e| format!("invalid percentage in --require {spec:?}: {e}"))?;
    if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
        return Err(format!(
            "percentage out of range (0..=100) in --require {spec:?}"
        ));
    }
    Ok((lang.to_string(), pct))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err("usage: vivi-i18n <extract|update|check> [options]".into());
    };
    let rest = &args[1..];

    match cmd {
        "extract" => {
            if !rest.is_empty() {
                return Err(format!(
                    "unexpected arguments for extract: {}",
                    rest.join(" ")
                ));
            }
            let root = Path::new(".");
            let entries = extract_from_dir(root)?;
            let pot_path = root.join("locales").join("vivi.pot");
            if let Some(parent) = pot_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
            }
            std::fs::write(&pot_path, po::render_pot(&entries))
                .map_err(|e| format!("failed to write {}: {e}", pot_path.display()))?;
            println!(
                "extracted {} entries to {}",
                entries.len(),
                pot_path.display()
            );
            Ok(())
        }
        "update" => {
            if !rest.is_empty() {
                return Err(format!(
                    "unexpected arguments for update: {}",
                    rest.join(" ")
                ));
            }
            let locales_dir = Path::new("locales");
            // Extract straight from the sources; `locales/vivi.pot` is not committed.
            let entries = extract_from_dir(Path::new("."))?;
            let pot_content = po::render_pot(&entries);
            let po_files = i18n_po::discover_po_files(locales_dir)?;
            for (po_dir, po_path) in po_files {
                let existing = std::fs::read_to_string(&po_path)
                    .map_err(|e| format!("failed to read {}: {e}", po_path.display()))?;
                let merged = po::merge_po_content(&existing, &pot_content, &po_dir)?;
                std::fs::write(&po_path, merged)
                    .map_err(|e| format!("failed to write {}: {e}", po_path.display()))?;
                println!("updated {}", po_path.display());
            }
            Ok(())
        }
        "check" => {
            let mut requires = Vec::new();
            let mut i = 0usize;
            while i < rest.len() {
                if rest[i] == "--require" {
                    let spec = rest
                        .get(i + 1)
                        .ok_or_else(|| "missing value after --require".to_string())?;
                    requires.push(parse_require_spec(spec)?);
                    i += 2;
                } else if let Some(spec) = rest[i].strip_prefix("--require=") {
                    requires.push(parse_require_spec(spec)?);
                    i += 1;
                } else {
                    return Err(format!("unknown option for check: {}", rest[i]));
                }
            }
            match check::check_locales(Path::new("locales"), &requires) {
                Ok(reports) => {
                    for line in reports {
                        println!("{line}");
                    }
                    Ok(())
                }
                Err(errs) => Err(errs.join("\n")),
            }
        }
        other => Err(format!(
            "unknown subcommand {other:?}; expected extract, update, or check"
        )),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("vivi-i18n: {err}");
        std::process::exit(1);
    }
}
