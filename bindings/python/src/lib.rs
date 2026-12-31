//! Python binding of `gram-frame` (ADR-008, ADR-011): no semantics here, only marshalling of `frame::lower`.
use gram_value::Value;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
use std::ops::Range;

fn conv<'py>(gv: &Bound<'py, PyModule>, v: &Value) -> PyResult<Bound<'py, PyAny>> {
    let py = gv.py();
    match v {
        Value::Integer(n) => gv.getattr("IntegerValue")?.call1((*n,)),
        Value::BigInteger(b) => {
            let n = py.import("builtins")?.getattr("int")?.call1((b.as_str(),))?;
            gv.getattr("BigIntegerValue")?.call1((n,))
        }
        Value::Decimal(d) => gv.getattr("DecimalValue")?.call1((d.get(),)),
        Value::BigDecimal(b) => gv.getattr("BigDecimalValue")?.call1((b.as_str(),)),
        Value::Boolean(b) => gv.getattr("BooleanValue")?.call1((*b,)),
        Value::String(s) => gv.getattr("StringValue")?.call1((s.as_str(),)),
        Value::Tagged(t) => gv.getattr("TaggedValue")?.call1((t.tag(), t.content())),
        Value::Range(r) => {
            let lo = r.lower().map(|x| conv(gv, x)).transpose()?;
            let hi = r.upper().map(|x| conv(gv, x)).transpose()?;
            gv.getattr("RangeValue")?.call1((lo, hi))
        }
        Value::Measurement(m) => gv.getattr("MeasurementValue")?.call1((conv(gv, m.magnitude())?, m.unit())),
        Value::Array(items) => {
            let xs = items.iter().map(|x| conv(gv, x)).collect::<PyResult<Vec<_>>>()?;
            gv.getattr("ArrayValue")?.call1((PyTuple::new(py, xs)?,))
        }
        Value::Map(m) => {
            let es = m
                .iter()
                .map(|(k, x)| PyTuple::new(py, [k.into_pyobject(py)?.into_any(), conv(gv, x)?]))
                .collect::<PyResult<Vec<_>>>()?;
            gv.getattr("MapValue")?.call1((PyTuple::new(py, es)?,))
        }
    }
}

type Obj<'py> = Bound<'py, PyAny>;

/// A record with named attributes (a `types.SimpleNamespace`), so a field is read by name, never by position.
fn record<'py>(py: Python<'py>, fields: Vec<(&str, Obj<'py>)>) -> PyResult<Obj<'py>> {
    let kwargs = PyDict::new(py);
    for (k, v) in fields {
        kwargs.set_item(k, v)?;
    }
    py.import("types")?.getattr("SimpleNamespace")?.call((), Some(&kwargs))
}

fn span<'py>(py: Python<'py>, r: &Range<usize>) -> PyResult<Obj<'py>> {
    Ok(PyTuple::new(py, [r.start, r.end])?.into_any())
}

fn opt_span<'py>(py: Python<'py>, r: &Option<Range<usize>>) -> PyResult<Obj<'py>> {
    match r {
        Some(r) => span(py, r),
        None => Ok(py.None().into_bound(py)),
    }
}

fn spans<'py>(py: Python<'py>, rs: &[Range<usize>]) -> PyResult<Obj<'py>> {
    Ok(PyList::new(py, rs.iter().map(|r| span(py, r)).collect::<PyResult<Vec<_>>>()?)?.into_any())
}

fn text<'py>(py: Python<'py>, s: &str) -> PyResult<Obj<'py>> {
    Ok(s.into_pyobject(py)?.into_any())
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

fn item<'py>(py: Python<'py>, i: &frame::ItemProvenance) -> PyResult<Obj<'py>> {
    record(py, vec![("span", span(py, &i.span)?), ("node_kind", text(py, &i.node_kind)?), ("tag_span", opt_span(py, &i.tag_span)?)])
}

fn items<'py>(py: Python<'py>, xs: &[frame::ItemProvenance]) -> PyResult<Obj<'py>> {
    Ok(PyList::new(py, xs.iter().map(|x| item(py, x)).collect::<PyResult<Vec<_>>>()?)?.into_any())
}

fn entry<'py>(py: Python<'py>, e: &frame::EntryProvenance) -> PyResult<Obj<'py>> {
    record(
        py,
        vec![
            ("key", text(py, &e.key)?),
            ("key_span", span(py, &e.key_span)?),
            ("value_span", span(py, &e.value_span)?),
            ("value_node_kind", text(py, &e.value_node_kind)?),
            ("tag_span", opt_span(py, &e.tag_span)?),
            ("array_items", items(py, &e.array_items)?),
        ],
    )
}

fn row_provenance<'py>(py: Python<'py>, r: &frame::RowProvenance) -> PyResult<Obj<'py>> {
    let arrow = match &r.arrow {
        Some(a) => record(
            py,
            vec![
                ("family", text(py, family_text(a.family))?),
                ("direction", text(py, direction_text(a.direction))?),
                ("span", span(py, &a.span)?),
                ("brackets", opt_span(py, &a.brackets)?),
            ],
        )?,
        None => py.None().into_bound(py),
    };
    let seps = PyList::new(py, r.label_seps.iter().map(|s| sep_text(*s)))?.into_any();
    record(
        py,
        vec![
            ("span", span(py, &r.span)?),
            ("spelling", text(py, r.spelling.as_str())?),
            ("id_span", opt_span(py, &r.id_span)?),
            ("arrow", arrow),
            ("label_seps", seps),
            ("label_sep_spans", spans(py, &r.label_sep_spans)?),
            ("label_spans", spans(py, &r.label_spans)?),
            ("doc_comment", opt_span(py, &r.doc_comment)?),
            ("record_span", opt_span(py, &r.record_span)?),
            ("mentions", spans(py, &r.mentions)?),
        ],
    )
}

fn prop_provenance<'py>(py: Python<'py>, p: &frame::PropProvenance) -> PyResult<Obj<'py>> {
    let entries = PyList::new(py, p.map_entries.iter().map(|e| entry(py, e)).collect::<PyResult<Vec<_>>>()?)?.into_any();
    record(
        py,
        vec![
            ("row", p.row.into_pyobject(py)?.into_any()),
            ("key", text(py, &p.key)?),
            ("key_span", span(py, &p.key_span)?),
            ("sep", text(py, sep_text(p.sep))?),
            ("sep_span", span(py, &p.sep_span)?),
            ("value_span", span(py, &p.value_span)?),
            ("value_node_kind", text(py, &p.value_node_kind)?),
            ("tag_span", opt_span(py, &p.tag_span)?),
            ("array_items", items(py, &p.array_items)?),
            ("map_entries", entries),
        ],
    )
}

fn rows_of<'py>(py: Python<'py>, gv: &Bound<'py, PyModule>, out: &frame::Lowering) -> PyResult<Bound<'py, PyList>> {
    let rows = PyList::empty(py);
    for r in out.frame.rows() {
        let es = r
            .props
            .iter()
            .map(|(k, x)| PyTuple::new(py, [k.into_pyobject(py)?.into_any(), conv(gv, x)?]))
            .collect::<PyResult<Vec<_>>>()?;
        let props = gv.getattr("MapValue")?.call1((PyTuple::new(py, es)?,))?;
        rows.append((r.id.clone(), r.labels.clone(), props, r.members.clone()))?;
    }
    Ok(rows)
}

fn severity_text(s: frame::Severity) -> &'static str {
    match s {
        frame::Severity::Error => "error",
        frame::Severity::Warning => "warning",
    }
}

/// Lower a document and return everything the library records (ADR-013): `(rows, diagnostics, provenance)`.
/// `rows` is what `lower` returns. A diagnostic is a record with `code`, `severity`, `start`, `end`, `line`,
/// `column`, `help`, `focus_span`, `related` and `dropped`. `provenance` has `rows` (one record per row, by
/// handle), `props`, `string_spans`
/// and `comment_spans`. Every span is a `(start, end)` tuple of UTF-8 byte offsets.
#[pyfunction]
fn lower_with_provenance<'py>(py: Python<'py>, text_in: &str) -> PyResult<(Bound<'py, PyList>, Bound<'py, PyList>, Obj<'py>)> {
    let gv = py.import("gram_value")?;
    let out = frame::lower(text_in);
    let rows = rows_of(py, &gv, &out)?;
    let diags = PyList::empty(py);
    for d in &out.diagnostics {
        let related = PyList::empty(py);
        for r in &d.related {
            related.append(record(
                py,
                vec![
                    ("label", text(py, &r.label)?),
                    ("span", span(py, &r.span)?),
                    ("line", r.line.into_pyobject(py)?.into_any()),
                    ("column", r.column.into_pyobject(py)?.into_any()),
                ],
            )?)?;
        }
        let dropped = match d.dropped {
            Some(s) => text(py, s.as_str())?,
            None => py.None().into_bound(py),
        };
        diags.append(record(
            py,
            vec![
                ("code", text(py, d.code.as_str())?),
                ("severity", text(py, severity_text(d.severity))?),
                ("start", d.span.start.into_pyobject(py)?.into_any()),
                ("end", d.span.end.into_pyobject(py)?.into_any()),
                ("line", d.line.into_pyobject(py)?.into_any()),
                ("column", d.column.into_pyobject(py)?.into_any()),
                ("help", text(py, &d.help)?),
                ("focus_span", opt_span(py, &d.focus_span)?),
                ("related", related.into_any()),
                ("dropped", dropped),
            ],
        )?)?;
    }
    let prov = &out.provenance;
    let prov_rows = PyList::new(py, prov.rows().iter().map(|r| row_provenance(py, r)).collect::<PyResult<Vec<_>>>()?)?;
    let prov_props = PyList::new(py, prov.props().iter().map(|p| prop_provenance(py, p)).collect::<PyResult<Vec<_>>>()?)?;
    let provenance = record(
        py,
        vec![("rows", prov_rows.into_any()), ("props", prov_props.into_any()), ("string_spans", spans(py, prov.string_spans())?), ("comment_spans", spans(py, prov.comment_spans())?)],
    )?;
    Ok((rows, diags, provenance))
}

/// Lower a document. Returns `(rows, diagnostics)`; a row is `(id, labels, props, members)` with `props` a
/// `gram_value.MapValue`; a diagnostic is `(code, severity, start, end, line, column, help)` (byte offsets).
#[pyfunction]
fn lower<'py>(py: Python<'py>, text: &str) -> PyResult<(Bound<'py, PyList>, Bound<'py, PyList>)> {
    let gv = py.import("gram_value")?;
    let out = frame::lower(text);
    let rows = PyList::empty(py);
    for r in out.frame.rows() {
        let es = r
            .props
            .iter()
            .map(|(k, x)| PyTuple::new(py, [k.into_pyobject(py)?.into_any(), conv(&gv, x)?]))
            .collect::<PyResult<Vec<_>>>()?;
        let props = gv.getattr("MapValue")?.call1((PyTuple::new(py, es)?,))?;
        rows.append((r.id.clone(), r.labels.clone(), props, r.members.clone()))?;
    }
    let diags = PyList::empty(py);
    for d in &out.diagnostics {
        let sev = match d.severity {
            frame::Severity::Error => "error",
            frame::Severity::Warning => "warning",
        };
        diags.append((d.code.as_str(), sev, d.span.start, d.span.end, d.line, d.column, d.help.clone()))?;
    }
    Ok((rows, diags))
}

#[pymodule]
fn gram_frame(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(lower, m)?)?;
    m.add_function(wrap_pyfunction!(lower_with_provenance, m)?)?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
