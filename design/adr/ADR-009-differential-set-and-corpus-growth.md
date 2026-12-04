---
id: ADR-009
title: A Shared Differential Document Set and How the Corpus Grows From It
status: proposed
rfcs: [RFC-003]
created: 2026-12-04
---

# ADR-009: A Shared Differential Document Set and How the Corpus Grows From It

## 1. Context

The conformance corpus is a set of hand-written cases, each a document with its expected frame and diagnostics (117 case directories today). It pins what someone thought to write down. For a document with several problems at once, the frame and the diagnostics depend on how the rules interact: which references still resolve inside an element dropped for another reason, and in what order elements are dropped. Two native ports, one in Python and one in TypeScript, passed every runnable case and then differed from the Rust library on 22% of 10,099 random documents with errors. They agreed on all 1,901 random documents without errors. The differences came to light only because the library was run as a reference on random documents; seven rules that a second implementation gets wrong appeared that way and none is in a case.

The random documents came from a Python generator kept in a spike directory (`design/spikes/SPIKE-003-python-native-vs-shared-core/scripts/differential.py`), and the TypeScript spike exported its output to files. Another port would have to find the generator, run it with the same seed, and get the same documents; a change to the generator silently changes the set. The first version of the generator also missed a bug in the port's lowering of octal literals, because it produced too few literal forms, and it produced only ASCII, which cannot exercise the conversion from UTF-16 offsets to UTF-8 bytes that a JavaScript port needs.

The strategy for other languages (a shared Rust core first, and native ports that declare a conformance class) depends on a differential run that every port performs identically. This decision defines that run: where its documents come from, how a port compares against the reference, and how a difference becomes a permanent corpus case. It settles RFC-003 7.16 and the enforcement part of 7.9.

## 2. Decision

### 2.1 One committed document set

The repository holds `conformance/differential/documents.jsonl`: 10,000 documents, one JSON string per line, about 1.5 MB. Every implementation reads this file; none generates its own. The file's SHA-256 digest is recorded in `conformance/differential/README.md` with the generator's name and seed, and is the name of the set.

A generator in Rust, `examples/differential_documents.rs` in the `gram-frame` crate, produces the set deterministically from a fixed seed. A test in the crate (`tests/differential_set.rs`) regenerates the set, fails if it differs from the committed file, and lowers every document in it with the library without a panic. The generator replaces the Python one, which stays in the spike directories as history.

### 2.2 What the generator covers

The generator is written to the following requirements, and the test in 2.1 checks the properties it can:

- **Collisions:** identifiers come from a pool of 8, so that duplicates, restating arrows and unresolved references are common (about 85% of documents then contain an error).
- **Values:** every literal form of the `gram-value` specification (section 2 of `spec/values.md`) appears: decimal, octal, hexadecimal and negative integers, `-0`, the boundary between decimal and big decimal, escapes, single-quoted, backtick and fenced strings, symbols, measurements, ranges, arrays, maps with repeated keys, and tagged strings.
- **Shapes:** node, bracket, annotated and header forms; relationship chains of one to three hops with each arrow direction; unlabeled and anonymous nodes between hops; members that are references, nodes, relationships and nested brackets.
- **Text:** about 10% of documents contain non-ASCII text in identifiers, labels or strings (accented Latin, CJK, emoji), a few begin with a byte-order mark or use CRLF line endings, and about 5% are truncated at a random point to produce syntax errors.
- **Depth:** brackets nest at most 3 levels, so the set stays below the nesting where the library overflows its stack (RFC-003 7.17).

### 2.3 How a port runs it

A port lowers each document with itself and with the reference for its language, and compares the two. The reference is the shared-core artifact of ADR-008 2.3, installed as a development dependency; for a language without an artifact yet, it is the `gram-frame` command's JSON output (`table --format json` and `check`). The comparison covers, per document, every row (`id`, `labels`, `props`, `members`) and every diagnostic's `code`, `severity`, `start` and `end`; help text is not compared (ADR-003 2.1).

The run reports the number of documents the reference accepts without error that differ, the number with errors that differ, and the five smallest differing documents. By ADR-008 2.5, a port declares error-exact when the second count is also 0, and valid-documents-only when only the first is. A port release names the set it ran by digest.

### 2.4 Every difference that reflects a rule becomes a corpus case

When a differential run shows a difference that reflects a rule, a person reduces the document by deleting patterns, members and entries while the difference persists, and adds the result as a case in the topic it fits (ADR-005 2.1), with the library's output as expected. The corpus then pins the rule, and a port that fails the case no longer needs the differential run to find out. If the difference shows behavior the library should not have, such as a diagnostic reported twice for one problem, the library is fixed first and the case added after.

The first batch of cases comes from the findings of SPIKE-003 (its section 5.3): property errors inside an element dropped as a duplicate, definitions of an identifier made invalid by an earlier rejected record, references that survive when their owner is dropped later, the order of drops at collection time and after, a header entry whose nested map repeats a key, and chains with a dropped hop. Findings the port did not reproduce at the end of that spike (a member listed twice that forms a cycle reports `containment-cycle` twice; each nested dropped duplicate reports its own `duplicate-definition`) are reviewed first, to decide whether the library's behavior is intended, and are pinned only if it is.

### 2.5 Composition shapes are vocabulary

`conformance/vocabulary.gram` gains a list of shape names beside its list of features, and the corpus lint requires each listed shape to appear in at least one case, as it does for each feature and each diagnostic code (ADR-005). The first shapes are a chain whose middle node is anonymous and shared by two hops, a chain with a dropped hop, an element dropped as a duplicate that contains a property error, and a reference whose owner is dropped after collection. A shape is added to the list when a differential run shows a gap that no case exercises.

### 2.6 The set changes by replacement

A change to the generator produces a new file and a new digest; the old file is not kept in the repository. Ports re-run against the new set and name its digest in their next release.

## 3. Alternatives Considered

- **Store the library's expected output for every document.** Rejected: 10,000 expected tables are large, each port would have to read the format they are stored in, and it freezes the output of a library that is still gaining rules. Running the reference on each document gives the same check without storing it.
- **A generator in each language.** Rejected: each would produce different documents, so two ports could both be clean on different sets, and no run could be compared across languages.
- **Keep the Python generator.** Rejected: the Rust test suite would need a Python toolchain, and the determinism check in 2.1 could not run in the crate's own tests.
- **Grow the corpus by hand only.** Rejected: the gap was found only by running random documents; the corpus alone gave 95 of 95 for ports that differed on a fifth of documents with errors.
- **Require every port to be error-exact.** Rejected: it would block a native port until the corpus pins every composition of errors, which takes the cases of 2.4 and a long tail the spikes did not finish. The valid-documents-only class lets a port ship while that growth continues.
- **Property-based tests in each language.** Rejected as the primary check: they find disagreements with each language's own expectations, not with the library, and the findings would not accumulate in one corpus.

## 4. Consequences

- The repository gains a 1.5 MB data file and a generator of about 150 lines to write in Rust, ported from the Python one with the additions of 2.2.
- A port can run the differential only once it has a reference: the shared-core artifact of its language, or the command. A language with neither cannot declare error-exact.
- The set is a snapshot. A fix to the generator replaces the file, so a port's declared class is tied to a digest and has to be re-run after each replacement.
- Reviewing the findings of 2.4 may show that some library behavior should change before it is pinned (a diagnostic reported twice for one problem). Those fixes are separate work and change rows the corpus already contains.
- Growing the corpus raises the cost of every rule change: a rule change touches the cases that pin it, and the set's differential run shows how many documents change.
- Open and not settled here: how other implementations obtain the corpus and the set (RFC-003 7.2), where the cross-language chain runs (7.12), who owns the harness for each language (7.4), and the handling of a nesting limit, which would let the set's depth bound in 2.2 move (7.17).
- Follow-up work: write the generator and its test; add the first batch of cases and shapes; write a differential runner for Python and for TypeScript, which can reuse the spikes' `differential.ts` and `export_docs.py` logic.

## 5. Related

- RFCs: RFC-003
- ADR-003 (diagnostics, conformance of partial frames), ADR-005 (case format and the lint), ADR-008 (strategy and port conformance classes)
- SPIKE-003 (the findings of 5.3) and SPIKE-004 (the TypeScript differential), under `design/spikes/`
