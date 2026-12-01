//! Lowering of property values from the syntax tree to `gram_value::Value`.

use gram_value::Value;
use tree_sitter::Node;

pub(crate) fn text<'a>(src: &'a str, n: Node<'_>) -> &'a str {
    &src[n.byte_range()]
}

fn content<'a>(src: &'a str, n: Node<'_>) -> &'a str {
    n.child_by_field_name("content").map(|c| text(src, c)).unwrap_or("")
}

fn unescape(s: &str, quote: char) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('/') => out.push('/'),
            Some('\\') => out.push('\\'),
            Some(q) if q == quote => out.push(q),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn string_value(src: &str, n: Node<'_>) -> String {
    let full = text(src, n);
    if full.starts_with("```") {
        content(src, n).to_string()
    } else {
        unescape(content(src, n), full.chars().next().unwrap_or('"'))
    }
}

/// Convert digits in `radix` to decimal digits, for hexadecimal and octal literals of any size.
fn radix_to_decimal(digits: &str, radix: u32) -> Option<String> {
    let mut dec: Vec<u32> = vec![0]; // little-endian decimal digits
    for c in digits.chars() {
        let mut carry = c.to_digit(radix)?;
        for d in dec.iter_mut() {
            let v = *d * radix + carry;
            *d = v % 10;
            carry = v / 10;
        }
        while carry > 0 {
            dec.push(carry % 10);
            carry /= 10;
        }
    }
    Some(dec.iter().rev().map(|d| char::from_digit(*d, 10).unwrap()).collect())
}

fn err(e: gram_value::Diagnostic) -> String {
    e.to_string()
}

fn integer_text(t: &str) -> Result<Value, String> {
    let t = if t == "-0" { "0" } else { t };
    Value::integer_from_digits(t).map_err(err)
}

fn number_text(t: &str) -> Result<Value, String> {
    if t.contains('.') {
        Value::decimal_from_text(t).map_err(err)
    } else {
        integer_text(t)
    }
}

fn numeric(src: &str, n: Node<'_>) -> Result<Value, String> {
    let t = text(src, n);
    match n.kind() {
        "integer" | "decimal" => number_text(t),
        "hexadecimal" => {
            let dec = radix_to_decimal(&t[2..], 16).ok_or("malformed hexadecimal")?;
            Value::integer_from_digits(&dec).map_err(err)
        }
        "octal" => {
            let dec = radix_to_decimal(&t[1..], 8).ok_or("malformed octal")?;
            Value::integer_from_digits(&dec).map_err(err)
        }
        "measurement" => {
            let split = t.find(|c: char| c.is_ascii_alphabetic()).ok_or("malformed measurement")?;
            Value::measurement(number_text(&t[..split])?, &t[split..]).map_err(err)
        }
        k => Err(format!("not a numeric literal: {k}")),
    }
}

/// The text of a record or map key.
pub(crate) fn key_name(src: &str, n: Node<'_>) -> String {
    match n.kind() {
        "quoted_name" => unescape(content(src, n), '`'),
        "double_quoted_name" => unescape(content(src, n), '"'),
        _ => text(src, n).to_string(),
    }
}

fn named_children<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.named_children(&mut c)
        .filter(|k| k.kind() != "comment" && k.kind() != "doc_comment")
        .collect()
}

/// Lower a value node to a `gram-value` value. The error is a message for a person.
pub(crate) fn lower_value(src: &str, n: Node<'_>) -> Result<Value, String> {
    match n.kind() {
        "integer" | "decimal" | "hexadecimal" | "octal" | "measurement" => numeric(src, n),
        "boolean_literal" => Ok(Value::boolean(text(src, n) == "true")),
        "symbol" => Ok(Value::string(text(src, n))),
        "string_literal" => Ok(Value::string(string_value(src, n))),
        "tagged_string" => {
            let tag = n.child_by_field_name("tag").map(|t| text(src, t)).ok_or("tagged string without a tag")?;
            let full = text(src, n);
            let body = if full.starts_with("```") {
                content(src, n).to_string()
            } else {
                unescape(content(src, n), '`')
            };
            Value::tagged(tag, body).map_err(err)
        }
        "range" => {
            let end = |f: &str| n.child_by_field_name(f).map(|e| numeric(src, e)).transpose();
            Value::range(end("lower")?, end("upper")?).map_err(err)
        }
        "array" => {
            let items = named_children(n).into_iter().map(|c| lower_value(src, c)).collect::<Result<Vec<_>, _>>()?;
            Ok(Value::array(items))
        }
        "map" => {
            let mut entries = Vec::new();
            for e in named_children(n) {
                let k = e.child_by_field_name("key").ok_or("map entry without a key")?;
                let v = e.child_by_field_name("value").ok_or("map entry without a value")?;
                entries.push((key_name(src, k), lower_value(src, v)?));
            }
            Value::map(entries).map_err(err)
        }
        k => Err(format!("cannot lower node kind {k}")),
    }
}

/// An identifier or label: a symbol, a backticked name, or an integer.
pub(crate) fn name_text(src: &str, n: Node<'_>) -> String {
    match n.kind() {
        "quoted_name" => unescape(content(src, n), '`'),
        _ => text(src, n).to_string(),
    }
}
