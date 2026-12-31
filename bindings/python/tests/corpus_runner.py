"""Runs the conformance corpus (`conformance/`, ADR-005) against the Python binding, in the Python host (ADR-008 2.4).

A case directory holds `input.gram`, `frame.gram` and `diagnostics.gram`. As in the Rust runner, the expected files are
themselves read by the producer under test: a frame file is a document whose elements are the rows, with the pattern
`anon-0` appended so that members can refer to row 0; a diagnostics file lists `(id {code, severity, span})` elements.
"""
from pathlib import Path

import gram_value as gv

import gram_frame

ROOT = Path(__file__).resolve().parents[3]
CORPUS = ROOT / "conformance"
SKIPS = ROOT / "tests" / "skips.gram"


def read_rows(path, problems, frame_ref=False):
    src = path.read_text(encoding="utf-8")
    rows, diags = gram_frame.lower(src + "\n(anon-0)\n" if frame_ref else src)
    for d in diags:
        problems.append(f"{path}: {d[0]} at {d[2]}..{d[3]}")
    rows = list(rows)
    if frame_ref and rows:
        last = rows.pop()
        if last[0] == "anon-0":
            j = len(rows)
            rows = [(i, lb, p, [0 if m == j else m for m in ms]) for i, lb, p, ms in rows]
        else:
            problems.append(f"{path}: pattern named anon-0 is not allowed")
    return rows


def read_frame(path, problems):
    out = []
    for i, (rid, labels, props, members) in enumerate(read_rows(path, problems, frame_ref=True)):
        if rid == f"anon-{i}":
            rid = None
        elif rid and rid.startswith("anon-"):
            problems.append(f"{path}: row {i} is named {rid}, expected anon-{i}")
        out.append((rid, list(labels), props, list(members)))
    return out


def read_diags(path, problems):
    out = []
    for row in read_rows(path, problems)[1:]:
        props = dict(row[2].entries)
        span = props["span"]
        out.append((props["code"].value, props["severity"].value, span.lower.value, span.upper.value))
    return out


def skips():
    found = {}
    for row in read_rows(SKIPS, [])[1:]:
        props = dict(row[2].entries)
        found[props["case"].value] = props["reason"].value
    return found


def same_row(got, want):
    return got[0] == want[0] and got[1] == want[1] and got[3] == want[3] and gv.equals(got[2], want[2])


def _norm(v):
    """A property value of `provenance.gram` as plain Python: integers, strings, `(start, end)` and lists."""
    if isinstance(v, gv.RangeValue):
        return (v.lower.value, v.upper.value)
    if isinstance(v, gv.ArrayValue):
        return [_norm(x) for x in v.items]
    return v.value


def read_provenance(path, problems):
    """The expected nodes of a `provenance.gram` (ADR-005 2.6) as `(label, fields)` pairs, in file order."""
    return [(row[1][0], {k: _norm(v) for k, v in row[2].entries}) for row in read_rows(path, problems)[1:]]


_SEP = {":": "single", "::": "double"}


def _kept(fields):
    """Fields in the corpus form: an absent or empty field is omitted."""
    return {k: v for k, v in fields.items() if v is not None and v != []}


def _items(row, key, entry, items):
    for index, i in enumerate(items):
        yield "Item", _kept({"row": row, "key": key, "entry": entry, "index": index, "span": i.span, "node_kind": i.node_kind, "tag_span": i.tag_span})


def render_provenance(prov):
    """The binding's provenance in the corpus form of ADR-005 2.6: `(label, fields)` pairs in the same order."""
    out = []
    for handle, r in enumerate(prov.rows):
        a = r.arrow
        out.append((
            "Row",
            _kept({
                "row": handle,
                "span": r.span,
                "spelling": r.spelling,
                "id_span": r.id_span,
                "arrow_family": a and a.family,
                "arrow_direction": a and a.direction,
                "arrow_span": a and a.span,
                "brackets": a and a.brackets,
                "label_seps": [_SEP[s] for s in r.label_seps],
                "label_sep_spans": r.label_sep_spans,
                "label_spans": r.label_spans,
                "doc_comment": r.doc_comment,
                "record_span": r.record_span,
                "mentions": r.mentions,
            }),
        ))
    for p in prov.props:
        out.append((
            "Prop",
            _kept({
                "row": p.row, "key": p.key, "key_span": p.key_span, "sep": _SEP[p.sep], "sep_span": p.sep_span,
                "value_span": p.value_span, "value_node_kind": p.value_node_kind, "tag_span": p.tag_span,
            }),
        ))
        out.extend(_items(p.row, p.key, None, p.array_items))
        for e in p.map_entries:
            out.append((
                "Entry",
                _kept({
                    "row": p.row, "key": p.key, "entry": e.key, "key_span": e.key_span, "value_span": e.value_span,
                    "value_node_kind": e.value_node_kind, "tag_span": e.tag_span,
                }),
            ))
            out.extend(_items(p.row, p.key, e.key, e.array_items))
    if prov.string_spans:
        out.append(("Strings", {"spans": prov.string_spans}))
    if prov.comment_spans:
        out.append(("Comments", {"spans": prov.comment_spans}))
    return out


def run_case(case):
    """Return ("pass" | "fail" | "bad-case", [messages])."""
    problems = []
    text = (case / "input.gram").read_bytes().decode("utf-8")
    want_rows = read_frame(case / "frame.gram", problems)
    want_diags = read_diags(case / "diagnostics.gram", problems)
    if problems:
        return "bad-case", problems
    rows, diags = gram_frame.lower(text)
    got = [(i, list(lb), p, list(m)) for i, lb, p, m in rows]
    messages = []
    if len(got) != len(want_rows) or not all(same_row(g, w) for g, w in zip(got, want_rows)):
        messages.append(f"frame: got {len(got)} rows, expected {len(want_rows)}")
        for k, (g, w) in enumerate(zip(got, want_rows)):
            if not same_row(g, w):
                messages.append(f"  first difference at row {k}: got {g[:2]}{g[3]} expected {w[:2]}{w[3]}")
                break
    got_diags = [(c, s, a, b) for c, s, a, b, *_ in diags]
    if got_diags != want_diags:
        messages.append(f"diagnostics: got {got_diags}, expected {want_diags}")
    if not all(d[6] for d in diags):
        messages.append("a diagnostic has no help")
    messages.extend(check_provenance(case, text))
    return ("fail" if messages else "pass"), messages


def check_provenance(case, text):
    """Compare provenance with `provenance.gram` when the case has one (ADR-005 2.6, ADR-013 2.5)."""
    expected_file = case / "provenance.gram"
    if not expected_file.exists():
        return []
    unreadable = []
    want = read_provenance(expected_file, unreadable)
    if unreadable:
        return unreadable
    got = render_provenance(gram_frame.lower_with_provenance(text)[2])
    # `doc_comment` is returned by the binding but the corpus leaves it out until RFC-002 settles doc comments.
    for _, fields in got:
        fields.pop("doc_comment", None)
    if got == want:
        return []
    for k, (g, w) in enumerate(zip(got, want)):
        if g != w:
            return [f"provenance: first difference at node {k}: got {g}, expected {w}"]
    return [f"provenance: got {len(got)} nodes, expected {len(want)}"]


def cases():
    return sorted(p.parent for p in CORPUS.rglob("input.gram"))
