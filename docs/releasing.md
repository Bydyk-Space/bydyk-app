# Releasing Bydyk

How a version of Bydyk gets from `main` to users: the GitHub release, the app's own updater and the
Homebrew cask. For maintainers with push access to `BydykSpace/bydyk-app`.

## What a release is

Pushing a tag `vX.Y.Z` runs [`.github/workflows/release.yml`](../.github/workflows/release.yml),
which publishes a GitHub release with six files:

| File                                | Used by                                                               |
| ----------------------------------- | --------------------------------------------------------------------- |
| `Bydyk_X.Y.Z_aarch64.dmg`           | People downloading by hand, and the Homebrew cask                     |
| `Bydyk_X.Y.Z_aarch64.app.tar.gz`    | The app's updater: the new app, signed with the updater key           |
| `latest.json`                       | The app's updater: the newest version and where to get it             |
| `Bydyk_X.Y.Z_aarch64_rust.cdx.json` | Anyone checking what the app is made of: the SBOM of its Rust crates  |
| `Bydyk_X.Y.Z_frontend.cdx.json`     | The same, for the npm packages in its window                          |
| `Bydyk_X.Y.Z_SHA256.txt`            | Anyone checking a download: `shasum -a 256 -c Bydyk_X.Y.Z_SHA256.txt` |

The two SBOMs are CycloneDX 1.7. One lists the Rust crates compiled into the app, for its target
and without build or dev dependencies, from `cargo-cyclonedx`. The other lists the npm packages
bundled into its window. Those are the frontend's `dependencies`, so a package that ends up in the
built app belongs there, not in `devDependencies`; `pnpm sbom --prod` lists them with what they
depend on. It also lists the peer dependencies they name, such as Vite for SvelteKit, though those
only build the app and do not ship in it. `Bydyk_X.Y.Z_SHA256.txt` covers the `.dmg`, the update
archive and both SBOMs.

cargo-cyclonedx is installed by `taiki-e/install-action`, which checks the download against the
checksum that version of the action carries; Dependabot's updates of the action bring newer builds.

The release workflow then points the cask in [BydykSpace/homebrew-tap](https://github.com/BydykSpace/homebrew-tap) at
the new `.dmg`. Only macOS on Apple silicon is built so far.

## Database migrations

The schema of 0.1.0 is one baseline, `backend/engine/migrations/0001_baseline.sql`; the migrations
made during development were folded into it on 24 December 2026. From then on a migration that has
been released is never edited: every schema change is a new numbered file, listed in
`MIGRATIONS` in `backend/engine/src/migrations.rs`, with a test that data from the version before is
carried over. Users' databases are upgraded at launch, after a backup copy is taken.

## Release step by step

1. **Start from a green `main`.** Pull, and wait for CI to pass on the latest commit.
2. **Run the release recipe** with the new version, without a leading `v`:

   ```sh
   just release 0.2.0
   ```

   After asking for confirmation (`just --yes release 0.2.0` skips the question) it:
   - refuses unless you are on `main` with no uncommitted changes, `main` is the same as on
     GitHub, CI passed on that commit, the tag does not exist yet and the version is not lower
     than the current one;
   - sets the version in all four files that hold it, `Cargo.toml` (`[workspace.package]`),
     `package.json`, `frontend/package.json` and `backend/app/tauri.conf.json`, updates
     `Cargo.lock` and commits that as "Release v0.2.0". If the files already have the version,
     as for 0.1.0, it commits nothing;
   - makes the annotated tag `v0.2.0` and pushes `main` and the tag together, so neither arrives
     without the other. The push runs the pre-push checks like any other.

   It needs `gh` (signed in) and `jq`. Only tags of the form `vX.Y.Z` start a release;
   pre-release tags such as `v0.2.0-beta.1` do not, and the recipe accepts no such version.

3. **The tag starts the release workflow.** The workflow itself checks again that the tag
   matches `tauri.conf.json`.

4. **Watch the run** under Actions › Release. It has two jobs:
   - **Build and publish:** checks that the tag matches the version, builds the app, checks the
     app's code signature and that no build machine paths are in the binary, verifies the update
     archive's signature with `backend/tools` the way the app's updater will (against the public
     key in `tauri.conf.json`, and for the version being released), writes `latest.json`, creates
     the release as a draft with all three files and then publishes it.
   - **Update the Homebrew cask:** writes the new version and the `.dmg`'s checksum into
     `Casks/bydyk.rb` and commits it to the tap as `bydyk-bot`.

5. **Check the result** (see below), then edit the release notes on GitHub if the generated ones
   need it. The notes are for people; the updater does not show them.

## Checking a release

- The release page lists the three files.
- The updater sees it:

  ```sh
  curl -sL https://github.com/BydykSpace/bydyk-app/releases/latest/download/latest.json | jq .version
  ```

- Homebrew sees it: `brew update && brew info --cask bydykspace/tap/bydyk`.
- In an installed older version, Settings › Updates › Check now (or, on macOS, Bydyk ›
  Check for Updates… in the menu bar) offers the new version, and Update and restart brings it up
  running the new version.

## When something goes wrong

| Where it failed                | What to do                                                                                                                                                                                                                                   |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Before "Publish the release"   | Nothing is public. Delete the tag (`git tag -d v0.2.0 && git push --delete origin v0.2.0`), fix the problem on `main`, wait for CI and run `just release 0.2.0` again; or, if nothing needed fixing, re-run the job.                         |
| At "Publish the release"       | A draft may exist; delete it (`gh release delete v0.2.0 --yes`) before re-running, or creating the release fails.                                                                                                                            |
| Updating the Homebrew cask     | The release is live and the app's updater already offers it. Re-run the failed job, or edit the version and `sha256` in the tap by hand (`shasum -a 256 Bydyk_0.2.0_aarch64.dmg`).                                                           |
| A broken version was published | Ship a fixed, higher version; an update cannot be taken back from those who installed it. To stop more people getting it, delete the release (the updater and `latest` then fall back to the previous one) and revert the commit in the tap. |

## Secrets and settings

The secrets belong to the `release` environment (`BydykSpace/bydyk-app` › Settings › Environments),
which only runs on `vX.Y.Z` tags, so no workflow on a branch can read them; set one with
`gh secret set NAME --env release --repo BydykSpace/bydyk-app`. The "release tags" ruleset lets only
administrators create, move or delete `v*` tags. The variable is in Settings › Secrets and variables
› Actions:

| Name                                 | Kind     | What it is                                                                    |
| ------------------------------------ | -------- | ----------------------------------------------------------------------------- |
| `TAURI_SIGNING_PRIVATE_KEY`          | Secret   | Private key that signs update archives                                        |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Secret   | Its password                                                                  |
| `TAP_APP_CLIENT_ID`                  | Variable | Client ID of the `bydyk-bot` GitHub App (on the app's settings page)          |
| `TAP_APP_PRIVATE_KEY`                | Secret   | Private key of `bydyk-bot`, which may write to `BydykSpace/homebrew-tap` only |

`bydyk-bot` is a GitHub App of the organization, installed on `homebrew-tap` alone with Contents:
read and write. The organization has deploy keys turned off, which is why the tap is not reached
with one.

### The updater key

The app accepts an update only if it is signed with the private key whose public half is
`plugins.updater.pubkey` in `backend/app/tauri.conf.json`. GitHub secrets cannot be read back, so
the maintainer keeps the key and its password outside GitHub as well, in a password manager. **If
the key is lost, installed copies of Bydyk can never be updated again**; their users would have to
reinstall by hand.

Changing the key takes two releases, because installed copies trust only the old one:

1. Generate a new pair: `pnpm tauri signer generate -w <file>`.
2. Release a version whose `tauri.conf.json` has the **new** public key, still signed with the
   **old** private key (the secrets unchanged).
3. Once that release is out, replace both secrets with the new key and password. Releases from
   then on are signed with the new key.

### The bydyk-bot key

On the app's settings page (organization settings › Developer settings › GitHub Apps ›
bydyk-bot), generate a new private key, store it with
`gh secret set TAP_APP_PRIVATE_KEY --env release --repo BydykSpace/bydyk-app < new-key.pem`, delete the old key
there, and delete the downloaded `.pem`.

### Apple signing (not set up yet)

Without an Apple Developer ID, releases are signed ad hoc: macOS refuses to open a downloaded copy
until the user allows it in System Settings › Privacy & Security, and after every update macOS asks
once for the login password before Bydyk can read its key from the keychain. Once a Developer ID
exists, add these secrets and the workflow signs and notarizes by itself:

| Secret                       | What it is                                               |
| ---------------------------- | -------------------------------------------------------- |
| `APPLE_CERTIFICATE`          | The Developer ID Application certificate, `.p12`, base64 |
| `APPLE_CERTIFICATE_PASSWORD` | The `.p12` export password                               |
| `APPLE_SIGNING_IDENTITY`     | The certificate's name, `Developer ID Application: …`    |
| `APPLE_ID`                   | The Apple account's email                                |
| `APPLE_PASSWORD`             | An app-specific password for that account                |
| `APPLE_TEAM_ID`              | The team ID                                              |

Then remove the "not notarized" `caveats` from the cask and the "First launch" section from the
tap's README.

## Building a release locally

`just build` makes a release build without the update archive, and needs no keys. To build what CI
builds, update archive included:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat <key file>)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=<password>
pnpm tauri build --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":true}}'
```

CI also sets `RUSTFLAGS` (see the workflow) so the binary holds no paths from the build machine; a
local build does not unless you set the same. If bundling fails with `xattr: option -r not
recognized`, a Python `xattr` is ahead of `/usr/bin/xattr` in `PATH`; put `/usr/bin` first.
