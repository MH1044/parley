# ADR-0016: Sign in with publik at first launch, with a way past it

- **Status:** Superseded in part by ADR-0018 (the skip and the browser sign-in)
- **Date:** 2026-11-28

## Context

In November 2026 publik changed its listing rule: every app it lists opens with **Sign in with
publik** and counts its signed-in users (`POST /api/v1/telemetry`: `app_opened` at start, then
`active_session` every 30 minutes). A listing without both is held; Parley's listing (`parley`) is
held until a release has them. publik's scan reads the module file for the strings
`/api/v1/installs`, `/api/v1/telemetry` and `app_opened` and the literal `APP_SLUG = "<slug>"`, and
its built-app self-test now answers only after a real `GET /wallet`.

publik's reference module (`https://publikhq.com/sdk/publik.rs.md`, read again on 2026-11-26)
puts the gate before the app's first window with no way past it: while publik is unreachable it
shows only **Retry**, and after sign-in it stores publik as the AI provider without asking. Taken
as written, that would:

- stop Parley opening offline, against invariant I3 and the product's first promise (`docs/PRODUCT.md`
  F1: start a course offline);
- make every launch contact publikhq.com, including for learners who use their own key or a local
  model, against invariant I9;
- choose an AI provider at launch, against invariant I12 (the consent screen at the first AI
  action, never at launch or in onboarding);
- send the computer's hostname, which Parley sends only as a generic label and only on opt-in
  (module 06, adaptation 2).

## Decision

Parley shows **Sign in with publik** as the first screen of the first launch, before onboarding,
with **Use Parley without signing in** beside it, also when publik is unreachable. The screen makes
no network call until the learner presses **Sign in with publik**; that press is the learner's
acceptance of `DISCLOSURE` for provisioning (`POST /installs`), opens publik's sign-in page and
checks `GET /wallet` every 3 seconds for at most 10 minutes. Either answer is remembered, the screen
does not return, and **Sign in with publik** stays available in Settings > AI. Signing in chooses no
AI provider: `ai.provider` stays as it was and the consent dialog still appears at the first AI
action. For a learner whose install is signed in (`claim_state` claimed), Parley counts use as the
reference does, with no computer name, unless the learner turns **Count my use for publik** off in
Settings > AI (on by default), `DO_NOT_TRACK` is set, `PUBLIK_TELEMETRY` is off, or publik's shared
`consent.json` says `usage: false`. Nothing is counted for a learner who has not signed in.

Invariants I3, I9 and I12 now read:

- **I3** Offline core: placement, template lessons, cached lessons, reviews, exact and typo grading,
  streaks and stats work with a network fake that fails every call, and so does the first launch,
  through **Use Parley without signing in**.
- **I9** AI requests go only to the chosen provider, and the local provider never contacts
  publikhq.com. Apart from AI requests, publikhq.com is contacted only after the learner presses
  **Sign in with publik**, and for usage counting while the install is signed in and counting is on.
- **I12** The AI consent screen appears at the first AI action, never at launch or in onboarding.
  The first-launch sign-in screen is not a consent screen: it chooses no provider and sends nothing
  until it is pressed.

## Consequences

- Parley still opens offline and without an account, and no one is asked about AI before they use
  it.
- publik's rule says there is no way past the gate, so publik may keep the listing held until it
  accepts this form. Parley would then be unlisted rather than unusable offline.
- The polling of `GET /wallet` while the learner signs in is a status read, not a retry: a failed
  poll stops the polling and shows **Retry** (I4 holds).
- A signed-in install makes calls the learner did not trigger one by one: `app_opened` at each launch
  and `active_session` every 30 minutes. They carry the install key, a random ID shared by publik
  apps on this computer, the app version, the operating system and the processor family, never the
  computer's name. `SECURITY.md` and `docs/ARCHITECTURE.md` §8 list them.
- `publik.rs` grows towards the 2026-11-26 reference: the literal endpoint paths, `read_wallet`, the
  self-test's wallet read and usage counting, each difference from the reference marked as an
  adaptation, so later reference versions still merge.

## Alternatives considered

- **publik's gate as written.** Restores the listing at once, but Parley would no longer open
  offline or without an account, and own-key and local-model learners would contact publik at every
  launch. Rejected: it gives up the offline, no-account core the product is built on.
- **The gate at the first AI action.** Keeps every invariant as it was, but publik's rule names the
  app's start, and a learner who never uses AI would never see the sign-in. Rejected for now; it
  remains the fallback if publik accepts neither form.
- **The screen at every launch until the learner signs in.** Closer to publik's rule, but a screen
  to dismiss each time Parley opens is the kind of friction Parley removes elsewhere. Rejected.
- **Usage counting off until turned on.** Most private, but publik would count almost no signed-in
  learner. Rejected: signing in is the learner's choice, the screen says that it counts use, and the
  switch turns it off.
