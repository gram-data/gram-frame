# gram-frame for Python

The gram frame: a flat table of elements lowered from [gram](https://github.com/gram-data/tree-sitter-gram) text, with diagnostics. This package is the Rust library [`gram-frame`](https://github.com/gram-data/gram-frame) built as a Python extension, so it follows exactly the rules the library does.

```python
import gram_frame

rows, diagnostics = gram_frame.lower("(a:A {x: 1})-[:R]->(b)")
# rows: (id, labels, props, members) tuples; row 0 is the frame row; props is a gram_value.MapValue
# diagnostics: (code, severity, start, end, line, column, help), start and end are byte offsets
```

Property values are `gram_value` objects. Requires Python 3.10 or later. `lower` raises `UnicodeEncodeError` for a string with a lone surrogate, which has no UTF-8 encoding.

## Conformance declaration (ADR-008 2.7)

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `vX.Y.Z` of the release |
| Fidelity | Shared core: the frame and diagnostics are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame and diagnostics) |

## Build and test

```bash
cd bindings/python
python -m venv .venv && . .venv/bin/activate
pip install maturin pytest gram-value
maturin develop --release
pytest
```
