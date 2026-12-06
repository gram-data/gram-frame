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
    return ("fail" if messages else "pass"), messages


def cases():
    return sorted(p.parent for p in CORPUS.rglob("input.gram"))
