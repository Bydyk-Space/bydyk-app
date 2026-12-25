# Bydyk's everyday commands. Needs https://just.systems.
#
#   just           list the recipes
#   just check     everything a commit checks, on every file
#   just test      the Rust tests
#   just test-frontend, just test-ui    the frontend's unit and browser tests
#   just release 1.2.3   bump the version, tag and push: see docs/releasing.md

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
    pre-commit run cargo-deny --all-files --hook-stage pre-push

# Regenerate frontend/src/lib/bindings.ts from the Rust commands.
bindings:
    pnpm bindings

# Build installers; `just build --debug` for a debug bundle.
build *args:
    pnpm tauri build {{ args }}

# Runs from a clean `main` that matches GitHub and whose CI passed; the tag
# starts the release workflow. Needs gh and jq. See docs/releasing.md.
# Release a version (`just release 0.2.0`): set it everywhere, commit, tag, push.
[confirm("Set the version, commit, tag and push to GitHub?")]
[unix]
release version:
    #!/usr/bin/env bash
    set -euo pipefail
    version='{{ version }}'
    tag="v$version"
    fail() { echo "release: $*" >&2; exit 1; }

    [[ $version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] \
        || fail "'$version' is not a version like 1.2.3 (without a leading v)"
    [[ $(git branch --show-current) == main ]] || fail "switch to main first"
    [[ -z $(git status --porcelain) ]] || fail "commit or stash your changes first"
    git fetch --quiet origin main
    [[ $(git rev-parse HEAD) == $(git rev-parse origin/main) ]] \
        || fail "main is not the same as on GitHub; pull or push first"
    if git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null \
        || [[ -n $(git ls-remote --tags origin "refs/tags/$tag") ]]; then
        fail "$tag already exists"
    fi

    current=$(jq -r .version backend/app/tauri.conf.json)
    [[ $(printf '%s\n%s\n' "$current" "$version" | sort -V | tail -1) == "$version" ]] \
        || fail "$version is older than the current version, $current"

    commit=$(git rev-parse HEAD)
    read -r ci run < <(gh run list --workflow CI --commit "$commit" --limit 1 \
        --json status,conclusion,databaseId \
        --jq '.[0] | if . == null then "none -" elif .status != "completed" then "\(.status) \(.databaseId)" else "\(.conclusion) \(.databaseId)" end')
    case $ci in
        success) ;;
        none) fail "CI has not started on ${commit:0:7} yet; if you just pushed, wait a moment and run this again" ;;
        queued | in_progress | pending | requested | waiting)
            fail "CI on ${commit:0:7} is still running ('$ci'); wait for it with 'gh run watch $run --exit-status', then run this again" ;;
        *) fail "CI on ${commit:0:7} ended in '$ci'; fix it and push before releasing" ;;
    esac

    if [[ $version != "$current" ]]; then
        # Exactly one line changes in each file, or nothing is committed.
        bump() {
            local file=$1 from=$2 to=$3
            [[ $(grep -cF -- "$from" "$file") == 1 ]] || fail "expected one '$from' in $file"
            FROM=$from TO=$to perl -pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
        }
        bump Cargo.toml "version = \"$current\"" "version = \"$version\""
        for file in package.json frontend/package.json backend/app/tauri.conf.json; do
            bump "$file" "\"version\": \"$current\"" "\"version\": \"$version\""
        done
        cargo update --workspace --offline --quiet
        git commit --quiet --all --message "Release $tag"
        echo "Set the version to $version in Cargo.toml, Cargo.lock, both package.json and tauri.conf.json."
    else
        echo "The files already say $version; tagging the current commit."
    fi

    git tag --annotate "$tag" --message "Bydyk $version"
    git push --atomic origin main "$tag"
    echo "Pushed $tag. The release workflow: $(gh repo view --json url --jq .url)/actions/workflows/release.yml"
