//! The gram-frame WASI module (ADR-008, ADR-011): no semantics, only marshalling of `frame::lower`'s result as JSON.
//!
//! Protocol: the host calls `gf_alloc(n)` for a buffer, writes the UTF-8 document into it, calls
//! `gf_lower(ptr, n)`, which returns a pointer to the JSON result, whose length is `gf_result_len()`; the host
//! then calls `gf_free` on both buffers.
#![allow(clippy::not_unsafe_ptr_arg_deref)] // the host-facing C functions take raw pointers by design

use gram_value::Value;
use serde_json::{json, Value as J};
use std::alloc::{alloc, dealloc, Layout};

fn conv(v: &Value) -> J {
    match v {
        Value::Integer(n) => json!({"k": "integer", "v": n.to_string()}),
        Value::BigInteger(b) => json!({"k": "big_integer", "v": b.as_str()}),
        Value::Decimal(d) => json!({"k": "decimal", "v": d.get()}),
        Value::BigDecimal(b) => json!({"k": "big_decimal", "v": b.as_str()}),
        Value::Boolean(b) => json!({"k": "boolean", "v": b}),
        Value::String(s) => json!({"k": "string", "v": s}),
        Value::Tagged(t) => json!({"k": "tagged", "tag": t.tag(), "content": t.content()}),
        Value::Range(r) => json!({"k": "range", "lower": r.lower().map(conv), "upper": r.upper().map(conv)}),
        Value::Measurement(m) => json!({"k": "measurement", "magnitude": conv(m.magnitude()), "unit": m.unit()}),
        Value::Array(xs) => json!({"k": "array", "items": xs.iter().map(conv).collect::<Vec<_>>()}),
        Value::Map(m) => json!({"k": "map", "entries": m.iter().map(|(k, x)| json!([k, conv(x)])).collect::<Vec<_>>()}),
    }
}

static mut RESULT_LEN: usize = 0;

#[no_mangle]
pub extern "C" fn gf_alloc(n: usize) -> *mut u8 {
    unsafe { alloc(Layout::from_size_align(n.max(1), 1).unwrap()) }
}

#[no_mangle]
pub extern "C" fn gf_free(p: *mut u8, n: usize) {
    unsafe { dealloc(p, Layout::from_size_align(n.max(1), 1).unwrap()) }
}

#[no_mangle]
pub extern "C" fn gf_result_len() -> usize {
    unsafe { RESULT_LEN }
}

/// Lower the document at `p`, `n` bytes of UTF-8. Returns a buffer holding the JSON, `gf_result_len()` bytes.
#[no_mangle]
pub extern "C" fn gf_lower(p: *const u8, n: usize) -> *mut u8 {
    let src = unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, n)) };
    let out = frame::lower(src);
    let rows: Vec<J> = out
        .frame
        .rows()
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "labels": r.labels,
                "props": conv(&Value::Map(r.props.clone())),
                "members": r.members,
            })
        })
        .collect();
    let diags: Vec<J> = out
        .diagnostics
        .iter()
        .map(|d| {
            let sev = match d.severity {
                frame::Severity::Error => "error",
                frame::Severity::Warning => "warning",
            };
            json!([d.code.as_str(), sev, d.span.start, d.span.end, d.line, d.column, d.help])
        })
        .collect();
    let bytes = serde_json::to_vec(&json!({"rows": rows, "diags": diags})).unwrap();
    unsafe { RESULT_LEN = bytes.len() };
    let buf = gf_alloc(bytes.len());
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len()) };
    buf
}
