# Project Notes

## Application

- Simple axum-based web service returning country capitals from MongoDB.
- All logic in `src/main.rs`; async runtime driven by `tokio`.
- Exposes `GET /ping` (returns `{ "response": "pong" }`) and `GET /capitals/{country}`.
- Country lookup normalizes input casing before querying MongoDB.
- MongoDB connection string via `MONGODB_URI` (defaults to `mongodb://localhost:27017`).
- Primary collection constant resolves to `countries_capitals.capitals` in production builds and `countries_capitals.rust_jobs_test` when compiled for tests.

## Testing

- Unit tests cover country-name normalization helper.
- Integration test (`tests/integration.rs`) spins up the router against temporary `rust_jobs_test` collection, seeds documents, exercises happy-path and not-found cases, and drops the collection on teardown.
- Full suite passes locally with `cargo test`; coverage can be generated with `cargo llvm-cov` after installing `cargo-llvm-cov` and adding `llvm-tools-preview`.

## Workflows

- Workflow specs captured separately; implementation deferred to next phase.

## Workflow TODO (draft)

- [ ] Finalize workflow split (`ci.yml`, `lint.yml`, `security.yml`, `coverage.yml`, `publish.yml`) and confirm triggers per spec before authoring YAML.
- [x] Adopt `rust-toolchain.toml` pinning `stable` and installing `rustfmt`, `clippy`, and `llvm-tools-preview` across jobs.
- [ ] Provision MongoDB service image (target `mongo:7`) for CI/coverage jobs; reuse `MONGODB_URI` pointing at service and rely on `CAPITALS_COLLECTION_NAME` test override.
- [ ] `ci.yml` plan:
  - Matrix across `ubuntu-latest`, `macos-latest`, `windows-latest`.
  - Steps: checkout → toolchain setup → restore/cache Cargo dirs → spin up Mongo service → run `cargo test`.
  - Upload test logs on failure for easier triage.
- [ ] `lint.yml` plan:
  - Separate jobs for `cargo fmt -- --check`, `cargo clippy -- -D warnings`, `typos` (via `crate-ci/typos` or cargo install), and `markdownlint` (via `actionshub/markdownlint`).
  - Share Rust toolchain/caching setup where relevant.
- [ ] `security.yml` plan:
  - Schedule + push/PR triggers.
  - Install/run `cargo-deny` (add config if needed) and `cargo audit` with advisories update.
- [ ] `coverage.yml` plan:
  - Install `cargo-llvm-cov`, enable Mongo service.
  - Generate LCOV + HTML reports; collect as artifacts.
  - Upload LCOV to Codecov—require maintainers to set `CODECOV_TOKEN` (per [Codecov docs](https://docs.codecov.com/docs/adding-the-codecov-token)).
- [ ] `publish.yml` plan:
  - Trigger on `push` to `main` when `Cargo.toml` version changes.
  - Steps: run checks, execute `cargo release --workspace --no-confirm` (or tailored script) to tag + `cargo publish`.
  - Build multi-platform artifacts (Linux/macOS/Windows) via `cargo dist` and upload release assets.
  - Require `CARGO_REGISTRY_TOKEN` secret and any signing keys if added later.
- [ ] `git-cliff` integration:
  - Configure cliff template; run changelog generation as part of release workflow (manual approval or pre-release job).
  - Store generated changelog entries in release artifacts / ensure README mentions automation.
- [ ] Documentation/supporting updates:
  - Keep README/GitHub docs in sync (secrets list, workflow overview).
  - Note manual steps for maintainers (Codecov token, crates.io token, release approvals).
