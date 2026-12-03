---
id: SPIKE-002
title: Document Printer Round Trip
status: done
rfcs: [RFC-003]
created: 2026-12-03
---

# SPIKE-002: Document Printer Round Trip

## 1. Question

RFC-003 7.10 asks which frames must print and what happens to the rest, and its level 1 (5.2) defines pattern equivalence as isomorphism up to handle numbering. ADR-001 3.5 rejected comparing handles up to renaming because matching anonymous rows across two tables is graph isomorphism in general.

Can a document printer, one that writes a row with no identifier inline at its parent's member position and every other row by its identifier, turn a frame back into text that lowers to the same frame? Does that hold handle for handle, and where it does not, does it hold up to renumbering, and what does the renumbering-tolerant comparison cost?

Sub-questions:

1. **Pass rate and failure classes.** Over every `input.gram` in the conformance corpus that lowers without errors, how many frames come back identical (rows, ids, labels, properties, members, in handle order)? For each failure, what shape caused it (multi-hop paths, annotations, bracket members referring to earlier rows, merged duplicate definitions, forward references, implicit nodes)?
2. **Frames that cannot print.** Which frames have no document form, and why? A frame built by hand may violate what lowering guarantees, such as an anonymous row with two parents (`Frame::validate` does not forbid it).
3. **Cost of the fallback.** If handle-for-handle fails for some shapes, how hard is an equivalence check that tolerates renumbering on the frames in the corpus and on generated ones?
4. **Values.** Do property values survive printing through `gram-value`'s canonical text, including numbers, tagged strings, arrays and maps?
5. **Printer choices.** The frame is graph-neutral, so a relationship may print as an arrow or as a bracket pattern. Does the choice ever change the frame that comes back?

## 2. Method

A throwaway printer and harness under `scripts/` in this directory (Rust, a test crate or example that depends on `gram-frame`; nothing under `src/`).

1. **Printer.** Walk the frame in handle order. A row without an identifier is written inline where its parent lists it as a member; every other row is written once, by its identifier, at its first mention. Relationships print in one chosen form first, with a switch for the other form.
2. **Corpus round trip.** For each corpus input that lowers without errors: lower, print, lower the printed text, compare. Report identical, equal up to renumbering, or different, with the first difference.
3. **Generated frames.** Build random valid frames (mixes of nodes, relationships, bracket members, nested anonymous members, properties of every value kind), print, lower, compare. Generate from frames, not from text, so shapes the corpus lacks are reached.
4. **Renumbering-tolerant comparison.** Implement a canonical form (identifier-keyed rows first, then anonymous rows ordered by structure) and measure it on the corpus and the generated set. Record the cases that need more than a single pass.
5. **Both printer choices.** Repeat step 2 with arrows and with brackets, and record any frame that differs between them.

The corpus is read as the runner reads it; no case or corpus file is changed.

## 3. Time-box

One day, two at most. If handle-for-handle already holds for every corpus input by the end of the first day, step 4 shrinks to measuring the generated set and the spike ends.

## 4. Notes

2026-12-03, in the order the work went:

- **First printer, corpus run.** Writing every row with members as a bracket and each other row by identifier gave 61 of 65 error-free corpus frames identical. The four misses were reversed arrows and a multi-hop path, where the text order of members differed from the handle order. An arrow-form printer got 64 of 65.
- **Rule found: write a named row inline only when its handle is the next one the text would assign.** Otherwise mention it by name and write it later, in handle order. The one remaining corpus miss was a relationship whose endpoint was a named bracket defined further down; the rule fixed it, and both printers then matched all 65. Including the 30 corpus inputs that have errors (their frames are valid, just partial), both printers match all 95.
- **My generator was wrong twice.** It wrote id-only named nodes inside chains, which a document can only produce as implicit rows at the end of the table, and it wrote named paths that share an anonymous node, which no document can. Frames from those were never going to be handle-exact. I added a generator that writes random documents and lowers them, so every frame is one a document produced, and kept the frame-built generators as the population of frames that did not come from a document.
- **Wrong claim corrected.** I told the user a row without an identifier has one parent. It does not: in `(:A)-[:R]->(:B)<-[:S]-(:C)` the anonymous `B` is a member of both relationships (row 5 is a member of rows 2 and 4). The first printer refused such frames, and the canonical comparison counted parents. Both were redone.
- **Chains.** Two hops that share both endpoints leave the middle node ambiguous. The printer now tries each choice, simulates the order the text numbers rows in, and keeps one that matches. If none does and no anonymous node needs the chain form, it falls back to a bracket.
- **Reordering statements** (forward references) first left 4 of 30,000 frames renumbered, all the same case: a bracket whose members happen to form a chain was written as a chain. The bracket fallback fixed it.

## 5. Findings

The printer and harness are in `scripts/` (about 1,050 lines of Rust; `cargo run --release -- corpus ../../../../conformance`, `-- generated 30000`, `-- values`). Counts are from one run with fixed seeds.

**Pass rates, handle for handle (identical tables):**

| Population | Frames | Arrow-form printer | Bracket-only printer |
|---|---|---|---|
| Conformance corpus, error-free inputs | 65 | 65 | 65 |
| Conformance corpus, inputs with errors | 30 | 30 | 30 |
| Random documents, lowered | 30,000 | 30,000 | 16,124 (1,201 renumbered, 12,675 cannot print) |
| Random documents, statements reordered (forward references) | 30,000 | 30,000 | 16,057 (1,236 renumbered, 12,707 cannot print) |
| Random frames in document order, not from documents | 30,000 | 16,813 (10,159 renumbered, 3,028 cannot print) | 11,782 (6,267, 11,951) |
| Random frames, rows shuffled | 30,000 | 4,444 (18,743 renumbered, 6,813 cannot print) | 4,366 (13,802, 11,832) |

- **Frames that a document produced print and come back identical** with the arrow-form printer, in every case tried: 95 of 95 corpus frames and 60,000 of 60,000 random documents. The arrow form writes a two-node relationship as an arrow, an anonymous path as a chain, and anything else as a bracket.
- **A frame that prints always comes back equivalent.** No printed frame, in any population or mode, lowered to an inequivalent frame. The failures are handle order or "cannot print", never a change of meaning. A frame lowered from printed text is a fixed point: printing it again gave an identical frame in 45,021 of 45,021 (document order), 47,325 and 47,293 (documents), and 41,352 of 41,355 (shuffled). The three exceptions involve a chain that includes a relationship already written elsewhere (a restating arrow), which the document generator does not produce; I did not resolve them. They come back renumbered, not different.
- **Bracket-only printing fails where an anonymous node is shared.** An anonymous middle node of a chain is a member of two relationships, and a bracket can name it only once. That is 12,675 of 30,000 random documents. Reversed arrows with anonymous endpoints also change the order in which rows are numbered. Named rows are not a problem, since a name can be mentioned early and written later.
- **Which frames cannot print.** A frame prints unless an anonymous row has several parents that are not arranged as the shared node of a chain. The 30,000 random documents and the 95 corpus frames all print; the frames that did not were all built, not lowered. `Frame::validate` does not forbid such a frame, and no document can write one.
- **Renumbering-tolerant comparison costs little, and needs no isomorphism search.** A named row is identified by its identifier, and an anonymous row by where it sits: it is reached from a named row or from a parentless anonymous row, and a shared anonymous node is numbered by first visit, so sharing is part of the form. Frames are equivalent when the canonical texts are equal. On the 47,325 document comparisons (average 14 rows) it took about 13 microseconds each, against 0.23 microseconds for exact equality. This handles every case tried but is not proven complete: two parentless anonymous roots with identical structure are ordered arbitrarily, and I have not shown that can matter.
- **Values survive.** 9,037 random non-empty records (every value kind, including big integers, big decimals, tagged strings, ranges, measurements, arrays and maps, with strings holding quotes, newlines, tick marks and non-ASCII text) printed through `gram-value`'s canonical text and lowered to equal values: 0 mismatches.
- **The printer's choice of form never changed the frame.** Bracket and arrow printings of the same frame lowered to equivalent frames in every case where both printed (0 inequivalent). Arrow direction and family are spelling: the frame does not record them.
- **A gap in the corpus.** The corpus has no case where an anonymous node is shared by two hops of a chain: a counter over the 95 frames found none. That shape is what separates the two printers, and it is common in random documents (12,675 of 30,000).

**Not covered:** restating arrows in the input, comments, provenance, byte order marks, documents with more than a few dozen rows, and any timing of the printer itself.

## 6. Conclusion

- **Level 1 can require identical tables, not renumbering.** For a frame that lowering produced, print then lower returned the same table in every case once the printer used the arrow form, so the rule can be stated as: *the printed document lowers to a table equal to the original, row for row.* That is the same position-by-position comparison the corpus already makes (ADR-001 2.2), so ADR-001 3.5's objection never arises for frames from documents. A renumbering-tolerant comparison is still worth defining for frames that did not come from lowering (hand-built, or from another producer); it is cheap and needs no isomorphism search.
- **7.10: add a document printer, and do not ignore placeholder names.** The printer writes a row without an identifier inline at its parent, uses the arrow form for relationships and chains, and mentions a named row by name when its handle is not the next one the text would assign. It fails for a frame that has an anonymous row with several parents outside a chain, and reports why. Frames from documents never hit that case.
- **Pasteable text for RFC-003 §5.2, level 1:** "Level 1 holds when the printed document lowers to a table equal to the original, row for row. This holds for every table a document produced; a table built another way may need a comparison up to renumbering, which is cheap because anonymous rows are identified by where they sit."
- **Pasteable text for §5.1 item 4:** "A document printer writes a row without an identifier inline where its parent lists it, writes relationships and chains in arrow form, and fails with a reason on a table no document could produce."
- **Follow-up work this spike surfaces:** a corpus case for an anonymous node shared by two hops of a chain (ADR-005); a statement in ADR-001 that an anonymous row may have several parents, in a chain only; whether `Frame::validate` should say so; the restating-arrow case behind the three second-trip misses; and whether the document printer belongs in the library or in each implementation (RFC-003 7.4).
