//! Tests for ADR-001 (table and handles), ADR-002 (resolution and lowering) and ADR-003 (diagnostics).

use gram_frame::{classify, lower, Frame, GraphClass, Row, Severity, Violation};
use gram_value::Value;

/// One line per element row: `handle derived_class id [members]`. The frame row (row 0) is left out and the
/// other rows are numbered from 0, so each expectation reads as the elements of the document. The frame row
/// has its own tests below.
fn table(src: &str) -> Vec<String> {
    let out = lower(src);
    assert_eq!(out.frame.validate(), vec![], "frame of {src:?} violates its invariants");
    let classes = classify(&out.frame);
    out.frame
        .rows()
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, r)| {
            let members: Vec<String> = r.members.iter().map(|m| (m - 1).to_string()).collect();
            format!("{} {} {} [{}]", i - 1, classes[i], r.id.as_deref().unwrap_or("-"), members.join(","))
        })
        .collect()
}

/// One entry per diagnostic: `code@start..end`.
fn diags(src: &str) -> Vec<String> {
    lower(src)
        .diagnostics
        .iter()
        .map(|d| format!("{}@{}..{}", d.code, d.span.start, d.span.end))
        .collect()
}

fn codes(src: &str) -> Vec<&'static str> {
    lower(src).diagnostics.iter().map(|d| d.code.as_str()).collect()
}

// ---- ADR-001: rows, handles ------------------------------------------------------------------

#[test]
fn empty_document_has_no_element_rows() {
    assert_eq!(table(""), Vec::<String>::new());
    assert_eq!(diags(""), Vec::<String>::new());
}

#[test]
fn row_carries_subject_columns() {
    let out = lower(r#"(a:Person:Admin {name: "Ada", age: 36})"#);
    assert!(out.diagnostics.is_empty());
    let row = &out.frame.rows()[1];
    assert_eq!(row.id.as_deref(), Some("a"));
    assert_eq!(classify(&out.frame)[1], GraphClass::Node);
    assert_eq!(row.labels, ["Person", "Admin"]);
    assert_eq!(row.props.get("name"), Some(&Value::string("Ada")));
    assert_eq!(row.props.get("age"), Some(&Value::integer(36)));
    assert!(row.members.is_empty());
}

#[test]
fn double_colon_labels_are_plain_labels() {
    let out = lower("(a::Person)");
    assert_eq!(out.frame.rows()[1].labels, ["Person"]);
}

#[test]
fn anonymous_elements_have_no_id() {
    assert_eq!(table("()-[:R]->()"), ["0 relationship - [1,2]", "1 node - []", "2 node - []"]);
}

#[test]
fn handles_follow_start_offset_container_first() {
    assert_eq!(
        table("(a:A)-[r:R]->(b:B)"),
        ["0 relationship r [1,2]", "1 node a []", "2 node b []"]
    );
}

#[test]
fn reversed_arrow_swaps_members_not_numbering() {
    assert_eq!(
        table("(c:C)<-[r:R]-(d:D)"),
        ["0 relationship r [2,1]", "1 node c []", "2 node d []"]
    );
}

#[test]
fn undirected_and_bidirectional_keep_source_order() {
    assert_eq!(table("(a:A)--(b:B)")[0], "0 relationship - [1,2]");
    assert_eq!(table("(a:A)<-->(b:B)")[0], "0 relationship - [1,2]");
    assert_eq!(table("(a:A)==>(b:B)")[0], "0 relationship - [1,2]");
    assert_eq!(table("(a:A)~~>(b:B)")[0], "0 relationship - [1,2]");
}

#[test]
fn implicit_rows_trail_defined_rows() {
    // `a` is never defined; `b` is defined after its first use.
    let src = "(a)-[:R]->(b)\n(b:X)";
    assert_eq!(table(src), ["0 relationship - [2,1]", "1 node b []", "2 node a []"]);
    assert_eq!(codes(src), ["unresolved-reference"]);
}

#[test]
fn implicit_rows_are_ordered_by_first_reference() {
    let src = "(z)-[:R]->(y)\n(y)-[:R]->(z)";
    let t = table(src);
    assert_eq!(&t[2..], ["2 node z []", "3 node y []"]);
}

#[test]
fn dropped_elements_do_not_consume_handles() {
    // The second `a` is dropped; `b` takes the next handle.
    assert_eq!(table("(a:X)\n(a:Y)\n(b:Z)"), ["0 node a []", "1 node b []"]);
}

// ---- ADR-002: definitions and references -----------------------------------------------------

#[test]
fn bare_node_inside_relationship_is_a_reference() {
    assert_eq!(
        table("(a:A)\n(b:B)\n(a)-[:R]->(b)"),
        ["0 node a []", "1 node b []", "2 relationship - [0,1]"]
    );
    assert!(diags("(a:A)\n(b:B)\n(a)-[:R]->(b)").is_empty());
}

#[test]
fn node_with_labels_or_properties_is_a_definition() {
    assert_eq!(codes("(a:A)\n(a:B)-[:R]->(c:C)"), ["duplicate-definition"]);
    assert_eq!(codes("(a:A)\n(a {k: 1})-[:R]->(c:C)"), ["duplicate-definition"]);
}

#[test]
fn standalone_bare_node_restates_or_declares() {
    // With no definition elsewhere, a bare node declares the element, silently, and repeating it changes nothing.
    assert_eq!(table("(a)"), ["0 node a []"]);
    assert_eq!(table("(a)\n(a)"), ["0 node a []"]);
    assert!(diags("(a)\n(a)").is_empty());
    // With a definition elsewhere, before or after, it restates that element.
    assert_eq!(table("(a:X)\n(a)"), ["0 node a []"]);
    assert_eq!(lower("(a)\n(a:X)").frame.rows()[1].labels, ["X"]);
    assert_eq!(table("(a)\n(a:X)").len(), 1);
    assert!(diags("(a:X)\n(a)\n(a)").is_empty());
}

#[test]
fn an_empty_record_is_a_definition() {
    assert_eq!(codes("(a {})\n(a {})"), ["duplicate-definition"]);
    assert_eq!(codes("(a)\n(a {})"), Vec::<&str>::new());
    // Inside a relationship an empty record defines, so a later definition is a duplicate.
    assert_eq!(codes("(x:N)-[:R]->(b {})\n(b {})"), ["duplicate-definition"]);
    assert_eq!(codes("(x:N)-[:R]->(b)\n(b {})"), Vec::<&str>::new());
}

#[test]
fn bare_bracket_is_the_same_reference_as_a_bare_node() {
    assert_eq!(table("[a]\n[a]\n(a)"), ["0 node a []"]);
    assert_eq!(table("[a:A]\n[a]"), ["0 node a []"]);
    // Nested, it is a reference and warns when unresolved.
    assert_eq!(codes("[g | [a]]"), ["unresolved-reference"]);
    assert!(diags("[a:A]\n[g | [a]]").is_empty());
    assert_eq!(table("[a:A]\n[g | [a]]"), ["0 node a []", "1 annotation g [0]"]);
}

#[test]
fn bare_arrow_restates_a_relationship_with_the_same_endpoints() {
    let src = "(x:X)-[r:REL {w: 1}]->(y:Y)\n(x)-[r]->(y)";
    assert!(diags(src).is_empty());
    assert_eq!(table(src), ["0 relationship r [1,2]", "1 node x []", "2 node y []"]);
    // The endpoints are compared in member order, so a reversed arrow restates it too.
    assert!(diags("(x:X)-[r:REL]->(y:Y)\n(y)<-[r]-(x)").is_empty());
    assert_eq!(table("(x:X)-[r:REL]->(y:Y)\n(y)<-[r]-(x)").len(), 3);
}

#[test]
fn bare_arrow_before_its_definition_restates_it() {
    let src = "(x)-[r]->(y)\n(x:X)-[r:REL]->(y:Y)";
    assert!(diags(src).is_empty());
    let out = lower(src);
    assert_eq!(out.frame.rows().len(), 4);
    assert_eq!(out.frame.rows()[1].labels, ["REL"]);
}

#[test]
fn bare_arrows_alone_define_one_relationship() {
    let src = "(x:X)-[r]->(y:Y)\n(x)-[r]->(y)";
    assert!(diags(src).is_empty());
    assert_eq!(table(src), ["0 relationship r [1,2]", "1 node x []", "2 node y []"]);
}

#[test]
fn bare_arrow_with_other_endpoints_is_a_conflict() {
    let src = "(x:X)-[r:REL]->(y:Y)\n(x)-[r]->(z:Z)";
    let out = lower(src);
    let d: Vec<_> = out.diagnostics.iter().map(|d| (d.code.as_str(), &src[d.span.clone()])).collect();
    assert_eq!(d, [("endpoint-conflict", "(x)-[r]->(z:Z)")]);
    // The first appearance stays, and the new endpoint `z` is still a node.
    assert_eq!(
        table(src),
        ["0 relationship r [1,2]", "1 node x []", "2 node y []", "3 node z []"]
    );
    // A restatement that reverses the endpoints is a different relationship.
    assert_eq!(codes("(x:X)-[r:REL]->(y:Y)\n(x)<-[r]-(y)"), ["endpoint-conflict"]);
}

#[test]
fn a_restating_hop_in_a_path_is_the_relationship_it_restates() {
    let src = "(a:A)-[r1:R]->(b:B)\n(a)-[r1]->(b)-[r2:S]->(c:C)";
    assert!(diags(src).is_empty(), "{:?}", diags(src));
    let out = lower(src);
    let classes = classify(&out.frame);
    let path = classes.iter().position(|&c| c == GraphClass::Path).unwrap();
    let r1 = out.frame.handle_of("r1").unwrap();
    let r2 = out.frame.handle_of("r2").unwrap();
    assert_eq!(out.frame.rows()[path].members, [r1, r2]);
}

#[test]
fn bare_arrow_restating_a_node_is_a_conflict() {
    assert_eq!(codes("(r:N)\n(x:X)-[r]->(y:Y)"), ["endpoint-conflict"]);
}

#[test]
fn unresolved_warnings_come_only_from_nested_references() {
    assert!(diags("(a)\n(b)").is_empty());
    assert_eq!(codes("(a)-[:R]->(b)"), ["unresolved-reference", "unresolved-reference"]);
    // A standalone bare node that declares an element also resolves nested references to it.
    assert!(diags("(a)\n(b)\n(a)-[:R]->(b)").is_empty());
}

#[test]
fn unresolved_node_reference_warns_and_creates_a_node() {
    let out = lower("(a:A)-[:R]->(b)");
    assert_eq!(out.diagnostics.len(), 1);
    let d = &out.diagnostics[0];
    assert_eq!(d.code.as_str(), "unresolved-reference");
    assert_eq!(d.severity, Severity::Warning);
    assert_eq!(&"(a:A)-[:R]->(b)"[d.span.clone()], "(b)");
    assert_eq!(out.frame.rows()[3].id.as_deref(), Some("b"));
    assert_eq!(classify(&out.frame)[3], GraphClass::Node);
}

#[test]
fn an_unresolved_name_is_reported_once() {
    assert_eq!(codes("(x:X)-[:R]->(b)\n(x)-[:R]->(b)"), ["unresolved-reference"]);
}

#[test]
fn first_definition_wins_whether_or_not_it_repeats_exactly() {
    let out = lower("(a:X {k: 1})\n(a:X {k: 1})\n(a:Y)");
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["duplicate-definition"; 2]);
    assert_eq!(out.frame.rows().len(), 2);
    assert_eq!(out.frame.rows()[1].labels, ["X"]);
}

#[test]
fn definition_after_relationship_with_same_identifier_is_a_duplicate() {
    // A bare node restates a composite pattern without error; a definition of it is a duplicate.
    assert!(codes("()-[r:R]->()\n(r)").is_empty());
    assert_eq!(codes("()-[r:R]->()\n(r:N)"), ["duplicate-definition"]);
    assert_eq!(codes("(a:N)\n[a | x, y]"), ["duplicate-definition"]);
}

#[test]
fn a_dropped_duplicate_takes_what_is_written_in_it() {
    // The second `r` is dropped together with its labelled endpoint `c`; later references to `c` are silent.
    let src = "(a:N)-[r:R]->(b:N)\n(x:N)-[r:S]->(c:N)\n[g | c]";
    assert_eq!(codes(src), ["duplicate-definition"]);
    let t = table(src);
    assert!(t.iter().all(|l| !l.contains(" c ")), "{t:?}");
}

#[test]
fn bare_member_with_no_definition_is_an_error_and_drops_its_container() {
    assert_eq!(diags("[p | missing]"), ["unresolved-member@5..12"]);
    assert_eq!(table("[p | missing]"), Vec::<String>::new());
}

#[test]
fn bare_member_resolves_to_any_class() {
    let src = "(a:N)-[r:R]->(b:N)\n(c:N)-[s:S]->(d:N)\n[p | r, s]\n[q | a, r]";
    assert!(diags(src).is_empty());
    let out = lower(src);
    let p = out.frame.handle_of("p").unwrap();
    let q = out.frame.handle_of("q").unwrap();
    let classes = classify(&out.frame);
    assert_eq!(classes[p as usize], GraphClass::SubGraph);
    assert_eq!(classes[q as usize], GraphClass::SubGraph);
}

#[test]
fn bare_member_can_name_an_implicit_node() {
    let src = "(a:A)-[:R]->(b)\n[g | b, a]";
    assert_eq!(codes(src), ["unresolved-reference"]);
    let out = lower(src);
    let g = out.frame.handle_of("g").unwrap();
    assert_eq!(classify(&out.frame)[g as usize], GraphClass::Relationship);
}

#[test]
fn arrow_endpoint_may_reference_a_composite_pattern() {
    let src = "(x:N) (y:N) [p | x, y]\n(z:N)-[:R]->(p)";
    let out = lower(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let classes = classify(&out.frame);
    // The arrow from `z` (0 members) to `p` (2 members) is a sub-graph in the derived graph view.
    assert_eq!(classes[4], GraphClass::SubGraph);
    assert_eq!(out.frame.rows()[4].members, [5, 3]);
}

#[test]
fn arrow_endpoint_may_forward_reference_a_composite_pattern() {
    let src = "(z:N)-[:R]->(p)\n(x:N) (y:N) [p | x, y]";
    let out = lower(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(classify(&out.frame)[1], GraphClass::SubGraph);
}

#[test]
fn repeated_key_is_an_error_without_a_row_and_only_that_error_is_reported() {
    let src = "(a {k: 1, k: 2})\n(b:B)-[:R]->(a)";
    assert_eq!(codes(src), ["duplicate-key"]);
    // `b` stays; the relationship depended on the invalid `a` and is dropped.
    assert_eq!(table(src), ["0 node b []"]);
}

#[test]
fn repeated_key_does_not_poison_an_earlier_definition() {
    assert_eq!(codes("(a:N)\n(a {k: 1, k: 2})"), ["duplicate-definition", "duplicate-key"]);
    assert_eq!(table("(a:N)\n(a {k: 1, k: 2})"), ["0 node a []"]);
}

#[test]
fn repeated_map_key_is_duplicate_key_on_the_repeated_entry() {
    let src = "(a {m: {x: 1, x: 2}})\n(b:B)";
    let out = lower(src);
    let d: Vec<_> = out.diagnostics.iter().map(|d| (d.code.as_str(), &src[d.span.clone()])).collect();
    assert_eq!(d, [("duplicate-key", "x: 2")]);
    assert_eq!(table(src), ["0 node b []"]);
}

#[test]
fn rejected_property_value_is_an_error_without_a_row() {
    // A tagged string whose tag is `true` is rejected by gram-value.
    let src = "(a {t: ```true\nx\n```})\n(b:B)";
    assert_eq!(codes(src), ["invalid-value"]);
    assert_eq!(table(src), ["0 node b []"]);
}

// ---- ADR-002: containment cycles --------------------------------------------------------------

#[test]
fn self_containing_row_is_a_cycle() {
    assert_eq!(codes("[a | a]"), ["containment-cycle"]);
    assert_eq!(table("[a | a]"), Vec::<String>::new());
}

#[test]
fn mutual_containment_is_one_cycle_and_drops_both() {
    let src = "[a | b]\n[b | a]";
    assert_eq!(codes(src), ["containment-cycle"]);
    assert_eq!(table(src), Vec::<String>::new());
}

#[test]
fn rows_that_depend_on_a_cycle_are_dropped_silently() {
    let src = "[a | b]\n[b | a]\n[c | a]\n(d:N)";
    assert_eq!(codes(src), ["containment-cycle"]);
    assert_eq!(table(src), ["0 node d []"]);
}

// ---- ADR-002: classes -------------------------------------------------------------------------

#[test]
fn class_follows_members_not_spelling() {
    // A bracket with two node members is a relationship, like the arrow form.
    let src = "(a:N)\n(b:N)\n[r:R | a, b]";
    assert_eq!(table(src), ["0 node a []", "1 node b []", "2 relationship r [0,1]"]);
    // Zero members is a node, one is an annotation.
    assert_eq!(table("[x:T]"), ["0 node x []"]);
    assert_eq!(table("(a:N)\n[x | a]"), ["0 node a []", "1 annotation x [0]"]);
}

#[test]
fn bracket_with_non_node_members_is_a_sub_graph() {
    let src = "(a:N)\n(b:N)\n(c:N)\n[g | a, b, c]";
    assert_eq!(table(src)[3], "3 sub-graph g [0,1,2]");
    let src = "(a:N) (b:N) [r | a, b] [s | a, b]\n[g | r, s]";
    assert_eq!(*classify(&lower(src).frame).last().unwrap(), GraphClass::Path);
}

#[test]
fn multi_hop_path_emits_relationships_and_a_path_row() {
    let src = "(a:A)-[r1:R]->(b:B)<-[r2:S]-(c:C)";
    assert!(diags(src).is_empty());
    assert_eq!(
        table(src),
        [
            "0 path - [1,3]",
            "1 relationship r1 [2,4]",
            "2 node a []",
            "3 relationship r2 [5,4]",
            "4 node b []",
            "5 node c []",
        ]
    );
}

#[test]
fn single_hop_has_no_path_row() {
    assert!(table("(a:A)-[:R]->(b:B)").iter().all(|l| !l.contains(" path ")));
}

#[test]
fn walk_is_connected_whatever_the_arrows() {
    for src in [
        "(a:A)-->(b:B)-->(c:C)-->(d:D)",
        "(a:A)<--(b:B)-->(c:C)<--(d:D)",
        "(a:A)--(b:B)<-->(c:C)==>(d:D)~~>(e:E)",
    ] {
        let out = lower(src);
        assert!(out.diagnostics.is_empty(), "{src}");
        assert_eq!(classify(&out.frame)[1], GraphClass::Path, "{src}");
    }
}

#[test]
fn collection_of_unconnected_relationships_is_a_sub_graph() {
    let src = "(a:N)-[r1:R]->(b:N)\n(c:N)-[r2:R]->(d:N)\n[p | r1, r2]";
    assert!(diags(src).is_empty());
    let out = lower(src);
    assert_eq!(classify(&out.frame)[out.frame.handle_of("p").unwrap() as usize], GraphClass::SubGraph);
}

#[test]
fn collection_of_connected_relationships_is_a_path() {
    let src = "(a:N)-[r1:R]->(b:N)\n(b)-[r2:R]->(c:N)\n[p | r1, r2]";
    let out = lower(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(classify(&out.frame)[out.frame.handle_of("p").unwrap() as usize], GraphClass::Path);
}

#[test]
fn annotation_is_a_row_with_one_member() {
    let out = lower("@k(1) (a:N)");
    assert!(out.diagnostics.is_empty());
    let rows = out.frame.rows();
    assert_eq!(classify(&out.frame)[1], GraphClass::Annotation);
    assert_eq!(rows[1].id, None);
    assert_eq!(rows[1].props.get("k"), Some(&Value::integer(1)));
    assert_eq!(rows[1].members, [2]);
    assert_eq!(rows[2].id.as_deref(), Some("a"));
}

#[test]
fn several_annotations_make_one_record() {
    let out = lower("@a(1) @b(2) (n:N)");
    let rows = out.frame.rows();
    assert_eq!(classify(&out.frame).iter().filter(|&&c| c == GraphClass::Annotation).count(), 1);
    assert_eq!(rows[1].props.len(), 2);
    assert_eq!(codes("@a(1) @a(2) (n:N)"), ["duplicate-key"]);
}

#[test]
fn identified_annotation_carries_id_and_labels() {
    let out = lower("@@note:Note @k(1) (n:N)");
    assert!(out.diagnostics.is_empty());
    let row = &out.frame.rows()[1];
    assert_eq!(row.id.as_deref(), Some("note"));
    assert_eq!(row.labels, ["Note"]);
}

#[test]
fn annotation_target_follows_the_reference_rule() {
    // A bare inline target is a reference, so an unknown one warns and is created.
    let src = "@k(1) (a)";
    assert_eq!(codes(src), ["unresolved-reference"]);
    assert_eq!(table(src), ["0 annotation - [1]", "1 node a []"]);
    // Annotating a relationship.
    assert_eq!(classify(&lower("@k(1) (a:N)-[:R]->(b:N)").frame)[2], GraphClass::Relationship);
}

#[test]
fn nested_subject_patterns_lower_in_order() {
    let src = "[outer:O | (a:N), [inner:I | (b:N)], (c:N)-[:R]->(d:N)]";
    let out = lower(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let h = out.frame.handle_of("outer").unwrap();
    let o = out.frame.row(h).unwrap();
    assert_eq!(classify(&out.frame)[h as usize], GraphClass::SubGraph);
    assert_eq!(o.members.len(), 3);
}

#[test]
fn header_record_is_not_an_element_row() {
    assert_eq!(table("{title: \"x\"}\n(a:N)"), ["0 node a []"]);
}

// ---- ADR-003: diagnostics ---------------------------------------------------------------------

#[test]
fn syntax_errors_are_reported_and_the_element_is_dropped() {
    let out = lower("(a:N)\n(b");
    assert!(out.diagnostics.iter().all(|d| matches!(d.code.as_str(), "syntax-error" | "missing-token")));
    assert!(!out.diagnostics.is_empty());
    assert!(out.diagnostics.iter().all(|d| d.severity == Severity::Error));
    assert_eq!(table("(a:N)\n(b"), ["0 node a []"]);
}

#[test]
fn diagnostics_have_line_and_column_from_the_span_start() {
    let src = "(a:A)\n  (a:B)";
    let out = lower(src);
    let d = &out.diagnostics[0];
    assert_eq!((d.line, d.column), (2, 3));
    assert_eq!(&src[d.span.clone()], "(a:B)");
}

#[test]
fn columns_count_bytes() {
    // The second definition starts after 9 bytes, 7 characters.
    let src = "(`é`:A) (`é`:B)";
    let d = &lower(src).diagnostics[0];
    assert_eq!((d.line, d.column), (1, 10));
}

#[test]
fn diagnostics_are_ordered_by_span_start_then_code() {
    let src = "[p | missing]\n(a:A)-[:R]->(b)\n(a:B)";
    let out = lower(src);
    let starts: Vec<usize> = out.diagnostics.iter().map(|d| d.span.start).collect();
    let mut sorted = starts.clone();
    sorted.sort();
    assert_eq!(starts, sorted);
    assert_eq!(codes(src), ["unresolved-member", "unresolved-reference", "duplicate-definition"]);
}

#[test]
fn severity_comes_from_the_code() {
    let out = lower("(a:A)-[:R]->(b)\n(a:B)");
    let sev: Vec<_> = out.diagnostics.iter().map(|d| (d.code.as_str(), d.severity)).collect();
    assert_eq!(
        sev,
        [("unresolved-reference", Severity::Warning), ("duplicate-definition", Severity::Error)]
    );
}

#[test]
fn quoted_and_integer_identifiers() {
    assert_eq!(codes("(`a b`:N)\n(`a b`:M)"), ["duplicate-definition"]);
    assert_eq!(table("(1:N)-[:R]->(1)")[1], "1 node 1 []");
    assert_eq!(codes("(`a`:N)\n(a:M)"), ["duplicate-definition"]);
}

// ---- ADR-001: invariants ----------------------------------------------------------------------

fn row(id: Option<&str>, members: &[u32]) -> Row {
    Row { id: id.map(str::to_string), labels: vec![], props: Default::default(), members: members.to_vec() }
}

fn frame_row() -> Row {
    row(None, &[])
}

#[test]
fn validate_accepts_a_well_formed_table() {
    let f = Frame::from_rows(vec![
        frame_row(),
        row(Some("r"), &[2, 3]),
        row(Some("a"), &[]),
        row(Some("b"), &[]),
    ]);
    assert_eq!(f.validate(), vec![]);
}

#[test]
fn validate_accepts_an_anonymous_row_with_several_parents() {
    // The shared node of `(:A)-[:R]->(:B)<-[:S]-(:C)`: row 5 is a member of both relationships.
    let f = Frame::from_rows(vec![
        frame_row(),
        row(None, &[2, 4]),
        row(None, &[3, 5]),
        row(None, &[]),
        row(None, &[6, 5]),
        row(None, &[]),
        row(None, &[]),
    ]);
    assert_eq!(f.validate(), vec![]);
}

#[test]
fn validate_reports_each_invariant() {
    let dup = Frame::from_rows(vec![frame_row(), row(Some("a"), &[]), row(Some("a"), &[])]);
    assert_eq!(dup.validate(), vec![Violation::DuplicateId { id: "a".into() }]);

    let range = Frame::from_rows(vec![frame_row(), row(None, &[5])]);
    assert_eq!(range.validate(), vec![Violation::MemberOutOfRange { row: 1, member: 5 }]);

    let cycle = Frame::from_rows(vec![frame_row(), row(None, &[2]), row(None, &[1])]);
    assert!(matches!(cycle.validate()[0], Violation::Cycle { .. }));
}

#[test]
fn validate_requires_a_frame_row_with_no_members() {
    assert_eq!(Frame::from_rows(vec![]).validate(), vec![Violation::MissingFrameRow]);
    assert_eq!(
        Frame::from_rows(vec![row(None, &[1]), row(None, &[])]).validate(),
        vec![Violation::FrameRowHasMembers]
    );
}

#[test]
fn every_lowered_table_validates() {
    for src in [
        "",
        "(a)",
        "(a:A)-[:R]->(b:B)<-[:S]-(c:C)",
        "[p | missing]",
        "[a | b]\n[b | a]",
        "(a {k: 1, k: 2})",
        "@k(1) @@n:N (a)-[:R]->(b)-[:S]->(c)",
        "(x:N) (y:N) [p | x, y]\n(z:N)-[:R]->(p)",
        "(a:N)\n(a:M)",
        "(a",
    ] {
        assert_eq!(lower(src).frame.validate(), vec![], "{src:?}");
    }
}

#[test]
fn lowering_is_deterministic() {
    let src = "(a)-[:R]->(b)\n(b:X)\n@k(1) (c)\n[p | a, c]";
    assert_eq!(lower(src), lower(src));
}

// ---- ADR-001: the frame row ----------------------------------------------------------------

#[test]
fn every_frame_starts_with_the_frame_row() {
    for src in ["", "(a:N)", "()-[:R]->()", "@k(1) (a:N)", "(a)-[:R]->(b)"] {
        let out = lower(src);
        let row = &out.frame.rows()[0];
        let classes = classify(&out.frame);
        assert_eq!(classes[0], GraphClass::Frame, "{src:?}");
        assert_eq!((row.id.as_deref(), row.labels.len(), row.members.len()), (None, 0, 0), "{src:?}");
        assert_eq!(classes.iter().filter(|&&c| c == GraphClass::Frame).count(), 1);
    }
}

#[test]
fn an_empty_document_is_one_row_with_an_empty_record() {
    let out = lower("");
    assert_eq!(out.frame.rows().len(), 1);
    assert!(out.frame.rows()[0].props.is_empty());
    assert!(out.diagnostics.is_empty());
}

#[test]
fn the_frame_class_is_not_derived_from_the_statements() {
    // One statement would be an annotation, two nodes a relationship, and connected relationships a path.
    for src in ["(a:N)", "(a:N)\n(b:N)", "(a:N)-[r:R]->(b:N)\n(b)-[s:R]->(c:N)"] {
        assert_eq!(classify(&lower(src).frame)[0], GraphClass::Frame, "{src:?}");
    }
}

#[test]
fn the_header_record_is_the_frame_row_record() {
    let out = lower("{kind: \"ontology\", version: 2}\n(a:N)");
    assert!(out.diagnostics.is_empty());
    let doc = &out.frame.rows()[0];
    assert_eq!(doc.props.get("kind"), Some(&Value::string("ontology")));
    assert_eq!(doc.props.get("version"), Some(&Value::integer(2)));
    assert_eq!(table("{kind: \"x\"}\n(a:N)"), ["0 node a []"]);
}

#[test]
fn a_repeated_header_key_is_reported_and_the_first_is_kept() {
    let src = "{kind: \"reject\", kind: \"load\"}\n(a:N)";
    let out = lower(src);
    let d: Vec<_> = out.diagnostics.iter().map(|d| (d.code.as_str(), &src[d.span.clone()])).collect();
    assert_eq!(d, [("duplicate-key", "kind: \"load\"")]);
    assert_eq!(out.frame.rows()[0].props.get("kind"), Some(&Value::string("reject")));
    // The rest of the document is unaffected.
    assert_eq!(table(src), ["0 node a []"]);
    assert_eq!(out.frame.validate(), vec![]);
}

#[test]
fn a_rejected_header_value_is_reported_and_the_other_entries_stay() {
    let src = "{ok: 1, bad: ```true\nx\n```, also: true}\n(a:N)";
    let out = lower(src);
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["invalid-value"]);
    let doc = &out.frame.rows()[0];
    assert_eq!(doc.props.get("ok"), Some(&Value::integer(1)));
    assert_eq!(doc.props.get("also"), Some(&Value::boolean(true)));
    assert_eq!(doc.props.get("bad"), None);
}

#[test]
fn a_header_with_a_syntax_error_gives_an_empty_record() {
    let out = lower("{kind: }\n(a:N)");
    assert!(out.diagnostics.iter().any(|d| d.code.as_str() == "syntax-error" || d.code.as_str() == "missing-token"));
    assert!(out.frame.rows()[0].props.is_empty());
    assert_eq!(table("{kind: }\n(a:N)"), ["0 node a []"]);
}

#[test]
fn the_frame_row_is_never_dropped() {
    for src in ["[a | a]", "(a {k: 1, k: 2})", "(a", "[p | missing]"] {
        assert_eq!(classify(&lower(src).frame)[0], GraphClass::Frame, "{src:?}");
    }
}

#[test]
fn a_duplicate_definition_says_where_the_first_one_is() {
    let out = lower("(a {x: 1})\n\n(a {x: 2})");
    let d = &out.diagnostics[0];
    assert!(d.help.contains("first defined on line 1"), "{}", d.help);
}

#[test]
fn every_diagnostic_has_a_help() {
    for src in ["(a {x: 1})(a {x: 2})", "(a", "{k: 1, k: 2}", "(a)-[:K]->(b)", "[x | nope]", "(a {k: tag`x`})"] {
        for d in lower(src).diagnostics {
            assert!(!d.help.trim().is_empty(), "{src}: {} has no help", d.code);
        }
    }
}

// ---- ADR-003: related spans and focus spans ---------------------------------------------------

#[test]
fn duplicate_definition_has_focus_and_related_spans() {
    let src = "(a:N)\n(a:M)";
    let out = lower(src);
    let d = &out.diagnostics[0];
    assert_eq!(d.code.as_str(), "duplicate-definition");
    assert_eq!(&src[d.span.clone()], "(a:M)");
    assert_eq!(&src[d.focus_span.clone().unwrap()], "a");
    assert_eq!(d.related.len(), 1);
    assert_eq!(d.related[0].label, "first defined here");
    assert_eq!(&src[d.related[0].span.clone()], "(a:N)");
    assert_eq!((d.related[0].line, d.related[0].column), (1, 1));
}

#[test]
fn endpoint_conflict_has_focus_and_related_spans() {
    let src = "(a:N)-[r:R]->(b:N)\n(a)-[r]->(c:N)";
    let out = lower(src);
    let d = out.diagnostics.iter().find(|d| d.code.as_str() == "endpoint-conflict").unwrap();
    assert_eq!(&src[d.focus_span.clone().unwrap()], "r");
    assert_eq!(d.related[0].label, "first defined here");
    assert_eq!(d.related[0].line, 1);
}

#[test]
fn containment_cycle_has_a_focus_span_when_named() {
    let src = "(a)-[a:R]->(b)";
    let out = lower(src);
    let d = out.diagnostics.iter().find(|d| d.code.as_str() == "containment-cycle").unwrap();
    assert_eq!(&src[d.focus_span.clone().unwrap()], "a");
}

#[test]
fn duplicate_key_relates_to_the_first_occurrence() {
    let src = "(a {k: 1, k: 2})";
    let out = lower(src);
    let d = &out.diagnostics[0];
    assert_eq!(&src[d.span.clone()], "k: 2");
    assert_eq!(&src[d.focus_span.clone().unwrap()], "k");
    assert_eq!(&src[d.related[0].span.clone()], "k: 1");
    assert_eq!(d.related[0].label, "first written here");

    let msrc = "(a {m: {x: 1, x: 2}})";
    let md = &lower(msrc).diagnostics[0];
    assert_eq!(&msrc[md.span.clone()], "x: 2");
    assert_eq!(&msrc[md.related[0].span.clone()], "x: 1");
}

#[test]
fn diagnostics_without_a_second_location_have_empty_related() {
    for d in lower("(a {k: ```true\nx\n```})").diagnostics {
        assert!(d.related.is_empty());
        assert!(d.focus_span.is_none());
    }
}

#[test]
fn a_dropped_duplicate_records_how_it_was_written() {
    use gram_frame::Spelling;
    let cases = [
        ("(a:Person)\n(a:Again)", Spelling::Node),
        ("(a:Person)\n(b)-[a:KNOWS]->(c)", Spelling::Arrow),
        ("(a:Person)\n[a:Group | b]", Spelling::Bracket),
        ("(a:Person)\n@k(1) @@a (b)", Spelling::AnnotationShorthand),
    ];
    for (src, want) in cases {
        let out = lower(src);
        let d = out.diagnostics.iter().find(|d| d.code.as_str() == "duplicate-definition").unwrap_or_else(|| panic!("{src}: {:?}", out.diagnostics));
        assert_eq!(d.dropped, Some(want), "{src}");
    }
    let out = lower("(a:N)-[r:R]->(b:N)\n(a)-[r]->(c:N)");
    let d = out.diagnostics.iter().find(|d| d.code.as_str() == "endpoint-conflict").unwrap();
    assert_eq!(d.dropped, Some(Spelling::Arrow));
    assert!(lower("(a {k: 1, k: 2})").diagnostics.iter().all(|d| d.dropped.is_none()));
}

#[test]
fn a_leading_byte_order_mark_is_not_counted_in_columns() {
    // The mark takes bytes 0..3; the span still counts them, the column does not.
    let src = "\u{feff}(a:N) (a:M)";
    let out = lower(src);
    let d = out.diagnostics.iter().find(|d| d.code.as_str() == "duplicate-definition").unwrap();
    assert_eq!((d.line, d.column), (1, 7));
    let first = lower("\u{feff}(a {k: 1, k: 2})");
    let d = first.diagnostics.iter().find(|d| d.code.as_str() == "duplicate-key").unwrap();
    assert_eq!(d.span.start, 3 + "(a {k: 1, ".len());
    assert_eq!((d.line, d.column), (1, 11));
}
