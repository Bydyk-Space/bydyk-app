# Bydyk

Local-first task management and calendar planning for the desktop. Your data lives in an encrypted
SQLite file on your own machine.

**Status:** early development. The foundations are in place (encrypted storage, recovery code,
typed bridge between the Rust backend and the UI); tasks, events and calendars are next. See
[docs/roadmap.md](docs/roadmap.md) for the plan and [docs/requirements.md](docs/requirements.md)
for what Bydyk is meant to do.

## Layout

```text
backend/
  engine/        All storage and rules. No UI, no Tauri. Reusable on mobile later.
    migrations/  Numbered SQL migrations, embedded in the binary
    src/         vault.rs is the entry point; changes.rs is the only write path for synced data;
                 ics.rs reads calendar feeds and is the only user of the calcard library
  app/           The Tauri shell: window, OS keychain, commands. Builds the `bydyk` executable.
  tools/         Release tooling, not shipped: verify-update checks an update's signature.
frontend/        Svelte user interface. Renders and collects input only.
  src/lib/bindings.ts     Generated from the Rust commands. Do not edit.
  src/lib/components/     Bydyk's own screens and controls
  src/lib/components/ui/  shadcn-svelte components, written by its CLI (see below)
docs/            Requirements and roadmap
```

The Cargo workspace (`Cargo.toml`) and the pnpm workspace (`package.json`) both sit at the root, so
every command below runs from the repository root.

Two rules keep the split honest:

- **Rules go in the engine.** A command in `backend/app` locks the vault, calls the engine and
  converts the error. The frontend never decides anything about data.
- **Synced data is written through `Writer`** (`engine/src/changes.rs`), never with direct SQL, so
  every field edit lands in the change log that sync will use. New synced tables are registered in
  `SYNCED_TABLES`.

## Develop

You need [Rust](https://rustup.rs) (the version is pinned in `rust-toolchain.toml` and installed
automatically), [pnpm](https://pnpm.io) 11 and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system. pnpm downloads the
Node 26 release named in the lockfile and runs every script with it (`devEngines` in
`package.json`).

```sh
pnpm install
pnpm dev
```

Everyday commands are recipes in the `justfile`; they need [just](https://just.systems). `just`
alone lists them.

| Command              | What it does                                                |
| -------------------- | ----------------------------------------------------------- |
| `just dev`           | Run the app with hot reload                                 |
| `just check`         | Everything a commit checks, on every file (pre-commit)      |
| `just check-push`    | Everything a push checks: tests, bindings, dependency audit |
| `just check-all`     | Both of the above: what CI runs                             |
| `just test`          | Rust tests; arguments go to cargo (`just test -p engine`)   |
| `just test-frontend` | Frontend unit tests (Vitest)                                |
| `just test-ui`       | Frontend browser tests (Playwright)                         |
| `just clippy`        | Clippy, with warnings as errors                             |
| `just types`         | TypeScript and Svelte type check                            |
| `just lint`          | Prettier and ESLint, without changing files                 |
| `just format`        | Format everything (Prettier and rustfmt)                    |
| `just deny`          | Audit the Rust dependencies                                 |
| `just bindings`      | Regenerate `frontend/src/lib/bindings.ts` from the commands |
| `just build`         | Build installers (`just build --debug` for a debug bundle)  |

The `pnpm` scripts in `package.json` (`pnpm dev`, `pnpm test`, `pnpm lint`, …) still work; the
recipes call them.

### UI components

The interface is built from [shadcn-svelte](https://www.shadcn-svelte.com) components (Bits UI and
Tailwind CSS). They are source files in `frontend/src/lib/components/ui`, not a package, and are
left as the CLI writes them: ESLint and Prettier skip that folder. To add one:

```sh
cd frontend
pnpm dlx shadcn-svelte@latest add tooltip
```

Theme colours are CSS variables in `frontend/src/app.css`.

### Checks before commit and push

Checks run through [pre-commit](https://pre-commit.com). Install it, then once per clone:

```sh
pre-commit install
```

- **On commit:** file hygiene, secret scanning (gitleaks), spelling (typos), yamllint and
  actionlint for `.github`, Prettier, ESLint, svelte-check, rustfmt and Clippy. Only the tools for
  the files you changed run. actionlint also checks the workflows' scripts if
  [ShellCheck](https://www.shellcheck.net) is installed.
- **On push:** the Rust tests, the frontend unit tests, a check that the generated bindings are
  committed, and `cargo deny check`. The hook builds cargo-deny itself on its first run, with your
  default Rust toolchain; if that is old, `rustup update stable` first.

CI runs the same checks on Linux (ARM), plus a weekly dependency audit; macOS is built by each
release.

### Frontend tests

- **Unit tests** (`just test-frontend`) cover logic that needs no browser, such as how the
  calendar lays events out. They live beside the code as `*.test.ts`.
- **Browser tests** (`just test-ui`) check what is drawn, in Chromium, with the Rust backend
  replaced by a stand-in ([frontend/tests/backend.ts](frontend/tests/backend.ts)). They start
  their own dev server on port 1422, so a running `just dev` is left alone. Before the first
  run, download the browser: `pnpm --filter frontend exec playwright install chromium`. CI runs
  them on Linux.

### Code standards

- **Lints are errors.** The lint set is in the root `Cargo.toml`: Clippy's pedantic group, no
  `unsafe`, and no `unwrap`, `expect`, `panic!` or unchecked indexing outside tests. An exception
  is written as `#[expect(lint, reason = "...")]` at the narrowest scope that works.
- **Dependencies are audited.** `deny.toml` fails the build on a known vulnerability, an
  unmaintained crate, a licence that is not on the allow-list, or a crate from outside crates.io.
- **Formats that users depend on are pinned by tests.** The key-derivation labels and the recovery
  code format must never change; a test fails if they do.

### Debug builds are kept apart from real data

A debug build stores its database in a `dev` subfolder of the app data directory and keeps its key
in a plain file there (`dev-root.key`) instead of the system keychain. macOS ties a keychain entry
to the exact binary that created it, so an unsigned debug binary would prompt for the keychain
password after every rebuild. To exercise the real keychain in a debug build, set
`BYDYK_KEYSTORE=os`. Release builds always use the system keychain; the file store is compiled
out.

To start again from a clean first run, delete the `dev` folder:

| System  | App data directory                        |
| ------- | ----------------------------------------- |
| macOS   | `~/Library/Application Support/app.bydyk` |
| Linux   | `~/.local/share/app.bydyk`                |
| Windows | `%APPDATA%\app.bydyk`                     |

## Releases and updates

Pushing a tag `vX.Y.Z` builds the macOS app and publishes it as a GitHub release, with the files
the app's own updater reads, and updates the Homebrew cask in
[Bydyk-Space/homebrew-tap](https://github.com/Bydyk-Space/homebrew-tap). Release builds look for a new
version at launch and once a day unless turned off in Settings, and install one only when the user
asks; they accept only updates signed with the project's updater key. Debug builds never update
themselves.

The steps, the secrets, recovering from a failed release and changing keys are in
[docs/releasing.md](docs/releasing.md).

## Encryption

- The database is encrypted with SQLCipher. There is no unencrypted mode; if encryption is
  unavailable or the key is wrong, opening fails.
- One random 32-byte root key per user is kept in the OS keychain. The database key (and later the
  sync key) is derived from it with HKDF-SHA256.
- The recovery code is the root key in Crockford base32 with a checksum. It is shown at first
  launch, can be copied or saved to a file, and is the only way back if the keychain entry is lost.
- On a system with no keychain, the root key is stored in a file encrypted with a passphrase
  (Argon2id, XChaCha20-Poly1305).

## Licence

[MIT](LICENSE)
