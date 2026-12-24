# Bydyk's everyday commands. Needs https://just.systems.
#
#   just           list the recipes
#   just check     everything a commit checks, on every file
#   just test      the Rust tests
#   just test-frontend, just test-ui    the frontend's unit and browser tests

set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

# List the recipes.
default:
    @just --list --unsorted

# Install the JavaScript dependencies.
install:
    pnpm install

# Run the app with hot reload.
dev:
    pnpm dev

alias pre-commit := check

# Everything a commit checks, on every file (pre-commit).
check:
    pre-commit run --all-files

# Everything a push checks: tests, bindings, dependency audit (pre-push).
check-push:
    pre-commit run --all-files --hook-stage pre-push

# Both of the above: what CI runs.
check-all: check check-push

# The Rust tests; pass arguments on to cargo, e.g. `just test -p engine tasks`.
test *args:
    cargo test --workspace {{ args }}

# The frontend's unit tests (Vitest): layout and other logic that needs no browser.
test-frontend:
    pnpm test:frontend

# The frontend's browser tests (Playwright), against a stand-in for the backend.
# Once, before the first run: pnpm --filter frontend exec playwright install chromium
test-ui *args:
    pnpm test:ui {{ args }}

# Clippy, with warnings as errors.
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# TypeScript and Svelte type check.
types:
    pnpm check

# Prettier and ESLint, without changing files.
lint:
    pnpm lint

# Format everything (Prettier and rustfmt).
format:
    pnpm format

# Audit the Rust dependencies: advisories, licences, sources.
deny:
    cargo deny check

# Regenerate frontend/src/lib/bindings.ts from the Rust commands.
bindings:
    pnpm bindings

# Build installers; `just build --debug` for a debug bundle.
build *args:
    pnpm tauri build {{ args }}
