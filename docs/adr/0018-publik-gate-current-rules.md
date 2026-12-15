# ADR-0018: The publik gate as publik's current rules ask: no way past it, inside the app

- **Status:** Accepted
- **Date:** 2026-12-15

## Context

publik took Parley's listing (`parley`) down. ADR-0016 gave Parley a first screen with **Use Parley
without signing in** beside **Sign in with publik**, opened publik's sign-in page in the system
browser, and showed the screen once. publik's current rules for every listed app, read from its
setup guide and reference module (`https://publikhq.com/sdk/publik.rs.md`) on 2026-12-15, differ in
three ways:

- **No way past the gate.** The Sign in with publik screen shows until the install is signed in
  (`claim_state` claimed), at every launch, and has no way past it. When publik does not answer,
  the screen says "publik is not reachable. Check your connection." and offers **Retry**.
- **Sign in inside the app.** The sign-in runs in a web view on the app's own window (publik's
  `embed_url`, ending at a page under `/embed/done`). The system browser never opens.
- **Get a plan inside the app.** There is no pay screen at start. The app offers **Get a plan** and
  **Use my own key** only when publik answers `402`, and **Get a plan** shows the plan page inside
  the app (`error.plan_embed_url` under `/embed/plan/`, else `error.embed_url` under
  `/embed/claim/`, else the same fields of a fresh `GET /wallet`). The 402's `error.why` and
  `error.features`, when present, are shown above its message.

publik holds a listing that does not meet them, whatever the app's type or owner. The maintainer
decided to follow publik's setup guide exactly.

## Decision

Parley's first screen is **Sign in with publik** at every launch until the install is signed in, with
no way past it: **Use Parley without signing in** and its command are removed, and an answered
screen is no longer remembered. The body reads "This app uses your publik account. Click Sign in
with publik and sign in here. No browser opens." The press still provisions this install
(`POST /installs`, the learner's acceptance of `DISCLOSURE`), reads `GET /wallet`, and shows publik's
sign-in page in a child window of the main window: incognito, titled "Sign in with publik", 480 by
720, with no new windows, navigation limited to web pages, closing itself when a page under
`/embed/done` has loaded, and never opening the browser. The wallet is read again when it closes.
When publik cannot be reached the screen shows its message and **Retry**.

Once the credential on this computer says the install is signed in, Parley opens with no network
call at launch, as before; usage counting is unchanged.

On a publik `402` the one action is **Get a plan**, which shows the plan page inside the app in the
same child window; only when publik gives no inside page does it open the top-up link in the
browser. **Use my own key** stays available in Settings > AI. Signing in still chooses no AI
provider.

Invariants I3 and I12 now read:

- **I3** Offline core: placement, template lessons, cached lessons, reviews, exact and typo grading,
  streaks and stats work with a network fake that fails every call, once this install has signed in
  with publik. The sign-in gate is the only screen that needs publik.
- **I12** The AI consent screen appears at the first AI action, never at launch or in onboarding.
  The sign-in gate is not a consent screen: it chooses no provider and sends nothing until it is
  pressed.

## Consequences

- A first launch needs publik reachable and a publik account. A learner with neither cannot start
  Parley until they have both. After signing in once, Parley works offline as before: lessons,
  reviews, grading and stats need no network.
- A learner who signed in before this change is not asked again; one who used Parley without
  signing in is asked at the next launch.
- Own-key and local-model learners must also sign in, and usage counting starts for them (they can
  turn **Count my use for publik** off in Settings > AI).
- Parley keeps its own gate screen in the web view and its own commands, rather than the reference's
  native dialogs; the module file records the difference as an adaptation. The child window loads an
  external publik page and holds no capability, so the window of the app stays `core:default`.
- The page of a `402` carries a ticket that lasts 30 minutes, so it is shown at once and never
  stored.

## Alternatives considered

- **Keeping Use Parley without signing in (ADR-0016).** Keeps the account-free first launch, but
  publik holds the listing without it. Rejected: the listing is the way learners find Parley.
- **Opening the sign-in in the browser and checking `GET /wallet` every 3 seconds.** Works for a
  command-line tool, but publik's rule for a desktop app is that no browser opens. Rejected.
- **The reference's native dialogs for the gate.** Faithful to the reference, but Parley's gate is a
  screen of its own with the disclosure and the usage-counting line beside it. Rejected: the web
  view's screen shows the same words and buttons, and only the sign-in page itself is a window.
