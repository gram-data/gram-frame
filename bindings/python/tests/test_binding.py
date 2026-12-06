import json
from pathlib import Path

import gram_value as gv
import pytest

import gram_frame

DOCUMENTS = Path(__file__).resolve().parents[3] / "conformance" / "differential" / "documents.jsonl"


def test_version_is_the_cargo_version():
    cargo = (Path(__file__).resolve().parents[1] / "Cargo.toml").read_text()
    version = next(line for line in cargo.splitlines() if line.startswith("version = ")).split('"')[1]
    assert gram_frame.__version__ == version


def test_a_document_lowers_to_rows_and_diagnostics():
    rows, diags = gram_frame.lower("(a:A {x: 1})-[:R]->(b)")
    assert [d[0] for d in diags] == ["unresolved-reference"]  # `b` is only referred to, never defined
    assert [r[:2] for r in rows] == [(None, []), (None, ["R"]), ("a", ["A"]), ("b", [])]
    assert isinstance(rows[2][2], gv.MapValue)


def test_a_diagnostic_carries_code_severity_byte_span_position_and_help():
    _, diags = gram_frame.lower('(a {k: "é"})\n[x | missing]')
    code, severity, start, end, line, column, help_ = diags[0]
    assert (code, severity) == ("unresolved-member", "error")
    assert (start, end) == (19, 26)  # byte offsets: `é` is two bytes, so one more than the character offsets
    assert (line, column) == (2, 6) and help_


def test_a_lone_surrogate_is_refused_not_replaced():
    with pytest.raises(UnicodeEncodeError):
        gram_frame.lower('(a {k: "\ud800"})')
    gram_frame.lower('(a {k: "😀"})')  # a character outside the Basic Multilingual Plane is fine


def test_the_differential_set_lowers_with_consistent_tables():
    """The binding returns a well-formed frame for every document of the shared set (ADR-009 2.3).

    The full comparison against the Rust reference is the same call on both sides of one library, so what the binding
    can get wrong is marshalling: wrong counts, wrong spans, a lost value. Those are checked here.
    """
    n = 0
    for line in DOCUMENTS.read_text(encoding="utf-8").splitlines():
        text = json.loads(line)
        rows, diags = gram_frame.lower(text)
        size = len(text.encode("utf-8"))
        assert rows and rows[0][0] is None  # row 0 is the frame row
        for _, _, props, members in rows:
            assert isinstance(props, gv.MapValue)
            assert all(0 <= m < len(rows) for m in members)
        for code, severity, start, end, line_no, column, help_ in diags:
            assert severity in ("error", "warning") and 0 <= start <= end <= size and help_
            assert line_no >= 1 and column >= 1
        n += 1
    assert n == 10_000
