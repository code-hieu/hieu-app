set dotenv-load

# Run the Tauri app and its frontend dev server.
run:
    npm run tauri dev

# Run GitHub Actions locally in Docker.
ci:
    act push -W .github/workflows/ci.yml -j rust -P ubuntu-24.04=catthehacker/ubuntu:act-24.04

# Run all Rust workspace tests.
test-backend:
    cargo nextest run --workspace --locked

# Run all opt-in live provider smoke tests from .env.
test-live:
    cargo test -p translation --locked --test live_chat_completions --test live_anthropic --test live_gemini -- --ignored --nocapture

# Type-check the frontend and run its test script if configured.
test-frontend:
    npm run check
    npm run test --if-present

# Run backend and frontend checks.
test: test-backend test-frontend

# List generated mutation-test candidates for a backend crate.
mutants-list crate:
    cargo mutants -p {{crate}} --list

# Run mutation testing for a backend crate, forwarding extra cargo-mutants options.
mutants crate *args:
    cargo mutants -p {{crate}} --jobs 4 {{args}}
