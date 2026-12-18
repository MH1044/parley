# Third-party software, models and data

Every direct dependency, with its licence and source. Transitive dependencies are checked by the
licence gates (`deny.toml`, `scripts/check-npm-licences.mjs`) on every build. Models and datasets
get a row here when a module adds them.

## Rust crates (crates.io)

| Crate | Licence | Used for |
|---|---|---|
| tauri | Apache-2.0 OR MIT | The desktop shell |
| tauri-build | Apache-2.0 OR MIT | Build-time setup of the Tauri crate |
| tauri-plugin-dialog | Apache-2.0 OR MIT | The native file dialog for backups, called from Rust only so the web view needs no dialog permission (it brings tauri-plugin-fs, Apache-2.0 OR MIT, and rfd, MIT) |
| tauri-plugin-opener | Apache-2.0 OR MIT | Opening publik API's claim, top-up and add-credit links in the browser, called from Rust only (`open_url`) so the web view needs no opener permission (it brings open, MIT) |
| tauri-plugin-single-instance (desktop builds only) | Apache-2.0 OR MIT | One copy of Parley at a time: a second launch brings the open window to the front and exits, so two copies never share the data folder; on Linux it finds the first copy over the D-Bus session bus through zbus (MIT), already in the tree for the keychain |
| tauri-plugin-notification (desktop builds only), with notify-rust, tauri-winrt-notification (Windows), mac-notification-sys (macOS), zbus 6 and zruntime (Linux) | Apache-2.0 OR MIT; MIT OR Apache-2.0; MIT for zbus and zruntime | The daily reminder's one desktop notification, sent from Rust so the web view has no notification permission; notify-rust has one maintainer, and ADR-0017 names the exit (the platform notification calls) |
| tauri-plugin-fs (Android builds only; already in the tree under tauri-plugin-dialog) | Apache-2.0 OR MIT | Reading a `content://` file the Android picker returns, and writing a backup or course pack to the place chosen there, through the activity's content resolver; called from Rust only, and the web view is granted none of its commands |
| tauri-plugin (build time only) | Apache-2.0 OR MIT | Builds the Kotlin side of the app's own Android plugin, tauri-plugin-parley-android (`app/src-tauri/android-plugin`, part of this repository: the microphone prompt, clearing the web view's cookies after publik's sign-in page, and the `rs.tts.Bridge` class the tts crate needs on Android) |
| webpki-root-certs (Android builds only) | CDLA-Permissive-2.0 | Mozilla's root certificates, bundled, which TLS is checked against on Android (the operating system's store needs a Kotlin component there); desktop builds use the operating system's store |
| reqwest, blocking, with rustls and no crypto provider of its own | MIT OR Apache-2.0 | The one HTTP transport: AI calls (with server-sent events for streamed chat) and pack downloads; certificates checked against the operating system's store through rustls-platform-verifier (MIT OR Apache-2.0) |
| rustls, with the ring provider | Apache-2.0 OR ISC OR MIT; ring is Apache-2.0 AND ISC | TLS for every request; ring builds with the C compiler alone on every platform the app ships for |
| keyring, with its platform stores (keyring-core, windows-native-keyring-store, apple-native-keyring-store, zbus-secret-service-keyring-store) | MIT OR Apache-2.0 | The learner's own key in the operating system's keychain; on Linux the Secret Service is reached over zbus (MIT), so no system D-Bus library is needed (ADR-0013) |
| uuid, with v4 | Apache-2.0 OR MIT | The random install id of the publik API reference module |
| rodio 0.23, with the playback, MP3 and WAV features only | MIT OR Apache-2.0 | Playing sentences through the default output device, and decoding a natural-voice clip to measure it and to stretch it for slow mode; it brings cpal (Apache-2.0; ALSA on Linux) and Symphonia's MP3, WAV and PCM parts (MPL-2.0) |
| cpal 0.18, default features off (a direct dependency from module 10) | Apache-2.0 | Recording a take from the default input device (WASAPI, CoreAudio, ALSA, AAudio); already in the tree under rodio for playback |
| rubato 5.1 | MIT OR Apache-2.0 | Resampling a take to 16 kHz with its FFT resampler; one maintainer, so ADR-0015 names the exit (a windowed-sinc resampler of our own). It brings audioadapter and audioadapter-buffers (MIT OR Apache-2.0), realfft (MIT), rustfft (MIT OR Apache-2.0) and windowfunctions (MIT) |
| hound 3.5 | Apache-2.0 | Writing a take as 16-bit PCM WAV, and reading one for local Whisper; one maintainer, so ADR-0015 names the exit (the 44-byte header by hand) |
| symphonia 0.5, with the aac, flac, isomp4, mkv, mp3, ogg, pcm, vorbis and wav features only (a direct dependency of the audio crate from module 12) | MPL-2.0 | Decoding the audio of a learner's own files (MP3, AAC and M4A, MP4, FLAC, OGG Vorbis, WAV, MKV) so they can be transcribed in chunks; pure Rust, several maintainers, already in the tree under rodio for MP3 and WAV, and MPL-2.0 is on the licence allow list. Only the file's first audio track is read, never video frames |
| image 0.25, with the jpeg, png and webp features only (module 12) | MIT OR Apache-2.0 | Reading a learner's photo, turning it upright by its EXIF orientation, shrinking it and writing it again as a baseline JPEG from raw pixels, so no EXIF, XMP, IPTC or ICC data is sent; it brings zune-jpeg and zune-core (MIT OR Apache-2.0 OR Zlib), png (MIT OR Apache-2.0), image-webp (MIT OR Apache-2.0), moxcms and its pxfm (BSD-3-Clause OR Apache-2.0), bytemuck (Zlib OR Apache-2.0 OR MIT) and byteorder-lite (Unlicense OR MIT) |
| whisper-rs 0.16, only with the feature `local-whisper` (off by default) | Unlicense | Local speaking checks through whisper.cpp; one maintainer, so ADR-0015 names the exit (whisper.cpp's C API through our own bindings, or provider transcription only). It brings whisper-rs-sys 0.15 (Unlicense), which builds the whisper.cpp sources it carries (MIT, Georgi Gerganov and contributors) with cmake and generates bindings with bindgen (BSD-3-Clause) at build time |
| tts 0.26, default features off (Windows, macOS and Android only) | MIT | The operating system's voices: WinRT on Windows, AVFoundation on macOS, Android's TextToSpeech; one maintainer, so ADR-0014 names the exit (the platform speech APIs directly). It brings windows 0.58 (MIT OR Apache-2.0) and oxilangtag (MIT). Linux speaks through Speech Dispatcher's `spd-say` command, run as a separate program and not linked |
| windows-sys (Windows only) | MIT OR Apache-2.0 | `AttachConsole`, so a release build started with `PUBLIK_SELF_TEST` prints its line in the console that started it |
| chrono, with the clock feature only | MIT OR Apache-2.0 | The local UTC offset of the desktop clock, so a day of the streak is the learner's day |
| serde | MIT OR Apache-2.0 | Serialisation of command results and errors |
| serde_json | MIT OR Apache-2.0 | JSON output of the command-line tool, the fixture manifest, and the untyped pass of a syllabus before its schema check |
| serde_yaml_ng | MIT | Reading `syllabus.yaml` and `numbers.yaml` (YAML 1.2: `no` and `yes` stay strings) |
| jsonschema | MIT | JSON Schema checks of content, settings, backups and every AI response; built without its network resolver |
| rusqlite, with bundled SQLite | MIT; SQLite is public domain | Sentence packs and the learner's store (`parley.sqlite3`: course, items, cards, review log) |
| fsrs | BSD-3-Clause | FSRS-6 scheduling of every card with the default parameters (no training); its `priority-queue` dependency, offered as LGPL-3.0-or-later OR MPL-2.0, is taken under MPL-2.0 |
| unicode-segmentation | MIT OR Apache-2.0 | UAX #29 word boundaries in the tokeniser |
| unicode-normalization | MIT OR Apache-2.0 | Unicode NFC for every comparison of words |
| strsim | MIT | Optimal string alignment distance between words, for typo tolerance in grading |
| whatlang 0.18 | MIT | Language identification of AI text (trigram profiles), restricted to English, Spanish, French and German: an AI exercise or story in the wrong language is dropped (lesson check L4, story checks S2 and S6) |
| rust-stemmers 1.2 | MIT AND BSD-3-Clause (the crate under MIT; its Snowball algorithms under BSD-3-Clause) | Snowball stems for Spanish, French and German: the coverage check counts a word form the forms table does not list when its stem is an allowed lemma's (L5, S3) |
| toml | MIT OR Apache-2.0 | Reading `content/packs.lock.toml` (and `deny.toml`, `Cargo.toml` in tests) |
| sha2 | MIT OR Apache-2.0 | SHA-256 of generated fixtures, pack checksums, the content hash and forms-table headers, AI cache keys and idempotency keys |
| regex (tests only) | MIT OR Apache-2.0 | The source-hygiene test's patterns |
| ignore (tests only) | Unlicense OR MIT | The source-hygiene test's fallback walk, honouring `.gitignore` |
| libtest-mimic (tests only) | MIT OR Apache-2.0 | One test per golden case directory |
| tempfile (tests only) | MIT OR Apache-2.0 | Temporary directories in tests |
| tokio, with the rt feature (tests only; already part of reqwest) | MIT | Calling the HTTP transport from inside an async runtime in its tests, as the desktop app's commands do |

## npm packages (registry.npmjs.org)

| Package | Licence | Used for |
|---|---|---|
| react, react-dom | MIT | The interface |
| @tauri-apps/api | Apache-2.0 OR MIT | Calling commands from the web view |
| vite, @vitejs/plugin-react | MIT | Building the front end |
| typescript | Apache-2.0 | Type checking |
| vitest, jsdom | MIT | Interface unit tests |
| @testing-library/react, @testing-library/dom, @testing-library/jest-dom | MIT | Rendering and querying components in tests |
| eslint, @eslint/js, typescript-eslint, eslint-plugin-react-hooks, eslint-plugin-react-refresh, globals | MIT | Lint |
| @types/node, @types/react, @types/react-dom | MIT | Type definitions |

## Build and CI tools (not shipped)

| Tool | Licence | Used for |
|---|---|---|
| cargo-deny | MIT OR Apache-2.0 | The Rust licence gate |
| actions/checkout, actions/setup-node | MIT | Continuous integration |
| Swatinem/rust-cache | MIT | Caching Cargo builds in continuous integration |
| taiki-e/install-action | Apache-2.0 OR MIT | Installing cargo-deny in continuous integration |
| tauri-cli 2 (`cargo tauri`) | Apache-2.0 OR MIT | Building the installers (Windows NSIS, macOS disk image, Linux AppImage and .deb) and the Android APK in the release and CI workflows; installed on the runner, never shipped |
| actions/upload-artifact, actions/download-artifact, actions/setup-java, the `gh` command line | MIT; the command line is MIT | Moving the installers between the build jobs and the draft release, and publishing it |
| tauri-driver | Apache-2.0 OR MIT | The launch smoke in continuous integration: a W3C WebDriver server in front of the platform's driver |
| WebKitWebDriver (Ubuntu's webkitgtk-webdriver from 26.04, webkit2gtk-driver before), Microsoft Edge WebDriver, Xvfb | the platform's own terms | The platform WebDriver tauri-driver talks to, and a virtual display on Linux; installed on the runner by the e2e job, never shipped or linked |
| py-fsrs 6.3.2, run with uv | py-fsrs MIT; uv MIT OR Apache-2.0 | Recording the FSRS reference values in `tests/cases/02-srs-and-learner-model/fsrs_reference.json` with `scripts/reference/fsrs_reference.py`, run once, never in the build |

## Models

| Model | Licence | Used for |
|---|---|---|
| Whisper `tiny` as whisper.cpp's `ggml-tiny.bin` (77,691,713 bytes) | MIT (OpenAI's weights; the ggml conversion, MIT) | Local speaking checks, the smallest and quickest; the model the CI job `whisper` tests with |
| Whisper `base` as `ggml-base.bin` (147,951,465 bytes) | MIT (OpenAI's weights; the ggml conversion, MIT) | Local speaking checks: the default model and gate G4's |
| Whisper `small` as `ggml-small.bin` (487,601,967 bytes) | MIT (OpenAI's weights; the ggml conversion, MIT) | Local speaking checks, the most accurate of the three |

Each is a file of the Hugging Face repository `ggerganov/whisper.cpp` at commit
`5359861c739e955e79d9a303bcbc70fb988958b1`, pinned by URL, size and SHA-256 in
`models/registry.toml`, downloaded only when the learner asks (Settings > Speaking, or
`parley whisper download`), kept only once it matches, and never committed or shipped.

## Datasets

| Dataset | Licence | Used for |
|---|---|---|
| Tatoeba per-language exports (sentences, links) | CC BY 2.0 FR | Read by `parley pack build`; the pack keeps every author for attribution |
| Wiktionary through wiktextract (kaikki.org) extracts | CC BY-SA 4.0 and GFDL | Read by `parley forms extract` and `parley pack build` for inflected form to lemma |

Both are downloaded by checksum into the git-ignored `data-cache/` and never committed. What
ships is derived from them: sentence packs as release assets pinned by SHA-256 in
`content/packs.lock.toml`, and `content/<lang>/forms.tsv` under the content licence (CC BY-SA
4.0, ADR-0003), with the credits in `content/ATTRIBUTION.md`. The small fixtures under
`tests/fixtures/` are written for this project (CC0) and only imitate the file formats.

## Other

| Item | Licence | Note |
|---|---|---|
| `app/src-tauri/icons/*` | Project's own (MIT OR Apache-2.0) | Generated placeholder images until the packaging module designs the real icons |
