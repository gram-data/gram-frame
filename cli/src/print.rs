//! Rendering a frame: the corpus notation, a text table, and JSON (ADR-006 2.3).

use gram_frame::{graph, ArrowFamily, Direction, Frame, LabelSep, Lowering, Row};
use gram_value::{Context, Value};
use serde_json::{json, Value as Json};

/// The record of a row in gram text, or why it has none.
pub fn record_text(row: &Row) -> Result<String, String> {
    Value::Map(row.props.clone())
        .to_text_in(Context::Record)
        .map_err(|e| format!("a property has no gram text: {e:?}"))
}

fn is_symbol(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '@'))
}

/// A name as a plain symbol when it can be, else in backticks.
fn name(s: &str) -> String {
    if is_symbol(s) {
        return s.to_string();
    }
    let mut out = String::from("`");
    for c in s.chars() {
        match c {
            '`' => out.push_str("\\`"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c => out.push(c),
        }
    }
    out.push('`');
    out
}

/// The identifier a row has in the corpus notation.
fn row_name(frame: &Frame, handle: usize) -> String {
    match frame.rows()[handle].id.as_deref() {
        Some(id) => name(id),
        None => format!("anon-{handle}"),
    }
}

/// The frame in the expected-frame notation of the conformance corpus (ADR-005 2.2).
pub fn gram(frame: &Frame) -> Result<String, String> {
    if let Some(id) = frame.rows().iter().filter_map(|r| r.id.as_deref()).find(|id| id.starts_with("anon-")) {
        return Err(format!("the identifier {id:?} begins with anon-, which the corpus notation reserves"));
    }
    let mut out = String::new();
    for (i, row) in frame.rows().iter().enumerate() {
        let props = if row.props.is_empty() { String::new() } else { record_text(row)? };
        if i == 0 {
            if !props.is_empty() {
                out.push_str(&props);
                out.push('\n');
            }
            continue;
        }
        let labels: String = row.labels.iter().map(|l| format!(":{}", name(l))).collect();
        let props = if props.is_empty() { props } else { format!(" {props}") };
        let head = format!("{}{labels}{props}", row_name(frame, i));
        if row.members.is_empty() {
            out.push_str(&format!("({head})\n"));
        } else {
            let members: Vec<_> = row.members.iter().map(|&m| row_name(frame, m as usize)).collect();
            out.push_str(&format!("[{head} | {}]\n", members.join(", ")));
        }
    }
    Ok(out)
}

fn family(f: ArrowFamily) -> &'static str {
    match f {
        ArrowFamily::Single => "single",
        ArrowFamily::Double => "double",
        ArrowFamily::Squiggle => "squiggle",
    }
}

fn direction(d: Direction) -> &'static str {
    match d {
        Direction::Forward => "forward",
        Direction::Backward => "backward",
        Direction::Both => "both",
        Direction::Undirected => "undirected",
    }
}

fn separator(s: LabelSep) -> &'static str {
    match s {
        LabelSep::Single => ":",
        LabelSep::Double => "::",
    }
}

/// An aligned table of the rows, with derived graph class and provenance columns when asked.
pub fn text(low: &Lowering, with_graph: bool, provenance: bool) -> Result<String, String> {
    let classes = with_graph.then(|| graph::classify(&low.frame));
    let mut head = vec!["row"];
    if with_graph {
        head.push("class");
    }
    head.extend(["id", "labels", "props", "members"]);
    if provenance {
        head.extend(["span", "spelling", "arrow", "brackets", "separators"]);
    }
    let mut table: Vec<Vec<String>> = vec![head.into_iter().map(String::from).collect()];
    for (i, row) in low.frame.rows().iter().enumerate() {
        let mut cells = vec![i.to_string()];
        if let Some(classes) = &classes {
            cells.push(classes[i].as_str().to_string());
        }
        cells.extend([
            row.id.as_deref().map(name).unwrap_or_else(|| "-".into()),
            row.labels.iter().map(|l| format!(":{}", name(l))).collect(),
            if row.props.is_empty() { String::new() } else { record_text(row)? },
            row.members.iter().map(u32::to_string).collect::<Vec<_>>().join(","),
        ]);
        if provenance {
            let p = low.provenance.row(i as u32);
            cells.push(p.map(|p| format!("{}..{}", p.span.start, p.span.end)).unwrap_or_default());
            cells.push(p.map(|p| p.spelling.as_str().to_string()).unwrap_or_default());
            cells.push(
                p.and_then(|p| p.arrow.as_ref()).map(|a| format!("{}/{}", family(a.family), direction(a.direction))).unwrap_or_default(),
            );
            cells.push(
                p.and_then(|p| p.arrow.as_ref())
                    .and_then(|a| a.brackets.as_ref())
                    .map(|b| format!("{}..{}", b.start, b.end))
                    .unwrap_or_default(),
            );
            cells.push(p.map(|p| p.label_seps.iter().map(|s| separator(*s)).collect::<Vec<_>>().join(",")).unwrap_or_default());
        }
        table.push(cells);
    }
    let widths: Vec<usize> = (0..table[0].len()).map(|c| table.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
    let mut out = String::new();
    for r in &table {
        let line: Vec<String> = r.iter().zip(&widths).map(|(c, w)| format!("{c:<w$}")).collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    Ok(out)
}

/// The rows as JSON values, with derived graph class and provenance fields when asked.
pub fn json_rows(low: &Lowering, with_graph: bool, provenance: bool) -> Result<Vec<Json>, String> {
    let classes = with_graph.then(|| graph::classify(&low.frame));
    let mut rows = Vec::new();
    for (i, row) in low.frame.rows().iter().enumerate() {
        let mut r = json!({
            "row": i,
            "id": row.id,
            "labels": row.labels,
            "props": record_text(row)?,
            "members": row.members,
        });
        if let Some(classes) = &classes {
            r["class"] = json!(classes[i].as_str());
        }
        if provenance {
            if let Some(p) = low.provenance.row(i as u32) {
                r["span"] = json!([p.span.start, p.span.end]);
                r["spelling"] = json!(p.spelling.as_str());
                if let Some(a) = &p.arrow {
                    r["arrow"] = json!({
                        "family": family(a.family),
                        "direction": direction(a.direction),
                        "span": [a.span.start, a.span.end],
                        "brackets": a.brackets.as_ref().map(|b| [b.start, b.end]),
                    });
                }
                if let Some(rs) = &p.record_span {
                    r["record_span"] = json!([rs.start, rs.end]);
                }
                if !p.mentions.is_empty() {
                    r["mentions"] = json!(p.mentions.iter().map(|m| [m.start, m.end]).collect::<Vec<_>>());
                }
                r["label_separators"] = json!(p.label_seps.iter().map(|s| separator(*s)).collect::<Vec<_>>());
                let props: Vec<Json> = low
                    .provenance
                    .props_of(i as u32)
                    .iter()
                    .map(|q| {
                        let mut v = json!({
                            "key": q.key,
                            "key_span": [q.key_span.start, q.key_span.end],
                            "value_span": [q.value_span.start, q.value_span.end],
                            "value_node_kind": q.value_node_kind,
                        });
                        if let Some(t) = &q.tag_span {
                            v["tag_span"] = json!([t.start, t.end]);
                        }
                        if !q.array_items.is_empty() {
                            v["array_items"] = json!(q
                                .array_items
                                .iter()
                                .map(item_json)
                                .collect::<Vec<_>>());
                        }
                        if !q.map_entries.is_empty() {
                            v["map_entries"] = json!(q
                                .map_entries
                                .iter()
                                .map(|e| {
                                    let mut m = json!({
                                        "key": e.key,
                                        "key_span": [e.key_span.start, e.key_span.end],
                                        "value_span": [e.value_span.start, e.value_span.end],
                                        "value_node_kind": e.value_node_kind,
                                    });
                                    if let Some(t) = &e.tag_span {
                                        m["tag_span"] = json!([t.start, t.end]);
                                    }
                                    if !e.array_items.is_empty() {
                                        m["array_items"] = json!(e
                                            .array_items
                                            .iter()
                                            .map(item_json)
                                            .collect::<Vec<_>>());
                                    }
                                    m
                                })
                                .collect::<Vec<_>>());
                        }
                        v
                    })
                    .collect();
                if !props.is_empty() {
                    r["props_provenance"] = json!(props);
                }
            }
        }
        rows.push(r);
    }
    Ok(rows)
}

/// An array element's provenance as JSON: its span and node kind, and its tag span when it is a tagged string.
fn item_json(it: &gram_frame::ItemProvenance) -> serde_json::Value {
    let mut v = json!({"span": [it.span.start, it.span.end], "node_kind": it.node_kind});
    if let Some(t) = &it.tag_span {
        v["tag_span"] = json!([t.start, t.end]);
    }
    v
}
