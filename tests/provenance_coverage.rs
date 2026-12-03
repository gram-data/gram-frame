//! Provenance locates every piece of syntax a text-editing tool needs to find.
//!
//! A tool that edits gram text (removes a tag, rewrites a label, inserts a line) needs the byte span of the exact
//! token, not just of the element around it. This test parses each corpus document with `tree-sitter-gram`, walks
//! the syntax tree, and checks that every locatable token appears in `Provenance`. A role the walk finds that
//! provenance lacks fails the test, so a gap shows up here before a consumer files it.

use gram_frame::{lower, Lowering};
use std::collections::BTreeMap;
use std::ops::Range;
use tree_sitter::Node;

#[derive(Default)]
struct Located {
    id: Vec<Range<usize>>,
    mention: Vec<Range<usize>>,
    label: Vec<Range<usize>>,
    label_sep: Vec<Range<usize>>,
    key: Vec<Range<usize>>,
    sep: Vec<Range<usize>>,
    value: Vec<Range<usize>>,
    tag: Vec<Range<usize>>,
    arrow: Vec<Range<usize>>,
    brackets: Vec<Range<usize>>,
    doc: Vec<Range<usize>>,
    record: Vec<Range<usize>>,
    strings: Vec<Range<usize>>,
}

fn located(low: &Lowering) -> Located {
    let mut l = Located::default();
    for r in low.provenance.rows() {
        l.id.extend(r.id_span.clone());
        l.mention.extend(r.mentions.iter().cloned());
        l.label.extend(r.label_spans.iter().cloned());
        l.label_sep.extend(r.label_sep_spans.iter().cloned());
        if let Some(a) = &r.arrow {
            l.arrow.push(a.span.clone());
            l.brackets.extend(a.brackets.clone());
        }
        l.doc.extend(r.doc_comment.clone());
        l.record.extend(r.record_span.clone());
    }
    for p in low.provenance.props() {
        l.key.push(p.key_span.clone());
        l.sep.push(p.sep_span.clone());
        l.value.push(p.value_span.clone());
        l.tag.extend(p.tag_span.clone());
        for i in &p.array_items {
            l.value.push(i.span.clone());
            l.tag.extend(i.tag_span.clone());
        }
        for e in &p.map_entries {
            l.key.push(e.key_span.clone());
            l.value.push(e.value_span.clone());
            l.tag.extend(e.tag_span.clone());
            for i in &e.array_items {
                l.value.push(i.span.clone());
                l.tag.extend(i.tag_span.clone());
            }
        }
    }
    l.strings = low.provenance.string_spans().to_vec();
    l
}

fn contains(set: &[Range<usize>], r: &Range<usize>) -> bool {
    set.iter().any(|s| s == r)
}

fn within(set: &[Range<usize>], r: &Range<usize>) -> bool {
    set.iter().any(|s| s.start <= r.start && r.end <= s.end)
}

/// Walk the tree, recording each locatable token that provenance lacks as `role -> [(text, span)]`.
fn walk(n: Node<'_>, src: &str, l: &Located, gaps: &mut BTreeMap<&'static str, Vec<String>>, seen: &mut BTreeMap<&'static str, usize>) {
    let r = n.byte_range();
    let mut miss = |role: &'static str, ok: bool| {
        *seen.entry(role).or_default() += 1;
        if !ok {
            gaps.entry(role).or_default().push(format!("{:?}@{}..{}", &src[r.clone()], r.start, r.end));
        }
    };
    let parent = n.parent().map(|p| p.kind());
    let field = n.parent().and_then(|p| {
        let mut c = p.walk();
        let i = p.children(&mut c).position(|k| k.id() == n.id())?;
        p.field_name_for_child(i as u32)
    });
    match (n.kind(), parent, field) {
        (_, _, Some("identifier")) => miss("identifier", contains(&l.id, &r) || within(&l.mention, &r)),
        ("symbol" | "quoted_name" | "double_quoted_name", Some("labels"), _) => miss("label", contains(&l.label, &r)),
        (":" | "::", Some("labels"), _) => miss("label separator", contains(&l.label_sep, &r)),
        (_, Some("record_property" | "map_entry" | "property_annotation"), Some("key")) => miss("property key", contains(&l.key, &r)),
        (_, Some("record_property" | "map_entry" | "property_annotation"), Some("value")) => miss("property value", contains(&l.value, &r)),
        (":", Some("record_property"), _) => miss("property separator", contains(&l.sep, &r)),
        (_, Some("array"), _) if n.is_named() && n.kind() != "comment" => miss("array element", contains(&l.value, &r)),
        (_, Some("tagged_string"), Some("tag")) => miss("tag", contains(&l.tag, &r)),
        ("left_arrow" | "right_arrow" | "bidirectional_arrow" | "undirected_arrow", _, _) => {
            // Known gap: an arrow that restates a relationship already defined is merged into it, and its
            // token is not recorded (only the restating pattern, in `mentions`).
            let restating = n.child_by_field_name("identifier").is_some_and(|i| within(&l.mention, &i.byte_range()));
            miss("arrow", contains(&l.arrow, &r) || restating)
        }
        ("record", Some("gram_pattern"), Some("root")) => miss("header record", contains(&l.record, &r)),
        ("doc_comment", _, _) => miss("doc comment", contains(&l.doc, &r)),
        _ => {}
    }
    // A newline in a comment between a tag and its string is the comment's, so only the string's own parts count.
    let own_break = match n.kind() {
        "string_literal" => src[r.clone()].contains('\n'),
        "tagged_string" => {
            let mut c = n.walk();
            let tag = n.child_by_field_name("tag").map(|t| t.id());
            let found = n.children(&mut c).any(|k| Some(k.id()) != tag && !k.is_extra() && src[k.byte_range()].contains('\n'));
            found
        }
        _ => false,
    };
    if own_break {
        miss("multi-line string", contains(&l.strings, &r));
    }
    let mut c = n.walk();
    for k in n.children(&mut c) {
        walk(k, src, l, gaps, seen);
    }
}

fn corpus() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![std::path::PathBuf::from("conformance")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().is_some_and(|f| f == "input.gram") {
                out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    // Shapes the corpus does not spell out: every kind of scalar position, tags with comments, fences, annotations.
    for (i, src) in [
        "/** d */\n{h: 1}\n(a:N::M {k: [md`x`, 2, \"s\"], m: {z: 1, `q r`: [```sql\nselect 1\n```, md// c\n`y`]}, t: ```\nl1\nl2\n```})",
        "(a)-[r:R {w: 1}]->(b)<-[s::S]-(c)\n(a)=>(c)\n(a)~~(c)\n(b)<-->(c)",
        "@x(1) @y(md`t`) (c:C)\n[g:G {p: [``` md\nx\n```]} | c, a]\n[h | g]",
        "[a:A | [b:B | c]]\n(c:C)",
    ]
    .into_iter()
    .enumerate()
    {
        out.push((format!("extra-{i}"), src.to_string()));
    }
    out.sort();
    out
}

#[test]
fn provenance_locates_every_token_of_a_kept_document() {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_gram::LANGUAGE.into()).unwrap();
    let mut checked = 0;
    let mut seen = BTreeMap::new();
    let mut report = Vec::new();
    for (name, src) in corpus() {
        let low = lower(&src);
        // Only documents whose every element is kept: a dropped element has no provenance by design.
        if low.diagnostics.iter().any(|d| d.severity == gram_frame::Severity::Error || d.dropped.is_some()) {
            continue;
        }
        checked += 1;
        let tree = parser.parse(&src, None).unwrap();
        let mut gaps = BTreeMap::new();
        walk(tree.root_node(), &src, &located(&low), &mut gaps, &mut seen);
        for (role, items) in gaps {
            report.push(format!("{name}: {role}: {}", items.join(", ")));
        }
    }
    assert!(checked > 20, "only {checked} corpus documents were checked");
    // Every role was exercised, so a role the corpus stops covering fails here instead of passing vacuously.
    for role in [
        "identifier", "label", "label separator", "property key", "property value", "property separator", "array element", "tag",
        "arrow", "header record", "doc comment", "multi-line string",
    ] {
        assert!(seen.get(role).copied().unwrap_or(0) > 0, "no corpus document exercises {role:?}: {seen:?}");
    }
    assert!(report.is_empty(), "provenance lacks tokens ({checked} documents checked):\n{}", report.join("\n"));
}
