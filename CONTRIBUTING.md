# Contributing

## Setup

- Install stable Rust with `clippy` and `rustfmt`, and run `npm ci` once.
- Start the app with `just run`.

## Checks

- `just test`: backend and frontend checks.
- `just test-backend`: Rust workspace tests via `cargo nextest`.
- `just test-frontend`: Svelte type-check and test script.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D clippy::all` are enforced in CI.

## Coding conventions

### Rust module layout and tests

- Modules use the `module_name/mod.rs` layout, not `module_name.rs`.
- Tests are always kept in a separate `module_name/tests.rs` file, declared
  with `#[cfg(test)] mod tests;` in the parent `mod.rs`. Do not use inline
  `#[cfg(test)] mod tests { ... }` blocks.
- Every `mod.rs` has a sibling `tests.rs`, even when it contains no tests yet.
  The crate root follows the same rule: `src/lib.rs` must have a sibling
  `src/tests.rs` declared with `#[cfg(test)] mod tests;`, even if empty.

### Error handling

- **Typed errors with `thiserror`.** Each layer defines its own
  `#[derive(Debug, Error)]` enum or struct with `#[error("...")]` messages,
  `#[from]` for automatic wrapping, and `#[error(transparent)]` for wrapper
  variants. Use distinct variants for distinct failure modes so callers can
  match on them, and include structured context (`path`, `position`, `limit`,
  `offset`, `length`) in fields rather than only in formatted text.
- **Validate at construction.** Types that enforce invariants (`IdAssertion`,
  `EndpointTemplate`, `EventMap`, `LamportCounter`, `ContentHash`) provide
  fallible constructors or parsers so downstream code can rely on those
  invariants.
- **No panics on untrusted input.** Return `Result` and propagate with `?`.
  `expect`/`unwrap` in production code is permitted only for provably
  impossible internal failures, with a message explaining the invariant (for
  example `"writing to a String cannot fail"` or `"length checked"`). Tests may
  unwrap freely.
- **Bound untrusted input.** Enforce explicit caps on compressed/decompressed
  sizes, nesting depth, and error-body lengths, returning dedicated limit
  errors instead of reading unbounded data (`MAX_EVENT_VALUE_BYTES`,
  `MAX_ERROR_BODY_BYTES`, `MAX_PROVIDER_MESSAGE_CHARS`).
- **Sanitize provider text.** Never embed raw provider response text or
  credentials in errors or logs. Route untrusted provider messages through
  `ProviderMessage::sanitize`, which strips ANSI escapes, control/format
  characters, collapses whitespace, redacts secrets, and bounds length.
- **Classify retryable failures.** Errors that callers may retry expose
  `is_retryable()` and, where applicable, `retry_after()` capped at
  `MAX_RETRY_AFTER`; overall retries are bounded by `TRANSLATION_DEADLINE`.

## Testing

- Cover all features with unit tests first, asserting exact behavior, boundaries,
  and error cases.
- Add property tests where the behavior is general and can be stated as an
  invariant, rather than writing one test per example.
- Run mutation testing from time to time — generally as each feature is
  completed — and use the surviving mutants to find and close gaps in the test
  suite.

Mutation testing is a manual diagnostic tool, not part of CI or `just test`.
Install it with `cargo install --locked cargo-mutants --version 27.1.0`, then use:

- `just mutants <crate>` for a full crate run.
- `just mutants-list <crate>` to preview generated mutants.

Equivalent and non-terminating mutants are recorded in `.cargo/mutants.toml`
with justification.

## Design decisions

See [ARCHITECTURE.md](ARCHITECTURE.md).
