//! Clean-room Valve KeyValues (VDF / ACF) text parser.

use crate::error::{ColdShelfError, Result};
use std::collections::BTreeMap;

/// Parsed node in a Valve KeyValues document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Map(BTreeMap<String, VdfValue>),
}

impl VdfValue {
    /// Looks up a child value by key using ASCII case-insensitive matching.
    pub fn get_ci(&self, key: &str) -> Option<&VdfValue> {
        match self {
            Self::Map(map) => map
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Self::Str(_) => None,
        }
    }

    /// Returns the string payload if this value is `VdfValue::Str`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            Self::Map(_) => None,
        }
    }

    /// Returns the inner map if this value is `VdfValue::Map`.
    pub fn as_map(&self) -> Option<&BTreeMap<String, VdfValue>> {
        match self {
            Self::Map(m) => Some(m),
            Self::Str(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Atom(String),
    OpenBrace,
    CloseBrace,
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '{' {
            tokens.push(Token::OpenBrace);
            i += 1;
            continue;
        }
        if ch == '}' {
            tokens.push(Token::CloseBrace);
            i += 1;
            continue;
        }
        if ch == '"' {
            i += 1;
            let mut buf = String::new();
            let mut closed = false;
            while i < chars.len() {
                let c = chars[i];
                if c == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    match next {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        '\\' => buf.push('\\'),
                        '"' => buf.push('"'),
                        other => buf.push(other),
                    }
                    i += 2;
                    continue;
                }
                if c == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                buf.push(c);
                i += 1;
            }
            if !closed {
                return Err(ColdShelfError::StoreError(
                    "unterminated quoted string in VDF/ACF".to_owned(),
                ));
            }
            tokens.push(Token::Atom(buf));
            continue;
        }

        let mut bare = String::new();
        while i < chars.len()
            && !chars[i].is_whitespace()
            && chars[i] != '{'
            && chars[i] != '}'
            && chars[i] != '"'
        {
            bare.push(chars[i]);
            i += 1;
        }
        if !bare.is_empty() {
            tokens.push(Token::Atom(bare));
        }
    }

    Ok(tokens)
}

fn parse_map(tokens: &[Token], pos: &mut usize, expect_closing_brace: bool) -> Result<VdfValue> {
    let mut map = BTreeMap::new();

    while *pos < tokens.len() {
        match &tokens[*pos] {
            Token::CloseBrace => {
                if expect_closing_brace {
                    *pos += 1;
                    return Ok(VdfValue::Map(map));
                }
                return Err(ColdShelfError::StoreError(
                    "unexpected '}' at root of VDF/ACF".to_owned(),
                ));
            }
            Token::OpenBrace => {
                return Err(ColdShelfError::StoreError(
                    "unexpected '{' without preceding key in VDF/ACF".to_owned(),
                ));
            }
            Token::Atom(key) => {
                let key = key.clone();
                *pos += 1;
                if *pos >= tokens.len() {
                    return Err(ColdShelfError::StoreError(format!(
                        "missing value for VDF key '{key}'"
                    )));
                }
                let val = match &tokens[*pos] {
                    Token::OpenBrace => {
                        *pos += 1;
                        parse_map(tokens, pos, true)?
                    }
                    Token::Atom(s) => {
                        let s = s.clone();
                        *pos += 1;
                        VdfValue::Str(s)
                    }
                    Token::CloseBrace => {
                        return Err(ColdShelfError::StoreError(format!(
                            "unexpected '}}' after VDF key '{key}'"
                        )));
                    }
                };
                map.insert(key, val);
            }
        }
    }

    if expect_closing_brace {
        return Err(ColdShelfError::StoreError(
            "unclosed '{' block in VDF/ACF".to_owned(),
        ));
    }

    Ok(VdfValue::Map(map))
}

/// Parses a Valve KeyValues (`.vdf` / `.acf`) document into a nested map.
pub fn parse_vdf(input: &str) -> Result<VdfValue> {
    let cleaned = input.trim_start_matches('\u{feff}');
    let tokens = tokenize(cleaned)?;
    let mut pos = 0;
    parse_map(&tokens, &mut pos, false)
}

/// Escapes a string for writing inside double-quoted VDF/ACF values.
pub fn escape_vdf_str(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_libraryfolders_vdf() {
        let vdf = r#"
        // Steam library folders
        "libraryfolders"
        {
            "0"
            {
                "path"      "C:\\Program Files (x86)\\Steam"
                "label"     ""
            }
            "1"
            {
                "path"      "/mnt/games/SteamLibrary"
            }
        }
        "#;

        let root = parse_vdf(vdf).expect("parse vdf");
        let libs = root.get_ci("libraryfolders").expect("libraryfolders");
        assert_eq!(
            libs.get_ci("0")
                .and_then(|v| v.get_ci("path"))
                .and_then(VdfValue::as_str),
            Some("C:\\Program Files (x86)\\Steam")
        );
        assert_eq!(
            libs.get_ci("1")
                .and_then(|v| v.get_ci("path"))
                .and_then(VdfValue::as_str),
            Some("/mnt/games/SteamLibrary")
        );
    }

    #[test]
    fn parses_appmanifest_acf() {
        let acf = r#"
        "AppState"
        {
            "appid"         "620"
            "Universe"      "1"
            "name"          "Portal 2"
            "StateFlags"    "4"
            "installdir"    "Portal 2"
            "SizeOnDisk"    "123456789"
            "buildid"       "14289103"
        }
        "#;

        let root = parse_vdf(acf).expect("parse acf");
        let app = root.get_ci("AppState").expect("AppState");
        assert_eq!(app.get_ci("appid").and_then(VdfValue::as_str), Some("620"));
        assert_eq!(
            app.get_ci("name").and_then(VdfValue::as_str),
            Some("Portal 2")
        );
        assert_eq!(
            app.get_ci("buildid").and_then(VdfValue::as_str),
            Some("14289103")
        );
    }
}
