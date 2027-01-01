//! Changes in a project's settings, which are JSON. What isn't changed stays as it was written, also what this library
//! doesn't know.

use crate::file::File;
use crate::layout::quote;
use serde_json::Value;
use std::ops::Range;

/// Empty if they can't be read.
pub(crate) fn read(settings: &File) -> Value {
    serde_json::from_str(settings.to_string().trim_start_matches('\u{feff}')).unwrap_or_default()
}

struct Member {
    name: String,
    /// From the quote before the name to the end of the value.
    whole: Range<usize>,
    value: Range<usize>,
}

/// Where the next token begins: what is before it is white space.
fn skip(text: &str, at: usize) -> usize {
    at + text[at..].len() - text[at..].trim_start().len()
}

/// Where the value ends that begins at `at`. The text is valid JSON.
fn end_of(text: &str, at: usize) -> usize {
    let (bytes, mut n, mut depth) = (text.as_bytes(), at, 0);
    loop {
        match bytes[n] {
            b'"' => {
                n += 1;
                while bytes[n] != b'"' {
                    n += if bytes[n] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            _ if depth == 0 => {
                // A number or a word.
                while n + 1 < bytes.len() && !matches!(bytes[n + 1], b',' | b'}' | b']') && !bytes[n + 1].is_ascii_whitespace() {
                    n += 1;
                }
            }
            _ => {}
        }
        n += 1;
        if depth == 0 {
            return n;
        }
    }
}

/// What is in the object that begins at `at`.
fn members(text: &str, at: usize) -> Vec<Member> {
    let (mut all, mut n) = (Vec::new(), skip(text, at + 1));
    while text.as_bytes()[n] == b'"' {
        let name = n..end_of(text, n);
        let value = skip(text, skip(text, name.end) + 1);
        let value = value..end_of(text, value);
        n = skip(text, value.end);
        if text.as_bytes()[n] == b',' {
            n = skip(text, n + 1);
        }
        all.push(Member { name: serde_json::from_str(&text[name.clone()]).unwrap_or_default(), whole: name.start..value.end, value });
    }
    all
}

/// As KiCad writes it, `depth` levels down.
fn pretty(value: &Value, depth: usize) -> String {
    serde_json::to_string_pretty(value).expect("it is one").replace('\n', &format!("\n{}", "  ".repeat(depth)))
}

/// Puts a value in the place of the one that is at `path`. What is on the way there is made, if it isn't there yet:
/// KiCad has the names in the order of the alphabet. None if the text isn't an object, or something on the way isn't.
pub(crate) fn set(text: &str, path: &[&str], value: &Value) -> Option<String> {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok().filter(Value::is_object)?;
    let mut at = text.find('{')?;
    for (depth, name) in path.iter().enumerate() {
        let all = members(text, at);
        if let Some(there) = all.iter().find(|m| m.name == *name) {
            if depth + 1 == path.len() {
                let same = serde_json::from_str::<Value>(&text[there.value.clone()]).is_ok_and(|old| old == *value);
                return Some(if same { text.into() } else { [&text[..there.value.start], &pretty(value, depth + 1), &text[there.value.end..]].concat() });
            }
            at = there.value.start;
            if text.as_bytes()[at] != b'{' {
                return None;
            }
            continue;
        }
        let inside = path[depth + 1..].iter().rev().fold(value.clone(), |v, name| Value::Object([(name.to_string(), v)].into_iter().collect()));
        let (space, new) = ("  ".repeat(depth + 1), format!("{}: {}", quote(name), pretty(&inside, depth + 1)));
        return Some(match all.iter().rfind(|m| m.name.as_str() < *name) {
            Some(before) => format!("{},\n{space}{new}{}", &text[..before.whole.end], &text[before.whole.end..]),
            None if all.is_empty() => format!("{{\n{space}{new}\n{}}}{}", "  ".repeat(depth), &text[end_of(text, at)..]).replacen('{', &format!("{}{{", &text[..at]), 1),
            None => format!("{}{new},\n{space}{}", &text[..all[0].whole.start], &text[all[0].whole.start..]),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_value_takes_the_place_of_another_and_the_rest_stays() {
        let text = "{\n  \"a\" : {\"deep\": [1, {\"x\": \"}\\\"\"}] , \"n\":12.0},\n  \"z\": \"\\u00fc\"\n}\n";
        assert_eq!(set(text, &["a", "n"], &json!(3)).unwrap(), text.replace("12.0", "3"));
        assert_eq!(set(text, &["a", "deep"], &json!([])).unwrap(), text.replace("[1, {\"x\": \"}\\\"\"}]", "[]"));
        assert_eq!(set(text, &["z"], &json!("ü")).unwrap(), text, "the same again is no change");
        assert_eq!(set(text, &["z"], &json!(["b"])).unwrap(), text.replace("\"\\u00fc\"", "[\n    \"b\"\n  ]"));
        assert_eq!((set(text, &["z", "in"], &json!(1)), set("[]", &["a"], &json!(1)), set("{", &["a"], &json!(1))), (None, None, None));
    }

    #[test]
    fn what_isnt_there_yet_is_made_where_kicad_has_it() {
        for (before, after) in [
            ("{}", "{\n  \"m\": {\n    \"n\": 1\n  }\n}"),
            ("\u{feff}{ }\n", "\u{feff}{\n  \"m\": {\n    \"n\": 1\n  }\n}\n"),
            ("{\n  \"a\": {}\n}\n", "{\n  \"a\": {},\n  \"m\": {\n    \"n\": 1\n  }\n}\n"),
            ("{\n  \"z\": 1\n}\n", "{\n  \"m\": {\n    \"n\": 1\n  },\n  \"z\": 1\n}\n"),
            ("{\n  \"a\": 1,\n  \"m\": {},\n  \"z\": 1\n}\n", "{\n  \"a\": 1,\n  \"m\": {\n    \"n\": 1\n  },\n  \"z\": 1\n}\n"),
            ("{\n  \"m\": {\n    \"a\": 1,\n    \"z\": 2\n  }\n}\n", "{\n  \"m\": {\n    \"a\": 1,\n    \"n\": 1,\n    \"z\": 2\n  }\n}\n"),
        ] {
            assert_eq!(set(before, &["m", "n"], &json!(1)).as_deref(), Some(after), "{before}");
        }
    }
}
