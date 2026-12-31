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


# ADR-013: lower_with_provenance


def test_with_provenance_returns_the_same_rows_as_lower():
    text = '(a:A {x: [1, "é"]})-[:R]->(b)'
    rows, _ = gram_frame.lower(text)
    rows2, _, prov = gram_frame.lower_with_provenance(text)
    assert [r[:2] + (r[3],) for r in rows2] == [r[:2] + (r[3],) for r in rows]
    assert len(prov.rows) == len(rows)  # one record per row, by handle


def test_a_row_record_has_byte_spans_spelling_and_arrow():
    text = '(a:A {k: "é"})-[:R]->(b)'
    rows, _, prov = gram_frame.lower_with_provenance(text)
    rel = next(i for i, r in enumerate(rows) if r[1] == ["R"])
    r = prov.rows[rel]
    assert r.spelling == "arrow"
    assert (r.arrow.family, r.arrow.direction) == ("single", "forward")
    start, end = r.arrow.span
    assert text.encode()[start:end] == b"-[:R]->"  # byte offsets: `é` is two bytes
    assert r.arrow.brackets is not None
    node = next(i for i, x in enumerate(rows) if x[0] == "a")
    assert text.encode()[slice(*prov.rows[node].id_span)] == b"a"
    assert prov.rows[node].label_seps == [":"]
    assert prov.rows[0].spelling == "frame"


def test_property_records_have_key_and_value_spans_and_items():
    text = '(a {k: [1, "x"], m: {z: 2}})'
    _, _, prov = gram_frame.lower_with_provenance(text)
    by_key = {p.key: p for p in prov.props}
    k, m = by_key["k"], by_key["m"]
    assert text[slice(*k.key_span)] == "k" and text[slice(*k.value_span)] == '[1, "x"]'
    assert k.value_node_kind == "array" and k.sep == ":"
    assert [i.node_kind for i in k.array_items] == ["integer", "string_literal"]
    assert [e.key for e in m.map_entries] == ["z"]
    assert text[slice(*m.map_entries[0].value_span)] == "2"


def test_comment_spans_list_every_comment_without_its_line_ending():
    text = '/** d */\r\n(a {s: "// no"}) // yes\r\n'
    prov = gram_frame.lower_with_provenance(text)[2]
    assert [text.encode()[slice(*s)] for s in prov.comment_spans] == [b"/** d */", b"// yes"]


def test_string_spans_cover_multi_line_strings():
    text = '(a {s: ```\nx\ny\n```})'
    _, _, prov = gram_frame.lower_with_provenance(text)
    assert prov.string_spans and text.encode()[slice(*prov.string_spans[0])].startswith(b"```")


def test_a_diagnostic_carries_focus_span_related_and_dropped():
    text = "(a {x: 1})\n(a {x: 2})"
    _, diags, _ = gram_frame.lower_with_provenance(text)
    d = next(d for d in diags if d.code == "duplicate-definition")
    assert d.severity == "error" and d.help and d.line == 2
    assert text[slice(*d.focus_span)] == "a"
    assert d.dropped == "node"
    assert [(r.label, text[slice(*r.span)]) for r in d.related][0][1].startswith("(a")
    assert d.related[0].line == 1 and d.related[0].column == 1
    plain = next(x for x in gram_frame.lower_with_provenance("[x | missing]")[1])
    assert plain.focus_span is None and plain.related == [] and plain.dropped is None


def test_provenance_is_returned_for_a_document_with_errors():
    rows, diags, prov = gram_frame.lower_with_provenance("(a)\n(a {broken")
    assert diags and len(prov.rows) == len(rows)


def test_with_provenance_refuses_a_lone_surrogate_too():
    with pytest.raises(UnicodeEncodeError):
        gram_frame.lower_with_provenance('(a {k: "\ud800"})')


def _is_boundary(data, i):
    return i == len(data) or (data[i] & 0xC0) != 0x80  # not a UTF-8 continuation byte


def test_the_differential_set_has_well_formed_provenance():
    """ADR-013 2.5: one record per row, and every span lies inside the text on character boundaries."""

    def check(data, s):
        if s is None:
            return
        start, end = s
        assert 0 <= start <= end <= len(data) and _is_boundary(data, start) and _is_boundary(data, end)

    n = 0
    for line in DOCUMENTS.read_text(encoding="utf-8").splitlines():
        text = json.loads(line)
        data = text.encode("utf-8")
        rows, diags, prov = gram_frame.lower_with_provenance(text)
        assert len(prov.rows) == len(rows)
        for r in prov.rows:
            for s in [r.span, r.id_span, r.doc_comment, r.record_span, *r.label_sep_spans, *r.label_spans, *r.mentions]:
                check(data, s)
            if r.arrow:
                check(data, r.arrow.span)
                check(data, r.arrow.brackets)
        for p in prov.props:
            assert 0 <= p.row < len(rows)
            for s in [p.key_span, p.sep_span, p.value_span, p.tag_span]:
                check(data, s)
            for i in p.array_items:
                check(data, i.span)
                check(data, i.tag_span)
            for e in p.map_entries:
                for s in [e.key_span, e.value_span, e.tag_span, *[i.span for i in e.array_items]]:
                    check(data, s)
        for s in [*prov.string_spans, *prov.comment_spans]:
            check(data, s)
        for d in diags:
            check(data, d.focus_span)
            for rel in d.related:
                check(data, rel.span)
        assert [(d.code, d.severity, d.start, d.end) for d in diags] == [(c, sv, a, b) for c, sv, a, b, *_ in gram_frame.lower(text)[1]]
        n += 1
    assert n == 10_000


def test_every_rust_provenance_field_is_marshalled():
    """Each record carries exactly the fields of `bindings/provenance-fields.json` (ADR-013 4).

    The Rust side of the manifest is checked by `src/provenance.rs`, so a field added to a Rust type fails there
    until the manifest lists it, and fails here until this binding returns it.
    """
    manifest = json.loads((Path(__file__).resolve().parents[2] / "provenance-fields.json").read_text())
    expected = {
        name: {b for binding in fields.values() for b in (binding or [])}
        for name, fields in manifest.items()
        if not name.startswith("_")
    }
    text = '(a {x: 1, k: [1, "y"], m: {z: [2]}})-[:R]->(b)\n(a {x: 2})'
    _, diags, prov = gram_frame.lower_with_provenance(text)
    props = prov.props
    assert any(p.array_items for p in props) and any(p.map_entries for p in props)
    entries = [e for p in props for e in p.map_entries]
    items = [i for p in props for i in p.array_items] + [i for e in entries for i in e.array_items]
    arrows = [r.arrow for r in prov.rows if r.arrow is not None]
    dup = next(d for d in diags if d.code == "duplicate-definition")
    seen = {
        "Provenance": [prov],
        "RowProvenance": prov.rows,
        "Arrow": arrows,
        "ItemProvenance": items,
        "EntryProvenance": entries,
        "PropProvenance": props,
        "Diagnostic": diags,
        "RelatedSpan": dup.related,
    }
    assert set(seen) == set(expected)
    for name, records in seen.items():
        assert records, f"the sample document has no {name}"
        for record in records:
            assert set(vars(record)) == expected[name], name
