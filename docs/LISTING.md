# Listing

What Parley's page on publik says, drawn from `docs/PRODUCT.md` §9. The maintainer's one-time setup
run (`docs/PUBLIK-INTEGRATION.md` §2) derives the listing from this file; publik picks up each new
tagged release within a day. A test counts the lengths below.

| Field | Value |
|---|---|
| Name | Parley |
| Summary | Learn Spanish, French or German by speaking. No hearts, no ads, works offline. |
| Category | Education |
| alternativeTo | Duolingo, Speak, Pimsleur |
| Platforms | Windows (installer), macOS (disk image, Intel and Apple silicon), Linux (AppImage and .deb); Android: build from source for now |
| Licence | MIT OR Apache-2.0 (code); course content CC BY-SA 4.0; sentence packs CC BY 2.0 FR (Tatoeba) |
| Publik API products | ai.chat, ai.transcribe, ai.speech |
| Repository | https://github.com/MH1044/parley |
| Releases | https://github.com/MH1044/parley/releases (tags `v<major>.<minor>.<patch>`; course packs are on separate `packs-<date>` releases) |

## Limits

- The name is at most 18 characters and the summary at most 80.
- The products are exactly the three above, as in `docs/PUBLIK-INTEGRATION.md` §1: Parley uses no
  embeddings, image generation or web search.

## Why publik lists it

Publik lists an app that needs a service it covers only if the app runs on publik API. Parley
does: publik API is its default provider for chat, transcription and speech, and the learner's own
key and a local model stay as the alternatives. The app opens with **Sign in with publik** and
counts signed-in use only while that is on (ADR-0016, ADR-0018).

## What a tester downloads

A tagged release carries the installers (a Windows `-setup.exe`, a `.dmg` for each of Intel and
Apple silicon, a Linux `.AppImage` and `.deb`), built unsigned until a certificate exists;
`RELEASING.md` says what Windows SmartScreen and macOS Gatekeeper show. The course's units that a
native speaker has not reviewed yet ship as a labelled beta, and the About page lists them.
