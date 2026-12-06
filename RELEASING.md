# Releasing

How to publish a new version of `gram-frame` (library crate) and `gram-frame-cli` (CLI crate + GitHub Release binaries for `gram extension install frame`).

The two workspace crates, the Python wheel (`gram-frame` on PyPI) and the npm package (`@gram-data/frame`) share one version and are released together by pushing a tag `vX.Y.Z` (ADR-011).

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

4. **PyPI (Python wheel `gram-frame`):** register a pending trusted publisher for the project `gram-frame` on PyPI (PyPI allows this before the project exists). Repository `gram-data/gram-frame`, workflow `release.yml`, environment `release`. The first tag then creates the project. Verify the steps against PyPI's current pages when you set it up (ADR-011 2.6).
5. **npm (`@gram-data/frame`):** npm allows trusted publishing only for a package that exists, so publish the first version by hand from a build of the tag (`cd bindings/wasm && npm ci && npm run build && npm publish --access public`, logged in to an account that can publish under `@gram-data`), then configure the trusted publisher on the package: repository `gram-data/gram-frame`, workflow `release.yml`, environment `release`. The trusted-publishing step of `publish-npm` needs npm 11.5.1 or later and skips a version that already exists, so the tag that follows the manual publish does not fail on it. Verify against npm's current pages when you set it up (ADR-011 2.6).

## Versioning before 1.0

While `relate-gram` is the one known consumer, a patch release (0.1.x) may change the public API and reported values: new public fields or types, and changed `line`/`column`, `message` or `help`. Every such change is listed in `CHANGELOG.md` under Added or Changed. Consumers that need stability pin an exact version (`=0.1.2`) and read the changelog before bumping.

Two things hold across patch releases: the corpus (`conformance/`) changes only by adding cases or by an ADR amendment, and diagnostic `code` strings and byte `span`s are not renamed or re-based without an ADR. A second consumer, or a declared stable API, ends this policy and moves breaking changes to minor releases.

## Cutting a release

1. Bump `version` in `Cargo.toml`, `cli/Cargo.toml` (including the `gram-frame` dependency version there), `bindings/python/Cargo.toml`, `bindings/wasm/Cargo.toml` and `bindings/wasm/package.json` (and the matching entries in `Cargo.lock`, `bindings/python/Cargo.lock`, `bindings/wasm/Cargo.lock` and `bindings/wasm/package-lock.json`), and update `CHANGELOG.md` with the conformance declaration of ADR-008 2.7 (corpus version = the release tag, fidelity, layers). `verify` fails the release if any of the five differs from the tag.
2. Verify locally:
   ```sh
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo test --doc
   cargo publish --dry-run -p gram-frame
   # the bindings, each in its own directory (their READMEs list the prerequisites)
   (cd bindings/python && maturin develop --release && pytest)
   (cd bindings/wasm && npm ci && npm run build && npm test)
   ```
3. Merge to `main` and wait for CI (`rust`, `corpus`, `python` and `wasm`) to pass.
4. Tag the merge commit and push the tag:
   ```sh
   git tag v0.1.0 && git push origin v0.1.0
   ```
5. Approve the `release` environment jobs in GitHub Actions:
   - `build-binaries` compiles `gram-frame-<target-triple>.<tar.gz|zip>` archives for macOS, Linux, and Windows.
   - `github-release` creates the GitHub Release with all archives and `SHA256SUMS.txt`.
   - `build-wheels` builds the Python wheel (stable ABI, one per platform) on the five runners and runs the corpus on each; `build-sdist` and `build-npm` build the source distribution and the npm package.
   - `publish-pypi` and `publish-npm` publish them by trusted publishing; PyPI skips files that exist, npm skips an existing version. `github-release` creates the release only if it is absent, so a re-run of the workflow is safe.
   - `publish-crates` publishes `gram-frame` and `gram-frame-cli` to crates.io (skipping any version already published).
