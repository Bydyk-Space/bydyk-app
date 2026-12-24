# Releasing Bydyk

How a version of Bydyk gets from `main` to users: the GitHub release, the app's own updater and the
Homebrew cask. For maintainers with push access to `Bydyk-Space/bydyk-app`.

## What a release is

Pushing a tag `vX.Y.Z` runs [`.github/workflows/release.yml`](../.github/workflows/release.yml),
which publishes a GitHub release with three files:

| File                             | Used by                                                     |
| -------------------------------- | ----------------------------------------------------------- |
| `Bydyk_X.Y.Z_aarch64.dmg`        | People downloading by hand, and the Homebrew cask           |
| `Bydyk_X.Y.Z_aarch64.app.tar.gz` | The app's updater: the new app, signed with the updater key |
| `latest.json`                    | The app's updater: the newest version and where to get it   |

It then points the cask in [Bydyk-Space/homebrew-tap](https://github.com/Bydyk-Space/homebrew-tap) at
the new `.dmg`. Only macOS on Apple silicon is built so far.

## Database migrations

The schema of 0.1.0 is one baseline, `backend/engine/migrations/0001_baseline.sql`; the migrations
made during development were folded into it on 24 December 2026. From then on a migration that has
been released is never edited: every schema change is a new numbered file, listed in
`MIGRATIONS` in `backend/engine/src/migrations.rs`, with a test that data from the version before is
carried over. Users' databases are upgraded at launch, after a backup copy is taken.

## Release step by step

1. **Start from a green `main`.** CI must pass on the commit being released.
2. **Set the version** in all four places, without a leading `v`:
   - `Cargo.toml` (`[workspace.package]` `version`)
   - `package.json`
   - `frontend/package.json`
   - `backend/app/tauri.conf.json`

   The workflow checks only `tauri.conf.json`, which names the files and is what the updater
   compares, but the four must stay the same. Run `cargo check` so `Cargo.lock` follows, then
   commit and push to `main`.

3. **Tag and push the tag:**

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

   Only tags of the form `vX.Y.Z` start a release; pre-release tags such as `v0.2.0-beta.1` do
   not.

4. **Watch the run** under Actions › Release. It has two jobs:
   - **Build and publish:** checks that the tag matches the version, builds the app, checks the
     app's code signature and that no build machine paths are in the binary, verifies the update
     archive's signature against the public key in `tauri.conf.json`, writes `latest.json`, creates
     the release as a draft with all three files and then publishes it.
   - **Update the Homebrew cask:** writes the new version and the `.dmg`'s checksum into
     `Casks/bydyk.rb` and commits it to the tap as `bydyk-bot`.

5. **Check the result** (see below), then edit the release notes on GitHub if the generated ones
   need it. The notes are for people; the updater does not show them.

## Checking a release

- The release page lists the three files.
- The updater sees it:

  ```sh
  curl -sL https://github.com/Bydyk-Space/bydyk-app/releases/latest/download/latest.json | jq .version
  ```

- Homebrew sees it: `brew update && brew info --cask bydyk-space/tap/bydyk`.
- In an installed older version, Settings › General › Updates › Check now offers the new version,
  and Update and restart brings it up running the new version.

## When something goes wrong

| Where it failed                | What to do                                                                                                                                                                                                                                   |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Before "Publish the release"   | Nothing is public. Fix the problem on `main`, move the tag (`git tag -d v0.2.0 && git push --delete origin v0.2.0`, then tag again) or, if nothing needed fixing, re-run the job.                                                            |
| At "Publish the release"       | A draft may exist; delete it (`gh release delete v0.2.0 --yes`) before re-running, or creating the release fails.                                                                                                                            |
| Updating the Homebrew cask     | The release is live and the app's updater already offers it. Re-run the failed job, or edit the version and `sha256` in the tap by hand (`shasum -a 256 Bydyk_0.2.0_aarch64.dmg`).                                                           |
| A broken version was published | Ship a fixed, higher version; an update cannot be taken back from those who installed it. To stop more people getting it, delete the release (the updater and `latest` then fall back to the previous one) and revert the commit in the tap. |

## Secrets and settings

In `Bydyk-Space/bydyk-app` › Settings › Secrets and variables › Actions:

| Name                                 | Kind     | What it is                                                                     |
| ------------------------------------ | -------- | ------------------------------------------------------------------------------ |
| `TAURI_SIGNING_PRIVATE_KEY`          | Secret   | Private key that signs update archives                                         |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Secret   | Its password                                                                   |
| `TAP_APP_ID`                         | Variable | ID of the `bydyk-bot` GitHub App                                               |
| `TAP_APP_PRIVATE_KEY`                | Secret   | Private key of `bydyk-bot`, which may write to `Bydyk-Space/homebrew-tap` only |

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
`gh secret set TAP_APP_PRIVATE_KEY --repo Bydyk-Space/bydyk-app < new-key.pem`, delete the old key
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
