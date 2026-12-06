---
id: ADR-011
title: Where Bindings Live, What They Are Called, and How They Are Released
status: accepted
rfcs: [RFC-003]
created: 2026-12-05
---

# ADR-011: Where Bindings Live, What They Are Called, and How They Are Released

## 1. Context

The first language artifacts are a Python wheel (a platform-specific installable file built with PyO3, a Rust library for writing Python extension modules) and one WebAssembly module with JavaScript glue for Node and browsers (ADR-008 2.3). Each is built from the Rust library `gram-frame` and each runs the conformance corpus in its own host. Before either is built, four practical questions need one answer each: which directory builds them, what they are called on PyPI and npm, which version they carry, and how a release publishes them.

What the repository already fixes:

- The root `Cargo.toml` is a workspace with one member, `cli/`. `cargo test --workspace` and `cargo clippy --workspace` in the `rust` CI job build every member, and the `corpus` job lints the conformance files.
- Both crates carry one version and are released together. Pushing a tag `vX.Y.Z` starts `.github/workflows/release.yml`: a `verify` job checks the tag against both `Cargo.toml` files, that the commit is on `main`, and that the `rust` and `corpus` jobs passed; binaries are then built on five runners (Linux x64 and arm64, macOS arm64 and Intel, Windows x64); the crates are published to crates.io by trusted publishing (the registry accepts a token minted for one repository, workflow and environment, so no stored secret is needed) under the protected `release` environment. `RELEASING.md` describes this and says that, before 1.0, a patch release may change the public API.
- The repository is public, so runner minutes are not a constraint.
- Neither `gram-frame` on PyPI nor `@gram-data/frame` on npm exists. The packages the bindings depend on do: `gram-value` 0.2.0 on PyPI (it requires Python 3.10 or later) and `@gram-data/value` 0.2.0 on npm.
- The SPIKE-003 wheel was named `gram-frame-py` and declared `requires-python >=3.9`, which is below the floor of its own dependency.

The decision settles RFC-003 7.4 and 7.5 and part of 7.1.

## 2. Decision

### 2.1 Bindings live in this repository, outside the Cargo workspace

| Directory | Contents |
|---|---|
| `bindings/python/` | The PyO3 crate, `pyproject.toml`, the Python tests and the corpus runner |
| `bindings/wasm/` | The WebAssembly crate, the JavaScript glue and WASI shim, `package.json`, the TypeScript tests and the corpus runner |

Each is a separate Cargo project with its own `Cargo.lock` and a path dependency on the library (`gram-frame = { path = "../.." }`). Each `Cargo.toml` declares an empty `[workspace]` table, as the spike crates did, which makes it its own workspace root, so the root workspace does not change. The library's package `exclude` list gains `bindings/`, so neither binding reaches crates.io inside the library crate. The `rust` and `corpus` jobs are unchanged.

A native port (ADR-008 2.5) is outside this decision; its location is chosen when one is written.

A binding's runner reads the corpus at `conformance/` in the same checkout; the packages do not ship it. Each binding has its own CI job, which builds the artifact, runs the corpus in the host (ADR-008 2.4) and the differential set (ADR-009 2.3).

### 2.2 Names

| | PyPI | npm |
|---|---|---|
| Package | `gram-frame` | `@gram-data/frame` |
| Import | `gram_frame` | `@gram-data/frame` |

The pattern is the one `gram-value` uses: the hyphenated name on PyPI and crates.io, the short name under the `@gram-data` organisation on npm. The name `gram-frame-py` is dropped. The `gram-frame` command keeps its crate name `gram-frame-cli`; the Python package installs no executable.

### 2.3 One version, one tag

The library crate, `gram-frame-cli`, the wheel and the npm package carry the same version, and `release.yml` checks the tag against all four manifests (the two `Cargo.toml` files it checks now, `bindings/python/Cargo.toml` and `bindings/wasm/package.json`). The Python distribution takes its version from `bindings/python/Cargo.toml`: its `pyproject.toml` declares `dynamic = ["version"]` and no static `version` (maturin, the build tool, then reads the Cargo version; the spike's static `version = "0.0.0"` would otherwise win, and the check would pass while the wheel kept an older number). One tag publishes everything. A rule change in the library therefore reaches every language in one release, which is the property ADR-008 2.1 is chosen for. A release of the library that changes nothing a binding exposes still republishes the binding, so the numbers never drift.

Each release states, in its `CHANGELOG.md` entry and in each package's README, the three declarations ADR-008 2.7 requires: the corpus version, the fidelity level and the layers shipped. The corpus has no version of its own; it lives in this repository and every artifact is built from the release tag, so a release's corpus version is its own version, and the declaration says that `conformance/` at tag `vX.Y.Z` was run. The pre-1.0 policy of `RELEASING.md` applies to the packages too.

Dependencies on the property-value package track the range the library crate uses (`gram-value = "0.2.0"`): `gram-value>=0.2.0,<0.3` for Python and `@gram-data/value` `^0.2.0` for npm (the same set of versions under the caret rule before 1.0).

The owner of the repository cuts every release, as now.

### 2.4 The Python wheel

- `requires-python = ">=3.10"`, the floor of `gram-value`.
- Built against the stable ABI (`abi3-py310`, the Python interface that stays valid across interpreter versions), giving one wheel per platform instead of one per platform and interpreter. The SPIKE-003 binding builds with `abi3-py310` without code changes (PyO3 0.25). If a later change cannot use it, the fallback is one wheel per supported interpreter, recorded in an amendment.
- Platforms follow the existing release runners: Linux x64 and arm64, macOS arm64 and Intel, Windows x64. A source distribution is published as well, so other platforms can build; `maturin sdist` bundles the library's sources into it. A build from the source distribution on a machine without the repository is part of the first release's checks.
- The corpus and the differential set run on every platform of the matrix in the release build, and on Linux x64 in ordinary CI.

### 2.5 The WebAssembly package

- Built for `wasm32-wasip1` on `ubuntu-latest`, with `clang` and the Debian `wasi-libc` package installed (the grammar's C code needs its headers; the spike built in 13 seconds).
- One package, with one module, serves Node and browsers (ADR-008 2.3). It contains the `.wasm` module, the ES module glue, the WASI shim for browsers and the type declarations. The module and the wheels are built in CI and are not committed. The first release is ES modules only, with type declarations; a CommonJS entry is added when a consumer asks for one.
- The corpus runs in Node and in Chromium through Playwright, as the spike did.

### 2.6 Publishing

The `release` job order is: `verify`, then the existing crates and binaries, then the wheels and the package, each published by trusted publishing under the `release` environment. A re-run of the whole workflow must be safe at every step:

- **crates.io and npm** skip a version that is already published, as the crates.io steps do now, because a version there is published as a unit.
- **PyPI** skips existing files one by one (the `skip-existing` option of the publishing action), because the version exists as soon as the first of the five wheels and the source distribution arrives, and a failure after that leaves files missing; skipping the whole version would leave the release incomplete.
- **The GitHub Release** is created only if it does not exist, and its assets are uploaded with overwrite. The existing `github-release` job runs `gh release create` unconditionally, so a re-run after any later failure would fail at the start and block every publisher after it; the job is changed in the same pull request that adds the bindings. The `verify` job's list of required CI jobs (now `rust` and `corpus`) gains the two binding jobs, named `python` and `wasm`.

The registry setup is the owner's, done when the first release is prepared:

- **PyPI:** a pending trusted publisher for the project `gram-frame` (PyPI allows registering one before the project exists). To be verified at setup.
- **npm:** the package must exist before trusted publishing can be configured on it, as on crates.io, so the first version is published by hand and the trusted publisher is configured afterwards. To be verified at setup.

### 2.7 Text the host cannot encode

Gram text is Unicode and the library takes UTF-8. A host string can hold sequences that have no UTF-8 encoding: JavaScript and Python strings can contain a lone surrogate (half of a character outside the Basic Multilingual Plane, such as `"\ud800"`, or an emoji cut in half by a slice at a UTF-16 index). A binding does not replace such a sequence and lower the result, because the frame would then describe a document other than the one passed in, with no diagnostic. It refuses the input before lowering, with the host's own error for text that cannot be encoded:

- **npm package:** `lower` throws a `TypeError`.
- **Python wheel:** `lower` raises `UnicodeEncodeError`, which PyO3 raises when it converts the string.

This is a property of the call, not of the document, so it is not a diagnostic and has no code in ADR-003. A binding for another language follows the same rule: input its host cannot encode as UTF-8 is an error of the host's kind, never silently repaired. SPIKE-004 found the divergence (the shared core replaced a lone surrogate, the native port reported it); each binding has a test for it.

## 3. Alternatives Considered

- **A repository per language.** Rejected: a rule change then needs a pull request in each repository and a version agreement between them, each repository needs its own copy of or access to the corpus, and the path dependency on the library becomes a published-version dependency that every library release must wait for.
- **Bindings as workspace members.** Rejected: `cargo test --workspace` and `cargo clippy --workspace` in the `rust` job would build PyO3 and the WebAssembly crate for every contributor, requiring Python development files, and PyO3 would enter the library's `Cargo.lock`. Separate projects keep the library's checks as they are.
- **Independent versions per language, with a compatibility table.** Rejected: the table would be maintained by hand, and a user could not tell from one number which rules a package implements. One version is also what `RELEASING.md` already does for the two crates.
- **One workflow file per language.** Rejected: the `verify` checks and the `release` environment approval would be duplicated, and a tag could publish one registry and not another.
- **Names with a language suffix (`gram-frame-py`, `@gram-data/frame-wasm`).** Rejected: the package is the library as seen from that language, and `gram-value` names its packages without a suffix.
- **Replacing the sequence with U+FFFD, or reporting a diagnostic.** Rejected: replacement hides that the document changed, and a diagnostic needs a document to lower, which does not exist for text that cannot be encoded.
- **A wheel per interpreter version from the start.** Not chosen: it multiplies the matrix by the number of supported Pythons for a 65-line binding. It stays as the fallback in 2.4.

## 4. Consequences

- Neither registry name is reserved by the decision; another party could take `gram-frame` or `@gram-data/frame` before the first release. The owner can publish a placeholder or the first version early.
- A release always publishes five artifact families (crates, binaries, wheels, source distribution, npm package), so a failure in any of them leaves the release partly published. The idempotent steps (2.6) make the re-run safe; they do not make the release atomic.
- Continuous integration for the bindings (wheel builds on five runners; a browser) takes longer than the current jobs, and the Python matrix is only fully exercised on a tag. A platform-specific failure surfaces at release time.
- Linux wheels for the musl C library (`musllinux`), Windows on arm64, and a Python version above those the matrix covers at release time are not decided; RFC-003 7.1 stays open for them. So does the range of Node versions supported, given that Node's WASI support is experimental (ADR-008 4).
- The repository gains toolchains beyond Rust: Python with `maturin` (the build tool for PyO3 packages), and Node. Contributors who do not work on bindings are not affected, because the bindings are outside the workspace.
- Release verification gains manifest checks for two more files; a version bump touches four files, and `RELEASING.md` is updated to say so.
- Where a future language's binding lives (Go, Swift) is not decided here; this layout, `bindings/<language>/`, is the default.

## 5. Related

- RFCs: RFC-003
- ADR-008 (strategy and artifacts), ADR-009 (the differential set each binding runs), ADR-010 (limits a binding inherits)
