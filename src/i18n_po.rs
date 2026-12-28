use rspolib::pofile;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Discovers `locales/<po_dir>/LC_MESSAGES/vivi.po` files sorted by `<po_dir>`.
pub fn discover_po_files(locales_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = std::fs::read_dir(locales_dir)
        .map_err(|e| format!("failed to read locales dir {}: {e}", locales_dir.display()))?;
    let mut found = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| format!("failed to read entry in {}: {e}", locales_dir.display()))?;
        let dir_path = entry.path();
        if !dir_path.is_dir() {
            continue;
        }
        let po_path = dir_path.join("LC_MESSAGES").join("vivi.po");
        if !po_path.is_file() {
            continue;
        }
        let po_dir = entry
            .file_name()
            .into_string()
            .map_err(|os| format!("non-UTF-8 locale directory name: {os:?}"))?;
        found.push((po_dir, po_path));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

/// Parses a Gettext `Plural-Forms` header (`nplurals=K; plural=<expr>;`) into
/// `(nplurals, rust_usize_expr)` over `n: u64`.
pub fn parse_plural_expr(header: &str) -> Result<(usize, String), String> {
    let mut nplurals: Option<usize> = None;
    let mut plural_raw: Option<&str> = None;

    for part in header.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| format!("invalid Plural-Forms clause: {part:?}"))?;
        match key.trim() {
            "nplurals" => {
                if nplurals.is_some() {
                    return Err("duplicate nplurals in Plural-Forms header".into());
                }
                let val = value
                    .trim()
                    .parse::<usize>()
                    .map_err(|e| format!("invalid nplurals value: {e}"))?;
                if val == 0 {
                    return Err("nplurals must be at least 1".into());
                }
                nplurals = Some(val);
            }
            "plural" => {
                if plural_raw.is_some() {
                    return Err("duplicate plural expression in Plural-Forms header".into());
                }
                let expr = value.trim();
                if expr.is_empty() {
                    return Err("empty plural expression".into());
                }
                plural_raw = Some(expr);
            }
            other => {
                return Err(format!("unknown Plural-Forms field: {other:?}"));
            }
        }
    }

    let nplurals = nplurals.ok_or_else(|| "missing nplurals in Plural-Forms header".to_string())?;
    let plural_raw =
        plural_raw.ok_or_else(|| "missing plural expression in Plural-Forms header".to_string())?;

    let mut parser = PluralParser::new(plural_raw);
    let expr = parser.parse_ternary()?;
    parser.skip_ws();
    if parser.pos != parser.src.len() {
        return Err(format!(
            "unexpected trailing token at byte {} in plural expression: {:?}",
            parser.pos,
            &plural_raw[parser.pos..]
        ));
    }

    let (u64_expr, _) = as_u64(expr);
    Ok((nplurals, format!("({u64_expr}) as usize")))
}

/// Parses all PO files under `locales_dir` and emits Rust catalog source code.
pub fn generate_catalog(locales_dir: &Path) -> Result<String, String> {
    let po_files = discover_po_files(locales_dir)?;
    let mut locales = Vec::with_capacity(po_files.len());

    for (po_dir, po_path) in po_files {
        let content = std::fs::read_to_string(&po_path)
            .map_err(|e| format!("failed to read {}: {e}", po_path.display()))?;
        // rspolib 0.1.2's `From<Vec<u8>>` leaves `path_or_content` empty and silently parses nothing.
        let po = if po_path.to_str().is_some() {
            pofile(po_path.as_path())
        } else {
            pofile(content.as_str())
        }
        .map_err(|e| format!("failed to parse {}: {e}", po_path.display()))?;
        let (id, autonym) = locale_metadata(&po_dir, &po);
        let plural_header = po
            .metadata
            .get("Plural-Forms")
            .map(String::as_str)
            .unwrap_or("nplurals=2; plural=(n != 1);");
        let (nplurals, plural_expr) = parse_plural_expr(plural_header)
            .map_err(|e| format!("invalid Plural-Forms in {}: {e}", po_path.display()))?;

        let mut strings: BTreeMap<(String, String), String> = BTreeMap::new();
        let mut plurals: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();

        for entry in &po.entries {
            if entry.obsolete || entry.fuzzy() || entry.msgid.is_empty() {
                continue;
            }
            let ctx = entry.msgctxt.clone().unwrap_or_default();
            if entry.msgid_plural.is_some() {
                if entry.msgstr_plural.len() != nplurals
                    || entry.msgstr_plural.iter().any(|s| s.is_empty())
                {
                    continue;
                }
                plurals.insert((ctx, entry.msgid.clone()), entry.msgstr_plural.clone());
            } else if let Some(msgstr) = &entry.msgstr {
                if !msgstr.is_empty() {
                    strings.insert((ctx, entry.msgid.clone()), msgstr.clone());
                }
            }
        }

        locales.push(CompiledLocale {
            id,
            po_dir,
            autonym,
            nplurals,
            plural_expr,
            strings,
            plurals,
        });
    }

    let mut out = String::new();
    out.push_str(
        "pub struct LangInfo {\n\
         \x20   pub id: &'static str,\n\
         \x20   pub po_dir: &'static str,\n\
         \x20   pub autonym: &'static str,\n\
         }\n\n",
    );

    out.push_str("pub const LANGUAGES: &[LangInfo] = &[\n");
    out.push_str("    LangInfo { id: \"en\", po_dir: \"\", autonym: \"English\" },\n");
    for loc in &locales {
        writeln!(
            out,
            "    LangInfo {{ id: {:?}, po_dir: {:?}, autonym: {:?} }},",
            loc.id, loc.po_dir, loc.autonym
        )
        .unwrap();
    }
    out.push_str("];\n\n");

    for (i, loc) in locales.iter().enumerate() {
        let idx = i + 1;
        writeln!(out, "const STRINGS_{idx}: &[((&str, &str), &str)] = &[").unwrap();
        for ((ctx, msgid), msgstr) in &loc.strings {
            writeln!(out, "    (({ctx:?}, {msgid:?}), {msgstr:?}),").unwrap();
        }
        out.push_str("];\n\n");

        writeln!(out, "const PLURALS_{idx}: &[((&str, &str), &[&str])] = &[").unwrap();
        for ((ctx, msgid), forms) in &loc.plurals {
            write!(out, "    (({ctx:?}, {msgid:?}), &[").unwrap();
            for form in forms {
                write!(out, "{form:?}, ").unwrap();
            }
            out.push_str("]),\n");
        }
        out.push_str("];\n\n");
    }

    out.push_str(
        "pub fn lookup(locale: usize, ctx: &str, msgid: &str) -> Option<&'static str> {\n\
         \x20   let table: &[((&str, &str), &str)] = match locale {\n",
    );
    for i in 0..locales.len() {
        let idx = i + 1;
        writeln!(out, "        {idx} => STRINGS_{idx},").unwrap();
    }
    out.push_str(
        "        _ => return None,\n\
         \x20   };\n\
         \x20   table\n\
         \x20       .binary_search_by_key(&(ctx, msgid), |(k, _)| *k)\n\
         \x20       .ok()\n\
         \x20       .map(|i| table[i].1)\n\
         }\n\n",
    );

    out.push_str("pub fn plural_index(locale: usize, n: u64) -> usize {\n    match locale {\n");
    for (i, loc) in locales.iter().enumerate() {
        let idx = i + 1;
        if loc.nplurals == 1 {
            writeln!(out, "        {idx} => 0,").unwrap();
        } else {
            writeln!(
                out,
                "        {idx} => ({}).min({}),",
                loc.plural_expr,
                loc.nplurals - 1
            )
            .unwrap();
        }
    }
    out.push_str(
        "        _ => usize::from(n != 1),\n\
         \x20   }\n\
         }\n\n",
    );

    out.push_str(
        "pub fn lookup_plural(locale: usize, ctx: &str, msgid: &str, n: u64) -> Option<&'static str> {\n\
         \x20   let table: &[((&str, &str), &[&str])] = match locale {\n",
    );
    for i in 0..locales.len() {
        let idx = i + 1;
        writeln!(out, "        {idx} => PLURALS_{idx},").unwrap();
    }
    out.push_str(
        "        _ => return None,\n\
         \x20   };\n\
         \x20   let forms = table\n\
         \x20       .binary_search_by_key(&(ctx, msgid), |(k, _)| *k)\n\
         \x20       .ok()\n\
         \x20       .map(|i| table[i].1)?;\n\
         \x20   let idx = plural_index(locale, n);\n\
         \x20   forms.get(idx).or_else(|| forms.first()).copied()\n\
         }\n",
    );

    Ok(out)
}

struct CompiledLocale {
    id: String,
    po_dir: String,
    autonym: String,
    nplurals: usize,
    plural_expr: String,
    strings: BTreeMap<(String, String), String>,
    plurals: BTreeMap<(String, String), Vec<String>>,
}

fn locale_metadata(po_dir: &str, po: &rspolib::POFile) -> (String, String) {
    let id = po_dir.replace('_', "-");
    let autonym = po
        .metadata
        .get("X-Vivi-Autonym")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| match po_dir {
            "zh_CN" => "简体中文".to_string(),
            _ => id.clone(),
        });
    (id, autonym)
}

struct Expr {
    code: String,
    is_bool: bool,
    atomic: bool,
}

fn atom(code: String, atomic: bool) -> String {
    if atomic {
        code
    } else {
        format!("({code})")
    }
}

fn as_u64(expr: Expr) -> (String, bool) {
    if expr.is_bool {
        (format!("u64::from({})", expr.code), true)
    } else {
        (expr.code, expr.atomic)
    }
}

fn as_bool(expr: Expr) -> (String, bool) {
    if expr.is_bool {
        (expr.code, expr.atomic)
    } else {
        (format!("{} != 0u64", atom(expr.code, expr.atomic)), false)
    }
}

struct PluralParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> PluralParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek_byte(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn eat(&mut self, tok: &str) -> bool {
        self.skip_ws();
        if self.src[self.pos..].starts_with(tok.as_bytes()) {
            self.pos += tok.len();
            true
        } else {
            false
        }
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_or()?;
        if self.eat("?") {
            let (cond_code, _) = as_bool(cond);
            let then_expr = self.parse_ternary()?;
            if !self.eat(":") {
                return Err(format!("expected ':' at byte {}", self.pos));
            }
            let else_expr = self.parse_ternary()?;
            if then_expr.is_bool && else_expr.is_bool {
                Ok(Expr {
                    code: format!(
                        "if {cond_code} {{ {} }} else {{ {} }}",
                        then_expr.code, else_expr.code
                    ),
                    is_bool: true,
                    atomic: false,
                })
            } else {
                let (t_code, _) = as_u64(then_expr);
                let (e_code, _) = as_u64(else_expr);
                Ok(Expr {
                    code: format!("if {cond_code} {{ {t_code} }} else {{ {e_code} }}"),
                    is_bool: false,
                    atomic: false,
                })
            }
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while self.eat("||") {
            let rhs = self.parse_and()?;
            let (l, la) = as_bool(lhs);
            let (r, ra) = as_bool(rhs);
            lhs = Expr {
                code: format!("{} || {}", atom(l, la), atom(r, ra)),
                is_bool: true,
                atomic: false,
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_eq()?;
        while self.eat("&&") {
            let rhs = self.parse_eq()?;
            let (l, la) = as_bool(lhs);
            let (r, ra) = as_bool(rhs);
            lhs = Expr {
                code: format!("{} && {}", atom(l, la), atom(r, ra)),
                is_bool: true,
                atomic: false,
            };
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_rel()?;
        loop {
            let op = if self.eat("==") {
                "=="
            } else if self.eat("!=") {
                "!="
            } else {
                break;
            };
            let rhs = self.parse_rel()?;
            let (l, la) = as_u64(lhs);
            let (r, ra) = as_u64(rhs);
            lhs = Expr {
                code: format!("{} {op} {}", atom(l, la), atom(r, ra)),
                is_bool: true,
                atomic: false,
            };
        }
        Ok(lhs)
    }

    fn parse_rel(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_mod()?;
        loop {
            let op = if self.eat("<=") {
                "<="
            } else if self.eat(">=") {
                ">="
            } else if self.eat("<") {
                "<"
            } else if self.eat(">") {
                ">"
            } else {
                break;
            };
            let rhs = self.parse_mod()?;
            let (l, la) = as_u64(lhs);
            let (r, ra) = as_u64(rhs);
            lhs = Expr {
                code: format!("{} {op} {}", atom(l, la), atom(r, ra)),
                is_bool: true,
                atomic: false,
            };
        }
        Ok(lhs)
    }

    fn parse_mod(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_primary()?;
        while self.eat("%") {
            let rhs = self.parse_primary()?;
            let (l, la) = as_u64(lhs);
            let (r, ra) = as_u64(rhs);
            if r == "0u64" {
                return Err("modulo by zero in plural expression".into());
            }
            lhs = Expr {
                code: format!("{} % {}", atom(l, la), atom(r, ra)),
                is_bool: false,
                atomic: false,
            };
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let Some(b) = self.peek_byte() else {
            return Err("unexpected end of plural expression".into());
        };
        if b == b'(' {
            self.pos += 1;
            let inner = self.parse_ternary()?;
            if !self.eat(")") {
                return Err(format!("expected ')' at byte {}", self.pos));
            }
            return Ok(inner);
        }
        if b.is_ascii_digit() {
            let start = self.pos;
            while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            let num_str = std::str::from_utf8(&self.src[start..self.pos])
                .map_err(|e| format!("invalid integer literal: {e}"))?;
            let val = num_str
                .parse::<u64>()
                .map_err(|e| format!("invalid integer literal {num_str:?}: {e}"))?;
            return Ok(Expr {
                code: format!("{val}u64"),
                is_bool: false,
                atomic: true,
            });
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = self.pos;
            while self.pos < self.src.len()
                && (self.src[self.pos].is_ascii_alphanumeric() || self.src[self.pos] == b'_')
            {
                self.pos += 1;
            }
            let ident = std::str::from_utf8(&self.src[start..self.pos])
                .map_err(|e| format!("invalid identifier: {e}"))?;
            if ident == "n" {
                return Ok(Expr {
                    code: "n".into(),
                    is_bool: false,
                    atomic: true,
                });
            }
            return Err(format!(
                "unsupported identifier {ident:?} in plural expression"
            ));
        }
        Err(format!(
            "unexpected character {:?} at byte {}",
            b as char, self.pos
        ))
    }
}

#[cfg(test)]
mod po_tests {
    use super::*;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vivi_i18n_po_test_{}_{}_{}",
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

    fn run_rustc_snippet(label: &str, source: &str) -> String {
        let dir = TempDir::new(label);
        let src_path = dir.path().join("main.rs");
        let bin_name = if cfg!(windows) {
            "snippet.exe"
        } else {
            "snippet"
        };
        let bin_path = dir.path().join(bin_name);
        std::fs::write(&src_path, source).unwrap();

        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let compile = Command::new(rustc)
            .arg("--edition=2021")
            .arg("-D")
            .arg("warnings")
            .arg(&src_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("failed to invoke rustc");
        assert!(
            compile.status.success(),
            "generated Rust failed to compile:\nstderr:\n{}\nsource:\n{}",
            String::from_utf8_lossy(&compile.stderr),
            source
        );

        let run = Command::new(&bin_path)
            .output()
            .expect("failed to run compiled snippet");
        assert!(
            run.status.success(),
            "compiled snippet failed:\nstderr:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8(run.stdout).unwrap()
    }

    #[test]
    fn plural_expr_supports_chinese_english_slavic_and_rejects_bad_syntax() {
        let (n1, e1) = parse_plural_expr("nplurals=1; plural=0;").unwrap();
        assert_eq!((n1, e1.as_str()), (1, "(0u64) as usize"));
        let (n2, _) = parse_plural_expr("nplurals=2; plural=(n != 1);").unwrap();
        assert_eq!(n2, 2);
        let (n3, e3) = parse_plural_expr(
            "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);",
        )
        .unwrap();
        assert_eq!(n3, 3);
        assert!(e3.contains("if"));
        assert!(parse_plural_expr("nplurals=2; plural=system();").is_err());
        assert!(parse_plural_expr("nplurals=0; plural=0;").is_err());
        assert!(parse_plural_expr("nplurals=2; plural=n % 0;").is_err());
        assert!(parse_plural_expr("nplurals=2;").is_err());
        assert!(parse_plural_expr("plural=0;").is_err());
        assert!(parse_plural_expr("nplurals=2; plural=(n != 1;").is_err());
        assert!(parse_plural_expr("nplurals=2; plural=n + 1;").is_err());
    }

    #[test]
    fn plural_expr_evaluates_expected_indices_for_samples() {
        let (_, zh_expr) = parse_plural_expr("nplurals=1; plural=0;").unwrap();
        let (_, en_expr) = parse_plural_expr("nplurals=2; plural=(n != 1);").unwrap();
        let (_, ru_expr) = parse_plural_expr(
            "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);",
        )
        .unwrap();

        let src = format!(
            r#"
fn zh(n: u64) -> usize {{ let _ = n; {zh_expr} }}
fn en(n: u64) -> usize {{ {en_expr} }}
fn ru(n: u64) -> usize {{ {ru_expr} }}

fn main() {{
    let samples = [0u64, 1, 2, 4, 5, 11, 12, 14, 21, 22, 25, 111, 121];
    assert_eq!(
        samples.map(zh),
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        samples.map(en),
        [1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]
    );
    assert_eq!(
        samples.map(ru),
        [2, 0, 1, 1, 2, 2, 2, 2, 0, 1, 2, 2, 0]
    );
    print!("ok");
}}
"#
        );

        assert_eq!(run_rustc_snippet("plural_eval", &src), "ok");
    }

    #[test]
    fn generate_catalog_skips_fuzzy_empty_and_obsolete_entries() {
        let dir = TempDir::new("catalog");
        let po_dir = dir.path().join("zh_CN").join("LC_MESSAGES");
        std::fs::create_dir_all(&po_dir).unwrap();
        let po_content = r#"msgid ""
msgstr ""
"Project-Id-Version: vivi\n"
"Language: zh_CN\n"
"MIME-Version: 1.0\n"
"Content-Type: text/plain; charset=UTF-8\n"
"Content-Transfer-Encoding: 8bit\n"
"Plural-Forms: nplurals=1; plural=0;\n"
"X-Vivi-Autonym: 简体中文\n"

msgid "Close"
msgstr "关闭"

msgctxt "menu"
msgid "Open"
msgstr "打开"

msgid "{n} file"
msgid_plural "{n} files"
msgstr[0] "{n} 个文件"

#, fuzzy
msgid "Draft"
msgstr "草稿"

msgid "Untranslated"
msgstr ""

msgid "Quote \"test\"\nline"
msgstr "引号 \"测试\"\n换行"

#~ msgid "Legacy"
#~ msgstr "旧版"
"#;
        std::fs::write(po_dir.join("vivi.po"), po_content).unwrap();

        let code = generate_catalog(dir.path()).unwrap();
        assert!(code.contains("关闭"), "missing normal entry:\n{code}");
        assert!(code.contains("打开"), "missing contextual entry:\n{code}");
        assert!(code.contains("{n} 个文件"), "missing plural entry:\n{code}");
        assert!(code.contains("zh-CN"), "missing BCP-47 id:\n{code}");
        assert!(code.contains("简体中文"), "missing autonym:\n{code}");
        assert!(!code.contains("草稿"), "fuzzy entry leaked:\n{code}");
        assert!(
            !code.contains("Untranslated"),
            "empty entry leaked:\n{code}"
        );
        assert!(!code.contains("旧版"), "obsolete entry leaked:\n{code}");

        let harness = format!(
            r#"{code}

fn main() {{
    assert_eq!(LANGUAGES.len(), 2);
    assert_eq!(LANGUAGES[0].id, "en");
    assert_eq!(LANGUAGES[0].po_dir, "");
    assert_eq!(LANGUAGES[0].autonym, "English");
    assert_eq!(LANGUAGES[1].id, "zh-CN");
    assert_eq!(LANGUAGES[1].po_dir, "zh_CN");
    assert_eq!(LANGUAGES[1].autonym, "简体中文");

    assert_eq!(lookup(0, "", "Close"), None);
    assert_eq!(lookup(1, "", "Close"), Some("关闭"));
    assert_eq!(lookup(1, "", "Open"), None);
    assert_eq!(lookup(1, "menu", "Open"), Some("打开"));
    assert_eq!(lookup(1, "", "Draft"), None);
    assert_eq!(lookup(1, "", "Untranslated"), None);
    assert_eq!(lookup(1, "", "Legacy"), None);
    assert_eq!(lookup(1, "", "Quote \"test\"\nline"), Some("引号 \"测试\"\n换行"));

    assert_eq!(plural_index(0, 1), 0);
    assert_eq!(plural_index(0, 2), 1);
    assert_eq!(plural_index(1, 0), 0);
    assert_eq!(plural_index(1, 5), 0);
    assert_eq!(lookup_plural(1, "", "{{n}} file", 0), Some("{{n}} 个文件"));
    assert_eq!(lookup_plural(1, "", "{{n}} file", 5), Some("{{n}} 个文件"));
    assert_eq!(lookup_plural(0, "", "{{n}} file", 1), None);
    print!("ok");
}}
"#
        );
        assert_eq!(run_rustc_snippet("catalog_eval", &harness), "ok");
    }

    #[test]
    fn generate_catalog_sorts_locales_and_handles_slavic_plurals() {
        let dir = TempDir::new("catalog_multi");
        let zh_dir = dir.path().join("zh_CN").join("LC_MESSAGES");
        let ru_dir = dir.path().join("ru").join("LC_MESSAGES");
        std::fs::create_dir_all(&zh_dir).unwrap();
        std::fs::create_dir_all(&ru_dir).unwrap();

        std::fs::write(
            zh_dir.join("vivi.po"),
            r#"msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=1; plural=0;\n"

msgid "Play"
msgstr "播放"
"#,
        )
        .unwrap();

        std::fs::write(
            ru_dir.join("vivi.po"),
            r#"msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);\n"
"X-Vivi-Autonym: Русский\n"

msgid "{n} track"
msgid_plural "{n} tracks"
msgstr[0] "{n} трек"
msgstr[1] "{n} трека"
msgstr[2] "{n} треков"

msgid "{n} incomplete"
msgid_plural "{n} incompletes"
msgstr[0] "{n} неполный"
msgstr[1] ""
msgstr[2] "{n} неполных"
"#,
        )
        .unwrap();

        let code = generate_catalog(dir.path()).unwrap();
        assert!(
            !code.contains("неполный"),
            "incomplete plural leaked:\n{code}"
        );

        let harness = format!(
            r#"{code}

fn main() {{
    assert_eq!(LANGUAGES.len(), 3);
    assert_eq!(LANGUAGES[0].id, "en");
    assert_eq!(LANGUAGES[1].id, "ru");
    assert_eq!(LANGUAGES[1].autonym, "Русский");
    assert_eq!(LANGUAGES[2].id, "zh-CN");
    assert_eq!(LANGUAGES[2].autonym, "简体中文");

    assert_eq!(lookup_plural(1, "", "{{n}} track", 1), Some("{{n}} трек"));
    assert_eq!(lookup_plural(1, "", "{{n}} track", 2), Some("{{n}} трека"));
    assert_eq!(lookup_plural(1, "", "{{n}} track", 5), Some("{{n}} треков"));
    assert_eq!(lookup_plural(1, "", "{{n}} track", 11), Some("{{n}} треков"));
    assert_eq!(lookup_plural(1, "", "{{n}} track", 21), Some("{{n}} трек"));
    assert_eq!(lookup_plural(1, "", "{{n}} incomplete", 1), None);
    assert_eq!(lookup(2, "", "Play"), Some("播放"));
    print!("ok");
}}
"#
        );
        assert_eq!(run_rustc_snippet("catalog_multi_eval", &harness), "ok");
    }
}
