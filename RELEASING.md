# Releasing

How to publish a new version of `gram-frame` (library crate) and `gram-frame-cli` (CLI crate + GitHub Release binaries for `gram extension install frame`).

Both workspace crates share one version and are released together by pushing a tag `vX.Y.Z`.

## One-time setup (repository owner)

1. **GitHub environment:** Create a protected environment named `release` in repository settings with yourself as a required reviewer.
2. **First crates.io publish (manual):** crates.io only allows configuring trusted publishing for an existing crate. Publish `0.1.0` once by hand:
   ```sh
   cargo publish -p gram-frame
   # Wait ~30s for crates.io index propagation, then:
   cargo publish -p gram-frame-cli
   ```
   Then configure trusted publishers on crates.io for both `gram-frame` and `gram-frame-cli`:
   - Repository: `gram-data/gram-frame`
   - Workflow: `release.yml`
   - Environment: `release`
3. **`gram-extensions` registry:** After `v0.1.0` binaries are published on GitHub Releases, add the extension entry to `gram-data/gram-extensions/registry.toml`:
   ```toml
   [[extension]]
   name = "frame"
   description = "Check gram files and inspect their frames"
   github = "gram-data/gram-frame"
   bin = "gram-frame"
   ```

## Versioning before 1.0

While `relate-gram` is the one known consumer, a patch release (0.1.x) may change the public API and reported values: new public fields or types, and changed `line`/`column`, `message` or `help`. Every such change is listed in `CHANGELOG.md` under Added or Changed. Consumers that need stability pin an exact version (`=0.1.2`) and read the changelog before bumping.

Two things hold across patch releases: the corpus (`conformance/`) changes only by adding cases or by an ADR amendment, and diagnostic `code` strings and byte `span`s are not renamed or re-based without an ADR. A second consumer, or a declared stable API, ends this policy and moves breaking changes to minor releases.

## Cutting a release

1. Bump `version` in `Cargo.toml` and `cli/Cargo.toml` (including the `gram-frame` dependency version in `cli/Cargo.toml`) and update `CHANGELOG.md`.
2. Verify locally:
   ```sh
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo test --doc
   cargo package --dry-run -p gram-frame
   ```
3. Merge to `main` and wait for CI (`rust` and `corpus`) to pass.
4. Tag the merge commit and push the tag:
   ```sh
   git tag v0.1.0 && git push origin v0.1.0
   ```
5. Approve the `release` environment jobs in GitHub Actions:
   - `build-binaries` compiles `gram-frame-<target-triple>.<tar.gz|zip>` archives for macOS, Linux, and Windows.
   - `github-release` creates the GitHub Release with all archives and `SHA256SUMS.txt`.
   - `publish-crates` publishes `gram-frame` and `gram-frame-cli` to crates.io (skipping any version already published).
