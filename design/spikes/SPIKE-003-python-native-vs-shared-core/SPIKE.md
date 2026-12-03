---
id: SPIKE-003
title: Python Frame, Native Port vs Shared Rust Core
status: in-progress
rfcs: [RFC-003]
created: 2026-12-03
---

# SPIKE-003: Python Frame, Native Port vs Shared Rust Core

## 1. Question

RFC-003 5.4 offers two strategies for bringing the frame to other languages: a native port per language checked by the conformance corpus, or one shared Rust core exposed through a binding. RFC-003 7.1 asks what the shared core costs in a language, 7.3 asks how much work a native port is, and 7.8 asks that the measures and thresholds be stated before the investigation, so that its result is a decision and not a description.

For Python, the first language of the first batch (after Rust): which strategy meets the thresholds in 2.3 on the measures in 2.2, and what does the other cost where it misses?

This spike answers for Python only, and for Node-style TypeScript (7.7) it says nothing. It settles level 1 of RFC-003 5.2 (frame and diagnostics); provenance (7.6) is a stretch measure.

## 2. Method

Both candidates are built under `scripts/` in this directory (nothing under `src/`, no corpus file changed), then measured against the same corpus.

### 2.1 The two candidates

- **Native port.** Python code that parses with the `tree-sitter-gram` Python binding and lowers to a frame itself, following ADR-001 to ADR-003, using Python's `gram-value` package if it exists and a minimal stand-in for values if not (recorded in Notes; the stand-in's size is counted separately). The port is written from the ADRs and corpus, not by transliterating `src/lower.rs`, because a real port would not have the other implementation's author at hand. When a case fails, the fix is made from the ADR text; any rule found only by reading the Rust is recorded in Notes as an ADR gap.
- **Shared core.** A thin binding over the `gram-frame` crate (PyO3 with maturin), exposing `lower(text) -> Frame` with rows, diagnostics and, as a stretch, provenance, and a Python-side comparison. The binding makes no semantic decisions.

### 2.2 Measures

| # | Measure | How |
|---|---|---|
| M1 | Cases passing | Corpus runner in Python, per layer (frame, diagnostics; provenance as a stretch), on all cases at the start and at the end of the time-box |
| M2 | Lines of code | Non-blank, non-comment lines of the lowering and runner, split into frame, diagnostics, values and glue |
| M3 | Rules found only in Rust | Count of times the port needed the Rust source because ADRs and corpus did not say |
| M4 | Install steps and artifact size | Steps from a clean virtualenv to a passing import, wheel size per platform built here (Linux x86_64 only; other platforms are estimated and marked so) |
| M5 | Lowering time | Median over 100 runs for a 1 KB, 50 KB and 1 MB generated document; for the binding, with the time to build Python row objects included and a second figure with it excluded |
| M6 | Error and debugging quality | A Rust panic or error raised through the binding versus a Python exception from the port, judged on three seeded faults (a malformed input, an invalid UTF-8 byte string, a deeply nested value); recorded as an example, not a score |

### 2.3 Thresholds, fixed before the first run

- **Native port is viable** if it reaches 100% of frame and diagnostic cases (M1) within the time-box, with M3 no higher than 3, and its lowering is within 5 times the time of the shared core at 50 KB (M5).
- **Shared core is viable** if one wheel installs with a single command and no compiler on Linux x86_64 (M4), the wheel is under 15 MB, and it passes 100% of the same cases through the Python runner.
- **Both viable:** choose the shared core first (RFC-003 5.4, the combined strategy), and record the port's M2 as the price of a later native port.
- **Only the port is viable:** the shared core fails on install or size; choose native ports and record the corpus gaps the port found (M3).
- **Only the shared core is viable:** the port misses M1 or M3; choose the shared core and record which rules the corpus does not pin down.
- **Neither viable:** record what failed; do not pick.

A result at a threshold's edge is reported with its number and not rounded into either side.

### 2.4 Corpus access (7.2)

The Python runner reads `conformance/` straight from this repository by path. The spike records whether the runner needed anything the corpus format does not state (ADR-005), which bears on how a pinned copy would work.

## 3. Time-box

Three days: one for the corpus runner and the shared-core binding, one and a half for the native port, half a day for measuring and writing Findings. If the port is not at 80% of frame cases by the end of day two, stop it and record where it stood; that is a finding for M1 and M3 and does not extend the box.

## 4. Notes

2026-12-03, in the order the work went:

- **Set-up.** `tree-sitter-gram` 0.7.1 and `gram-value` 0.2.0 both install from PyPI on Python 3.13, so no stand-in for values is needed. The Python binding is 0.7.1 and the Rust crate pins 0.7.0 (`conformance/GRAMMAR_VERSION`); the two were not compared on the corpus beyond what the runner shows. Python `gram-value` has constructors and equality but no parser from syntax tree to value, so the port has to write that lowering (it is not in ADR-001 to ADR-003 either; see M3 below).
- **Runner (`scripts/runner.py`).** Reads the corpus as ADR-005 describes, with the expected files lowered by the producer under test, as the Rust runner does. It needed one thing the corpus format does not state: the skip list. ADR-005 2.5 says each package keeps a `skips.gram`; the Rust one is `tests/skips.gram`, outside `conformance/`, so a second implementation has to be told where to look or keep its own. It currently reads the Rust file.
- **Shared core (`scripts/core/`, PyO3 0.25 + maturin).** About 80 lines of Rust, no semantics; it builds `gram_value` objects on the Python side so the comparison uses Python `gram_value.equals`. First build 30 s. Corpus result: 95 pass, 1 skipped (`frame-doc`, RFC-002), 0 fail.
- **Native port (`scripts/native/gramframe.py`).** Written from ADR-001 to ADR-003, the grammar's `node-types.json` and `gram_value`'s Python constructors. Not read: `src/lower.rs`, `src/value.rs`. Any time the port needs to look at them is logged below as an M3 event.

## 5. Findings

_(filled in once the spike concludes)_

## 6. Conclusion

_(filled in once the spike concludes)_
