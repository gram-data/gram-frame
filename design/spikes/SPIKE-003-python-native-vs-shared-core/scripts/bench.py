"""M5: lowering time for generated valid documents of about 1 KB, 50 KB and 1 MB, per candidate.
usage: bench.py   (needs gram_frame_py and the native port importable)"""
import sys, time, statistics
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent / "native"))
import gram_frame_py, gramframe


def document(target):
    out, size, i = [], 0, 0
    while size < target:
        line = f'(p{i}:Person {{name: "n{i}", age: {20 + i % 50}, tags: ["a", "b"]}})\n(p{i})-[:KNOWS {{since: 2020, w: 1.5}}]->(p{i + 1}:Person)\n'
        out.append(line)
        size += len(line)
        i += 2
    return "".join(out)


def med(f, doc, n):
    ts = []
    for _ in range(n):
        t = time.perf_counter()
        f(doc)
        ts.append(time.perf_counter() - t)
    return statistics.median(ts) * 1000


print(f"{'size':>8} {'rows':>7} | {'core ms (objects)':>18} {'core ms (no objects)':>21} {'native ms':>10} {'native/core':>12}")
for target, n in ((1_000, 100), (50_000, 100), (1_000_000, 5)):
    d = document(target)
    rows = gram_frame_py.lower_counts(d)[0]
    a = med(gram_frame_py.lower, d, n)
    b = med(gram_frame_py.lower_counts, d, n)
    c = med(gramframe.lower, d, n)
    print(f"{len(d):>8} {rows:>7} | {a:>18.2f} {b:>21.2f} {c:>10.2f} {c / a:>11.1f}x")
