# Releasing

Releases are cut by pushing a tag. The Release workflow (`.github/workflows/release.yml`) refuses
to run without release notes, and, from the packaging module onwards, verifies, builds the
installers, drafts the GitHub release with the notes, uploads the artifacts and publishes only when
every job is green.

## One version, three places

The version lives in `Cargo.toml` under `[workspace.package]`, in `app/src-tauri/tauri.conf.json`
and in `app/package.json`. A test fails when they differ. `parley --version` and the window's
About line both report it.

## Steps

1. Write the notes: `docs/releases/<version>.md`, with what is new, what is known to be broken, and
   the result of the manual checklist in `docs/TESTING.md` §9 on every platform the release ships
   on. `scripts/check-release-notes <version>` confirms the file exists; the workflow runs it first.
2. Bump the version in the three places above (and `app/package-lock.json`), and regenerate the
   one golden that names it: `PARLEY_BLESS=00-scaffold cargo test -p parley-cli --test golden -- 00-scaffold`.
3. `scripts/verify` green, then commit: `chore(release): v<version>`.
4. Tag and push: `git tag v<version>`, `git push origin main`, `git push origin v<version>`.
5. Watch the Release run to completion. A red run is fixed by the next commit and a new tag; a tag
   is never moved. The run checks the notes and that the tag names the version in `Cargo.toml`,
   runs `scripts/verify`, builds the installers (Windows NSIS `-setup.exe`, a macOS `.dmg` each for
   Intel and Apple silicon, a Linux `.AppImage` and `.deb`, all with local Whisper), makes a draft
   release with the notes, uploads, and publishes only when every build job is green. A manual run
   of the workflow with a version builds the installers and stops before the draft.
6. Course packs are published separately, on a `packs-<YYYY-MM-DD>` tag, and pinned by checksum in
   `content/packs.lock.toml`. Build them, pin the lock (its URLs name the `packs-<date>` release),
   commit, then push the tag: the Packs workflow rebuilds the three packs, refuses a pack whose
   SHA-256 differs from the lock, and publishes them in a release that is not marked latest.
   Publish packs before the app release that needs them.

## Release builds

`cargo tauri build --features local-whisper` builds with the release profile (LTO, one codegen
unit), which needs a few gigabytes of memory: build installers in the workflow, not on a small
machine. whisper.cpp is built for the architecture, not the build machine's own processor
(`GGML_NATIVE=OFF`).

## The update check

The app asks `https://github.com/MH1044/parley/releases/latest` where it redirects to and reads the
tag. Only `v<major>.<minor>.<patch>` tags count; a `packs-` release is never offered, and neither
is a pre-release (GitHub's latest page skips them, and a tag with a suffix does not parse). Keep
the app releases as the latest release and mark every other kind of release as not latest.

## Signing

Unsigned installers are expected until the maintainer has: a Windows code-signing certificate
(then the NSIS bundle is signed through `bundle.windows.signCommand` or the certificate thumbprint
in `tauri.conf.json`), an Apple developer account for signing and notarisation (ADR-0010; the
`APPLE_*` secrets Tauri's bundler reads), and an Android upload key in the repository secrets
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_ALIAS` (the Release
workflow then also builds and attaches a signed APK).

## What a tester sees with an unsigned installer

Installers are unsigned until a signing certificate exists.

- **Windows**: SmartScreen shows "Windows protected your PC". Click **More info**, then
  **Run anyway**. The installer then runs normally.
- **macOS**: Gatekeeper refuses to open the app the first time. Open **System Settings** >
  **Privacy & Security**, scroll to the message about Parley, and click **Open Anyway**; confirm
  once more. Signing and notarisation need an Apple developer account (ADR-0010).
- **Linux**: mark the AppImage executable (`chmod +x`) and run it, or install the `.deb` with the
  package manager.

Testers are told this in the release notes of every unsigned release.
