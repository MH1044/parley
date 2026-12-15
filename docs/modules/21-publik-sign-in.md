# 21: Sign in with publik

## Goal

Parley opens on **Sign in with publik** at every launch until the install is signed in, with no
way past it, shows publik's sign-in and plan pages inside the app, and counts the use of learners
who sign in, as publik's current rules ask (ADR-0018, which replaced ADR-0016's skip and browser
sign-in on 2026-12-15). Once signed in, Parley opens with no network call and works offline, and
nobody is asked about AI before they use it. Settings > AI keeps **Sign in with publik** for a
disconnected computer. Signing in chooses no AI provider: the consent dialog of module 06 still
comes at the first AI action. On a publik 402 the one action is **Get a plan**, which shows publik's
plan page inside the app.

publik's listing for Parley (`parley`) is held until a release has the sign-in and usage counting.
publik's scan reads `publik.rs` for `/api/v1/installs`, `/api/v1/telemetry`, `app_opened` and
`APP_SLUG`, and its built-app self-test now answers only after a real `GET /wallet`.

## Depends on

04 (launch, onboarding, Settings), 06 (publik module, provisioning, status, consent dialog, the
built-app self-test), ADR-0016, ADR-0018. `docs/PUBLIK-CONTRACT.md` stays an unchanged copy; where publik's
2026-11-26 reference differs from it, Design notes record the difference.

## Scope

1. **The gate.** Unless the install is signed in (`claim_state` claimed in the credential file,
   read locally), the first screen of every launch is **Sign in with publik**, before onboarding or
   the path, and there is no way past it. It makes no network call until its button is pressed. It
   shows the lead, `publik::DISCLOSURE` verbatim, the counting line and **Sign in with publik**
   (Messages). An install that is signed in opens with no network call, as before.
2. **No way past.** There is no **Use Parley without signing in** and no command for it;
   `publik.sign_in_offered` is a record of a sign-in that nothing reads, and no recorded answer
   opens the app (a settings file from an earlier version with it true still gets the gate).
3. **Sign in with publik.** Provisions this install if the credential file has no key
   (`POST /installs`, the learner pressing being the acceptance of `DISCLOSURE`; `device_name` only
   as module 06 sends it), then reads `GET /wallet` once. Already claimed: signed in. Otherwise the
   core shows publik's sign-in page inside the app: the wallet's `embed_url`, else the
   credential's, else the claim page with `/claim/` replaced by `/embed/claim/`, in a child window
   of the main window (title "Sign in with publik", 480 by 720, incognito, no new windows,
   navigation limited to `https`, `http`, `about`, `blob` and `data`, closing itself once a page
   under `/embed/done` has loaded, never the system browser), on a thread that does not block the
   main window. When the window has closed (done or closed by the learner) the wallet is read once
   more. Signed in: the credential's `claim_state` becomes `claimed`, `publik.sign_in_offered` is
   recorded, usage counting starts, `ai://status` is emitted, and onboarding or the path opens.
   Not signed in: the gate stays, with "You are not signed in yet. Click Sign in with publik to try
   again." No page to show: "publik did not give a sign-in page. Try again later."
4. **Failures on the gate.** No answer from publik: "publik is not reachable. Check your
   connection." with **Retry** (which runs scope 3 again), and nothing else on the screen. Nothing
   is retried by itself (I4). An error answer shows publik's `error.message`, or "publik answered
   {code}. Try again later." when it has none, with **Retry**. A build without a `pat_` token:
   "This build has no publik API app token." with **Retry**.
5. **No provider is chosen.** Signing in, on the screen or in Settings, never changes `ai.provider`
   and never opens the consent dialog; with `ai.provider` unset, the first AI action still opens
   module 06's **Set up AI features** dialog (I12). If the learner then presses **Continue with
   publik API**, the existing credential is used and nothing is provisioned again.
6. **Settings > AI, publik account.** A block at the top of Settings > AI. Not signed in: "Not
   signed in." and **Sign in with publik**, which opens the same sign-in as a dialog
   (**Not now** closes it). Signed in: "Signed in
   with publik." and the switch **Count my use for publik** (`publik.count_use`, on by default)
   with its help line. Module 06's first-run card gains the counting line under **Sign in with
   publik**.
   **Get a plan** on a 402 (ADR-0018) is scope 12.
7. **Usage counting.** For a signed-in install, at each launch and right after signing in, Parley
   sends `app_opened`, then `active_session` every 30 minutes while it runs, each as one
   `POST /api/v1/telemetry` on a background thread with a 5-second limit, never retried, never
   blocking or failing anything. Body, exactly as the reference: `{"v":1,"app":"parley",
   "install_id":<id>,"event":<event>,"app_version":<version without a leading v>,"os":<os>}` plus
   `"arch"` (`"x64"` or `"arm64"`) when the processor is one of those; the install key, when the
   credential has one, in the `Authorization` header. `install_id` is the random UUID v4 shared by
   publik apps on this computer in `<publik dir>/telemetry.json`, created only when an event is
   about to be sent and never over another app's file. No computer name and no other field.
8. **Counting off.** Before each event, nothing is sent and no `telemetry.json` is created when
   any of these holds: the install is not signed in; `publik.count_use` is false;
   `DO_NOT_TRACK` is set to anything but empty, `0` or `false`; `PUBLIK_TELEMETRY` is `0`, `false`
   or `off`; `<publik dir>/consent.json` has `"usage": false`. Turning the switch off stops the next
   event.
9. **The module file.** `crates/parley-publik/src/publik.rs` follows the 2026-11-26 reference where
   Parley uses it: the installs, wallet and telemetry URLs are built from publik's origin and the
   literal paths `"/api/v1/installs"`, `"/api/v1/wallet"` and `"/api/v1/telemetry"`;
   `read_wallet`, the usage counting (`send_event`, the shared install ID, the opt-outs, the
   interval) and the `"app_opened"` and `"active_session"` events are in this file, in code. Each
   difference from the reference is marked `// ADAPTATION n` (10 onwards) and listed in Design
   notes.
10. **Built-app self-test.** `self_test` provisions, then reads `GET /wallet`: a wallet answer
    prints `publik self-test: ok parley <version> (install <first 8 characters>)`; otherwise
    `publik self-test: failed: <message>` with the wallet's `error.message`, or "GET /wallet
    answered <code>". It still runs first, before logging, the database or any window.
11. **Docs.** ARCHITECTURE §4 (`publik` settings), §5 (commands), §7 (I9 as ADR-0016 words it; I3
    and I12 as ADR-0018 words them) and §8 (the sign-in and usage-counting calls); `docs/PUBLIK-INTEGRATION.md` §2, §4
    and §10; `SECURITY.md` (the telemetry fields; no computer name); the CONTRIBUTING.md publik
    block (one line, Messages); `docs/PRODUCT.md` (the first-launch screen in onboarding, F1 still
    offline); `README.md`; `docs/HANDBOOK.md`; module 06's spec (a pointer here), `docs/adr/0018-publik-gate-current-rules.md`.
12. **Get a plan inside the app** (ADR-0018). On a publik 402 the interface shows, when the body has
    `error.why` and `error.features`, "Why you may need credit", the reason, "Credit powers these
    features:" and the list, above the message; the one action is **Get a plan**, which shows
    publik's plan page inside the app in the same child window as the sign-in: the page of the 402
    (`error.plan_embed_url` under `/embed/plan/`, else `error.embed_url` under `/embed/claim/`),
    else the same fields of a `GET /wallet` read at the press. Only a page under publik's origin and
    those paths is shown, and the page is never stored (its ticket lasts 30 minutes). Only when
    publik gives no inside page is `top_up_url` opened in the browser. When the window closes the
    wallet is read again and the status refreshed. **Use my own key** stays in Settings > AI.

## Files

- `crates/parley-core/src/settings.rs`, `schemas/settings.schema.json` (`publik` section),
  `crates/parley-core/src/api.rs` (`Launch.sign_in`, `SignInStep`, `COMMANDS`),
  `crates/parley-core/src/app/mod.rs` (`app_start`, `publik_sign_in_offered`),
  `crates/parley-core/src/ai/client.rs` (`AiStatus.signed_in`)
- `crates/parley-publik/src/publik.rs` (scope 7 to 10), `crates/parley-publik/src/service.rs`
  (`sign_in_start`, `sign_in_check`, `signed_in`, `start_usage_counting`),
  `crates/parley-publik/src/lib.rs` and `proof.rs` (their `PublikEnv` literals)
- `app/src-tauri/src/commands/{ai.rs,app.rs}`, `app/src-tauri/src/gate.rs` (the child window),
  `app/src-tauri/src/lib.rs` (registration)
- `app/src/App.tsx`, `app/src/screens/SignIn/SignIn.tsx` (screen and dialog body),
  `app/src/screens/Settings/AiSection.tsx`, `app/src/components/AiSetupDialog.tsx` (the counting
  line on the first-run card), `app/src/api/commands.ts`, `app/src/strings/en.json`
- Docs as scope 11.
- Tests: `crates/parley-core/tests/m21_publik_sign_in.rs`,
  `crates/parley-publik/tests/m21_publik_sign_in.rs` (with `tests/fake.rs`),
  `app/src/test/m21/*.test.tsx`, and `app/src-tauri/tests/m21_publik_sign_in.rs` for the desktop
  half (the launch clearing the screen for a signed-in install, and what signing in changes),
  through `commands::app::launch` and `commands::ai::answer_signed_in` over an `AppState` built
  without a window. No golden cases: the module adds no CLI output.

## Interfaces

- Settings gain `publik: PublikSettings { sign_in_offered: bool, count_use: bool }`, defaults
  false and true; a `settings.json` without `publik` loads with the defaults and no settings
  notice. The schema stays `parley.settings/1`.
- `api::Launch` gains `sign_in: bool`: `app_start` in the core sets it to true (ADR-0018; it read
  `!settings.publik.sign_in_offered` until 2026-12-15); the desktop command then clears it when
  `AiService::signed_in()` is true.
- `Parley::publik_sign_in_offered(&mut self) -> Result<(), AppError>` sets
  `publik.sign_in_offered` to true and saves, as a record that nothing reads.
- `api::SignInStep { state: String, message: Option<String> }`, `state` one of `waiting` (the sign-in
  page was shown and closed before the learner was signed in),
  `signed_in`, `unreachable`, `failed` (serialised as JSON with these names).
- `AiStatus` gains `signed_in: bool`: the credential file's `claim_state` is `claimed`, read
  locally, whatever `ai.provider` is.
- `AiService::sign_in_start(&mut self, ai: &AiSettings) -> (SignInStep, Option<String>)`: scope 3's
  provisioning and first wallet read; the `String` is the page to show inside the app, present only
  with `waiting` (none to show is a `failed` step). `AiService::plan_page(&mut self,
  from_402: Option<&str>) -> Result<PlanPage, AppError>`: scope 12's page, `PlanPage::Inside(url)` or
  `PlanPage::Browser(top_up_url)`. `AiService::after_plan(&mut self, ai) -> AiStatus`: one
  `GET /wallet` applied to the status. `AiService::sign_in_check(&mut self) -> SignInStep`: one `GET /wallet`.
  `AiService::signed_in(&self) -> bool`. `AiService::start_usage_counting(&self, count_use: Arc<dyn
  Fn() -> bool + Send + Sync>)`: starts the thread of scope 7 once per process (a second call does
  nothing); `count_use` is read before each event.
- `PublikEnv` gains `publik_dir: PathBuf` (the folder holding `apps/`), `do_not_track:
  Option<String>`, `telemetry: Option<String>` (`PUBLIK_TELEMETRY`), `telemetry_url:
  Option<String>` (`PUBLIK_TELEMETRY_URL`, overriding the URL) and `telemetry_interval_seconds:
  Option<String>` (`PUBLIK_TELEMETRY_INTERVAL_SECONDS`: 1 to 86,400, else 1,800; for tests), all
  read from the process only in `from_process()`; it implements `Default` (empty values, empty
  paths) so literals can end with `..PublikEnv::default()`.
- `publik::read_wallet_in(env, key) -> Result<(u16, Option<Value>, Option<String>), String>` as the
  reference's `read_wallet` (Err: "publik is not reachable. Check your connection.").
  `publik::send_event_in(env, event, count_use: bool) -> Option<u16>`: the HTTP status, or `None`
  when counting is off or nothing answered. `publik::usage_off_in(env, count_use) -> bool`.
- New commands, appended to `COMMANDS` (56 in all; `publik_sign_in_skip`, the third, was replaced by
  `publik_get_plan` on 2026-12-15): `publik_sign_in_start() -> SignInStep` (shows the sign-in page
  in the child window and answers when it has closed and the wallet was read again; never the
  browser, never from the web view), `publik_sign_in_check() -> SignInStep` (one wallet read),
  `publik_get_plan(inside_url: Option<String>) -> AiStatus` (scope 12). On `signed_in` both
  sign-in commands call `publik_sign_in_offered`, start usage counting and emit `ai://status`. `app_start` starts usage
  counting when the install is signed in. The switch is written with `settings_set`.

## UI

- `App.tsx`: `launch.sign_in` true opens the `sign_in` screen first; `onDone` opens onboarding, or
  the path when `launch.onboarded`. In `commands.ts`, `Launch.sign_in` and `AiStatus.signed_in` are
  optional booleans and a missing one counts as false, so earlier tests' mocks stay valid.
- `SignIn` (`<main>` named **Sign in with publik**): heading, lead, `DISCLOSURE` in the smaller
  note style, the counting line, then **Sign in with publik** (primary), the only button. One press
  is one `publik_sign_in_start`; the button waits while publik's page is open, then `signed_in`
  opens the app and anything else shows its note with the button again (**Retry** after an
  unreachable or failed answer). Nothing is polled. Esc does nothing on this screen.
- The Settings dialog body reuses `SignIn`, with **Not now**.
- The first-run card keeps its content and gains the counting line under **Sign in with publik**.
- `AiBanner`, on a 402 (`needs_credit`): the reason ("Why you may need credit", the reason, "Credit
  powers these features:", the list) above the message when `action.why` and `action.features`
  are there; **Get a plan**, which calls `publik_get_plan` with `action.inside_url` (or null) and
  is the only action; then the line "or use your own key or a local model in Settings".

## Messages

All in `app/src/strings/en.json`, except the Rust messages marked (core):

- Heading and primary button: **Sign in with publik**
- Lead: "This app uses your publik account. Click Sign in with publik and sign in here. No browser
  opens."
- Counting line: "While you are signed in, Parley tells publik when you open it and every 30
  minutes while you use it, with no computer name. You can turn this off in Settings > AI."
- Not signed in after the window closed: "You are not signed in yet. Click Sign in with publik to
  try again."
- 402 (publik's words): **Get a plan**, "Why you may need credit", "Credit powers these features:".
- (core) Unreachable: "publik is not reachable. Check your connection." Button **Retry**.
- (core) Error answer without a message: "publik answered {code}. Try again later."
- (core) No token: "This build has no publik API app token."
- (core) No page: "publik did not give a sign-in page. Try again later."
- Settings: "Not signed in.", "Signed in with publik.", switch **Count my use for publik**, help
  "Tells publik when you open Parley and every 30 minutes while you use it. No computer name is
  sent.", dialog link **Not now**.
- CONTRIBUTING.md publik block, before `Docs`: "- Sign in with publik: the first screen at every
  launch until signed in, inside the app and with no way past it (ADR-0018); usage counting
  (`/api/v1/telemetry`) only while signed in, switchable"

## Out of scope

- Sign out: module 06's **Disconnect** already forgets the install key.
- publik's pay screen (the reference's "Choose how to pay for AI" and "Connect your plan"): the
  reference shows none at start, and Parley keeps module 06's consent dialog and Settings > AI for
  the choice of provider. **Get a plan** on a 402 is in scope (scope 12).
- `remaining_percent` and `prepaid_remaining_percent` from `GET /wallet`.
- Tagging a release and publik's self-update skill (module 14).
- Android and iOS transport for the counting (module 13 brings `reqwest` there as on desktop).

## Design notes

**publik's reference, read 2026-11-26** (`skills/setup.md`, `skills/publish.md`, `skills/api.md`,
`sdk/publik.rs.md`), against the 2026-11-06 reading module 06 copied:

- Every listed app opens with Sign in with publik and counts signed-in users; a listing without
  both is held. The scan needs the endpoint strings and `APP_SLUG` in code in the module file.
- The reference gate (`ensure_signed_in`) provisions, reads `GET /wallet`, shows **Sign in with
  publik** until `claim_state` is `claimed`, checks every 3 seconds for at most 10 minutes, offers
  only **Retry** when publik is unreachable, and has no way past it. Parley shows it once, with a
  way past it, and without blocking start-up (ADR-0016). Since 2026-11-26 the reference shows no
  pay screen at start and stores `publik` as the AI choice after sign-in; Parley stores no choice
  (I12) and keeps module 06's dialog.
- Usage counting (`send_event`, `telemetry_install_id`, `usage_off`, `start_telemetry`) is copied
  with the transport of adaptation 3 and the environment of adaptation 6; Parley adds its own
  switch to the opt-outs and counts only signed-in installs.
- The reference's `self_test` now reads `GET /wallet` after provisioning and prints
  `publik self-test: ok <slug> <version>`. Parley adds the wallet read and keeps the install
  suffix, which contract test 18 names; publik's setup skill reads the line by its prefix.
- The reference provisions with `device_name` from `hostname`; Parley keeps adaptation 2.

**Decision, 2026-12-15 (ADR-0018).** publik took Parley's listing down: the screen of ADR-0016 had a
way past it, opened publik's page in the browser and was shown once, against publik's current
rules. The maintainer decided to follow publik's setup guide and reference module (read again
2026-12-15) exactly, in three ways: (1) the sign-in runs inside the app, in a child window built as
the reference's `sign_in_window` (incognito, `on_new_window` denies, navigation limited to web
schemes, closes on `/embed/done`, never the browser) and the wallet is read again when it closes;
(2) there is no way past the gate: **Use Parley without signing in** and `publik_sign_in_skip` are
gone, the gate shows at every launch until the credential says `claimed`, and an unreachable publik
shows "publik is not reachable. Check your connection." with **Retry**; (3) a 402 offers **Get a
plan**, which shows the plan page inside the app (`inside_url`: `plan_embed_url`, else `embed_url`,
else a fresh wallet read), with the reason (`why`, `features`) above the message, and only falls
back to `top_up_url` in the browser when publik gives no inside page. A signed-in install still
opens with no network call. The press still provisions and reads the wallet itself (the reference
does it at launch); Parley keeps the disclosure and the learner's acceptance on the press
(ADR-0016) because it shows `DISCLOSURE` on the gate, and the gate offers Retry after every
failure. The reference's native dialogs for the gate are not used; the gate is the web view's
screen. The polling of `GET /wallet` every 3 seconds is gone, since the child window's closing is
the answer (the reference polls only for a window-less tool); `publik_sign_in_check` stays as one
wallet read.

**Adaptations of `publik.rs`, 10 onwards** (1 to 9 are module 06's):

- **10 Endpoint URLs.** `url_in` builds the installs, wallet and telemetry URLs from `ORIGIN`
  (`https://publikhq.com`) and the literal paths `"/api/v1/installs"`, `"/api/v1/wallet"` and
  `"/api/v1/telemetry"`. The reference reads `PUBLIK_ORIGIN` for its tests; Parley keeps
  adaptation 6 instead: with `PUBLIK_API_BASE_URL` (`PublikEnv.base_url`) set, the part of the path
  after `/api/v1` goes under that base, so the fake server stands in for publik, and
  `PUBLIK_TELEMETRY_URL` (`PublikEnv.telemetry_url`) overrides the telemetry URL alone. `origin_in`
  gives publik's page origin the same way.
- **11 Self-test.** After provisioning, `self_test_in` reads `GET /wallet` with the new key; the ok
  line follows a wallet answer (200 with a `claim_state`) and keeps the `(install <8 characters>)`
  suffix that contract test 18 names. Otherwise the failed line carries the wallet's
  `error.message`, or "GET /wallet answered <code>", or, with no answer, "publik is not reachable.
  Check your connection."
- **12 Provisioning failures.** `provision_answer_in` returns a `SetupError`: module 06's message,
  and publik's status and `error.message` when publik answered, so the sign-in screen can say
  "publik answered {code}. Try again later." while the consent dialog keeps module 06's messages.
  The provisioning body is module 06's, unchanged (`arch` as Rust names the processor, contract
  test 2); only usage counting uses publik's `x64` and `arm64`.
- **13 Usage counting.** The reference's `send_event`, `telemetry_install_id`, `usage_off`,
  `start_telemetry` and the interval are in the file as `_in` twins (adaptation 6). Parley counts
  only a signed-in install (`signed_in_in`: the credential file holds a key and its `claim_state`
  is `claimed`, read locally) and adds the learner's switch to the opt-outs, read before each
  event. The key sent is the credential file's only (`PUBLIK_API_KEY` is not this install's key).
  `send_event_in` returns the status instead of printing it, and nothing is logged (the reference's
  debug line is left out). The shared ID file is created with create-new, so another app's file is
  never written over, with mode 0600 on Unix; a file whose ID is not a UUID v4 is neither used nor
  replaced, and an ID that cannot be saved lasts for this run. The thread is started by
  `AiService::start_usage_counting` and ends when the service is dropped.
- **14 The gate as a screen.** The reference's `ensure_signed_in`, its gate screen and terminal
  interface, `set_choice` and the stored choice are not copied as code: Parley's gate is the web
  view's `SignIn`, shown at every launch until signed in with no way past it (ADR-0018), its steps
  run one command at a time (`sign_in_start`, `sign_in_check`), and signing in chooses no AI
  provider (ADR-0016; I12). The reference's `GateUi::sign_in` is `app-tauri`'s `gate::show`.
- **15 Pages inside the app.** `inside_url_in`, `embed_url_for_sign_in` and `credit_offer_in` are the
  reference's `inside_url`, its `embed_url` derivation (wallet, credential, claim page read as
  `/embed/claim/`) and the extras of `top_up_url_from_402` (the inside page, `why`, `features`),
  with the origin passed in (adaptation 6, 10) so tests use a fake origin. `top_up_url_from_402`
  keeps its two values, which module 06's contract test names. The interface may hint the 402's page
  back to `publik_get_plan`; the core checks it again against the origin and the two paths, and a
  page that fails is replaced by a fresh wallet read.

**Decisions made during implementation:**

- **Signing in chooses no provider.** With `ai.provider = unset`, module 06 resolves through the
  contract's order, so any credential on disk would make consent unnecessary. A credential that
  signing in had to create therefore carries `"ai_consent": false` in Parley's own credential file
  (`apps/parley.json`); while it does and the provider is `unset`, `needs_consent` stays true and
  no client is handed out, so the first AI action still opens **Set up AI features** (I12).
  **Continue with publik API** removes the field and uses the credential as it is, with no second
  `POST /installs`. A credential made by module 06's consent never carries the field. **Use
  publik API** in Settings while another provider is in use follows module 06 (no dialog when a key
  resolves) and also removes it.
- **Signed in** means the credential file holds a key and says `claimed`. **Disconnect** forgets
  the key, so a disconnected install counts as signed out, as Out of scope says.
- **Signing in through the first-run card's link.** Module 06's wallet refresh (at launch and when
  Settings opens, only while `ai.provider = publik`) writes `claim_state: claimed` into the
  credential when the wallet says so. `ai_status` and the start-up refresh then start usage
  counting (once per run), as signing in on the screen does.
- **The page shown** (from 2026-12-15, ADR-0018) is the wallet's `embed_url`, else the credential's,
  else the claim page read as `/embed/claim/`; it is the core's, shown by the core in a child window
  of the main window, never from the web view and never in the browser. (Until then the wallet's
  `claim_url`, else the credential's, else publik's wallet page was opened in the browser.)
- **Messages.** A wallet error's `error.message` has the install key removed before it reaches the
  interface (I1); an empty message counts as none. `sign_in_check` without a key answers `failed`
  with no message, and the screen just stops checking.
- **Once per process** is once per `AiService`: the desktop app has one per process, and each test
  builds its own.
- **`app_start`** now runs on a blocking thread, since it reads the credential through the AI
  service's lock; the window never waits on an AI request holding it.
- **Restore** keeps `publik.sign_in_offered` true when it was already true on this computer;
  `count_use` comes from the backup. The record no longer decides anything (ADR-0018).
- **Settings > AI.** While the install is not signed in, **Sign in with publik** is the account
  block's only; module 06's provider section shows **Add a plan or pack** once claimed and no
  sign-in button of its own, so the page never has two buttons with that name. The first-run card
  shows the counting line only under **Sign in with publik**, not under **Add a plan or pack**.
- **The screen.** After an unreachable or failed answer the primary button is **Retry**. The
  screen is outside the history, so back and forward do nothing there; in the Settings dialog Esc
  is **Not now**. publik's disclosure reuses the consent dialog's string, which a module 06 test
  holds to `DISCLOSURE`. (Until 2026-12-15 the screen also polled every 3 seconds and had **Use
  Parley without signing in**; both are gone.)
- **Documents.** Besides the sections scope 11 names, `docs/PUBLIK-INTEGRATION.md` §3 (the local
  provider now reads the credential's `claim_state`, never its key), §9 (the calls to publikhq.com
  apart from AI), §11 (the self-test's wallet read) and the copy of the `CONTRIBUTING.md` block in
  §12 were brought in line.

## Acceptance tests

Core tests in `crates/parley-core/tests/m21_publik_sign_in.rs` (`FailingNet`, temporary data
directory); publik tests in `crates/parley-publik/tests/m21_publik_sign_in.rs` (the fake server of
`tests/fake.rs` on 127.0.0.1, a `PublikEnv` built in the test, never the process environment); UI
tests in `app/src/test/m21/` (mocked commands, fake timers). Contract tests 1 to 18 and module 06's
dialog text test keep passing; module 06's self-test tests gain a `GET /wallet` route on their fake.

1. Settings: a fresh profile has `publik.sign_in_offered` false and `publik.count_use` true; a
   `settings.json` written without `publik` loads with those values and no settings notice; both
   round-trip through `settings_set` and validate against `schemas/settings.schema.json`.
2. Core, `FailingNet`: `app_start` gives `sign_in` true on a fresh profile and again after
   `publik_sign_in_offered` and on the next launch (no recorded answer is a way past the gate);
   onboarding, placement, a template lesson and a review work with every network call failing once
   signed in (I3); `data_delete_all` clears the record. Desktop: `launch` clears `sign_in` only for
   a claimed credential with its key, with no request.
3. `sign_in_start` with no credential and an anonymous wallet: exactly one `POST /api/v1/installs`
   (no `device_name` with `share_device_name` off; the generic label with it on) and one
   `GET /api/v1/wallet` with the new key in the `Authorization` header; the credential file is
   written; the step is `waiting` and the page is the wallet's `embed_url`, else the credential's,
   else the claim link with `/claim/` read as `/embed/claim/`; with none, a `failed` step with "publik
   did not give a sign-in page. Try again later." and no page.
4. `sign_in_start` with a credential whose wallet answers `claimed`: no `POST /installs`, step
   `signed_in`, no URL, and `signed_in()` true afterwards.
5. `sign_in_check`: anonymous gives `waiting` with exactly one request (`GET /api/v1/wallet`);
   claimed gives `signed_in` and the credential's `claim_state` is `claimed`.
6. Unreachable (a closed port): `sign_in_start` and `sign_in_check` give `unreachable` with
   "publik is not reachable. Check your connection." and one attempt each (I4); a 500 with
   `error.message` gives `failed` with that message; a 500 without one gives "publik answered 500.
   Try again later."; no app token gives `failed` with "This build has no publik API app token."
   and no request.
7. Signing in leaves `ai.provider` as it was (`unset`, `own_key`, `local`) and `needs_consent`
   unchanged; after signing in with `unset`, `consent_accept` sends no second `POST /installs`.
8. Usage counting: with a claimed credential, `count_use` true and a 1-second interval, the fake
   receives `app_opened` and then `active_session` at `POST /api/v1/telemetry`, each body exactly
   the scope 7 fields (`v` 1, `app` "parley", a UUID v4 `install_id` equal in both, `app_version`
   without a leading `v`, `os`, `arch` when x64 or arm64) with no `device_name` or other key, and
   the install key in `Authorization`; `telemetry_url` set sends there instead; a second
   `start_usage_counting` sends no second `app_opened`.
9. The shared ID: an existing `telemetry.json` with a valid UUID v4 is used as it is and never
   rewritten; an invalid one is not used; with none, one is created holding the ID sent.
10. Counting off: no telemetry request and no `telemetry.json` when the credential is anonymous or
    missing, `count_use` is false, `DO_NOT_TRACK` is `1` or `true` (but counting does run with it
    empty, `0` or `false`), `PUBLIK_TELEMETRY` is `0`, `false` or `off`, or `consent.json` has
    `"usage": false`; `count_use` turning false between two events stops the second.
11. A telemetry server that fails (500, or a closed port) gets one request per event, nothing is
    retried, and `send_event_in` returns without panicking within its limit.
12. I9: with `ai.provider` local and a claimed credential, a judge call goes only to the localhost
    fake and the publik fake receives only telemetry; with no credential and `ai.provider` local, a
    launch and a judge call send nothing to the publik fake. Contract test 12 still passes.
13. Self-test: a fake answering `/installs` and `/wallet` prints `publik self-test: ok parley
    <version> (install <8 characters>)`; `/wallet` answering 401 with `error.message` "bad key"
    prints `publik self-test: failed: bad key`; 401 without a message prints `publik self-test:
    failed: GET /wallet answered 401`.
14. The scan strings: in `crates/parley-publik/src/publik.rs`, outside comments, the file contains
    `"/api/v1/installs"`, `"/api/v1/telemetry"`, `"app_opened"` and
    `pub const APP_SLUG: &str = "parley";`, and the provisioning test (3) shows the installs URL
    is built from them.
15. I1: the results of `publik_sign_in_start`, `publik_sign_in_check` and `ai_status`, the
    `ai://status` event and the log lines of a sign-in and of usage counting contain no `pk_` key.
16. UI: `sign_in` true shows the gate with the exact Messages before onboarding, with
    **Sign in with publik** as its only button; false (or missing) opens onboarding or the path as
    before, with no network call; a second launch of an install that is not signed in shows it
    again.
17. UI: there is no **Use Parley without signing in** on the gate, the dialog or any note, and no
    `publik_sign_in_skip` call; the strings have no "without signing in" and no "in your browser".
18. UI: **Sign in with publik** calls `publik_sign_in_start` once and waits while the page is open
    (nothing polled, no `ai_open_link`, no `window.open`); `signed_in` opens onboarding or the path;
    `waiting` shows "You are not signed in yet. Click Sign in with publik to try again." with the
    button again; `unreachable` shows "publik is not reachable. Check your connection." with
    **Retry** as the only button (calling `publik_sign_in_start` again, nothing by itself); a failed
    step or a build without a token shows its message with **Retry**; an answer after the screen was
    left is dropped.
19. UI, Settings > AI: `signed_in` false shows "Not signed in." and **Sign in with publik**, whose
    dialog has no skip button and whose **Not now** closes it; `signed_in`
    true shows "Signed in with publik." and **Count my use for publik**, which writes
    `publik.count_use` through `settings_set`; the first-run card shows the counting line.
20. `COMMANDS` in `api.rs` equals the list in `commands.ts` (56 module-21 names:
    `publik_sign_in_start`, `publik_sign_in_check`, `publik_get_plan`) and every name is registered;
    the copy-rule test passes over the new strings.
21. Desktop: the sign-in flow shows the page inside the app (a stand-in for the child window), reads
    the wallet again after it, never opens the browser, shows nothing when publik is unreachable or
    the install is already signed in, and a closed window leaves the gate (`waiting`). The child
    window's navigation rule allows only `https`, `http`, `about`, `blob` and `data`, and ends on a
    path under `/embed/done`.
22. Get a plan (core and desktop): the 402's page (publik's origin, under `/embed/plan/` or
    `/embed/claim/`) is shown inside the app with no wallet read first; a page that is not publik's,
    or is under another path, is never shown or opened and a fresh wallet read decides
    (`plan_embed_url`, else `embed_url`); the browser gets `top_up_url` only when the wallet gives no
    inside page; none at all is an error; the wallet is read once after the window closes, and the
    status has no key. A 402's `plan_embed_url`, `embed_url`, `why` and `features` reach the error
    (`inside_url`, `why`, `features` of its action) with the key removed.
23. UI, the 402 banner: one action, **Get a plan**, which calls `publik_get_plan` with the 402's
    `inside_url` (or null) and never `ai_open_link`; `why` and `features` show above the message as
    "Why you may need credit", the reason, "Credit powers these features:" and the list, and show
    nothing when absent; "or use your own key or a local model in Settings" stays.

## Status

Done (2026-12-01). Changed 2026-12-15 by ADR-0018: the gate shows at every launch with no way past
it, sign-in and plans open inside the app, and **Get a plan** replaces the 402 link.
