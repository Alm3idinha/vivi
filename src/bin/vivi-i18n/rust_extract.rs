use std::collections::{BTreeMap, HashSet};

use crate::{record_entry, EntryKey, ExtractedEntry};

const TR_FUNCS: &[&str] = &[
    "tr",
    "tr_ctx",
    "tr_n",
    "tr_n_ctx",
    "tr_fmt",
    "tr_fmt_ctx",
    "tr1",
    "tr_mark",
];

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

// ---------------------------------------------------------------------------
// Rust lexer & extractor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RustTok {
    Ident(String),
    Str(String),
    ByteStr,
    CharLit,
    Lifetime,
    ColonColon,
    Dot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Hash,
    Eq,
    Colon,
    Other(char),
}

struct RustLexer<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
}

impl<'a> RustLexer<'a> {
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
                let mut depth = 1usize;
                while depth > 0 {
                    if self.peek_str("/*") {
                        self.bump();
                        self.bump();
                        depth += 1;
                    } else if self.peek_str("*/") {
                        self.bump();
                        self.bump();
                        depth -= 1;
                    } else if self.bump().is_none() {
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    fn parse_escape(&mut self) -> Option<char> {
        let esc = self.bump()?;
        match esc {
            '\\' => Some('\\'),
            '"' => Some('"'),
            '\'' => Some('\''),
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            '0' => Some('\0'),
            'x' => {
                let mut val = 0u32;
                for _ in 0..2 {
                    let h = self.bump()?.to_digit(16)?;
                    val = (val << 4) | h;
                }
                char::from_u32(val)
            }
            'u' => {
                if self.bump()? != '{' {
                    return None;
                }
                let mut val = 0u32;
                let mut any = false;
                while let Some(ch) = self.bump() {
                    if ch == '}' {
                        return if any { char::from_u32(val) } else { None };
                    }
                    if ch == '_' {
                        continue;
                    }
                    let d = ch.to_digit(16)?;
                    val = (val << 4) | d;
                    any = true;
                }
                None
            }
            '\n' => {
                self.skip_string_continuation_ws();
                None
            }
            '\r' => {
                if self.peek() == Some('\n') {
                    self.bump();
                }
                self.skip_string_continuation_ws();
                None
            }
            other => Some(other),
        }
    }

    fn skip_string_continuation_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn parse_regular_string(&mut self) -> Option<String> {
        if self.bump() != Some('"') {
            return None;
        }
        let mut out = String::new();
        while let Some(ch) = self.bump() {
            match ch {
                '"' => return Some(out),
                '\\' => {
                    if let Some(decoded) = self.parse_escape() {
                        out.push(decoded);
                    }
                }
                other => out.push(other),
            }
        }
        None
    }

    fn try_parse_raw_string(&mut self, prefix_len: usize) -> Option<String> {
        let saved_pos = self.pos;
        let saved_line = self.line;
        self.pos += prefix_len;
        let mut hashes = 0usize;
        while self.peek() == Some('#') {
            self.bump();
            hashes += 1;
        }
        if self.peek() != Some('"') {
            self.pos = saved_pos;
            self.line = saved_line;
            return None;
        }
        self.bump();
        let start = self.pos;
        while let Some(ch) = self.bump() {
            if ch == '"' {
                let after_quote = self.pos;
                let mut matched = 0usize;
                while matched < hashes && self.peek() == Some('#') {
                    self.bump();
                    matched += 1;
                }
                if matched == hashes {
                    return Some(self.src[start..after_quote - 1].to_string());
                }
            }
        }
        None
    }

    fn try_parse_char_literal(&mut self) -> bool {
        let saved_pos = self.pos;
        let saved_line = self.line;
        if self.bump() != Some('\'') {
            return false;
        }
        match self.bump() {
            Some('\\') => {
                let _ = self.parse_escape();
            }
            Some('\'') | None => {
                self.pos = saved_pos;
                self.line = saved_line;
                return false;
            }
            Some(_) => {}
        }
        if self.peek() == Some('\'') {
            self.bump();
            true
        } else {
            self.pos = saved_pos;
            self.line = saved_line;
            false
        }
    }

    fn next_token(&mut self) -> Option<(RustTok, usize)> {
        self.skip_ws_and_comments();
        let line = self.line;
        let ch = self.peek()?;

        if ch == '"' {
            let s = self.parse_regular_string()?;
            return Some((RustTok::Str(s), line));
        }

        if ch == '\'' {
            if self.try_parse_char_literal() {
                return Some((RustTok::CharLit, line));
            }
            self.bump();
            while let Some(c) = self.peek() {
                if is_ident_continue(c) {
                    self.bump();
                } else {
                    break;
                }
            }
            return Some((RustTok::Lifetime, line));
        }

        if is_ident_start(ch) {
            if self.peek_str("br#") || self.peek_str("br\"") {
                if self.try_parse_raw_string(2).is_some() {
                    return Some((RustTok::ByteStr, line));
                }
            } else if self.peek_str("r#") || self.peek_str("r\"") {
                if let Some(s) = self.try_parse_raw_string(1) {
                    return Some((RustTok::Str(s), line));
                }
            } else if self.peek_str("b\"") {
                self.bump();
                let _ = self.parse_regular_string();
                return Some((RustTok::ByteStr, line));
            } else if self.peek_str("b'") {
                self.bump();
                let _ = self.try_parse_char_literal();
                return Some((RustTok::CharLit, line));
            }
            let start = self.pos;
            self.bump();
            while let Some(c) = self.peek() {
                if is_ident_continue(c) {
                    self.bump();
                } else {
                    break;
                }
            }
            return Some((RustTok::Ident(self.src[start..self.pos].to_string()), line));
        }

        if self.peek_str("::") {
            self.bump();
            self.bump();
            return Some((RustTok::ColonColon, line));
        }

        self.bump();
        let tok = match ch {
            '.' => RustTok::Dot,
            '(' => RustTok::LParen,
            ')' => RustTok::RParen,
            '[' => RustTok::LBracket,
            ']' => RustTok::RBracket,
            '{' => RustTok::LBrace,
            '}' => RustTok::RBrace,
            ',' => RustTok::Comma,
            ';' => RustTok::Semi,
            '#' => RustTok::Hash,
            '=' => RustTok::Eq,
            ':' => RustTok::Colon,
            other => RustTok::Other(other),
        };
        Some((tok, line))
    }
}

fn tokenize_rust(source: &str) -> Vec<(RustTok, usize)> {
    let mut lex = RustLexer::new(source);
    let mut tokens = Vec::new();
    while let Some(tok) = lex.next_token() {
        tokens.push(tok);
    }
    tokens
}

fn is_cfg_test_attr(tokens: &[(RustTok, usize)], start: usize) -> (bool, usize) {
    // Expects tokens[start] == Hash and tokens[start + 1] == LBracket.
    if start + 1 >= tokens.len() || tokens[start + 1].0 != RustTok::LBracket {
        return (false, start + 1);
    }
    let mut i = start + 2;
    let mut depth = 1usize;
    while i < tokens.len() && depth > 0 {
        match tokens[i].0 {
            RustTok::LBracket => depth += 1,
            RustTok::RBracket => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    let inner = &tokens[start + 2..i.saturating_sub(1)];
    let is_cfg_test = inner.len() == 4
        && matches!(&inner[0].0, RustTok::Ident(s) if s == "cfg")
        && inner[1].0 == RustTok::LParen
        && matches!(&inner[2].0, RustTok::Ident(s) if s == "test")
        && inner[3].0 == RustTok::RParen;
    (is_cfg_test, i)
}

fn skip_rust_item(tokens: &[(RustTok, usize)], mut i: usize) -> usize {
    // Skip any additional outer attributes before the item itself.
    while i + 1 < tokens.len()
        && tokens[i].0 == RustTok::Hash
        && tokens[i + 1].0 == RustTok::LBracket
    {
        let (_, next) = is_cfg_test_attr(tokens, i);
        i = next;
    }
    let mut paren = 0usize;
    let mut bracket = 0usize;
    while i < tokens.len() {
        match tokens[i].0 {
            RustTok::LParen => paren += 1,
            RustTok::RParen => paren = paren.saturating_sub(1),
            RustTok::LBracket => bracket += 1,
            RustTok::RBracket => bracket = bracket.saturating_sub(1),
            RustTok::Semi if paren == 0 && bracket == 0 => return i + 1,
            RustTok::LBrace if paren == 0 && bracket == 0 => {
                let mut brace = 1usize;
                i += 1;
                while i < tokens.len() && brace > 0 {
                    match tokens[i].0 {
                        RustTok::LBrace => brace += 1,
                        RustTok::RBrace => brace -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                return i;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

fn parse_leading_str_args(
    tokens: &[(RustTok, usize)],
    lparen_idx: usize,
    count: usize,
) -> Option<Vec<String>> {
    let mut args = Vec::with_capacity(count);
    let mut i = lparen_idx + 1;
    for arg_idx in 0..count {
        match tokens.get(i)?.0 {
            RustTok::Str(ref s) => {
                args.push(s.clone());
                i += 1;
            }
            _ => return None,
        }
        if arg_idx + 1 < count {
            if tokens.get(i)?.0 != RustTok::Comma {
                return None;
            }
            i += 1;
        }
    }
    Some(args)
}

pub(crate) fn extract_rust_source(
    source: &str,
    rel_path: &str,
    entries: &mut BTreeMap<EntryKey, ExtractedEntry>,
) {
    let tokens = tokenize_rust(source);
    let mut scopes: Vec<HashSet<String>> = vec![HashSet::new()];
    let mut i = 0usize;

    while i < tokens.len() {
        // Skip `#[cfg(test)]` items so test fixtures never pollute `vivi.pot`.
        if tokens[i].0 == RustTok::Hash
            && tokens
                .get(i + 1)
                .is_some_and(|(t, _)| *t == RustTok::LBracket)
        {
            let (is_test, next) = is_cfg_test_attr(&tokens, i);
            if is_test {
                i = skip_rust_item(&tokens, next);
                continue;
            }
            i = next;
            continue;
        }

        match &tokens[i].0 {
            RustTok::LBrace => {
                scopes.push(HashSet::new());
            }
            RustTok::RBrace => {
                if scopes.len() > 1 {
                    scopes.pop();
                }
            }
            RustTok::Ident(kw) if kw == "let" => {
                let mut j = i + 1;
                if matches!(tokens.get(j), Some((RustTok::Ident(m), _)) if m == "mut") {
                    j += 1;
                }
                if let Some((RustTok::Ident(name), _)) = tokens.get(j) {
                    if TR_FUNCS.contains(&name.as_str())
                        && matches!(tokens.get(j + 1), Some((RustTok::Eq | RustTok::Colon, _)))
                    {
                        if let Some(scope) = scopes.last_mut() {
                            scope.insert(name.clone());
                        }
                    }
                }
            }
            RustTok::Ident(name)
                if TR_FUNCS.contains(&name.as_str())
                    && tokens
                        .get(i + 1)
                        .is_some_and(|(t, _)| *t == RustTok::LParen) =>
            {
                let line = tokens[i].1;
                let prev = i.checked_sub(1).map(|idx| &tokens[idx].0);
                let allowed = match prev {
                    Some(RustTok::Dot) => false,
                    Some(RustTok::Ident(kw)) if kw == "fn" => false,
                    Some(RustTok::ColonColon) => {
                        i >= 2 && matches!(&tokens[i - 2].0, RustTok::Ident(m) if m == "i18n")
                    }
                    _ => !scopes.iter().any(|s| s.contains(name)),
                };
                if allowed {
                    match name.as_str() {
                        "tr" | "tr1" | "tr_fmt" | "tr_mark" => {
                            if let Some(args) = parse_leading_str_args(&tokens, i + 1, 1) {
                                record_entry(entries, None, args[0].clone(), None, rel_path, line);
                            }
                        }
                        "tr_ctx" | "tr_fmt_ctx" => {
                            if let Some(args) = parse_leading_str_args(&tokens, i + 1, 2) {
                                record_entry(
                                    entries,
                                    Some(args[0].clone()),
                                    args[1].clone(),
                                    None,
                                    rel_path,
                                    line,
                                );
                            }
                        }
                        "tr_n" => {
                            if let Some(args) = parse_leading_str_args(&tokens, i + 1, 2) {
                                record_entry(
                                    entries,
                                    None,
                                    args[0].clone(),
                                    Some(args[1].clone()),
                                    rel_path,
                                    line,
                                );
                            }
                        }
                        "tr_n_ctx" => {
                            if let Some(args) = parse_leading_str_args(&tokens, i + 1, 3) {
                                record_entry(
                                    entries,
                                    Some(args[0].clone()),
                                    args[1].clone(),
                                    Some(args[2].clone()),
                                    rel_path,
                                    line,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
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
    fn extract_rust_calls() {
        let rust_src = r##"
// i18n::tr("ignored line comment")
/* /* nested */ tr("ignored block comment") */
fn demo(name: &str, c: u64) {
    let _ = i18n::tr("Save");
    let _ = crate::i18n::tr("Save"); // duplicate
    let _ = tr_ctx("tray", "Quit");
    let _ = tr_n("{n} song", "{n} songs", c);
    let _ = tr_n_ctx("queue", "{n} row", "{n} rows", c);
    let _ = tr_fmt("Version {ver}", &[("ver", &name)]);
    let _ = tr_fmt_ctx("about", "Build {id}", &[("id", &name)]);
    let _ = tr1("Open {}", name);
    let _ = tr_mark("Skip Intro & Credits");
    let _ = tr(r#"Raw "string""#);
    // Must not false-match unrelated identifiers or method calls.
    let _ = substr("nope");
    let _ = str("nope");
    let _ = obj.tr("nope");
    let _ = other_mod::tr("nope");
    let _ = tr_ctx("", "Empty ctx normalizes");
}

fn shadowed() {
    let tr = |k: &str| k;
    let _ = tr("sub");
    let _ = tr("audio");
    let _ = i18n::tr("Qualified still extracted");
}

#[cfg(test)]
mod tests {
    #[test]
    fn ignored() {
        let _ = tr("Test fixture must not leak");
    }
}
"##;

        let mut entries = BTreeMap::new();
        extract_rust_source(rust_src, "src/demo.rs", &mut entries);

        let save = entries.get(&key(None, "Save")).expect("Save");
        assert_eq!(save.occurrences.len(), 2);

        assert!(entries.contains_key(&key(Some("tray"), "Quit")));
        assert_eq!(
            entries
                .get(&key(None, "{n} song"))
                .and_then(|e| e.msgid_plural.as_deref()),
            Some("{n} songs")
        );
        assert_eq!(
            entries
                .get(&key(Some("queue"), "{n} row"))
                .and_then(|e| e.msgid_plural.as_deref()),
            Some("{n} rows")
        );
        assert!(entries.contains_key(&key(None, "Version {ver}")));
        assert!(entries.contains_key(&key(Some("about"), "Build {id}")));
        assert!(entries.contains_key(&key(None, "Open {}")));
        assert!(entries.contains_key(&key(None, "Skip Intro & Credits")));
        assert!(entries.contains_key(&key(None, "Raw \"string\"")));
        assert!(entries.contains_key(&key(None, "Empty ctx normalizes")));
        assert!(entries.contains_key(&key(None, "Qualified still extracted")));

        // Verify ignored items did NOT leak.
        for bad in [
            "ignored line comment",
            "ignored block comment",
            "nope",
            "sub",
            "audio",
            "Test fixture must not leak",
        ] {
            assert!(
                !entries.keys().any(|k| k.msgid == bad),
                "unexpectedly extracted {bad:?}"
            );
        }
    }
}
