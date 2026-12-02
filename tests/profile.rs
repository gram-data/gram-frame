//! Tests for ADR-007: Profile trait, ProfileContext, and the built-in `property-graph` profile.

use gram_frame::{lower, profile, Profile, ProfileContext, ProfileDiagnostic, PropertyGraph, Severity};

fn pg(src: &str) -> Vec<(String, String)> {
    let low = lower(src);
    let ctx = ProfileContext::new(src, &low);
    PropertyGraph
        .check(&ctx)
        .into_iter()
        .map(|d| {
            assert!(!d.help.is_empty(), "profile diagnostic {} has empty help", d.code);
            assert!(d.code.contains('.'), "profile diagnostic {} must be dot-namespaced", d.code);
            (d.code, src[d.span].to_string())
        })
        .collect()
}

#[test]
fn builtin_lookup_resolves_property_graph() {
    assert!(profile::builtin("property-graph").is_some());
    assert!(profile::builtin("unknown").is_none());
}

#[test]
fn property_graph_accepts_valid_nodes_and_directed_arrows() {
    let src = "(a:Person {name: \"Ada\"})\n(b:Person)\n(a)-[:KNOWS]->(b)\n(b)<-[:FOLLOWS]-(a)";
    assert_eq!(pg(src), Vec::<(String, String)>::new());
}

#[test]
fn property_graph_rejects_annotations_paths_and_subgraphs() {
    assert_eq!(pg("@k(1) (a:N)"), [("pg.unsupported-class".into(), "@k(1) (a:N)".into())]);
    // Multi-hop path reports on the Path row only, leaving its Relationship rows valid.
    assert_eq!(
        pg("(a:A)-[:R]->(b:B)-[:S]->(c:C)"),
        [("pg.unsupported-class".into(), "(a:A)-[:R]->(b:B)-[:S]->(c:C)".into())]
    );
    // Arrow whose endpoint is a composite pattern classifies as SubGraph.
    let src = "(x:N) (y:N) [p | x, y]\n(z:N)-[:R]->(p)";
    assert_eq!(
        pg(src),
        [
            ("pg.bracket-relationship".into(), "[p | x, y]".into()),
            ("pg.unsupported-class".into(), "(z:N)-[:R]->(p)".into()),
        ]
    );
}

#[test]
fn property_graph_rejects_arrow_family_and_direction_at_arrow_span() {
    assert_eq!(pg("(a:A)=[:R]=>(b:B)"), [("pg.arrow-family".into(), "=[:R]=>".into())]);
    assert_eq!(pg("(a:A)~[:R]~>(b:B)"), [("pg.arrow-family".into(), "~[:R]~>".into())]);
    assert_eq!(pg("(a:A)-[:R]-(b:B)"), [("pg.arrow-direction".into(), "-[:R]-".into())]);
    assert_eq!(pg("(a:A)<-[:R]->(b:B)"), [("pg.arrow-direction".into(), "<-[:R]->".into())]);
}

#[test]
fn property_graph_rejects_unresolved_references() {
    assert_eq!(
        pg("(a:A)-[:R]->(b)"),
        [("pg.unresolved-reference".into(), "(b)".into())]
    );
}

#[test]
fn custom_profile_uses_context_helpers() {
    struct NoDoubleColon;
    impl Profile for NoDoubleColon {
        fn name(&self) -> &'static str {
            "no-double-colon"
        }
        fn check(&self, ctx: &ProfileContext<'_>) -> Vec<ProfileDiagnostic> {
            let mut out = Vec::new();
            for p in ctx.provenance().props() {
                if p.sep == gram_frame::LabelSep::Double {
                    out.push(ctx.diagnostic(
                        "custom.double-colon",
                        Severity::Error,
                        p.sep_span.clone(),
                        format!("property {:?} uses `::`", p.key),
                        "Replace `::` with `:`.",
                    ));
                }
            }
            out
        }
    }

    let src = "(a:N)\n(b {x::1})";
    let low = lower(src);
    let ctx = ProfileContext::new(src, &low);
    let diags = NoDoubleColon.check(&ctx);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "custom.double-colon");
    assert_eq!((diags[0].line, diags[0].column), (2, 6));
    assert_eq!(ctx.text(&diags[0].span), "::");
}

#[test]
fn a_profile_can_attach_related_locations() {
    struct FirstLabel;
    impl Profile for FirstLabel {
        fn name(&self) -> &'static str {
            "first-label"
        }
        fn check(&self, ctx: &ProfileContext<'_>) -> Vec<ProfileDiagnostic> {
            let spans: Vec<_> = ctx.provenance().rows().iter().filter(|r| !r.label_spans.is_empty()).map(|r| r.label_spans[0].clone()).collect();
            let Some((first, rest)) = spans.split_first() else { return Vec::new() };
            rest.iter()
                .map(|s| {
                    let mut d = ctx.diagnostic("custom.label-again", Severity::Warning, s.clone(), "a label appears again", "Drop the repeat.");
                    d.related.push(ctx.related("first label here", first.clone()));
                    d
                })
                .collect()
        }
    }
    let src = "(a:N)\n(b:M)";
    let low = lower(src);
    let diags = FirstLabel.check(&ProfileContext::new(src, &low));
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].related.len(), 1);
    assert_eq!(diags[0].related[0].label, "first label here");
    assert_eq!((diags[0].related[0].line, diags[0].related[0].column), (1, 4));
    assert_eq!(ctx_text(src, &diags[0].related[0].span), "N");
}

fn ctx_text<'a>(src: &'a str, span: &std::ops::Range<usize>) -> &'a str {
    &src[span.clone()]
}

#[test]
fn the_property_graph_profile_attaches_no_related_locations() {
    let src = "(a:A)-[:R]->(b)\n[r:R | a, b]\n@k(1) (a)";
    let low = lower(src);
    let diags = gram_frame::PropertyGraph.check(&ProfileContext::new(src, &low));
    assert!(!diags.is_empty());
    assert!(diags.iter().all(|d| d.related.is_empty()));
}
