"""Corpus runner for SPIKE-003 (frame and diagnostics layers; ADR-005 2.2-2.4).

usage: runner.py {core|native} [corpus-dir]

A producer is a function ``lower(text) -> (rows, diags)`` where a row is ``(id, labels, props, members)`` with
``props`` a ``gram_value.MapValue`` and a diagnostic is ``(code, severity, start, end, line, col, help)`` with
byte offsets. As in the Rust runner, the expected files are themselves read with the producer under test.
"""
import sys, time
from pathlib import Path
import gram_value as gv


def load(kind):
    if kind == "core":
        import gram_frame_py
        return gram_frame_py.lower
    sys.path.insert(0, str(Path(__file__).parent / "native"))
    import gramframe
    return gramframe.lower


def read_rows(lower, path, problems, frame_ref=False):
    src = path.read_text(encoding="utf-8")
    rows, diags = lower(src + "\n(anon-0)\n" if frame_ref else src)
    for d in diags:
        problems.append(f"{path}: {d[0]} at {d[2]}..{d[3]}")
    rows = list(rows)
    if frame_ref and rows:
        last = rows.pop()
        if last[0] == "anon-0":
            j = len(rows)
            rows = [(i, l, p, [0 if m == j else m for m in ms]) for i, l, p, ms in rows]
        else:
            problems.append(f"{path}: pattern named anon-0 is not allowed")
    return rows


def read_frame(lower, path, problems):
    rows = read_rows(lower, path, problems, frame_ref=True)
    out = []
    for i, (rid, l, p, ms) in enumerate(rows):
        if rid == f"anon-{i}":
            rid = None
        elif rid and rid.startswith("anon-"):
            problems.append(f"{path}: row {i} is named {rid}, expected anon-{i}")
        out.append((rid, list(l), p, list(ms)))
    return out


def read_diags(lower, path, problems):
    out = []
    for r in read_rows(lower, path, problems)[1:]:
        props = {k: v for k, v in r[2].entries}
        rng = props.get("span")
        out.append((props["code"].value, props["severity"].value, rng.lower.value, rng.upper.value))
    return out


def run_case(lower, d):
    problems = []
    inp = (d / "input.gram").read_bytes().decode("utf-8")
    exp_rows = read_frame(lower, d / "frame.gram", problems)
    exp_diags = read_diags(lower, d / "diagnostics.gram", problems)
    if problems:
        return "bad-case", problems
    rows, diags = lower(inp)
    got = [(i, list(l), p, list(m)) for i, l, p, m in rows]
    frame_ok = len(got) == len(exp_rows) and all(
        g[0] == e[0] and g[1] == e[1] and g[3] == e[3] and gv.equals(g[2], e[2]) for g, e in zip(got, exp_rows)
    )
    gd = [(c, s, a, b) for c, s, a, b, *_ in diags]
    diag_ok = gd == exp_diags
    help_ok = all(x[6] for x in diags)
    msg = []
    if not frame_ok:
        msg.append(f"frame: got {len(got)} rows, expected {len(exp_rows)}")
        for k, (g, e) in enumerate(zip(got, exp_rows)):
            if not (g[0] == e[0] and g[1] == e[1] and g[3] == e[3] and gv.equals(g[2], e[2])):
                msg.append(f"  first difference at row {k}: got {g[:2]}{g[3]} expected {e[:2]}{e[3]}")
                break
    if not diag_ok:
        msg.append(f"diagnostics: got {gd}, expected {exp_diags}")
    if not help_ok:
        msg.append("diagnostic with empty help")
    return ("pass" if frame_ok and diag_ok and help_ok else ("diag-fail" if frame_ok else "frame-fail")), msg


def main():
    kind = sys.argv[1]
    corpus = Path(sys.argv[2] if len(sys.argv) > 2 else Path(__file__).resolve().parents[4] / "conformance")
    lower = load(kind)
    skips = {}
    sk = corpus.parent / "tests" / "skips.gram"
    if sk.exists():
        for r in read_rows(lower, sk, [])[1:]:
            pr = {k: v for k, v in r[2].entries}
            skips[pr["case"].value] = pr["reason"].value
    cases = sorted(p.parent for p in corpus.rglob("input.gram"))
    counts, fails = {}, []
    t0 = time.perf_counter()
    for d in cases:
        try:
            status, msg = run_case(lower, d)
        except Exception as e:  # a crash is a failure of the case, not of the run
            status, msg = "crash", [f"{type(e).__name__}: {e}"]
        if d.name in skips:  # ADR-005 2.5: a skipped case must still fail
            status = "skipped" if status != "pass" else "unexpected-pass"
        counts[status] = counts.get(status, 0) + 1
        if status not in ("pass", "skipped"):
            fails.append((d.name, status, msg))
    print(f"{kind}: {len(cases)} cases, {counts}, {time.perf_counter()-t0:.2f}s")
    for n, s, m in fails:
        print(f"  {s}: {n}")
        for line in m[:4]:
            print("     ", line[:300])


main()
