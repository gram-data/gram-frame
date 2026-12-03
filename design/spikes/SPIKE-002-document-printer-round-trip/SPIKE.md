---
id: SPIKE-002
title: Document Printer Round Trip
status: planned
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

_(dated entries kept during the work)_

## 5. Findings

_(filled in once the spike concludes)_

## 6. Conclusion

_(filled in once the spike concludes)_ The recommendation covers how to state level 1 in RFC-003 (handle-for-handle, or up to renumbering with a stated comparison), the answer to 7.10, and any change the printer needs to the rules of the frame.
