//! Tests for ADR-004: the provenance of each row.

use gram_frame::{lower, ArrowFamily, Direction, LabelSep, Spelling};
use std::ops::Range;

/// The byte range of the first occurrence of `needle` at or after `from`.
fn find(src: &str, needle: &str, from: usize) -> Range<usize> {
    let start = from + src[from..].find(needle).unwrap_or_else(|| panic!("{needle:?} not in {src:?}"));
    start..start + needle.len()
}

fn text<'a>(src: &'a str, r: &Range<usize>) -> &'a str {
    &src[r.clone()]
}

#[test]
fn one_record_per_row_aligned_with_the_frame() {
    for src in [
        "",
        "(a:A)-[r:R]->(b:B)<-[s:S]-(c:C)",
        "(a)-[:R]->(b)\n[g | a, b]",
        "@k(1) (a)",
        "(a:N)\n(a:M)\n[p | missing]\n[x | x]",
    ] {
        let out = lower(src);
        assert_eq!(out.provenance.rows().len(), out.frame.rows().len(), "{src:?}");
        for p in out.provenance.props() {
            assert!((p.row as usize) < out.frame.rows().len());
        }
    }
}

#[test]
fn spans_and_spellings_of_a_relationship() {
    let src = "(a:A)-[r:R]->(b:B)";
    let out = lower(src);
    let p = &out.provenance.rows()[1..];
    assert_eq!((p[0].spelling, text(src, &p[0].span)), (Spelling::Arrow, src));
    assert_eq!(text(src, p[0].id_span.as_ref().unwrap()), "r");
    assert_eq!((p[1].spelling, text(src, &p[1].span)), (Spelling::Node, "(a:A)"));
    assert_eq!(text(src, p[1].id_span.as_ref().unwrap()), "a");
    assert_eq!((p[2].spelling, text(src, &p[2].span)), (Spelling::Node, "(b:B)"));
}

#[test]
fn anonymous_rows_have_no_id_span() {
    let out = lower("()-[:R]->()");
    assert!(out.provenance.rows().iter().all(|p| p.id_span.is_none()));
}

#[test]
fn spans_of_a_multi_hop_path() {
    let src = "(a:A)-[r1:R]->(b:B)<-[r2:S]-(c:C)";
    let out = lower(src);
    let p = &out.provenance.rows()[1..];
    // path, r1, a, r2, b, c
    assert_eq!((p[0].spelling, text(src, &p[0].span)), (Spelling::Path, src));
    assert_eq!((p[1].spelling, text(src, &p[1].span)), (Spelling::Arrow, "(a:A)-[r1:R]->(b:B)"));
    assert_eq!((p[3].spelling, text(src, &p[3].span)), (Spelling::Arrow, "(b:B)<-[r2:S]-(c:C)"));
    assert_eq!(p[0].arrow, None);
}

#[test]
fn arrow_token_span_and_separator_spans() {
    let src = "(a::L {k::1})=[:R]=>(b:B)";
    let out = lower(src);
    let arrow_row = out.provenance.row(1).unwrap();
    let arrow = arrow_row.arrow.as_ref().unwrap();
    assert_eq!(text(src, &arrow.span), "=[:R]=>");

    let node_row = out.provenance.row(2).unwrap();
    assert_eq!(node_row.label_seps, [LabelSep::Double]);
    assert_eq!(text(src, &node_row.label_sep_spans[0]), "::");

    let props = out.provenance.props_of(2);
    assert_eq!(props.len(), 1);
    assert_eq!(props[0].sep, LabelSep::Double);
    assert_eq!(text(src, &props[0].sep_span), "::");
}

#[test]
fn arrow_family_and_direction() {
    use ArrowFamily::*;
    use Direction::*;
    for (arrow, family, direction) in [
        ("--", Single, Undirected),
        ("-->", Single, Forward),
        ("<--", Single, Backward),
        ("<-->", Single, Both),
        ("-[r:R]-", Single, Undirected),
        ("-[r:R]->", Single, Forward),
        ("<-[r:R]-", Single, Backward),
        ("<-[r:R]->", Single, Both),
        ("==", Double, Undirected),
        ("==>", Double, Forward),
        ("<==", Double, Backward),
        ("<==>", Double, Both),
        ("=[r:R]=>", Double, Forward),
        ("~~", Squiggle, Undirected),
        ("~~>", Squiggle, Forward),
        ("<~~", Squiggle, Backward),
        ("<~~>", Squiggle, Both),
        ("~[r:R]~>", Squiggle, Forward),
    ] {
        let src = format!("(a:A){arrow}(b:B)");
        let out = lower(&src);
        assert!(out.diagnostics.is_empty(), "{src}: {:?}", out.diagnostics);
        let a = out.provenance.rows()[1].arrow.as_ref().unwrap_or_else(|| panic!("{src}: no arrow"));
        assert_eq!((a.family, a.direction), (family, direction), "{src}");
    }
}

#[test]
fn only_arrow_rows_have_an_arrow() {
    let out = lower("(a:A)\n(b:B)\n[r | a, b]\n@k(1) (a)");
    assert!(out.provenance.rows().iter().all(|p| p.arrow.is_none()));
}

#[test]
fn label_separators_and_spans() {
    let src = "(a:A:B::C)";
    let out = lower(src);
    let p = &out.provenance.rows()[1];
    assert_eq!(p.label_seps, [LabelSep::Single, LabelSep::Single, LabelSep::Double]);
    let spans: Vec<&str> = p.label_spans.iter().map(|s| text(src, s)).collect();
    assert_eq!(spans, ["A", "B", "C"]);
}

#[test]
fn labels_on_arrows_and_brackets() {
    let src = "(a:N)-[r::R]->(b:N)\n[g::G:H]";
    let out = lower(src);
    let rel = &out.provenance.rows()[1];
    assert_eq!(rel.label_seps, [LabelSep::Double]);
    assert_eq!(text(src, &rel.label_spans[0]), "R");
    let g = out.frame.handle_of("g").unwrap();
    assert_eq!(out.provenance.row(g).unwrap().label_seps, [LabelSep::Double, LabelSep::Single]);
}

#[test]
fn property_provenance_keeps_source_order_and_node_kinds() {
    let src = r#"(a {z: 1, a: 010, m: "x", h: 0x1F})"#;
    let out = lower(src);
    let props = out.provenance.props_of(1);
    let keys: Vec<&str> = props.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["z", "a", "m", "h"]);
    let kinds: Vec<&str> = props.iter().map(|p| p.value_node_kind.as_str()).collect();
    assert_eq!(kinds, ["integer", "octal", "string_literal", "hexadecimal"]);
    assert_eq!(text(src, &props[1].key_span), "a");
    assert_eq!(text(src, &props[1].value_span), "010");
    assert_eq!(text(src, &props[2].value_span), r#""x""#);
    // The frame's record has no order of its own, but the value is the same whatever the spelling.
    let row = &out.frame.rows()[1];
    assert_eq!(row.props.get("a"), Some(&gram_value::Value::integer(8)));
}

#[test]
fn quoted_keys_span_their_backticks() {
    let src = "(a {`odd key`: 1})";
    let out = lower(src);
    let p = &out.provenance.props_of(1)[0];
    assert_eq!(p.key, "odd key");
    assert_eq!(text(src, &p.key_span), "`odd key`");
}

#[test]
fn props_are_recorded_for_the_right_row() {
    let src = "(a {k: 1})\n(b:B)\n(c {x: 2, y: 3})";
    let out = lower(src);
    assert_eq!(out.provenance.props_of(1).len(), 1);
    assert_eq!(out.provenance.props_of(2).len(), 0);
    assert_eq!(out.provenance.props_of(3).len(), 2);
    assert_eq!(out.provenance.props().len(), 3);
    assert!(out.provenance.props().windows(2).all(|w| w[0].row <= w[1].row));
}

#[test]
fn only_top_level_property_values_are_recorded() {
    let out = lower("(a {m: {x: 1, y: 2}, arr: [1, 2]})");
    let keys: Vec<&str> = out.provenance.props_of(1).iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["m", "arr"]);
}

#[test]
fn annotation_provenance() {
    let src = "@@n:Note @a(1) @b(0x1F) (x:N)";
    let out = lower(src);
    let p = &out.provenance.rows()[1];
    assert_eq!(p.spelling, Spelling::AnnotationShorthand);
    assert_eq!(text(src, &p.span), src);
    assert_eq!(text(src, p.id_span.as_ref().unwrap()), "n");
    let kinds: Vec<&str> = out.provenance.props_of(1).iter().map(|p| p.value_node_kind.as_str()).collect();
    assert_eq!(kinds, ["integer", "hexadecimal"]);
    assert_eq!(text(src, &out.provenance.props_of(1)[0].key_span), "a");
}

#[test]
fn bracket_spelling_and_span() {
    let src = "[g:G | (a:N)]";
    let out = lower(src);
    let p = &out.provenance.rows()[1];
    assert_eq!((p.spelling, text(src, &p.span)), (Spelling::Bracket, src));
}

#[test]
fn implicit_rows_record_their_first_reference() {
    let src = "(a:A)-[:R]->(b)\n(a)-[:R]->(b)";
    let out = lower(src);
    let b = out.frame.handle_of("b").unwrap();
    let p = out.provenance.row(b).unwrap();
    assert_eq!(p.spelling, Spelling::BareReference);
    assert_eq!(p.span, find(src, "(b)", 0));
    assert_eq!(text(src, p.id_span.as_ref().unwrap()), "b");
}

#[test]
fn quoted_identifier_span_covers_the_backticks() {
    let src = "(`a b`:N)";
    let out = lower(src);
    let p = &out.provenance.rows()[1];
    assert_eq!(text(src, p.id_span.as_ref().unwrap()), "`a b`");
}

#[test]
fn dropped_elements_have_no_provenance() {
    let src = "(a:X)\n(a:Y)\n(b:Z)";
    let out = lower(src);
    assert_eq!(out.provenance.rows().len(), 3);
    assert_eq!(text(src, &out.provenance.rows()[2].span), "(b:Z)");
}

#[test]
fn doc_comment_attaches_when_nothing_is_between() {
    let src = "/** about a */\n(a:N)\n// a plain comment\n(b:N)\n/** about c */\n// a plain comment\n(c:N)\n/** about d */\n(d:N)";
    let out = lower(src);
    let doc = |id: &str| {
        let h = out.frame.handle_of(id).unwrap();
        out.provenance.row(h).unwrap().doc_comment.clone().map(|r| text(src, &r).to_string())
    };
    assert_eq!(doc("a").as_deref(), Some("/** about a */"));
    assert_eq!(doc("b"), None);
    assert_eq!(doc("c"), None, "a plain comment between breaks the attachment");
    assert_eq!(doc("d").as_deref(), Some("/** about d */"));
}

#[test]
fn doc_comment_before_a_chain_belongs_to_its_first_row() {
    let src = "/** walk */\n(a:A)-[r1:R]->(b:B)-[r2:S]->(c:C)\n/** hop */\n(x:X)-[r3:T]->(y:Y)";
    let out = lower(src);
    let path = &out.provenance.rows()[1];
    assert_eq!(path.spelling, Spelling::Path);
    assert_eq!(text(src, path.doc_comment.as_ref().unwrap()), "/** walk */");
    let r3 = out.frame.handle_of("r3").unwrap();
    assert_eq!(text(src, out.provenance.row(r3).unwrap().doc_comment.as_ref().unwrap()), "/** hop */");
    // Other rows of the chain have none.
    let r1 = out.frame.handle_of("r1").unwrap();
    assert_eq!(out.provenance.row(r1).unwrap().doc_comment, None);
}

#[test]
fn doc_comment_before_an_annotation_and_a_member() {
    let src = "/** note */\n@k(1) (a:N)\n[g | /** first */ (b:N), /** second */ (c:N)]";
    let out = lower(src);
    let note = &out.provenance.rows()[1];
    assert_eq!(text(src, note.doc_comment.as_ref().unwrap()), "/** note */");
    let b = out.frame.handle_of("b").unwrap();
    let c = out.frame.handle_of("c").unwrap();
    assert_eq!(text(src, out.provenance.row(b).unwrap().doc_comment.as_ref().unwrap()), "/** first */");
    assert_eq!(text(src, out.provenance.row(c).unwrap().doc_comment.as_ref().unwrap()), "/** second */");
}

#[test]
fn provenance_spans_stay_inside_the_document() {
    let src = "(a:A {k: 1})-[r:R]->(b)\n@x(1) (a)\n[g | r]";
    let out = lower(src);
    for p in out.provenance.rows() {
        assert!(p.span.end <= src.len() && p.span.start <= p.span.end);
    }
}

#[test]
fn the_frame_row_spans_the_text_and_its_header_properties_are_recorded() {
    let src = "{kind: \"x\", n: 010}\n(a:N)";
    let out = lower(src);
    let doc = &out.provenance.rows()[0];
    assert_eq!(doc.spelling, Spelling::Frame);
    assert_eq!(doc.span, 0..src.len());
    assert_eq!((doc.id_span.is_none(), doc.arrow.is_none(), doc.label_spans.is_empty()), (true, true, true));
    let props = out.provenance.props_of(0);
    let kinds: Vec<(&str, &str)> = props.iter().map(|p| (p.key.as_str(), p.value_node_kind.as_str())).collect();
    assert_eq!(kinds, [("kind", "string_literal"), ("n", "octal")]);
    assert_eq!(text(src, &props[1].value_span), "010");
}

#[test]
fn array_items_record_each_scalar_element() {
    let src = "(n {xs: [1, \"a\", date`2024-01-01`], t: 5})";
    let out = lower(src);
    let props = out.provenance.props_of(1);
    let xs = props.iter().find(|p| p.key == "xs").unwrap();
    let items: Vec<_> = xs.array_items.iter().map(|i| (text(src, &i.span), i.node_kind.as_str())).collect();
    assert_eq!(items, [("1", "integer"), ("\"a\"", "string_literal"), ("date`2024-01-01`", "tagged_string")]);
    let t = props.iter().find(|p| p.key == "t").unwrap();
    assert!(t.array_items.is_empty());
}

#[test]
fn tag_span_covers_the_tag_name() {
    let src = "(n {d: date`2024-01-01`, s: \"x\"})";
    let out = lower(src);
    let props = out.provenance.props_of(1);
    let d = props.iter().find(|p| p.key == "d").unwrap();
    assert_eq!(text(src, d.tag_span.as_ref().unwrap()), "date");
    let s = props.iter().find(|p| p.key == "s").unwrap();
    assert!(s.tag_span.is_none());
}

#[test]
fn array_item_tag_span_covers_only_the_tag_name() {
    let cases = [
        "(n {xs: [md`x`]})",
        "(n {xs: [```md\nx\n```]})",
        "(n {xs: [```md  \nx\n```]})",
    ];
    for src in cases {
        let out = lower(src);
        let props = out.provenance.props_of(1);
        let item = &props.iter().find(|p| p.key == "xs").unwrap().array_items[0];
        assert_eq!(item.node_kind, "tagged_string", "{src:?}");
        assert_eq!(text(src, item.tag_span.as_ref().expect(src)), "md", "{src:?}");
    }
    for src in ["(n {xs: [\"x\", 1]})", "(n {xs: [```\nx\n```]})"] {
        let out = lower(src);
        let props = out.provenance.props_of(1);
        let xs = props.iter().find(|p| p.key == "xs").unwrap();
        assert!(xs.array_items.iter().all(|i| i.tag_span.is_none()), "{src:?}");
    }
    // The same holds for an array that is a map entry's value.
    let src = "(n {m: {k: [md`x`]}})";
    let out = lower(src);
    let props = out.provenance.props_of(1);
    let item = &props.iter().find(|p| p.key == "m").unwrap().map_entries[0].array_items[0];
    assert_eq!(text(src, item.tag_span.as_ref().unwrap()), "md");
}

#[test]
fn arrow_brackets_cover_the_relationship_subject() {
    let src = "(a)-[r:R]->(b)\n(c)-->(d)\n(e)=[:S]=>(f)";
    let out = lower(src);
    let arrows: Vec<_> = out
        .provenance
        .rows()
        .iter()
        .filter_map(|r| r.arrow.as_ref())
        .map(|a| a.brackets.as_ref().map(|b| text(src, b)))
        .collect();
    assert_eq!(arrows, [Some("[r:R]"), None, Some("[:S]")]);
}

#[test]
fn map_entries_record_key_value_and_node_kind() {
    let src = "(n {m: {a: 1, \"b c\": [2, \"x\"], t: ```sql\nselect 1\n```, s: ```\nl1\nl2\n```}, k: 5})";
    let out = lower(src);
    let props = out.provenance.props_of(1);
    let m = props.iter().find(|p| p.key == "m").unwrap();
    assert_eq!(m.value_node_kind, "map");
    let e: Vec<_> = m.map_entries.iter().map(|e| (e.key.as_str(), text(src, &e.key_span), e.value_node_kind.as_str())).collect();
    assert_eq!(e, [("a", "a", "integer"), ("b c", "\"b c\"", "array"), ("t", "t", "tagged_string"), ("s", "s", "string_literal")]);
    assert_eq!(text(src, &m.map_entries[0].value_span), "1");
    let arr = &m.map_entries[1];
    let items: Vec<_> = arr.array_items.iter().map(|i| (text(src, &i.span), i.node_kind.as_str())).collect();
    assert_eq!(items, [("2", "integer"), ("\"x\"", "string_literal")]);
    let tagged = &m.map_entries[2];
    assert_eq!(text(src, &tagged.tag_span.clone().unwrap()), "sql");
    // A fenced string inside a map value is located, with its line breaks inside the span.
    assert_eq!(text(src, &m.map_entries[3].value_span), "```\nl1\nl2\n```");
    // Properties that are not maps have no entries.
    assert!(props.iter().find(|p| p.key == "k").unwrap().map_entries.is_empty());
}

fn strings(src: &str) -> Vec<&str> {
    let out = lower(src);
    out.provenance.string_spans().iter().map(|r| &src[r.clone()]).collect()
}

#[test]
fn multiline_strings_are_listed_for_a_dropped_element() {
    let src = "(a {s: ```\ntext\n```, k: 1, k: 2})\n";
    let out = lower(src);
    assert!(out.diagnostics.iter().any(|d| d.code.as_str() == "duplicate-key"));
    assert_eq!(out.frame.rows().len(), 1, "the element is dropped");
    assert_eq!(strings(src), ["```\ntext\n```"]);
}

#[test]
fn a_tagged_multiline_string_in_a_dropped_element_is_listed() {
    let src = "(a {s: ```md\n# t\n```, k: 1, k: 2})\n(b {x: 1, x: 2, d: ```md\nz\n```})\n";
    assert_eq!(strings(src), ["```md\n# t\n```", "```md\nz\n```"]);
}

#[test]
fn a_kept_multiline_string_is_listed_once_in_every_position() {
    let src = "{h: ```\nh1\n```}\n(a {s: ```\nl1\n```, xs: [```\nq\n```], m: {e: ```\nr\n```}})\n[g {t: ```x\ny\n```} | (a)]\n@p(```\nan\n```) (c)\n";
    let list = strings(src);
    assert_eq!(list.len(), 6, "{list:?}");
    let mut sorted = lower(src).provenance.string_spans().to_vec();
    sorted.sort_by_key(|r| r.start);
    assert_eq!(sorted, lower(src).provenance.string_spans());
}

#[test]
fn strings_without_a_line_break_are_not_listed() {
    // A comment holding a fence, and quoted strings holding backticks or a fence on one line.
    let src = "// ```\nnot a string\n// ```\n(a {s: \"``` x ```\", t: `b`})\n";
    assert_eq!(strings(src), Vec::<&str>::new());
    assert_eq!(strings("(a {s: 'one', n: \"two\"})"), Vec::<&str>::new());
}

#[test]
fn multiline_strings_are_listed_for_every_kind_of_dropped_element() {
    // invalid-value, a second duplicate-definition, a containment cycle, and text with a syntax error.
    for src in [
        "(a {s: ```\nt\n```, v: 1..x})\n",
        "(a:N {s: ```\nt\n```})\n(a:M {s: ```\nu\n```})\n",
        "[a {s: ```\nt\n```} | a]\n",
        "(a {s: ```\nt\n```}) ((\n",
    ] {
        let out = lower(src);
        assert!(out.diagnostics.iter().any(|d| d.severity == gram_frame::Severity::Error), "{src:?}");
        let found = strings(src);
        assert!(found.iter().any(|s| s.starts_with("```\nt")), "{src:?}: {found:?}");
    }
    assert_eq!(strings("(a:N {s: ```\nt\n```})\n(a:M {s: ```\nu\n```})\n").len(), 2);
}

#[test]
fn record_span_says_whether_a_header_record_was_written() {
    for (src, want) in [("{}\n(a:N)", Some("{}")), ("{k: 1}\n(a:N)", Some("{k: 1}")), ("(a:N)", None), ("{} (a:N)", Some("{}")), ("", None)] {
        let out = lower(src);
        let row0 = &out.provenance.rows()[0];
        assert_eq!(row0.record_span.as_ref().map(|r| text(src, r)), want, "{src:?}");
        assert!(out.provenance.rows().iter().skip(1).all(|r| r.record_span.is_none()), "{src:?}");
    }
    // An empty record and no record give the same frame; only provenance tells them apart.
    assert_eq!(lower("{}\n(a:N)").frame, lower("(a:N)").frame);
}

fn mentions(src: &str, id: &str) -> Vec<String> {
    let out = lower(src);
    let row = out.frame.rows().iter().position(|r| r.id.as_deref() == Some(id)).unwrap_or_else(|| panic!("no row {id}"));
    out.provenance.rows()[row].mentions.iter().map(|r| text(src, r).to_string()).collect()
}

#[test]
fn mentions_list_every_appearance_of_an_identifier() {
    // A bare mention before the definition.
    let src = "(a)\n(a:N)";
    let out = lower(src);
    assert_eq!(out.frame.rows().len(), 2);
    let spans: Vec<_> = out.provenance.rows()[1].mentions.iter().map(|r| (r.start, r.end)).collect();
    assert_eq!(spans, [(0, 3), (4, 9)]);
    // A single definition has one mention.
    assert_eq!(mentions("(a:N)", "a"), ["(a:N)"]);
    // References as relationship endpoints, and a bare member.
    assert_eq!(mentions("(a:N)\n(b:N)\n(a)-->(b)\n[g | a, b]", "a"), ["(a:N)", "(a)", "a"]);
    // An implicit node lists each reference.
    assert_eq!(mentions("(a)-->(b)\n(b)-->(c)", "b"), ["(b)", "(b)"]);
    // A restating arrow is a mention of the relationship.
    assert_eq!(mentions("(a:N)\n(b:N)\n(a)-[r:R]->(b)\n(a)-[r]->(b)", "r").len(), 2);
    // A definition dropped with a diagnostic is not an appearance.
    let src = "(a:N)\n(a:M)";
    assert_eq!(mentions(src, "a"), ["(a:N)"]);
}

fn comments(src: &str) -> Vec<&str> {
    let out = lower(src);
    out.provenance.comment_spans().iter().map(|r| &src[r.clone()]).collect()
}

#[test]
fn every_comment_is_listed_and_slashes_in_strings_are_not() {
    let src = "// the people\n(ada:Person {\n  born: 1815, // in London\n  name: \"Ada // not a comment\"\n})\n";
    assert_eq!(comments(src), ["// the people", "// in London"]);
    assert_eq!(comments("({d: ```\n// no\n``` // yes\n})\n"), ["// yes"]);
    assert_eq!(comments("/** doc */\n(x)-->(y) /** trailing */\n"), ["/** doc */", "/** trailing */"]);
    assert!(comments("").is_empty());
}

#[test]
fn a_comment_span_excludes_the_line_ending() {
    assert_eq!(comments("(a) // c\r\n(b) //\r\n// last"), ["// c", "//", "// last"]);
}

#[test]
fn comments_are_listed_in_text_with_a_syntax_error() {
    assert_eq!(comments("(a) // one\n(b {k: } // two\n) // three\n"), ["// one", "// two", "// three"]);
}

#[test]
fn syntax_help_names_the_tag_rule_and_does_not_split_a_character() {
    // Multi-byte text on both sides puts the edges of the scanned stretch inside a character.
    for pad in 0..4 {
        let text = format!("(x {{s: \"{}{}\"}}) (a {{s: md `y`}}) // {}\n", "a".repeat(pad), "é€".repeat(80), "€é".repeat(80));
        let out = lower(&text);
        assert!(out.diagnostics.iter().any(|d| d.help.starts_with("A tag must touch its string")), "{:?}", out.diagnostics);
    }
}
