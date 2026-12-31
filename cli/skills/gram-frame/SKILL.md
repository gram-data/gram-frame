---
name: gram-frame
description: Check gram notation (.gram files) with the frame's semantic rules and inspect how a document lowers to elements. Use this skill when writing, editing, or validating gram files, when a gram document has a duplicate identifier, an undefined reference, or a conflicting relationship, and whenever `gram-frame` prints a diagnostic.
version: {{version}}
compatibility: Requires the gram-frame command (`gram-frame --version`).
---

# gram-frame

`gram-frame` reads a gram document, resolves its identifiers, and reports the problems that syntax alone does not show. It also prints the **frame**, the flat table of elements the document means. Use it after you write or change `.gram` text. For the syntax of gram itself, use the `gram` skill.

## Check a document

```bash
gram-frame check file.gram          # a file, or a directory searched for *.gram
gram-frame check -e '(a)-[:K]->(b)' # an inline expression
cat file.gram | gram-frame check    # standard input
```

Silence means no diagnostics. Each diagnostic is two lines:

```text
file.gram:31:5: error[duplicate-definition]: "a" is already defined
  help: "a" was first defined on line 25. To refer to it, write only the identifier; to define another element, use a different identifier.
```

- **Read the `help:` line and apply it**, then run the check again. Every diagnostic has one.
- A diagnostic can add `  related:` lines naming other places in the text, such as where an identifier was first defined. Open those lines before editing.
- Exit status: `0` no errors, `1` an error was reported, `2` a usage or input problem (an unreadable file), `3` an internal error (report it).
- A warning does not fail the exit status. Add `--strict` to fail on warnings too.
- Add `--profile property-graph` to also enforce the built-in strict property-graph subset (dot-namespaced `pg.*` codes).
- `--json` prints the same diagnostics as `gram lint --json` does (`rule` and `code` are the code above, `range` is 0-based line and UTF-16 character, `help` is the help text)). Where a diagnostic has them it also carries `focus_range` (the identifier at fault), `related` (other locations, each `{message, range}`), and `dropped` (how the dropped element was written: `node`, `arrow`, `bracket`, `path` or `annotation-shorthand`).

## The rules the diagnostics enforce

- **A definition carries content**: labels, a record `{...}` (even an empty one), or members. `(a:Person)` and `(a {})` define `a`.
- **A bare appearance carries only an identifier**: `(a)` restates or refers to an element. After `(a:Person)`, a later `(a)` refers to it. A top-level `(a)` with no definition declares `a` as a node without complaint.
- **Identifiers are document-wide.** Define each identifier once, wherever it appears, including inside brackets and relationships. A second definition with content is an error.
- **A forward reference is fine.** `(a)-[:K]->(b)` followed later by `(b:Person)` resolves `b` to the later definition.
- **A reference inside a relationship or a bracket must resolve to something.** An undefined one inside an arrow becomes an implicit node and a warning. An undefined bare member of a bracket is an error.
- **A bare arrow may restate a pattern** with the same endpoints: after `(a)-[r:K]->(b)`, writing `(a)-[r]->(b)` is fine; `(a)-[r]->(c)` is an error.
- **The frame is graph-neutral.** Every row holds `id`, `labels`, `props`, and ordered `members`; graph classes (`node`, `annotation`, `relationship`, `path`, `sub-graph`) are a derived view (`table --graph`).
- **The frame is not a tree.** `members` are row numbers, so one row can be a member of several rows (two relationships that share a node, or `[x | a]` and `[y | a]`) and can be listed twice by one row (a self-loop). The only containment rule is that no row contains itself, which is `containment-cycle`; the other table invariants (in-range member numbers, a memberless row 0) still hold. When you read a table, follow row numbers rather than assuming each row has one parent, and do not expect a member's row number to be higher or lower than its container's.

## Diagnostics and the usual fix

| Code | Severity | Usual fix |
|---|---|---|
| `syntax-error` | error | Look for a missing or extra bracket, parenthesis, brace, comma or colon at or just before the position. A tag must touch its string (``md`x` ``, not ``md `x` ``), an opening fence line takes no comment, and `/**/` is not a comment. |
| `missing-token` | error | Insert the token named in the message. |
| `duplicate-definition` | error | Write only the identifier to refer to the element, or use a different identifier for a new one. |
| `duplicate-key` | error | Remove or rename the repeated key; a record or map allows each key once. |
| `invalid-value` | error | Rewrite the property value as a number, string, boolean, range, array, map, or tagged string. |
| `unresolved-member` | error | Define the identifier elsewhere, or fix its spelling. |
| `unresolved-reference` | warning | Define the element with its labels or properties, such as `(b:Label)`, or fix the spelling; an implicit element was created. |
| `endpoint-conflict` | error | Repeat the arrow with its original endpoints, or give it a new identifier. |
| `containment-cycle` | error | Remove a member so no element contains itself. |
| `nesting-too-deep` | error | A pattern is nested more than 256 levels deep. Flatten the document: write a tree with relationships, a sequence as a literal list, or define inner elements at the top level and refer to them by identifier. The pattern and every element that contains it are dropped. |

## Inspect the frame

```bash
gram-frame table file.gram                     # one row per element
gram-frame table --graph file.gram             # add derived graph classes
gram-frame table --provenance file.gram        # add spans, spelling, arrows and their brackets
gram-frame table --provenance --format json file.gram   # also comment_spans and string_spans per file
gram-frame table --format json file.gram
gram-frame table --format gram file.gram       # the corpus notation, one pattern per row
```

Row 0 is the frame itself: its record is the document's leading `{...}` header. A row with no members is an atomic pattern, one member (provisionally an annotated pattern, ADR-012 4.4), two or more a general pattern; `--graph` refines these into the graph classes. Check that classes, labels, properties and members are what you meant, especially after a diagnostic dropped an element. Diagnostics go to standard error, and the table still prints.

`--format gram` names anonymous rows `anon-<row>` and refuses a document that defines an identifier starting with `anon-`.

## Related

- `gram-frame check` and `gram lint` apply different rules; run both when validating.
- `gram-frame skill check` reports whether this installed copy matches the command.
