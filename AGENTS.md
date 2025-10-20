# Project Notes

## Application

- Simple axum-based web service returning country capitals from MongoDB.
- All logic in `src/main.rs`; async runtime driven by `tokio`.
- Exposes `GET /ping` (returns `{ "response": "pong" }`) and `GET /capitals/{country}`.
- Country lookup normalizes input casing before querying MongoDB.
- MongoDB connection string via `MONGODB_URI` (defaults to `mongodb://localhost:27017`).
- Primary collection is `countries_capitals.capitals`; override via `CAPITALS_COLLECTION`.

## Testing

- Unit tests cover country-name normalization helper.
- Integration test (`tests/integration.rs`) spins up the router against temporary `rust_jobs_test` collection, seeds documents, exercises happy-path and not-found cases, and drops the collection on teardown.
- Full suite passes locally with `cargo test`; coverage can be generated with `cargo llvm-cov` after installing `cargo-llvm-cov` and adding `llvm-tools-preview`.

## Workflows

- Workflow specs captured separately; implementation deferred to next phase.
