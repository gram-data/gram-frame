"""M6: three seeded faults, one subprocess each so a crash of the process is visible.
usage: faults.py"""
import subprocess, sys, textwrap
from pathlib import Path

HERE = str(Path(__file__).parent / "native")
CASES = {
    "malformed input": 'repr(lower("(a:N)\\n)\\n(b"))[:120]',
    "invalid UTF-8 as bytes": 'lower(b"(a)\\xff")',
    "lone surrogate in str": 'lower("(a {x: \\"\\ud800\\"})")',
    "bracket nesting depth 200": 'len(lower("[ | " * 200 + "()" + "]" * 200)[0])',
    "bracket nesting depth 2000": 'len(lower("[ | " * 2000 + "()" + "]" * 2000)[0])',
    "bracket nesting depth 50000": 'len(lower("[ | " * 50000 + "()" + "]" * 50000)[0])',
}
for name, expr in CASES.items():
    print(f"== {name}")
    for kind in ("core", "native"):
        imp = "import gram_frame_py; lower = gram_frame_py.lower" if kind == "core" else f"import sys; sys.path.insert(0, {HERE!r}); import gramframe; lower = gramframe.lower"
        r = subprocess.run([sys.executable, "-c", f"{imp}\nprint({expr})"], capture_output=True, text=True)
        tail = (r.stdout.strip() or r.stderr.strip()).splitlines()
        print(f"  {kind:6} exit={r.returncode:<4} {tail[-1][:150] if tail else ''}")
