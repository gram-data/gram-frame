---
id: SPIKE-003
title: Python Frame, Native Port vs Shared Rust Core
status: done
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
- **Native port (`scripts/native/gramframe.py`).** Written from ADR-001 to ADR-003, the grammar's `node-types.json` and `gram_value`'s Python constructors. Not read: `src/lower.rs`, `src/value.rs`. Any time the port needs to look at them is logged below as an M3 event. (There were none; see Findings.)
- **Native port, first pass.** Written from the ADRs and the grammar. 42 of 95 cases on the first run; one grammar detail fixed 49 of the 53 failures (the `elements` field of a bracket pattern includes the `|` token, so `child_by_field_name` returns the wrong node; `node-types.json` shows it). Four more fixes from the corpus (a repeated key inside a map is `duplicate-key`, not `invalid-value`; an invalid repeat of a defined identifier reports both codes; identifiers defined inside a dropped duplicate resolve to nothing; a pattern with a missing token produces no row), then 95 of 95. Rules found only in the corpus, not in an ADR, are listed under Findings.
- **The corpus passes; is that enough?** To find out, `scripts/differential.py` generates random documents and compares the two candidates. The first run disagreed on 35% of all documents (1,054 of 3,000), and every disagreement was in a document with an error. On documents the core accepted without error, the two never differed.
- **Differential fixes.** I used the shared core as an oracle, not its source: I ran documents, read both outputs, and changed the port. The corpus stayed at 95 of 95 throughout. Disagreement fell from 35% to 15% of all documents (17.7% of those with errors), then I stopped: what remains is a long tail of cascade quirks (for example `[p | p, p]` reports the same `containment-cycle` twice; nested dropped duplicates report one `duplicate-definition` each), each needing the core's behaviour to settle. A rewrite of the resolve and drop step regressed to 46% of all documents before it was corrected; the order in which rows are dropped matters and the ADRs do not fix it.
- **Correction, added later the same day.** The Set-up note above says the value lowering "is not in ADR-001 to ADR-003 either". It is specified, in section 2 of `gram-value`'s specification (`spec/values.md`), and pinned by that library's conformance cases; the port was written without reading it, from the grammar and `gram_value`'s Python constructors, and the first differential runs did not catch what that omission cost (see the next note). M3 counts reads of the Rust source and is unaffected, but "rules found only in the corpus" in Findings 5.3 should not include value lowering.
- **Second correction: the differential generator was too narrow.** Reading section 2 of `spec/values.md` showed that the port lowered the octal literal `010` to 0 (the specification says `0[0-7]+` is base 8, so 8) and rejected `-0` (the specification says integer 0). The generator had produced only a few plain value forms, so neither case appeared and "0 of 1,370 valid documents differ" overstated the evidence. After fixing both and widening the generator to every literal form in the specification (octal, hex, signs, decimal and big-decimal boundaries, escapes, symbols, measurements, ranges, arrays, maps, tagged and fenced strings), four seeds of 3,000 documents gave 0 of 1,901 valid documents differing, and 2,226 of 10,099 documents with errors differing (22.0%). The error-document figure in 5.2 changed with the generator; the conclusion is unchanged. The lesson for any port: the generator must cover every form the specification names, and the specification's value section should be read before writing the port.
- **Not done:** provenance in either candidate (stretch measure, 7.6); wheels for platforms other than Linux x86_64; a cold install (pip had the packages cached, so install time is not reported).


## 5. Findings

_Reproduce: `scripts/runner.py {core|native}`, `scripts/differential.py N seed [shown] [--truncate]`, `scripts/bench.py`, `scripts/faults.py`. The core is built with `maturin build --release` in `scripts/core/`. One Linux x86_64 machine, Python 3.13, Rust 1.97, `tree-sitter-gram` 0.7.1 for the port and 0.7.0 for the core. One run each unless stated._

### 5.1 Measures

| # | Measure | Shared core | Native port |
|---|---|---|---|
| M1 | Corpus cases (96: 95 run, 1 skipped for RFC-002) | 95 of 95, 0 failing | 95 of 95, 0 failing |
| M2 | Lines of code (non-blank, no comments) | 65 Rust (binding) + the existing library | 527 Python: 104 values, 416 lowering, diagnostics and emission |
| M3 | Times the Rust source was needed | not applicable | 0 (see 5.3 for what the oracle gave instead) |
| M4 | Install and size | one wheel, 485 KB (installed library 1.2 MB), depends on `gram-value`; first build from source 30 s with a Rust toolchain | `pip install tree-sitter tree-sitter-gram gram-value`; the two tree-sitter packages are compiled wheels (2.2 MB and 78 KB) |
| M5 | Median lowering time, 1 KB / 50 KB / 1 MB | 0.39 / 20.9 / 587 ms with Python objects (0.33 / 17.2 / 401 ms without) | 0.89 / 47.0 / 1300 ms (2.2 to 2.3 times the core) |
| M6 | Faults | see 5.4 | see 5.4 |

M4 caveats: the wheel is built for CPython 3.13 only (no `abi3`), so a published package needs one wheel per Python minor version and platform unless `abi3` is enabled; no other platform was built, so the count is an estimate. Both candidates install compiled code, so neither is free of binary artifacts on a platform without wheels. The native port inherits the platform coverage of the `tree-sitter` and `tree-sitter-gram` wheels. Install time is not reported: pip had both in its cache.

M5 caveat: the core's time includes `tree-sitter` parsing, as the port's does; both scale linearly. The 1 MB figures are the median of 5 runs, the others of 100. The core's boundary cost (building `gram_value` objects) is 15% to 32% of its time.

### 5.2 How well the corpus pins behavior

The differential test (`scripts/differential.py`, three seeds of 3,000 random documents with identifiers drawn from a pool of 8, so errors are common) compares frame and diagnostic code and span after the port was fixed:

| Documents | Count | Differ |
|---|---|---|
| Accepted by the core with no error | 1,370 (477, 458, 435); after widening the value forms, 1,901 (483, 466, 463, 489) | **0** |
| With at least one error | 7,630; after widening, 10,099 | 1,405 (**18.4%**) before widening; 2,226 (**22.0%**) after |

A fourth run with truncated documents added (`--truncate`, seed 4) gave the same picture: 0 of 452 valid documents differ, 455 of 3,000 documents differ (17.9% of the 2,548 with errors). So on every valid document tried, the port and the core agree handle for handle, and the corpus is enough to reach that. Where a document has an error, the corpus is not enough: the partial frame and the full list of diagnostics depend on rules in ADR-002 and ADR-003 that say what to do for one problem, not how several interact.

### 5.3 Rules the port needed that no ADR states

Found from the corpus (no oracle needed):

1. A pattern that contains a syntax error produces no row; `syntax-error` and `missing-token` are reported once, from the tree.
2. A duplicate identifier whose record also has a repeated key reports both codes.

Found only by running the core on random documents (an oracle, not its source; each is a case the corpus does not have):

3. Property errors (`duplicate-key`, `invalid-value`) inside an element that is dropped as a duplicate are still reported; inside a pattern that has a syntax error they are not.
4. A definition of an identifier that an earlier rejected record made invalid is dropped without a diagnostic.
5. A reference collected from a surviving definition still resolves, and still warns, when its owner is dropped later because another member is unresolved; the restating-arrow check is silenced only when the arrow's parent was dropped while collecting.
6. Drops at collection time (duplicates, rejected records) happen before the restating-arrow check; drops from unresolved members happen after it.
7. A header entry whose nested map repeats a key is left out whole.
8. In a chain with a dropped hop, a node definition next to it goes with it, while a bare node reference survives if either neighboring hop does.
9. Unresolved after the time-box (the port reports differently): a member listed twice that forms a cycle reports `containment-cycle` twice; each nested dropped duplicate reports its own `duplicate-definition` in some chains; and a few chains where a dropped hop's neighbors differ.

By the threshold written in 2.3, M3 is 0. By the thing M3 was meant to measure, the answer is 7 rules a second implementation will get wrong until a case pins them (items 3 to 9, with 9 not solved).

### 5.4 Faults (M6)

| Fault | Shared core | Native port |
|---|---|---|
| Syntax error (`(a:N)`, `)`, `(b`) | diagnostics returned | same |
| `bytes` instead of `str` | `TypeError: argument 'text': 'bytes' object cannot be converted to 'PyString'` | `AttributeError: 'bytes' object has no attribute 'encode'` |
| Lone surrogate in a `str` | `UnicodeEncodeError` | `UnicodeEncodeError` |
| 200 nested brackets | works | works |
| 2,000 nested brackets | works | `RecursionError` (Python's limit) |
| 50,000 nested brackets | **the interpreter dies with SIGSEGV** (exit -11) | `RecursionError` |

The last row is a defect in the Rust library, not in the binding: `gram-frame check` on the same file aborts with "has overflowed its stack" (exit 134). It affects every binding of the shared core and any host process, and a suggested task for it was queued. It is independent of the strategy decision, but it shows what a shared core costs: a crash of the Rust library takes down the Python process, where a port fails with a catchable exception.

Value nesting in the grammar is bounded (an array holds scalars and a map entry holds a scalar or array, so values nest two levels); only patterns nest without limit.


## 6. Conclusion

### 6.1 Against the thresholds of 2.3

- **Native port: meets its threshold.** 100% of cases (M1), M3 of 0 (at most 3 allowed), and 2.2 times the core's time at 50 KB (within 5).
- **Shared core: meets its threshold** on what was measured here. One wheel installs with one command and no compiler on Linux x86_64, at 485 KB (under 15 MB), and passes the same cases. The platform and Python-version matrix was not measured.
- **Both viable,** so by 2.3 the choice is the shared core first, with the port's 527 lines as the price of a later native port.

The thresholds said nothing about error behavior, and that is where the two candidates differ: the core agrees with itself by construction, and the port agrees with it on valid documents only (5.2). I did not move the thresholds after seeing this; it is a gap in how 7.8 was posed, and the text below proposes a measure.

### 6.2 For RFC-003

Text that can be pasted into 5.4 or 7.1 and 7.3:

> A Python prototype (SPIKE-003) built both strategies. A native port written from ADR-001 to ADR-003 and the grammar passed all 95 runnable corpus cases in 527 lines, and agreed with the Rust implementation on every one of 1,901 random valid documents (after a first, narrower generator missed an octal-literal bug). On documents with errors it still disagreed on 22% after a round of fixes, which was not finished: the corpus pins what each error does alone, not the partial frame when several interact. A shared core built with PyO3 is 65 lines of binding, a 485 KB wheel, and 2.3 times faster at 50 KB. It inherits the Rust library's faults: a document with tens of thousands of nested brackets overflows the stack and kills the Python process.

Consequences to carry into RFC-003:

1. **Recommend the shared core first for Python** (the combined strategy of 5.4). It has no behavior to keep in step, and it is the reference a later port can be compared with.
2. **A native port is cheap to start and expensive to finish.** Level 1 on valid documents took one working session; matching the partial frame under errors needs corpus cases first. Either the corpus grows (7.9), or a port declares the Layer 3 level of ADR-003 2.3 (first expected error only) for documents with errors.
3. **Add a measure to 7.8:** the share of random documents, with and without errors, on which a candidate differs from the reference. The corpus coverage question of 7.9 then has a number, and the nine items of 5.3 are a first list of cases to add. The differential generator is reusable for the chain check of 5.3 in the RFC.
4. **Two things the spike showed about the corpus format (7.2):** a second implementation needs its own skip list and today the Rust one lives in `tests/skips.gram`, outside `conformance/`; and the expected files are read with the producer under test, so a port must lower `frame.gram` and `diagnostics.gram` correctly before it can judge anything, a bootstrapping risk that a different notation for expected tables would not have.
5. **TypeScript is not answered** (7.7). The same shape of spike is cheap for it, but a Node addon versus a WebAssembly build is a different question from a Python wheel.

Follow-ups that are not part of this spike: the stack overflow (queued as a suggested task), cases for items 3 to 9 of 5.3, and a second language.

