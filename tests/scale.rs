//! Scalability tests: large documents, many diagnostics, deep cascades, and O(1) handle lookup.

use gram_frame::{classify, lower, Code, GraphClass};
use std::fmt::Write as _;
use std::time::Instant;

fn generate_nodes(count: usize) -> String {
    let mut src = String::with_capacity(count * 64);
    for i in 0..count {
        let _ = writeln!(src, "(n{i}:Person {{name: \"Person {i}\", age: {}}})", i % 100);
    }
    src
}

#[test]
fn many_diagnostics_keep_exact_lines_and_columns() {
    let count = 5_000;
    let mut src = String::with_capacity(count * 24);
    for i in 0..count {
        let _ = writeln!(src, "(a{i})-[:K]->(b{i})");
    }
    let out = lower(&src);
    assert_eq!(out.diagnostics.len(), count * 2);
    assert!(out.diagnostics.iter().all(|d| d.code == Code::UnresolvedReference));
    // First and last lines have exact 1-based line and column.
    assert_eq!((out.diagnostics[0].line, out.diagnostics[0].column), (1, 1));
    let last = out.diagnostics.last().unwrap();
    assert_eq!(last.line, count);
    assert!(out.frame.validate().is_empty());
}

#[test]
fn deep_cascade_drops_linearly() {
    // 2,000 nested brackets depending on one unresolved member at the bottom.
    let depth = 2_000;
    let mut src = String::with_capacity(depth * 24);
    let _ = writeln!(src, "[c0 | missing]");
    for i in 1..depth {
        let _ = writeln!(src, "[c{i} | c{}]", i - 1);
    }
    let out = lower(&src);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, Code::UnresolvedMember);
    // Only the frame row survives.
    assert_eq!(out.frame.rows().len(), 1);
    assert_eq!(classify(&out.frame), [GraphClass::Frame]);
}

#[test]
fn handle_of_scales_across_thousands_of_rows() {
    let count = 5_000;
    let src = generate_nodes(count);
    let out = lower(&src);
    assert!(out.diagnostics.is_empty());
    assert_eq!(out.frame.rows().len(), count + 1);
    for i in 0..count {
        let id = format!("n{i}");
        assert_eq!(out.frame.handle_of(&id), Some((i + 1) as u32));
    }
    assert_eq!(out.frame.handle_of("missing"), None);
}

/// Matches SPIKE-007's 50,000-node (~3 MB) benchmark. Run in release mode:
/// `cargo test --release --test scale -- --ignored --nocapture`
#[test]
#[ignore]
fn benchmark_50k_nodes() {
    let count = 50_000;
    let src = generate_nodes(count);
    let t0 = Instant::now();
    let out = lower(&src);
    let lower_ms = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let violations = out.frame.validate();
    let validate_ms = t1.elapsed().as_millis();

    let t2 = Instant::now();
    for i in 0..count {
        assert_eq!(out.frame.handle_of(&format!("n{i}")), Some((i + 1) as u32));
    }
    let lookup_ms = t2.elapsed().as_millis();

    eprintln!(
        "50k nodes ({:.2} MB): lower={}ms, validate={}ms, 50k handle_of={}ms",
        src.len() as f64 / (1024.0 * 1024.0),
        lower_ms,
        validate_ms,
        lookup_ms,
    );
    assert!(out.diagnostics.is_empty());
    assert!(violations.is_empty());
    assert_eq!(out.frame.rows().len(), count + 1);
}

// A library function must not abort the host process on any input, so lowering walks nested brackets with an
// explicit stack. Each case runs on the test thread's small stack, with depths far beyond what recursion survives
// there (it overflowed an 8 MB stack before 50,000).

#[test]
fn deeply_nested_brackets_lower_without_recursion() {
    let depth = 50_000;
    let src = format!("{}(){}", "[ | ".repeat(depth), "]".repeat(depth));
    let out = lower(&src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics.first());
    // Row 0, one container per bracket, and the innermost node.
    assert_eq!(out.frame.rows().len(), depth + 2);
    // Each container's only member is the next row, in source order.
    let rows = out.frame.rows();
    assert_eq!(rows[1].members, [2]);
    assert_eq!(rows[depth].members, [depth as u32 + 1]);
    assert!(rows[depth + 1].members.is_empty());
    assert!(out.frame.validate().is_empty());
    assert_eq!(classify(&out.frame).len(), depth + 2);
    assert_eq!(out.provenance.rows().len(), depth + 2);
}

#[test]
fn deeply_nested_brackets_with_siblings_keep_member_order() {
    let depth = 20_000;
    let mut src = String::new();
    for i in 0..depth {
        let _ = write!(src, "[b{i} | (n{i}:N), ");
    }
    src.push_str("(leaf:N)");
    for i in (0..depth).rev() {
        let _ = write!(src, ", (m{i}:N)]");
    }
    let out = lower(&src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics.first());
    assert_eq!(out.frame.rows().len(), 1 + depth * 3 + 1);
    let b0 = out.frame.handle_of("b0").unwrap();
    let rows = out.frame.rows();
    let names: Vec<_> = rows[b0 as usize].members.iter().map(|&h| rows[h as usize].id.clone().unwrap()).collect();
    assert_eq!(names, ["n0", "b1", "m0"]);
}

#[test]
fn deeply_nested_brackets_with_unclosed_input_do_not_abort() {
    let src = "[ | ".repeat(50_000);
    let out = lower(&src);
    assert!(!out.diagnostics.is_empty());
}

#[test]
fn doc_comments_on_deep_brackets_lower_in_linear_time() {
    // Locating a doc comment through tree-sitter's sibling and parent lookups costs time in the depth.
    let depth = 8_000;
    let mut src = String::new();
    for _ in 0..depth {
        src.push_str("/** d */\n[ | ");
    }
    src.push_str("()");
    src.push_str(&"]".repeat(depth));
    let started = Instant::now();
    let out = lower(&src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics.first());
    assert!(out.provenance.rows().iter().skip(1).take(depth).all(|r| r.doc_comment.is_some()));
    assert!(started.elapsed().as_secs() < 10, "lowering took {:?}", started.elapsed());
}
