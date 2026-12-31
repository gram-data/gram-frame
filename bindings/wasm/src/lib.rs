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

fn span(r: &std::ops::Range<usize>) -> J {
    json!([r.start, r.end])
}

fn opt_span(r: &Option<std::ops::Range<usize>>) -> J {
    r.as_ref().map(span).unwrap_or(J::Null)
}

fn spans(rs: &[std::ops::Range<usize>]) -> J {
    J::Array(rs.iter().map(span).collect())
}

fn sep_text(s: frame::LabelSep) -> &'static str {
    match s {
        frame::LabelSep::Single => ":",
        frame::LabelSep::Double => "::",
    }
}

fn family_text(f: frame::ArrowFamily) -> &'static str {
    match f {
        frame::ArrowFamily::Single => "single",
        frame::ArrowFamily::Double => "double",
        frame::ArrowFamily::Squiggle => "squiggle",
    }
}

fn direction_text(d: frame::Direction) -> &'static str {
    match d {
        frame::Direction::Forward => "forward",
        frame::Direction::Backward => "backward",
        frame::Direction::Both => "both",
        frame::Direction::Undirected => "undirected",
    }
}

fn severity_text(s: frame::Severity) -> &'static str {
    match s {
        frame::Severity::Error => "error",
        frame::Severity::Warning => "warning",
    }
}

fn items(xs: &[frame::ItemProvenance]) -> J {
    J::Array(xs.iter().map(|i| json!({"span": span(&i.span), "nodeKind": i.node_kind, "tagSpan": opt_span(&i.tag_span)})).collect())
}

/// The provenance of ADR-013 2.2, with the Rust field names in `camelCase`.
fn provenance_json(p: &frame::Provenance) -> J {
    let rows: Vec<J> = p
        .rows()
        .iter()
        .map(|r| {
            let arrow = r.arrow.as_ref().map(|a| {
                json!({"family": family_text(a.family), "direction": direction_text(a.direction), "span": span(&a.span), "brackets": opt_span(&a.brackets)})
            });
            json!({
                "span": span(&r.span),
                "spelling": r.spelling.as_str(),
                "idSpan": opt_span(&r.id_span),
                "arrow": arrow,
                "labelSeps": r.label_seps.iter().map(|s| sep_text(*s)).collect::<Vec<_>>(),
                "labelSepSpans": spans(&r.label_sep_spans),
                "labelSpans": spans(&r.label_spans),
                "docComment": opt_span(&r.doc_comment),
                "recordSpan": opt_span(&r.record_span),
                "mentions": spans(&r.mentions),
            })
        })
        .collect();
    let props: Vec<J> = p
        .props()
        .iter()
        .map(|q| {
            let entries: Vec<J> = q
                .map_entries
                .iter()
                .map(|e| {
                    json!({
                        "key": e.key, "keySpan": span(&e.key_span), "valueSpan": span(&e.value_span),
                        "valueNodeKind": e.value_node_kind, "tagSpan": opt_span(&e.tag_span), "arrayItems": items(&e.array_items),
                    })
                })
                .collect();
            json!({
                "row": q.row, "key": q.key, "keySpan": span(&q.key_span), "sep": sep_text(q.sep), "sepSpan": span(&q.sep_span),
                "valueSpan": span(&q.value_span), "valueNodeKind": q.value_node_kind, "tagSpan": opt_span(&q.tag_span),
                "arrayItems": items(&q.array_items), "mapEntries": entries,
            })
        })
        .collect();
    json!({"rows": rows, "props": props, "stringSpans": spans(p.string_spans()), "commentSpans": spans(p.comment_spans())})
}

/// The diagnostic of ADR-013 2.3, as an object.
fn detailed_diagnostic(d: &frame::Diagnostic) -> J {
    json!({
        "code": d.code.as_str(),
        "severity": severity_text(d.severity),
        "start": d.span.start,
        "end": d.span.end,
        "line": d.line,
        "column": d.column,
        "help": d.help,
        "focusSpan": opt_span(&d.focus_span),
        "related": d.related.iter().map(|r| json!({"label": r.label, "span": span(&r.span), "line": r.line, "column": r.column})).collect::<Vec<_>>(),
        "dropped": d.dropped.map(|s| s.as_str()),
    })
}

fn rows_json(out: &frame::Lowering) -> Vec<J> {
    out.frame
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
        .collect()
}

/// Lower the document at `p`, `n` bytes of UTF-8, and hand the host the JSON, `gf_result_len()` bytes of it.
fn respond(p: *const u8, n: usize, detailed: bool) -> *mut u8 {
    let src = unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, n)) };
    let out = frame::lower(src);
    let result = if detailed {
        let diags: Vec<J> = out.diagnostics.iter().map(detailed_diagnostic).collect();
        json!({"rows": rows_json(&out), "diags": diags, "provenance": provenance_json(&out.provenance)})
    } else {
        let diags: Vec<J> = out
            .diagnostics
            .iter()
            .map(|d| json!([d.code.as_str(), severity_text(d.severity), d.span.start, d.span.end, d.line, d.column, d.help]))
            .collect();
        json!({"rows": rows_json(&out), "diags": diags})
    };
    let bytes = serde_json::to_vec(&result).unwrap();
    unsafe { RESULT_LEN = bytes.len() };
    let buf = gf_alloc(bytes.len());
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len()) };
    buf
}

/// Lower the document at `p`, `n` bytes of UTF-8. Returns a buffer holding the JSON, `gf_result_len()` bytes.
#[no_mangle]
pub extern "C" fn gf_lower(p: *const u8, n: usize) -> *mut u8 {
    respond(p, n, false)
}

/// As `gf_lower`, and the JSON also holds the provenance and the detailed diagnostics of ADR-013.
#[no_mangle]
pub extern "C" fn gf_lower_with_provenance(p: *const u8, n: usize) -> *mut u8 {
    respond(p, n, true)
}
