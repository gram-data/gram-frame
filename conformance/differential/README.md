# The shared differential document set

`documents.jsonl` holds 10,000 random gram documents, one JSON string per line (about 1.5 MB). Every implementation of the frame that wants to declare the error-exact conformance class (ADR-008 2.5, ADR-009 2.3) lowers each document with itself and with the reference for its language, and compares frames and diagnostics. No implementation generates documents of its own.

| | |
|---|---|
| Generator | `examples/differential_documents.rs` in the `gram-frame` crate (`cargo run --example differential_documents`) |
| Seed | `0x6772616d0001` |
| Documents | 10,000 |
| SHA-256 | `89be4788ac71424a936d8b5faacd7262853595d06081baba175a3daa3f215624` |

The digest is the name of the set. A release of a port or binding names the set it ran by this digest and by the commit of this repository.

## What the documents contain

Identifiers come from a pool of 8, so duplicates, restating arrows and unresolved references are common, and most documents have an error. Every literal form of the property-value specification appears (decimal, octal, hexadecimal, negative, `-0`, big integers and decimals, escapes, single-quoted, backtick and fenced strings, symbols, measurements, ranges, arrays, maps with repeated keys, tagged strings). Shapes: nodes, brackets, annotations, header records, chains of one to three hops with every arrow direction, anonymous nodes, and members that are references, nodes, relationships and brackets. About 10% of documents contain non-ASCII text, 1% begin with a byte-order mark, 2% use CRLF line endings and 5% are cut off at a random character. Brackets nest at most 3 levels, far below the nesting limit of ADR-010.

## Changing the set

`tests/differential_set.rs` fails when this file and the generator disagree, when the digest above is stale, or when a promised form or shape no longer appears. To change the set: edit the generator, run it, put the new digest in the table above, and announce the new set to every implementation that runs it.
