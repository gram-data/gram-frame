//! SPIKE-001: Run relate-gram's 71 invalid fixtures against a post-lowering policy over `gram-frame`.

use gram_frame::{
    classify, lower, ArrowFamily, Code, Direction, GraphClass, LabelSep, Lowering, PropProvenance,
    Row, RowProvenance, Spelling,
};
use gram_value::{Kind, Value};
use std::collections::BTreeMap;
use std::path::Path;

type Found = (String, usize, usize, usize);

fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let before = &src[..offset.min(src.len())];
    let line = 1 + before.bytes().filter(|&b| b == b'\n').count();
    // A leading byte order mark is not counted in a column (ADR-003 2.1); the offset still counts it.
    let bom = if src.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let line_start = before.rfind('\n').map_or(bom.min(before.len()), |i| i + 1);
    let col = before[line_start..].chars().count() + 1;
    (line, col)
}

fn at(src: &str, code: &str, offset: usize) -> Found {
    let (l, c) = line_col(src, offset);
    (code.to_string(), l, c, offset)
}

fn kind_key(v: &Value) -> String {
    match v {
        Value::Tagged(t) => format!("tag:{}", t.tag()),
        other => format!("{:?}", other.kind()),
    }
}

fn check_prop(src: &str, row: &Row, p: &PropProvenance, is_header: bool, out: &mut Vec<Found>) {
    if p.sep == LabelSep::Double {
        out.push(at(src, "construct.double-colon", p.sep_span.start));
    }
    if !is_header {
        if p.key.is_empty() {
            out.push(at(src, "key.empty", p.key_span.start));
        } else if p.key.starts_with('@') {
            out.push(at(src, "key.reserved", p.key_span.start));
        }
    }
    let Some(val) = row.props.get(&p.key) else { return };
    match p.value_node_kind.as_str() {
        "range" => out.push(at(src, "value.range", p.value_span.start)),
        "measurement" => out.push(at(src, "value.measurement", p.value_span.start)),
        "map" => out.push(at(src, "value.map", p.value_span.start)),
        "octal" => out.push(at(src, "value.octal", p.value_span.start)),
        "integer" | "hexadecimal" if val.kind() == Kind::BigInteger => {
            out.push(at(src, "value.integer-range", p.value_span.start));
        }
        "decimal" => {
            let digits = &src[p.value_span.clone()];
            let f: f64 = match val {
                Value::BigDecimal(b) => b.as_str().parse().unwrap_or(f64::INFINITY),
                _ => 1.0,
            };
            let nonzero = digits.chars().any(|c| ('1'..='9').contains(&c));
            if !f.is_finite() || (f == 0.0 && nonzero) {
                out.push(at(src, "value.decimal", p.value_span.start));
            }
        }
        "tagged_string" => {
            if let Value::Tagged(t) = val {
                if gram_value::tags::interpret_tag(t.tag(), t.content()).is_err() {
                    out.push(at(src, "value.tag-content", p.value_span.start));
                }
            }
        }
        "array" => {
            if let Value::Array(items) = val {
                let all_embeddings = !items.is_empty()
                    && items.iter().all(|v| matches!(v, Value::Tagged(t) if t.tag() == "embedding"));
                if all_embeddings {
                    out.push(at(src, "value.tag-content", p.value_span.start));
                    return;
                }
                if let Some(first) = items.first() {
                    let want = kind_key(first);
                    if items.iter().any(|v| kind_key(v) != want) {
                        // Top-level provenance has the array span; report at array start (note: SPIKE-007 had item span).
                        let bad = items.iter().position(|v| kind_key(v) != want).and_then(|i| p.array_items.get(i));
                        out.push(at(src, "value.array-mixed", bad.map_or(p.value_span.start, |it| it.span.start)));
                    }
                }
            }
        }
        _ => {}
    }
}

fn check_labels(src: &str, prov: &RowProvenance, out: &mut Vec<Found>) {
    for (sep, span) in prov.label_seps.iter().zip(&prov.label_sep_spans) {
        if *sep == LabelSep::Double {
            out.push(at(src, "construct.double-colon", span.start));
        }
    }
}

fn policy(src: &str, low: &Lowering) -> Vec<Found> {
    let mut out = Vec::new();
    // Syntax errors stop everything else, as in relate-gram.
    for d in &low.diagnostics {
        match d.code {
            Code::SyntaxError => out.push(at(src, "parse.error", d.span.start)),
            Code::MissingToken => out.push(at(src, "parse.missing", d.span.start)),
            _ => {}
        }
    }
    if !out.is_empty() {
        out.sort();
        return out;
    }

    for d in &low.diagnostics {
        match d.code {
            Code::DuplicateKey => out.push(at(src, "key.duplicate", d.span.start)),
            Code::DuplicateDefinition => out.push(at(src, "id.duplicate-definition", d.focus_span.as_ref().unwrap_or(&d.span).start)),
            Code::EndpointConflict => out.push(at(src, "id.endpoints-differ", d.focus_span.as_ref().unwrap_or(&d.span).start)),
            Code::ContainmentCycle => out.push(at(src, "id.kind-conflict", d.focus_span.as_ref().unwrap_or(&d.span).start)),
            _ => {}
        }
    }

    let classes = classify(&low.frame);
    for (i, row) in low.frame.rows().iter().enumerate() {
        let h = i as u32;
        let prov = low.provenance.row(h).expect("aligned provenance");

        if i == 0 {
            for p in low.provenance.props_of(0) {
                check_prop(src, row, p, true, &mut out);
                if p.key == "kind" {
                    if let Some(Value::String(s)) = row.props.get("kind") {
                        if s.as_str() != "property-graph" {
                            out.push(at(src, "file.kind", p.value_span.start));
                        }
                    }
                }
            }
            continue;
        }

        match prov.spelling {
            Spelling::Bracket => {
                out.push(at(src, "construct.subject-pattern", prov.span.start));
                continue;
            }
            Spelling::AnnotationShorthand => {
                out.push(at(src, "construct.annotation", prov.span.start));
                continue;
            }
            Spelling::Path => {
                // Individual hops are checked on their own Spelling::Arrow rows.
                continue;
            }
            Spelling::Arrow => {
                if let Some(arrow) = &prov.arrow {
                    if arrow.family != ArrowFamily::Single {
                        out.push(at(src, "rel.arrow-family", arrow.span.start));
                    }
                    match arrow.direction {
                        Direction::Undirected => out.push(at(src, "rel.undirected", arrow.span.start)),
                        Direction::Both => out.push(at(src, "rel.bidirectional", arrow.span.start)),
                        _ => {}
                    }
                    let plain = arrow.family == ArrowFamily::Single
                        && matches!(arrow.direction, Direction::Forward | Direction::Backward);
                    if row.id.is_some() && row.labels.is_empty() && row.props.is_empty() {
                        let off = prov.id_span.as_ref().map_or(arrow.span.start, |s| s.start);
                        out.push(at(src, "id.rel-never-defined", off));
                    } else {
                        match row.labels.len() {
                            0 if plain => out.push(at(src, "rel.no-type", arrow.span.start)),
                            0 | 1 => {}
                            _ => out.push(at(src, "rel.many-labels", arrow.span.start)),
                        }
                    }
                }
                // Check if an arrow endpoint is a composite pattern (not a Node).
                for &m in &row.members {
                    if classes[m as usize] != GraphClass::Node {
                        out.push(at(src, "id.kind-conflict", prov.span.start));
                    }
                }
            }
            Spelling::Node | Spelling::BareReference | Spelling::Frame => {}
        }

        check_labels(src, prov, &mut out);
        for p in low.provenance.props_of(h) {
            check_prop(src, row, p, false, &mut out);
        }
    }

    out.sort();
    out
}

fn expected(case_dir: &Path) -> Option<Vec<Found>> {
    let text = std::fs::read_to_string(case_dir.join("case.gram")).unwrap();
    let low = lower(&text);
    let mut v = Vec::new();
    for r in low.frame.rows().iter().filter(|r| r.labels.iter().any(|l| l == "Error")) {
        let Some(Value::String(code)) = r.props.get("code") else { return None };
        let Some(Value::Integer(line)) = r.props.get("line") else { return None };
        let Some(Value::Integer(col)) = r.props.get("column") else { return None };
        let Some(Value::Integer(off)) = r.props.get("offset") else { return None };
        v.push((code.clone(), *line as usize, *col as usize, *off as usize));
    }
    v.sort();
    Some(v)
}

#[test]
fn spike_relate_gram_invalid_fixtures() {
    let dir = Path::new("/Users/abk/Developer/relatedb/relate-gram/conformance/reject");
    let mut dirs: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut exact = 0usize;
    let mut code_only = 0usize;
    let mut skipped_non_file = 0usize;
    let mut misses: Vec<String> = Vec::new();
    let mut by_code: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new(); // (exact, code_match, total)

    for p in &dirs {
        let Some(want) = expected(p) else {
            skipped_non_file += 1;
            continue;
        };
        let input_path = if p.join("input.txt").exists() {
            p.join("input.txt")
        } else if p.join("input.bin").exists() {
            p.join("input.bin")
        } else {
            skipped_non_file += 1;
            continue;
        };
        let bytes = std::fs::read(&input_path).unwrap();
        let Ok(text) = String::from_utf8(bytes) else {
            skipped_non_file += 1;
            continue;
        };
        let low = lower(&text);
        let got = policy(&text, &low);
        let want_codes: Vec<&str> = want.iter().map(|w| w.0.as_str()).collect();
        let got_codes: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        let is_exact = got == want;
        let is_code_match = got_codes == want_codes;

        for w in &want {
            let e = by_code.entry(w.0.clone()).or_default();
            e.2 += 1;
            if is_exact {
                e.0 += 1;
            }
            if is_code_match {
                e.1 += 1;
            }
        }
        if is_exact {
            exact += 1;
        } else if is_code_match {
            code_only += 1;
            misses.push(format!(
                "SPAN-DIFF {}\n    want {:?}\n    got  {:?}",
                p.file_name().unwrap().to_string_lossy(),
                want,
                got
            ));
        } else {
            misses.push(format!(
                "CODE-DIFF {}\n    want {:?}\n    got  {:?}",
                p.file_name().unwrap().to_string_lossy(),
                want,
                got
            ));
        }
    }

    println!(
        "\n=== SPIKE-001 results: exact={exact}, code_only_span_diff={code_only}, skipped_non_file={skipped_non_file}, total={} ===",
        dirs.len()
    );
    for (c, (ex, cm, n)) in &by_code {
        println!("  {c:<28} exact={ex}/{n}  code_match={cm}/{n}");
    }
    for m in &misses {
        println!("{m}");
    }
}
