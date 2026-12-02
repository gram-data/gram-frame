//! Direct unit tests for property-value lowering (`src/value.rs`), comparing against constructed
//! `gram_value::Value` instances rather than self-hosting through `frame.gram`.

use gram_frame::{lower, Code};
use gram_value::Value;

fn prop(src: &str, key: &str) -> Value {
    let out = lower(src);
    assert!(out.diagnostics.is_empty(), "unexpected diagnostics for {src:?}: {:?}", out.diagnostics);
    out.frame.rows()[1]
        .props
        .get(key)
        .unwrap_or_else(|| panic!("missing property {key:?} in {src:?}"))
        .clone()
}

#[test]
fn strings_quotes_fenced_and_escapes() {
    assert_eq!(prop(r#"(n {s: "hello"})"#, "s"), Value::string("hello"));
    assert_eq!(prop("(n {s: 'hello'})", "s"), Value::string("hello"));
    assert_eq!(prop("(n {s: `hello`})", "s"), Value::string("hello"));
    assert_eq!(prop("(n {s: bare_sym})", "s"), Value::string("bare_sym"));
    assert_eq!(
        prop(r#"(n {s: "a\nb\tc\rd\be\ff\/\\\""})"#, "s"),
        Value::string("a\nb\tc\rd\u{8}e\u{c}f/\\\"")
    );
    assert_eq!(prop(r"(n {s: 'it\'s'})", "s"), Value::string("it's"));
    assert_eq!(prop(r"(n {s: `a\`b`})", "s"), Value::string("a`b"));
    // Fenced strings are raw (no unescaping).
    assert_eq!(prop("(n {s: ```\nline1\\nline2\n```})", "s"), Value::string("line1\\nline2\n"));
}

#[test]
fn integers_decimals_hex_octal_and_big_numbers() {
    assert_eq!(prop("(n {v: 0})", "v"), Value::integer(0));
    assert_eq!(prop("(n {v: -0})", "v"), Value::integer(0));
    assert_eq!(prop("(n {v: -42})", "v"), Value::integer(-42));
    assert_eq!(prop("(n {v: 0xFF})", "v"), Value::integer(255));
    assert_eq!(prop("(n {v: 0755})", "v"), Value::integer(493));
    assert_eq!(prop("(n {v: 3.5})", "v"), Value::decimal_from_text("3.5").unwrap());
    assert_eq!(prop("(n {v: -0.25})", "v"), Value::decimal_from_text("-0.25").unwrap());

    // Big integers beyond i64::MAX in decimal, hex, and octal.
    let big_dec = "9999999999999999999999999999999999999999";
    assert_eq!(
        prop(&format!("(n {{v: {big_dec}}})"), "v"),
        Value::integer_from_digits(big_dec).unwrap()
    );
    // 0x1_0000_0000_0000_0000_0000_0000_0000_0000 = 2^128
    assert_eq!(
        prop("(n {v: 0x100000000000000000000000000000000})", "v"),
        Value::integer_from_digits("340282366920938463463374607431768211456").unwrap()
    );
    // 010000000000000000000000 = 8^22 = 2^66
    assert_eq!(
        prop("(n {v: 010000000000000000000000})", "v"),
        Value::integer_from_digits("73786976294838206464").unwrap()
    );
}

#[test]
fn booleans_measurements_ranges_and_tagged_strings() {
    assert_eq!(prop("(n {b: true})", "b"), Value::boolean(true));
    assert_eq!(prop("(n {b: false})", "b"), Value::boolean(false));

    assert_eq!(
        prop("(n {m: 168cm})", "m"),
        Value::measurement(Value::integer(168), "cm").unwrap()
    );
    assert_eq!(
        prop("(n {m: -3.5kg})", "m"),
        Value::measurement(Value::decimal_from_text("-3.5").unwrap(), "kg").unwrap()
    );

    assert_eq!(
        prop("(n {r: 1..10})", "r"),
        Value::range(Some(Value::integer(1)), Some(Value::integer(10))).unwrap()
    );
    assert_eq!(
        prop("(n {r: 1...})", "r"),
        Value::range(Some(Value::integer(1)), None).unwrap()
    );
    assert_eq!(
        prop("(n {r: ...10})", "r"),
        Value::range(None, Some(Value::integer(10))).unwrap()
    );
    assert_eq!(
        prop("(n {r: 1m..5m})", "r"),
        Value::range(
            Some(Value::measurement(Value::integer(1), "m").unwrap()),
            Some(Value::measurement(Value::integer(5), "m").unwrap()),
        )
        .unwrap()
    );

    assert_eq!(
        prop("(n {t: date`2026-12-02`})", "t"),
        Value::tagged("date", "2026-12-02").unwrap()
    );
    assert_eq!(
        prop(r"(n {t: re`a\`b`})", "t"),
        Value::tagged("re", "a`b").unwrap()
    );
    assert_eq!(
        prop("(n {t: ```md\n# Title\n```})", "t"),
        Value::tagged("md", "# Title\n").unwrap()
    );
}

#[test]
fn arrays_maps_and_quoted_keys() {
    assert_eq!(prop("(n {a: []})", "a"), Value::array(vec![]));
    assert_eq!(
        prop("(n {a: [1, true, \"x\"]})", "a"),
        Value::array(vec![Value::integer(1), Value::boolean(true), Value::string("x")])
    );
    assert_eq!(
        prop(r#"(n {m: {`a b`: 1, "c\"d": [true]}})"#, "m"),
        Value::map(vec![
            ("a b", Value::integer(1)),
            ("c\"d", Value::array(vec![Value::boolean(true)])),
        ])
        .unwrap()
    );
}

#[test]
fn multiple_repeated_keys_in_a_map_are_all_reported() {
    let src = "(n {m: {a: 1, a: 2, b: 3, b: 4}})";
    let out = lower(src);
    let diags: Vec<_> = out.diagnostics.iter().map(|d| (d.code, &src[d.span.clone()])).collect();
    assert_eq!(diags, [(Code::DuplicateKey, "a: 2"), (Code::DuplicateKey, "b: 4")]);
}
