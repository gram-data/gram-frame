---
id: ADR-006
title: A Command-Line Tool for Checking and Inspecting Frames
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-006: A Command-Line Tool for Checking and Inspecting Frames

## 1. Context

`gram-frame` is a Rust library: `lower(text)` returns a frame (a flat table with one row per element of a [gram](https://github.com/gram-data/tree-sitter-gram) document), the diagnostics found while building it, and a provenance table of syntax-level facts. Nothing runs it except the test suite. To judge whether the frame's rules hold up on real files, someone has to read a table for a given input, see a diagnostic with its position, and compare the result with another tool, and today each of those means writing a throwaway Rust test.

The gram toolchain already has a command-line entry point to plug into. The `gram` binary (built from the `tree-sitter-gram` repository) offers `gram lint` for parse and semantic errors and dispatches any other subcommand to an executable named `gram-<name>` that it finds on `PATH`, forwarding the arguments and the exit code. `gram extension install <name>` fetches such an executable from the GitHub Releases of a repository listed in a registry (`gram-data/gram-extensions`); `gram-lsp` and `gram-ontology` are installed that way. `gram lint --json` prints diagnostics in a versioned JSON envelope whose Rust types live in the published crate `gram-diagnostics`.

Two forces shape the design:

- **The `gram` binary is expected to move.** It is likely to leave `tree-sitter-gram` for a repository of its own. A tool that is compiled into it, links against its internals, or lives in its source tree would have to move with it.
- **The tool is a testbed first.** Its near-term job is to exercise the frame on arbitrary files and to check its output against the conformance corpus and against `gram lint`. It has to be runnable from a clone without waiting for a release, a registry entry, or a `gram` installation.

The tool serves the parent RFC's goal of conformance testability: it makes the frame and its diagnostics observable for any input. It adds no semantics of its own and resolves no open question of that RFC.

## 2. Decision

### 2.1 An independent executable that `gram` can dispatch to

The tool is an executable named `gram-frame` with subcommands `check` and `table` (2.2, 2.3). It is complete without `gram`: all behavior lives in the executable, and `gram` contributes only the name. Run as `gram-frame check file.gram`, it needs nothing else installed. After it is on `PATH`, or installed through the extension registry, `gram frame check file.gram` runs the same program through `gram`'s existing dispatch. The tool follows the extension conventions (a `gram-<name>` executable, release archives named `<bin>-<target-triple>.<ext>`, exit code forwarded) and uses no `gram` code, configuration, or environment variable. Whether `gram` is built from `tree-sitter-gram` or from a successor repository has no effect on it.

A registry entry (`name = "frame"`, `github = "gram-data/gram-frame"`, `bin = "gram-frame"`) is added to `gram-extensions` when the first release is cut. It is not a precondition for using or testing the tool.

### 2.2 `gram-frame check`

`gram-frame check [PATHS]...` lowers each file and reports the diagnostics of ADR-003. It takes the same inputs and flags as `gram lint`, so the two can be run side by side on the same arguments:

- Paths are files, or directories searched recursively for `*.gram`. Directory entries are visited in lexicographic order, hidden entries and symbolic links are skipped, and a file named on the command line is read even if it is hidden or a link. With no path the tool reads standard input, reported under the path `-`. `-e <text>` checks an inline expression, reported under the path `-e`.
- `--strict` treats warnings as errors.
- `--json` prints the envelope below.

Text output is one line per diagnostic, `<path>:<line>:<column>: <severity>[<code>]: <message>`, followed by an indented line `  help: <help>` with the diagnostic's remediation (ADR-003 2.1). Line and column are 1-based, and the column counts Unicode characters from the start of the line, the unit `gram lint` uses in the `path:line:column` of its reports. Exit status is 0 when nothing at error severity was reported (or nothing at all, under `--strict`), 1 when something was, and 2 for a usage or input error such as an unreadable file. Whenever a frame is built, `check` also runs `Frame::validate` (ADR-001 2.4); a violation is reported as an internal error on standard error and exits with 3, since it means the library produced a malformed table.

JSON output is the `gram lint --json` envelope, schema version 1 (`schema_version`, `tool`, `files[]` of `path` and `diagnostics[]`), with `tool` set to `gram-frame/<version>`. Each diagnostic has `severity` (`error` or `warning`), `message`, `help`, `range` in 0-based line and UTF-16 character positions, and both `rule` and `code` set to the ADR-003 code, as `gram lint --json` sets them. The types come from the `gram-diagnostics` crate, so a consumer that already reads `gram lint --json` reads this without change. The crate is pinned to the same minor version as the `gram` release the tool is tested against, and the pin is raised deliberately. The library reports byte spans, a line, and a byte column; the tool computes the character and UTF-16 columns itself from the span and the source text.

### 2.3 `gram-frame table`

`gram-frame table [PATHS]...` prints the frame, one row per element, with the same input flags as `check`, including `--strict`, which changes only the exit status. It prints the frame even when diagnostics were reported, together with those diagnostics on standard error, because a partial frame is what ADR-003 defines for invalid input. Its exit status follows `check`. A frame belongs to one document, so output is per file: `text` prints a `==> <path> <==` line before each file's table, `json` holds one entry per file, and `gram` accepts exactly one input and treats more as a usage error (exit 2).

`--format` selects the output:

- `text` (default): an aligned table of `row`, `class`, `id`, `labels`, `props`, `members`, in the columns of ADR-001 2.1.
- `gram`: the expected-frame notation of the conformance corpus (ADR-005 2.2): the header record, then one pattern per row in row order, anonymous rows named `anon-<row>`, and `anon-0` for a member that is the frame row. Identifiers that are not plain symbols are written in backticks. If the document defines an identifier beginning with `anon-`, the notation cannot represent it, and the command exits 2 with a message saying so. Its output for an input is what that input's `frame.gram` should contain, which makes it the way to author a new corpus case.
- `json`: `{"schema_version": 1, "tool": ..., "files": [{"path": ..., "rows": [...]}]}`, each row with `row`, `id` (or null), `class`, `labels`, `props`, and `members`. A record is a string holding its gram text (the canonical text of `gram-value`), since the table's property values have no JSON mapping of their own.

`--provenance` adds the provenance columns to `text` and `json`: the row's byte span (`span`), its `spelling`, and, where present, `arrow` (family and direction) and `label_separators`, with the names and values of ADR-004. The `gram` format never carries provenance, since the corpus form does not.

### 2.4 Packaging and layout

The repository becomes a Cargo workspace. The root package stays the `gram-frame` library, with its dependency set unchanged. A second package in `cli/`, named `gram-frame-cli`, builds the binary `gram-frame` and depends on the library by path and version; it adds the command-line parsing, JSON, and `gram-diagnostics` dependencies. The CLI uses only the library's public API: `lower`, `Frame`, `Provenance`, and the diagnostic types. The corpus-notation printer of 2.3 lives in the CLI package; it moves into the library only if another consumer needs it.

The CLI package can therefore be lifted into its own repository by moving the directory and replacing the path dependency with a version, with no change to its code. The library has no dependency on the CLI.

### 2.5 Testing

The CLI's integration tests run the built binary over the whole corpus. For each case that the library passes, `table --format gram` on the case's `input.gram` must read back, under the runner's rules for `frame.gram`, as the same rows as the case's expected frame, and `check --json` must report the case's expected diagnostics, with each expected byte span converted to line and UTF-16 character by an independent implementation of the rule in 2.2, so that the conversion is itself tested. This checks the printer, the position conversion, and the exit codes against the corpus, and keeps the `gram` output from drifting from the notation ADR-005 defines. A few further tests cover input handling (standard input, `-e`, directories) and the exit codes.

## 3. Alternatives Considered

3.1. **A `frame` subcommand built into `gram`.** Rejected: `gram` would depend on `gram-frame`, which depends on `tree-sitter-gram`, so the repository that holds `gram` today would depend on a crate that depends on it, and the subcommand would have to move with `gram`. Dispatch to an executable gives the same command line without either coupling.

3.2. **A binary in the `gram-frame` package behind a `cli` feature.** Rejected: one package then carries the library's version and the CLI's dependencies together, and moving the CLI out later means splitting a published package. A separate package costs one more directory and removes that.

3.3. **Examples or a test harness run with `cargo run --example`.** Rejected: they cannot be installed, give no stable output format to compare against another tool, and exercise none of the input handling, JSON, or exit-code behavior that a user of the frame would meet.

3.4. **A language server instead of a command-line tool.** Not a replacement: an editor integration needs the same diagnostics and positions, so the CLI's conversions are reusable, but a server is a larger deliverable that the near-term validation does not need. It is a separate decision.

3.5. **Depending on `gram-data`, the library behind `gram lint`, for file walking and output.** Rejected: it ties the tool to the repository that is expected to move and adds a second grammar-level dependency, for conveniences that a few lines of directory traversal replace.

3.6. **A new diagnostics JSON schema for `gram-frame`.** Rejected: `gram lint --json` already defines an envelope and a published crate for it, and sharing it lets existing consumers read the output and lets the two tools' results be diffed directly.

3.7. **Putting `check` under the name `lint`.** Rejected: `gram lint` already exists and is built in, so `gram frame lint` and `gram lint` would give different results for one input, and the dispatch rules give built-in commands precedence with no way to select between the two. The frame's checks are also a different set: they are ADR-003's codes, not `gram lint`'s.

## 4. Consequences

- The frame can be run on any file today (`cargo run -p gram-frame-cli -- check file.gram`) without a release, and its output can be compared with `gram lint` on the same input.
- `table --format gram` makes new corpus cases cheap to write, and the corpus-backed tests keep the printer honest. A bug in the printer shows as a corpus failure instead of a silent misprint.
- `gram-frame check` and `gram lint` can disagree on a file. They apply different rules: one known difference is a header record with a syntax error, which the frame reports only as a syntax error. Finding such differences is what running the two side by side is for. The documentation says that `check` does not replace `lint`.
- The name `gram-frame` now means the project, the library, and the executable. The package for the executable is `gram-frame-cli` to keep the crates distinguishable; documents say "the `gram-frame` command" for the executable.
- Computing character and UTF-16 columns in the CLI keeps the library's spans as they are, and every consumer that needs those columns repeats the computation. If a second consumer appears, a helper belongs in the library.
- The JSON `rule` and `tool` values and the table schema are public once released. Changing them after the first release needs a schema version bump.
- Follow-up work: the registry entry and release workflow for the executable (2.1), a decision on whether `gram lint` should call the library directly once both settle, and the language server of 3.4.

## 5. Related

- RFCs: RFC-001
- ADR-001 (the table columns the `table` command prints, and `Frame::validate`), ADR-003 (the diagnostics `check` reports), ADR-004 (the provenance behind `--provenance`), ADR-005 (the corpus notation printed by `--format gram` and the corpus the tests run against).
