"""Random documents through both candidates; report the first documents on which they disagree.
usage: differential.py N [seed]   (run in an environment that has both gram_frame_py and the port)"""
import random, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent / "native"))
import gram_frame_py, gramframe
import gram_value as gv

IDS = ["a", "b", "c", "d", "r", "s", "p", "q"]
LABELS = ["A", "B", "R"]


def rid(rng, p=0.7):
    return rng.choice(IDS) if rng.random() < p else ""


def rec(rng):
    r = rng.random()
    if r < 0.5:
        return ""
    keys = [rng.choice("xyz") for _ in range(rng.choice([0, 1, 1, 2, 3]))]
    vals = ["1", "2.5", '"s"', "true", "[1, 2]", "{k: 1}", "{k: 1, k: 2}", "0x1F", "5kg", "1..3",
            # value forms added after SPIKE-004 found the octal bug: every literal form of spec/values.md section 2
            "010", "042", "-5", "-0", "-1.5", "1.50", "9223372036854775808", "0xFFFFFFFFFFFFFFFFFF",
            "0.10000000000000000001", "'q'", "`b`", '"a\\nb\\t\\"c\\""', "sym", "5.5kg", "-3kg", "1..2km",
            "[1, \"x\", true]", "{a: 1, b: \"x\"}", "date`2024-01-15`", "md```\nbody\n```"]
    return " {" + ", ".join(f"{k}: {rng.choice(vals)}" for k in keys) + "}"


def labels(rng):
    return "".join(":" + rng.choice(LABELS) for _ in range(rng.choice([0, 0, 1, 2])))


def node(rng):
    return f"({rid(rng)}{labels(rng)}{rec(rng)})"


def arrow(rng):
    i = rid(rng, 0.5)
    inner = f"{i}{labels(rng)}{rec(rng)}"
    form = rng.choice(["-[%s]->", "<-[%s]-", "-[%s]-", "<-[%s]->", "-[%s]->"]) if inner else rng.choice(["-->", "<--", "--", "<-->"])
    return form % inner if "%s" in form else form


def bracket(rng, depth=0):
    mem = []
    for _ in range(rng.choice([0, 1, 2, 3])):
        t = rng.random()
        mem.append(rng.choice(IDS) if t < 0.4 else (node(rng) if t < 0.6 or depth > 1 else bracket(rng, depth + 1) if t < 0.8 else rel(rng)))
    body = f"{rid(rng)}{labels(rng)}{rec(rng)}"
    return f"[{body} | {', '.join(mem)}]" if mem else f"[{body}]"


def rel(rng):
    hops = rng.choice([1, 1, 1, 2, 3])
    s = node(rng)
    for _ in range(hops):
        s += arrow(rng) + node(rng)
    return s


def annotated(rng):
    anns = ""
    if rng.random() < 0.4:
        anns += f"@@{rng.choice(IDS)}:{rng.choice(LABELS)} "
    for _ in range(rng.choice([1, 2])):
        anns += f"@{rng.choice('kl')}({rng.choice(['1', '\"v\"', 'true'])}) "
    return anns + rng.choice([node(rng), rel(rng)])


def doc(rng):
    out = []
    if rng.random() < 0.3:
        out.append("{h: 1" + rng.choice(["", ", h: 2", ", g: {k: 1, k: 2}"]) + "}")
    for _ in range(rng.choice([1, 2, 3, 4, 6])):
        t = rng.random()
        out.append(node(rng) if t < 0.3 else rel(rng) if t < 0.6 else bracket(rng) if t < 0.85 else annotated(rng))
    s = "\n".join(out)
    if TRUNCATE and rng.random() < 0.05:
        s = s[: rng.randrange(len(s))]  # truncated text: syntax errors
    return s


def norm(rows, diags):
    return ([(i, tuple(l), tuple((k, repr(v)) for k, v in p.entries), tuple(m)) for i, l, p, m in rows],
            [d[:4] for d in diags])


TRUNCATE = "--truncate" in sys.argv
sys.argv = [a for a in sys.argv if a != "--truncate"]


def main():
    n = int(sys.argv[1])
    rng = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    bad, crashes, kinds = [], 0, {}
    clean = clean_bad = 0
    for _ in range(n):
        d = doc(rng)
        a = gram_frame_py.lower(d)
        try:
            b = gramframe.lower(d)
        except Exception as e:
            crashes += 1
            bad.append((d, f"crash {type(e).__name__}: {e}"))
            continue
        na, nb = norm(*a), norm(*b)
        if not any(x[1] == "error" for x in a[1]):
            clean += 1
            clean_bad += na != nb
        if na != nb:
            what = "frame" if na[0] != nb[0] else "diagnostics"
            kinds[what] = kinds.get(what, 0) + 1
            bad.append((d, what, na, nb))
    print(f"documents with no error in the core's diagnostics: {clean}, of which {clean_bad} differ")
    print(f"{n} documents: {len(bad)} differ ({kinds}, {crashes} crashes)")
    groups = {}
    for item in bad:
        if len(item) > 2:
            ca, cb = [d[0] for d in item[2][1]], [d[0] for d in item[3][1]]
            sig = (item[1], tuple(sorted(set(ca) ^ set(cb))) or ("same-codes",))
        else:
            sig = ("crash", item[1][:40])
        groups.setdefault(sig, []).append(item)
    print("groups:", {k: len(v) for k, v in sorted(groups.items(), key=lambda kv: -len(kv[1]))})
    best = [min(v, key=lambda x: len(x[0])) for v in groups.values()]
    for item in sorted(best, key=lambda x: len(x[0]))[:int(sys.argv[3]) if len(sys.argv) > 3 else 5]:
        print("-----\n" + item[0])
        if len(item) > 2:
            print(" core  :", item[2]); print(" native:", item[3])
        else:
            print(" ", item[1])


if __name__ == "__main__":
    main()
