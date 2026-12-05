---
id: ADR-009
title: A Shared Differential Document Set and How the Corpus Grows From It
status: accepted
rfcs: [RFC-003]
created: 2026-12-04
---

# ADR-009: A Shared Differential Document Set and How the Corpus Grows From It

## 1. Context

The conformance corpus is a set of hand-written cases, each a document with its expected frame and diagnostics (96 cases today). It pins what someone thought to write down. For a document with several problems at once, the frame and the diagnostics depend on how the rules interact: which references still resolve inside an element dropped for another reason, what a bare arrow that repeats an earlier relationship does when its endpoints differ, and in what order elements are dropped. Two native ports, one in Python and one in TypeScript, passed every runnable case and then differed from the Rust library on 22% of 10,099 random documents with errors. They agreed on all 1,901 random documents without errors. The differences came to light only because the library was run as a reference on random documents; seven rules that a second implementation gets wrong appeared that way and none is in a case.

The random documents came from a Python generator kept in a spike directory (`design/spikes/SPIKE-003-python-native-vs-shared-core/scripts/differential.py`), and the TypeScript spike exported its output to files. Another port would have to find the generator, run it with the same seed, and get the same documents; a change to the generator silently changes the set. The first version of the generator also missed a bug in the port's lowering of octal literals, because it produced too few literal forms, and it produced only ASCII, which cannot exercise the conversion from UTF-16 offsets to UTF-8 bytes that a JavaScript port needs.

The strategy for other languages (ADR-008: a shared Rust core first, and native ports that declare one of two conformance classes) depends on a differential run that every port performs identically. This decision defines that run: where its documents come from, how a port compares against the reference, and how a difference becomes a permanent corpus case. It settles RFC-003 7.16 and the enforcement part of 7.9.

## 2. Decision

### 2.1 One committed document set

The repository holds `conformance/differential/documents.jsonl`: 10,000 documents, one JSON string per line, about 1.5 MB. Every implementation reads this file; none generates its own. The file's SHA-256 digest is recorded in `conformance/differential/README.md` with the generator's name and seed, and is the name of the set.

A generator in Rust, `examples/differential_documents.rs` in the `gram-frame` crate, produces the set deterministically from a fixed seed. It is a development tool that only this repository runs, so a Cargo example suffices; it is not installed, unlike the command of ADR-006. A test in the crate (`tests/differential_set.rs`) asserts that regenerating the set gives the committed file byte for byte, that the library lowers every document in it without a panic, and that each value form and shape listed in 2.2 appears in at least one document. The generator replaces the Python one, which stays in the spike directories as history.

### 2.2 What the generator covers

The generator is written to the following requirements:

- **Collisions:** identifiers come from a pool of 8, so that duplicates, restating arrows (a bare arrow that repeats an earlier relationship) and unresolved references are common and most documents contain an error.
- **Values:** every literal form of the specification of `gram-value`, the shared property-value library (section 2 of its `spec/values.md`) appears: decimal, octal, hexadecimal and negative integers, `-0`, the boundary between decimal and big decimal, escapes, single-quoted, backtick and fenced strings, symbols, measurements, ranges, arrays, maps with repeated keys, and tagged strings.
- **Shapes:** node, bracket, annotated and header forms; relationship chains of one to three hops with each arrow direction; unlabeled and anonymous nodes between hops; members that are references, nodes, relationships and nested brackets.
- **Text:** about 10% of documents contain non-ASCII text in identifiers, labels or strings (accented Latin, CJK, emoji), a few begin with a byte-order mark or use CRLF line endings, and about 5% are truncated at a random point to produce syntax errors.
- **Depth:** brackets nest at most 3 levels, so the set stays below the nesting where the library overflows its stack (RFC-003 7.17).

### 2.3 How a port runs it

A port lowers each document with itself and with the reference for its language, and compares the two. The reference is the shared-core artifact for that language (the PyO3 wheel or the WebAssembly module of ADR-008 2.3), installed as a development dependency; for a language without an artifact yet, it is the `gram-frame` command's JSON output (`table --format json` and `check --json`) read through a reference adapter that the port's harness supplies: the command prints `props` as gram text, which the adapter decodes with that language's `gram-value` package, and it prints diagnostic ranges as line and UTF-16 character positions, which the adapter converts to UTF-8 byte offsets using the document text. (A reference export that carries values and byte offsets directly would remove the adapter; ADR-006 does not provide one.) The comparison covers, per document, every row (`id`, `labels`, `props`, `members`) and every diagnostic's `code`, `severity`, `start` and `end`. Properties are equal when the `gram-value` package of that language says so; help text is not compared (ADR-003 2.1).

The run reports the number of documents the reference accepts without error that differ, the number with errors that differ, and the five smallest differing documents. By ADR-008 2.5, a port declares error-exact (it matches the library's frame and diagnostics on every document) when both counts are 0, and valid-documents-only when only the first count is 0 and a separate check passes: on every document the reference rejects, the port reports the first expected error with the reference's code and span (ADR-008 2.5). The run reports that check as a third number, the documents with errors on which the port misses the first error; zero differences on valid documents alone would also be met by a port that never reports an error. A port release names the set it ran by digest and by the commit of this repository.

### 2.4 Every difference is classified, and becomes a corpus case

A person classifies each difference a differential run shows:

- **A port defect** is fixed in the port, and a case is added if no existing case would have caught it.
- **A library defect**, such as a diagnostic reported twice for one problem, is fixed in the library first, and then a case is added.
- **Behavior that no rule states** is decided and written into the ADR that owns the rule (ADR-001 to ADR-004), and then a case pins it.

In every instance the case is the document reduced by deleting top-level patterns, members and entries while the difference persists, placed in the topic it fits (ADR-005 2.1), with the library's output as expected. A shared reduction tool is follow-up work (4). The corpus then pins the rule, and a port that fails the case no longer needs the differential run to find out.

The first batch of cases comes from the findings of SPIKE-003 (its section 5.3): property errors inside an element dropped as a duplicate, definitions of an identifier made invalid by an earlier rejected record, references that survive when their owner is dropped later, the order of drops at collection time and after, a header entry whose nested map repeats a key, and chains with a dropped hop. Findings the port did not reproduce at the end of that spike (a member listed twice that forms a cycle reports `containment-cycle` twice; each nested dropped duplicate reports its own `duplicate-definition`) are reviewed first, to decide whether the library's behavior is intended, and are pinned only if it is.

### 2.5 Composition shapes are vocabulary

`conformance/vocabulary.gram` gains a list of shape names beside its list of features, and the corpus lint requires each listed shape to appear in at least one case, as it does for each feature and each diagnostic code (ADR-005). The first shapes are a chain whose middle node is anonymous and shared by two hops, a chain with a dropped hop, an element dropped as a duplicate that contains a property error, and a reference whose owner is dropped after collection. A shape is added to the list when a differential run shows a gap that no case exercises.

### 2.6 The set changes by replacement

A change to the generator produces a new file and a new digest; the old file is not kept in the repository. Ports re-run against the new set and name its digest in their next release.

## 3. Alternatives Considered

- **Store a digest of the library's output for every document.** Rejected for now: a digest needs a canonical text of the frame that every port can produce, and the only one is the output of `gram-frame table --format gram`, which would require every port to implement a printer before it could run the check. In return, git would show which documents a rule change affects and a port without a reference artifact could check itself. Revisit once ports have printers.
- **Store the library's expected output for every document.** Rejected: 10,000 expected tables are large, each port would have to read the format they are stored in, and it freezes the output of a library that is still gaining rules. Running the reference on each document gives the same check without storing it.
- **A generator in each language.** Rejected: each would produce different documents, so two ports could both be clean on different sets, and no run could be compared across languages.
- **Keep the Python generator.** Rejected: the Rust test suite would need a Python toolchain, and the determinism check in 2.1 could not run in the crate's own tests.
- **Grow the corpus by hand only.** Rejected: the gap was found only by running random documents; the corpus alone gave 95 of 95 for ports that differed on a fifth of documents with errors.
- **Require every port to be error-exact.** Rejected: it would block a native port until the corpus pins every composition of errors, which takes the cases of 2.4 and a long tail the spikes did not finish. The valid-documents-only class lets a port ship while that growth continues.
- **Property-based tests in each language.** Rejected as the primary check: they find disagreements with each language's own expectations, not with the library, and the findings would not accumulate in one corpus.

## 4. Consequences

- The repository gains a 1.5 MB data file and a generator of about 150 lines to write in Rust, ported from the Python one with the additions of 2.2.
- A port can run the differential only once it has a reference: the shared-core artifact of its language, or the command. A language with neither cannot declare error-exact.
- The set is a snapshot. A fix to the generator replaces the file, so a port's declared class is tied to a digest and has to be re-run after each replacement. The replaced file stays in git history, which is why a release records the commit as well as the digest.
- Reviewing the findings of 2.4 may show that some library behavior should change before it is pinned (a diagnostic reported twice for one problem). Those fixes are separate work and change rows the corpus already contains.
- Growing the corpus raises the cost of every rule change: a rule change touches the cases that pin it, and the set's differential run shows how many documents change.
- Open and not settled here: how other implementations obtain the corpus and the set (RFC-003 7.2), where the cross-language chain runs (7.12), who owns the harness for each language (7.4), and the handling of a nesting limit, which would let the set's depth bound in 2.2 move (7.17).
- Follow-up work: the generator, its test and the first batch of cases are written (`examples/differential_documents.rs`, `tests/differential_set.rs`, the cases of ADR-002 2.5). Still to do: a differential runner for Python and for TypeScript, which can reuse the logic of the spikes' `differential.ts` and `export_docs.py`, and the shared reduction tool of 2.4; the first run of a port on the set will add cases for the differences it finds.

## 5. Related

- RFCs: RFC-003
- ADR-003 (diagnostics, conformance of partial frames), ADR-005 (case format and the lint), ADR-008 (strategy and port conformance classes)
- SPIKE-003 (the findings of 5.3) and SPIKE-004 (the TypeScript differential), under `design/spikes/`
