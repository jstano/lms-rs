//! A rule setting that maps a **language to a message**, as `{"en":"Hello","es":"Hola"}`.
//!
//! Ground truth: `taps/taps/src/main/java/com/unifocus/watson/common/labor/rules/validator/JsonResourceMapValidator.java`
//! and `~/workspace/unifocus/legacy-tbx-10.0/legacy-tbx-core/src/main/java/com/unifocus/tbx/locale/LocaleUtil.java`.
//!
//! Java reads these with `org.json.JSONObject`, which is **lenient**: single-quoted
//! strings, unquoted keys and bare values all parse (the specs write
//! `{'en':'XYZ'}`). [`parse`] accepts the same loose shape — a brace-delimited,
//! comma-separated list of `key : value` pairs, each side quoted with `'` or `"` or
//! bare — which is all the rules need.

/// `LocaleUtil.getSupportedLanguages()`.
pub const SUPPORTED_LANGUAGES: [&str; 8] = ["en", "fr", "es", "zh", "ja", "de", "ru", "pt"];

/// Why a loose JSON object failed to parse: where `new JSONObject(text)` throws
/// (not an object, unterminated, stray text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAnObject;

/// Parse a loose JSON object of string pairs, in source order.
pub fn parse(text: &str) -> Result<Vec<(String, String)>, NotAnObject> {
    let mut chars = text.trim().chars().peekable();
    if chars.next() != Some('{') {
        return Err(NotAnObject);
    }
    let mut pairs = Vec::new();
    loop {
        skip_ws(&mut chars);
        match chars.peek() {
            Some('}') => {
                chars.next();
                break;
            }
            None => return Err(NotAnObject),
            _ => {}
        }
        let key = token(&mut chars)?;
        skip_ws(&mut chars);
        if !matches!(chars.next(), Some(':') | Some('=')) {
            return Err(NotAnObject);
        }
        skip_ws(&mut chars);
        let value = token(&mut chars)?;
        pairs.push((key, value));
        skip_ws(&mut chars);
        match chars.next() {
            Some(',') | Some(';') => {}
            Some('}') => break,
            _ => return Err(NotAnObject),
        }
    }
    skip_ws(&mut chars);
    if chars.next().is_some() {
        return Err(NotAnObject);
    }
    Ok(pairs)
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip_ws(chars: &mut Chars) {
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
}

fn token(chars: &mut Chars) -> Result<String, NotAnObject> {
    match chars.peek().copied() {
        Some(quote @ ('\'' | '"')) => {
            chars.next();
            let mut out = String::new();
            loop {
                match chars.next() {
                    Some(c) if c == quote => return Ok(out),
                    Some('\\') => out.push(chars.next().ok_or(NotAnObject)?),
                    Some(c) => out.push(c),
                    None => return Err(NotAnObject),
                }
            }
        }
        Some(_) => {
            let mut out = String::new();
            while let Some(&c) = chars.peek() {
                if matches!(c, ':' | '=' | ',' | ';' | '}') || c.is_whitespace() {
                    break;
                }
                out.push(c);
                chars.next();
            }
            if out.is_empty() {
                Err(NotAnObject)
            } else {
                Ok(out)
            }
        }
        None => Err(NotAnObject),
    }
}

/// `JsonResourceMapValidator.isValidResourceMap`: empty or absent is valid, otherwise
/// an object whose every key is a supported language and every value non-empty.
pub fn is_valid_resource_map(json: Option<&str>) -> bool {
    match json {
        None => true,
        Some("") => true,
        Some(text) => parse(text).is_ok_and(|pairs| {
            pairs
                .iter()
                .all(|(k, v)| SUPPORTED_LANGUAGES.contains(&k.as_str()) && !v.is_empty())
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- java_parity_tests: JsonResourceMapValidatorTest.groovy ----

    #[test]
    fn is_valid_resource_map_returns_the_correct_value() {
        for (json, expected, scenario) in [
            (None, true, "null json string should be true"),
            (Some(""), true, "empty json string should be true"),
            (Some("{}"), true, "empty map should be true"),
            (Some("[]"), false, "json array should be false"),
            (
                Some("{'en':'some message'}"),
                true,
                "valid language with message should be true",
            ),
            (
                Some("{'en':'some message', 'ja':'other'}"),
                true,
                "multiple valid languages should be true",
            ),
            (
                Some("{'':'some message'}"),
                false,
                "empty language should be false",
            ),
            (
                Some("{'en':'some message', '':'some message'}"),
                false,
                "empty language with valid language should be false",
            ),
            (Some("{'en':''}"), false, "empty message should be false"),
            (
                Some("{'en':'some message', 'ja':''}"),
                false,
                "empty message with valid message should be false",
            ),
        ] {
            assert_eq!(is_valid_resource_map(json), expected, "{scenario}");
        }
    }

    // ---- behaviour from the Java ----

    #[test]
    fn an_unsupported_language_is_invalid() {
        assert!(!is_valid_resource_map(Some(r#"{"xx":"hello"}"#)));
        for language in SUPPORTED_LANGUAGES {
            assert!(is_valid_resource_map(Some(&format!(
                r#"{{"{language}":"m"}}"#
            ))));
        }
    }

    #[test]
    fn the_parser_accepts_both_quote_styles_bare_tokens_and_escapes() {
        assert_eq!(
            parse(r#" { "en" : 'it\'s', es:Hola , "fr":"a,b" } "#).unwrap(),
            vec![
                ("en".to_string(), "it's".to_string()),
                ("es".to_string(), "Hola".to_string()),
                ("fr".to_string(), "a,b".to_string())
            ]
        );
    }

    #[test]
    fn malformed_text_is_rejected() {
        for bad in [
            "",
            "{",
            "{'en'}",
            "{'en':'x'",
            "{'en':'x'} trailing",
            "{'en':'x',,}",
            "[1]",
            "x",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
