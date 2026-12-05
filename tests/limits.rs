//! The nesting limit (ADR-010): the depth rule, what a too-deep pattern drops, and the stack it needs.

use gram_frame::{lower, Code, Lowering, Severity, MAX_NESTING_DEPTH};

/// `levels` anonymous brackets, each holding the next, around `inner` (so `inner` sits at depth `levels + 1`).
fn nested(levels: usize, inner: &str) -> String {
    format!("{}{inner}{}", "[|".repeat(levels), "]".repeat(levels))
}

fn codes(out: &Lowering) -> Vec<Code> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn the_limit_is_256() {
    assert_eq!(MAX_NESTING_DEPTH, 256);
}

#[test]
fn a_pattern_at_the_limit_lowers_normally() {
    let out = lower(&nested(MAX_NESTING_DEPTH - 1, "(z:Leaf)"));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // The frame row, 255 brackets and the leaf.
    assert_eq!(out.frame.rows().len(), 1 + (MAX_NESTING_DEPTH - 1) + 1);
    assert!(out.frame.validate().is_empty());
}

#[test]
fn a_pattern_one_level_over_is_reported_and_drops_every_container() {
    let src = nested(MAX_NESTING_DEPTH, "(z:Leaf)");
    let out = lower(&src);
    assert_eq!(codes(&out), [Code::NestingTooDeep]);
    let d = &out.diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    let start = 2 * MAX_NESTING_DEPTH;
    assert_eq!(d.span, start..start + "(z:Leaf)".len());
    assert!(!d.help.is_empty());
    // Every bracket had the pattern as a member or contained one that did, so only the frame row is left.
    assert_eq!(out.frame.rows().len(), 1);
}

#[test]
fn each_outermost_too_deep_pattern_is_reported_once() {
    // Two members at depth 257, the first holding a pattern that is not reported separately.
    let out = lower(&nested(MAX_NESTING_DEPTH, "[ | (a:A)], (b:B)"));
    assert_eq!(codes(&out), [Code::NestingTooDeep, Code::NestingTooDeep]);
    assert_eq!(out.frame.rows().len(), 1);
}

#[test]
fn elements_outside_the_too_deep_pattern_survive() {
    let src = format!("(keep:K)\n{}\n(also:K)", nested(MAX_NESTING_DEPTH, "(z:Leaf)"));
    let out = lower(&src);
    assert_eq!(codes(&out), [Code::NestingTooDeep]);
    let ids: Vec<_> = out.frame.rows().iter().filter_map(|r| r.id.as_deref()).collect();
    assert_eq!(ids, ["keep", "also"]);
}

#[test]
fn identifiers_defined_inside_a_too_deep_pattern_resolve_to_nothing() {
    let src = format!("{}\n[w | y]", nested(MAX_NESTING_DEPTH, "(y:Y)"));
    let out = lower(&src);
    // `w` has a member that resolves to nothing, so it is dropped silently: only the depth error is reported.
    assert_eq!(codes(&out), [Code::NestingTooDeep]);
    assert_eq!(out.frame.rows().len(), 1);
}

#[test]
fn a_relationship_chain_does_not_nest() {
    let chain = "(a:A)-[:R]->(b:B)-[:S]->(c:C)";
    let out = lower(&nested(MAX_NESTING_DEPTH - 1, chain));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // One level more, and the whole chain is the too-deep pattern.
    let out = lower(&nested(MAX_NESTING_DEPTH, chain));
    assert_eq!(codes(&out), [Code::NestingTooDeep]);
    assert_eq!(out.diagnostics[0].span.len(), chain.len());
}

#[test]
fn an_annotation_is_one_level() {
    let ok = lower(&format!("@k(1) @j(2) {}", nested(MAX_NESTING_DEPTH - 2, "(z:Leaf)")));
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
    let over = lower(&format!("@k(1) @j(2) {}", nested(MAX_NESTING_DEPTH - 1, "(z:Leaf)")));
    assert_eq!(codes(&over), [Code::NestingTooDeep]);
}

#[test]
fn the_depth_is_reported_inside_an_element_dropped_for_another_reason() {
    let src = format!("(a:A)\n[a:B | {}]", nested(MAX_NESTING_DEPTH - 1, "(z:Leaf)"));
    let out = lower(&src);
    let mut found = codes(&out);
    found.sort_by_key(|c| c.as_str());
    assert_eq!(found, [Code::DuplicateDefinition, Code::NestingTooDeep]);
}

/// Run `f` on a thread with a stack of `kb` kilobytes, as a host with a small stack would.
fn on_stack<T: Send + 'static>(kb: usize, f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(kb * 1024).spawn(f).unwrap().join().expect("the thread overflowed its stack or panicked")
}

/// A document at the limit lowers on a 1 MB stack (ADR-010 2.1). Debug builds use larger stack frames than the
/// release builds the limit was measured on, so the gate runs in release mode (`cargo test --release`).
#[test]
fn a_document_at_the_limit_lowers_on_a_one_megabyte_stack() {
    if cfg!(debug_assertions) {
        return;
    }
    let out = on_stack(1024, || lower(&nested(MAX_NESTING_DEPTH - 1, "(z:Leaf)")));
    assert!(out.diagnostics.is_empty());
}

#[test]
fn a_very_deep_document_is_refused_without_overflowing_a_small_stack() {
    // Lowering 50,000 levels by recursion would need tens of megabytes; the depth check keeps it constant.
    let out = on_stack(2048, || lower(&nested(50_000, "(z:Leaf)")));
    assert_eq!(codes(&out), [Code::NestingTooDeep]);
    assert_eq!(out.frame.rows().len(), 1);
}
