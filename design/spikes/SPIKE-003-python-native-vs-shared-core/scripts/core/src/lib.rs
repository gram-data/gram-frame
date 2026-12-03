//! SPIKE-003 shared-core binding: no semantics here, only marshalling of `gram_frame::lower`'s result.
use gram_value::Value;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyTuple};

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
                .map(|(k, x)| Ok(PyTuple::new(py, [k.into_pyobject(py)?.into_any(), conv(gv, x)?])?))
                .collect::<PyResult<Vec<_>>>()?;
            gv.getattr("MapValue")?.call1((PyTuple::new(py, es)?,))
        }
    }
}

/// Lower a document. Returns `(rows, diagnostics)`; a row is `(id, labels, props, members)` with `props` a
/// `gram_value.MapValue`; a diagnostic is `(code, severity, start, end, line, column, help)` (byte offsets).
#[pyfunction]
fn lower<'py>(py: Python<'py>, text: &str) -> PyResult<(Bound<'py, PyList>, Bound<'py, PyList>)> {
    let gv = py.import("gram_value")?;
    let out = gram_frame::lower(text);
    let rows = PyList::empty(py);
    for r in out.frame.rows() {
        let es = r
            .props
            .iter()
            .map(|(k, x)| Ok(PyTuple::new(py, [k.into_pyobject(py)?.into_any(), conv(&gv, x)?])?))
            .collect::<PyResult<Vec<_>>>()?;
        let props = gv.getattr("MapValue")?.call1((PyTuple::new(py, es)?,))?;
        rows.append((r.id.clone(), r.labels.clone(), props, r.members.clone()))?;
    }
    let diags = PyList::empty(py);
    for d in &out.diagnostics {
        let sev = match d.severity {
            gram_frame::Severity::Error => "error",
            gram_frame::Severity::Warning => "warning",
        };
        diags.append((d.code.as_str(), sev, d.span.start, d.span.end, d.line, d.column, d.help.clone()))?;
    }
    Ok((rows, diags))
}

/// Lowering alone, no Python objects built: `(row count, diagnostic count)`. For SPIKE-003 measure M5 only.
#[pyfunction]
fn lower_counts(text: &str) -> (usize, usize) {
    let out = gram_frame::lower(text);
    (out.frame.rows().len(), out.diagnostics.len())
}

#[pymodule]
fn gram_frame_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(lower, m)?)?;
    m.add_function(wrap_pyfunction!(lower_counts, m)?)?;
    Ok(())
}
