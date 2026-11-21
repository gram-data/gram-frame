---
name: "adr-create"
description: "Create or update an Architecture Decision Record: the technical HOW for one decision, always linked to one or more parent RFCs. Never writes implementation code itself."
argument-hint: "Reference one or more parent RFCs (RFC-NNN[, RFC-MMM, ...]) plus the decision to record, or 'update ADR-005 ...' to revise"
compatibility: "Requires design/adr/ directory (created automatically on first use) and at least one existing parent RFC in design/rfc/"
metadata:
  author: "related-web"
user-invocable: true
disable-model-invocation: false
---

## User Input

```text
$ARGUMENTS
```

You **MUST** consider the user input before proceeding (if not empty). If empty, ask the user which parent RFC(s) this decision belongs to and what the decision is.

## Purpose

An ADR elaborates the technical **HOW** for one architecturally-significant decision: context, the decision itself, alternatives considered and rejected, and consequences. It is concrete enough to implement from, in the core package or an integration module. This is the Develop half of the double-diamond — diverge across options, converge on one, in a single document.

**Scope guard**: this skill only creates/updates the ADR file. It **never** writes implementation code or touches any integration module. Handing an ADR to implementation is a separate, explicit step the user takes later.

## Voice and audience

Write for a competent engineer who has just found the project: fluent in the general problem domain, but with no knowledge of its history, its files, or any sibling document. An ADR carries more project-specific detail than an RFC by design, so name that detail rather than assuming it — a reader meeting `SolveResult` or `ExtractedCsp` for the first time needs one clause saying what it is. If the project's `design/adr/README.md` states an audience, prefer that — it's more specific.

Design documents drift toward being written for their own authors, which reads to everyone else like overhearing a private argument. Four rules, in priority order:

1. **The topic is the grammatical subject — not the project, not the document.** Write about components, data shapes, constraints, failure modes. Not about "this project," "this ADR," "this subsection," or "the omission." Meta-talk ("this section decides…", "as discussed above") is navigation, not content: one pointer where a reader genuinely needs it, never as a substitute for saying the thing.

2. **Context opens on the forces, not the paperwork.** Name the technical situation and what makes a decision necessary before citing the parent RFC or any sibling ADR. Self-check: strip every `§`-reference and document number out of section 1. If what remains no longer explains why a decision is needed, rewrite it.

3. **Never defend a choice against an objection nobody raised.** Two constructions look identical and are not:
   - *Contrastive* — draws a boundary, carries information: "a callable tool, not the system itself." Keep these.
   - *Defensive* — answers an imagined accusation: "deliberate rather than stylistic," "economical rather than careless," "not just a hypothetical." Cut these. State the decision and let it stand.

   The tell: the negated half names a *fault* ("careless," "stylistic," "arbitrary," "a strawman") instead of a real alternative. In Alternatives Considered, "Rejected: <specific reason>" is complete — a rejected option needs a reason, not a rebuttal of imagined pushback.

4. **Context and Consequences are evidence, not confession.** Argue from artifacts: a file, a quoted line, a benchmark, an observed failure, a cost being paid now. Consequences should state trade-offs and follow-up work plainly ("this leaves X unhandled; see <parent RFC> open question N") without either apologizing for them or pre-justifying them.

Cross-references are navigation, never load-bearing: every sentence must still parse and mean the same thing with its `(§2.3)` parenthetical removed.

## Outline

1. **Require a non-main branch before making any changes**:
   - Run `git branch --show-current` and `git status --porcelain` (skip this whole check silently
     if not inside a git repository).
   - Determine the repository's main branch: prefer the short name from
     `git symbolic-ref refs/remotes/origin/HEAD`; fall back to `main` if that's unavailable.
   - If the current branch **is not** the main branch, proceed — this applies to both create and
     update.
   - If the current branch **is** the main branch and the worktree is **clean**, create and switch
     to a feature branch automatically, then continue on it. Derive a short, descriptive,
     kebab-case name from the user's request (2-4 words, prefixed `adr-`, for example
     `adr-conformance-corpus` or `adr-element-classification`); avoid dates, ticket numbers and
     generic names such as `design` or `changes`. Report the branch that was created.
   - If the current branch **is** the main branch and the worktree is **dirty** (any staged,
     unstaged or untracked output from `git status --porcelain`), **STOP** — do not create,
     switch or edit anything, because creating an ADR here could mix unrelated work into the new
     branch or leave it behind on the main branch. Tell the user the main branch has uncommitted
     work and ask how to proceed, offering:
     1. Stash the work, create the ADR branch, and reapply it there (the usual choice when the
        changes belong with the ADR work or are simply in progress).
     2. Commit or otherwise settle the existing work on the main branch first, then re-invoke
        `/adr-create`.
     3. Create the ADR branch anyway and carry the dirty work with it, if the user confirms the
        changes belong in the ADR's PR.
     Whichever they choose, continue only after their answer; never discard work.

2. **Resolve the parent RFC(s) — at least one required**:
   - Scan `$ARGUMENTS` for **all** `RFC-<N>` references (not just the first) — bare, zero-padded, filename, or `@design/rfc/RFC-003-*.md` path form.
   - Resolve each against `design/rfc/` (normalize numeric padding when matching).
   - **If no RFC reference is found, or none resolve to an existing file: STOP.** Do not create the ADR. Tell the user: an ADR must reference at least one existing parent RFC. If none exists yet, run `/rfc-create` first; otherwise list the RFCs found in `design/rfc/` and ask which one(s) this decision belongs to.
   - If a reference is found but doesn't resolve, tell the user and stop rather than silently dropping it — don't proceed with only the references that did resolve.
   - It's normal and expected for a decision to serve more than one RFC (e.g. shared infrastructure like a snapshot format that several framework integrations depend on) — resolve and keep all of them, don't ask the user to pick just one.

3. **Determine create vs. update** for the ADR itself, using the same `ADR-<N>` resolution logic (bare/zero-padded/filename/`@`-path) against `design/adr/` as `rfc-create` uses for RFCs.

4. **For create**: determine the next sequential number.
   - `mkdir -p design/adr` if it doesn't exist.
   - Scan `design/adr/` for `ADR-(\d+)-*.md`, take the max, add 1, zero-pad to 3 digits.
   - Generate a concise short name (2-4 words, kebab-case) for the decision.
   - Target file: `design/adr/ADR-<NNN>-<short-name>.md`.

5. **Write the ADR** with this structure:

   ```markdown
   ---
   id: ADR-<NNN>
   title: <Title>
   status: proposed
   rfcs: [RFC-<NNN>]
   created: <DATE>
   ---

   # ADR-<NNN>: <Title>

   ## 1. Context

   Technical context, constraints, and forces at play — elaborates on the parent RFC's high-level approach with the specifics needed to build it. Per "Voice and audience" rule 2, open on the forces themselves; the parent RFC reference belongs after a reader knows what is being decided and why.

   ## 2. Decision

   The specific technical decision. Concrete enough to implement from: name the components, data shapes, interfaces, or approach precisely. If the decision has more than one genuinely distinct facet (e.g. format, location, and a migration/seeding plan), break this section into numbered `### 2.1 ...`, `### 2.2 ...` subsections rather than one flat block — same convention as the RFC template's section 5.

   ## 3. Alternatives Considered

   Technical options evaluated and why each was rejected.

   ## 4. Consequences

   Trade-offs, risks, and follow-up work this decision implies.

   ## 5. Related

   - RFCs: RFC-<NNN>[, RFC-<MMM>, ...]
   ```

   Number every top-level `##` section sequentially (renumber if a section is later removed for not applying), matching the RFC template's convention — this keeps cross-references from other ADRs, RFCs, or spec.md unambiguous.

6. **Link back to each parent RFC**: for every resolved RFC, append this ADR's id to that RFC's `adrs:` front-matter list (if not already present), and to its `## ADRs` body section. An RFC's `adrs:` list may already contain other ADRs unrelated to this one — only add, never remove or reorder.

7. **For update**: apply requested edits directly (e.g. status transitions `proposed` → `accepted` / `rejected` / `superseded`).

8. **Maintain the index**: `design/adr/README.md` holds a living index table (`ADR | Title | Status | RFCs`).
   - If `design/adr/README.md` doesn't exist yet, create it (format doc + an empty index table) before continuing.
   - Create: append a new row for this ADR, its `RFCs` column listing every parent RFC.
   - Update: refresh this ADR's existing row in place — don't duplicate or reorder other rows.
   - Also refresh this ADR's entry in each parent RFC's `design/rfc/README.md` index row (its `ADRs` column) to include this ADR's id.

## Completion Report

Report:
- The ADR file path (created or updated) and its parent RFC(s).
- Its `status`.
- If newly created and status is accepted-enough to build: suggest the next step — implementing it in the relevant package or integration module, citing `ADR-<NNN>` in the commit or PR.
