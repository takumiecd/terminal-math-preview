use std::fmt::Write;

pub fn json_escape(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            c if c.is_control() => {
                let _ = write!(escaped, "\\u{:04x}", c as u32);
            }
            c => escaped.push(c),
        }
    }
    escaped
}

pub fn stringify_string(value: &str) -> String {
    format!("\"{}\"", json_escape(value))
}

pub fn stringify_string_array(values: &[String]) -> String {
    let mut out = String::from("[");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&stringify_string(value));
    }
    out.push(']');
    out
}

fn skip_ws(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn find_key(text: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let start = text.find(&needle)?;
    let after_key = start + needle.len();
    let colon_offset = text[after_key..].find(':')?;
    Some(skip_ws(text, after_key + colon_offset + 1))
}

fn parse_string_at(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }

    let mut out = String::new();
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => return Some((out, index + 1)),
            b'\\' => {
                index += 1;
                let escaped = *bytes.get(index)?;
                match escaped {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = text.get(index + 1..index + 5)?;
                        let value = u16::from_str_radix(hex, 16).ok()?;
                        out.push(char::from_u32(value as u32)?);
                        index += 4;
                    }
                    _ => return None,
                }
            }
            byte => out.push(byte as char),
        }
        index += 1;
    }

    None
}

pub fn parse_string_field(text: &str, key: &str) -> Option<String> {
    let start = find_key(text, key)?;
    let (value, _) = parse_string_at(text, start)?;
    Some(value)
}

pub fn parse_string_array_field(text: &str, key: &str) -> Option<Vec<String>> {
    let mut index = find_key(text, key)?;
    if text.as_bytes().get(index) != Some(&b'[') {
        return None;
    }
    index += 1;

    let mut values = Vec::new();
    loop {
        index = skip_ws(text, index);
        match text.as_bytes().get(index) {
            Some(b']') => return Some(values),
            Some(b'"') => {
                let (value, next) = parse_string_at(text, index)?;
                values.push(value);
                index = skip_ws(text, next);
                match text.as_bytes().get(index) {
                    Some(b',') => {
                        index += 1;
                    }
                    Some(b']') => return Some(values),
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
}

pub fn parse_bool_field(text: &str, key: &str) -> Option<bool> {
    let start = find_key(text, key)?;
    if text[start..].starts_with("true") {
        Some(true)
    } else if text[start..].starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn parse_f64_field(text: &str, key: &str) -> Option<f64> {
    let start = find_key(text, key)?;
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len() {
        let ch = bytes[end];
        if ch.is_ascii_digit() || matches!(ch, b'.' | b'-' | b'+' | b'e' | b'E') {
            end += 1;
        } else {
            break;
        }
    }
    text[start..end].parse::<f64>().ok()
}

pub fn parse_i64_field(text: &str, key: &str) -> Option<i64> {
    parse_f64_field(text, key).map(|value| value as i64)
}
