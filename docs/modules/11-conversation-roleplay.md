# 11: Conversation role-play

## Goal

A learner can hold a short spoken or typed conversation in a real-life scenario (café, shop,
directions, hotel, doctor, job interview) with a partner who answers at their level, corrects
their mistakes, ticks goals as they reach them, and speaks each reply. The reply streams as it is
written. A turn cap and the running cost are always visible, and the end-of-session summary turns
mistakes into new review items.

## Depends on

06, 09, 10. Feature-map rows **P7** (role-play turn) and **P8** (summary), plus P5 and P6 for voice;
§6.9 and §6.10 of `docs/PUBLIK-INTEGRATION.md`.

## Scope

- `prompts/roleplay_turn.v1.md`, `prompts/roleplay_summary.v1.md` with the exact text of §6.9 and
  §6.10; schemas `schemas/ai/roleplay_turn.v1.schema.json` and `roleplay_summary.v1.schema.json`.
- Migration `0004_conversations.sql` (`conversations`, `conversation_turns`); the personal skill
  `<lang>.personal.conversation` created on first use.
- Commands `scenario_list`, `conversation_start` (opening from the scenario, spoken, no AI call),
  `conversation_transcribe`, `conversation_turn`, `conversation_end`.
- Turns through `AiClient::chat_stream`: the message list of §6.9, incremental extraction of
  `reply`, `conversation://delta`, validation R1 to R5, `conversation://withdrawn` on failure, the
  reply spoken with `tts_play` only after validation.
- Words outside the known lemmas and the syllabus underlined; **Add to reviews** creates an item.
- Goals checklist, "Turn {n} of {cap}", the closing rule on the last turn, `end`.
- The cost line "This conversation: {amount}" from the summed charges of P5, P6 and P7 calls.
- Summary (P8): validation M1 to M5, items saved as new cards, the offline fallback from in-turn
  corrections, **Summarise again**.
- The backup (module 04) gains optional `conversations` and `conversation_turns` arrays.
- Resuming an unfinished conversation; XP (2 per learner turn, 5 per goal); the day counts for the
  streak.
- Gates G5 (role-play latency and validity) and G8 (daily cost).

## Files

- `crates/parley-core/src/ai/roleplay.rs`, `crates/parley-core/src/store/migrations/0004_conversations.sql`
- `prompts/roleplay_{turn,summary}.v1.md`, `schemas/ai/roleplay_{turn,summary}.v1.schema.json`
- `app/src-tauri/src/commands/conversation.rs`; `app/src/screens/Conversation/{List,Chat,Summary}.tsx`
- `tests/fixtures/ai/P7/*.json` (including SSE chunk files), `tests/fixtures/ai/P8/*.json`, `app/src/test/m11/*.test.tsx`, `crates/parley-core/src/app/conversation.rs`
- `crates/parley-core/tests/m11_conversation_roleplay.rs`

## Interfaces

As built (the planning-level signatures are in Design notes, 2026-12-15):

```rust
// crates/parley-core/src/ai/roleplay.rs
pub struct RoleplayCtx<'a> { scenario, lang, syllabus, forms, numbers, known_lemmas, personal_lemmas }
pub fn start(store: &mut Store, ctx: &RoleplayCtx, id: &str, now_ms: i64, local_date: LocalDate)
    -> Result<ConversationState, StoreError>;
pub fn plan_turn(store: &Store, ctx: &RoleplayCtx, id: &str, text: &str, spoken: bool, now_ms: i64)
    -> Result<TurnPlan, RoleplayError>;
pub fn run_turn(client: &dyn AiClient, cache: &Cache, plan: &TurnPlan,
    on_delta: &mut dyn FnMut(&str)) -> TurnOutcome;          // the one streamed request
pub fn finish_turn(store: &mut Store, ctx: &RoleplayCtx, plan: &TurnPlan, outcome: TurnOutcome)
    -> Result<TurnResult, RoleplayError>;
pub fn turn(client, cache, store, ctx, id, text, spoken, now_ms, on_delta)
    -> Result<TurnResult, RoleplayError>;                     // the three in one go
// TurnResult { reply, reply_en, correction, goals_done, end, new_words, turn, cap, cost_micros }
pub fn plan_summary / run_summary / finish_summary / end(client, cache, store, ctx, id, now_ms)
    -> Result<ConversationSummary, RoleplayError>;
pub struct ReplyExtractor { .. } impl ReplyExtractor { pub fn push(&mut self, chunk: &str) -> Option<String>; }
```

`push` returns the reply read so far (not the new piece) when it has grown, so the last value is
the final reply.

Commands (the app service, `crates/parley-core/src/app/conversation.rs`):
`scenario_list(lang)`, `conversation_start(lang, scenario_id)`, `conversation_get(conversation_id)`,
`conversation_transcribe(conversation_id, recording_id, local)`,
`conversation_turn(conversation_id, text, spoken)`, `conversation_end(conversation_id)` and
`conversation_add_word(conversation_id, turn, word)`; events `conversation://delta
{conversation_id, text}` and `conversation://withdrawn {conversation_id}`.

Messages: "This conversation: {amount}"; "Turn {n} of {cap}"; "This conversation has reached its
turn limit. End it to see your summary." (`turn_cap_reached`); "The AI answer could not be used."
with **Try again**; "Conversations need a connection or a local model."; "Summarising…"; **Summarise
again**; "No mistakes to review. Well done."; "Continue: {scenario}, turn {n}".

## Out of scope

- Video or avatars; free conversation without a scenario; phoneme feedback.

## Design notes

- The learner's text is inserted as a JSON string (§6.1). Assistant history messages carry the
  earlier reply JSON without `reply_en`, keeping the format visible to the model at low cost.
- `ReplyExtractor` handles JSON escapes split across chunks (`\"`, `\\`, `\uXXXX`).
- Decisions of 2026-12-15, made during implementation:
  - A turn is three steps, as module 08's judge is, so no lock is held during the call: `plan_turn`
    (reads the store, builds the message list), `run_turn` (the one streamed request, never
    retried) and `finish_turn` (checks R4 and R5, writes the turn and counts the charge). `turn`
    runs the three. The planning-level signature took only the store and an id; the context (the
    scenario, the course's syllabus, forms and numbers, the known lemmas and the lemmas of the
    learner's own items) is a `RoleplayCtx` argument, since a conversation id carries none of it.
    Errors are a `RoleplayError` (the cap, a closed conversation, an empty turn, a word that is not
    new, the store, or an `AiError`), which becomes an `AppError`; the cap is `turn_cap_reached`.
  - A conversation and its session share one id, and a conversation's cost is its session's cost.
    Every charge goes through `Store::add_session_cost`, which also adds it to the conversation's
    row: P7 and P8 in `finish_turn` and `finish_summary`, P6 in `record_take_charge` and P5 in
    `record_charge`, both of which count a charge under an id when its run, its story or its open
    conversation is in progress. A reply that failed its checks was still charged and counts. A
    summary asked for after the end counts too.
  - Turns are numbered in the order they were said: the opening is 0, the learner's first turn 1,
    the answer 2. The message list is rebuilt from the stored turns, so a resumed conversation
    sends exactly what an unbroken one would. The assistant message of an earlier reply is its
    JSON in the order `reply`, `correction`, `goals_done`, `end` (always false) with no
    `reply_en`; its `correction` is the one stored on the learner's turn before it, after R5.
  - The `{goals_list}` is "id (text); id (text)", and `{known_lemmas}` is "none yet" before any
    lesson. `known_lemmas` are the allowed lemmas of the skills the learner has begun, the function
    words left out, most frequent first, at most 150.
  - R1 is the schema, parsing and typing; R2 and R3 are checked before the answer is stored or
    cached, so a failing answer stores and caches nothing and counts one attempt (the next request
    has a new idempotency key); R4 and R5 depend on the conversation, not the model, so they are
    applied after the cache is read and the cache holds the model's answer as it came. A cache hit
    makes no request and streams nothing.
  - The cache key input of a turn is `{"messages": [...]}`, the whole message list; of a summary
    `{"lang", "scenario_id", "transcript"}`, as the contract says.
  - `end: true` is not stored: a resumed conversation turns the input off only at the turn limit
    or once ended. The turn that ends on the cap is reported with `end` true.
  - New words are the reply's tokens that are not function words, names or numbers and are not a
    form of any lemma of the syllabus, of the known lemmas or of the learner's own items (or have
    an allowed lemma's Snowball stem). The model gives no gloss of a single word, so **Add to
    reviews** saves the sentence the word is in: a `phrase` item with the sentence and its English,
    its lemmas from the forms table (the word itself where the table has none), under
    `<lang>.personal.conversation#p:<12 hex of the sentence's SHA-256>`; the same sentence is never
    added twice.
  - M4 drops, one by one, a summary item that is over 12 words, not in the course language (from
    four words), without an English gloss or lemma, equal once normalised to an item the learner
    has or to one kept before it; M5 drops a mistake whose words are in no learner line. Items
    are saved with ids from the SHA-256 of their normalised target, so asking again never adds one
    twice. The offline summary's items take the correction's English explanation as their English
    (nothing else is known offline).
  - Ending a conversation credits its session once (2 XP a learner turn, 5 a goal, the day and the
    streak, as any session) and marks it ended; a conversation with no learner turn earns nothing.
    **Summarise again** is the same command: a saved summary is returned with no request, and an
    unsaved one asks once more.
  - With AI not set up, `scenario_list` says `needs_setup` and `conversation_start` is
    `needs_consent`; the Conversations button on the path and the list itself open module 16's
    short panel ("A conversation uses AI: about $0.005 a turn with publik API, free with a local
    model.") before the consent dialog. With no connection or no local model the list says
    "Conversations need a connection or a local model." and offers no Start.
  - The reply is spoken by the interface through `PlayButton` (`tts_play` with the conversation's id
    as the session, so a natural voice's charge is counted), only for a turn that exists, that is,
    after validation. A conversation's tab is a screen of the path's history (`conversations`) and
    a running conversation is an activity left through its own buttons.
  - Golden cases: the one golden is `tests/fixtures/ai/P7/first-turn-request.json` (acceptance test
    2); the other rules are code tests in `crates/parley-core/tests/m11_conversation_roleplay.rs`
    over the hand-written answers of `tests/fixtures/ai/P7` and `P8`, since no `parley` command
    exposes a turn.
  - G5 and G8 are `live_g5` and `live_g8` in `crates/parley-cli/tests/gates_live.rs` with their
    thresholds in `scripts/gates/thresholds.toml`. G8 measures a scripted daily learner's
    conversation (ten turns and the summary) and counts the other features of the day at the
    figures of docs/PUBLIK-INTEGRATION.md §8 (one fresh lesson, ten judged answers, ten natural
    sentences, five speaking checks).

## Acceptance tests

Golden cases in `tests/cases/11-conversation-roleplay/`; code tests in
`crates/parley-core/tests/m11_conversation_roleplay.rs`; UI in `app/src/screens/Conversation/*.test.tsx`.
Contract tests 1 to 18 keep passing; this module adds tests 30, 31 and 34 of
`docs/PUBLIK-INTEGRATION.md` §11.

1. `conversation_start` for `cafe` in Spanish makes no AI request, stores the opening "¡Buenos días!
   ¿Qué le pongo?" as turn 0, and `tts_play` receives it.
2. The first turn's request equals the §6.9 example body (golden, system prompt fully rendered).
3. The third turn's request holds the system message, the opening, two earlier exchanges (assistant
   content without `reply_en`) and the new turn, in that order.
4. SSE fixture split mid-word and mid-escape → deltas whose last value equals the final `reply`;
   the first delta is emitted before the stream ends.
5. R1: a stream ending in invalid JSON → `conversation://withdrawn`, "The AI answer could not be
   used.", no turn stored, nothing cached; the learner's text is back in the input (UI test).
6. R2: an English `reply` of 6 words → invalid. R3: a 45-word reply at A1 → invalid.
7. R4: goals done `[greet]`, reply `["order_drink", "dance"]` → stored `["greet", "order_drink"]`.
8. R5: correction `original: "una leche"` when the learner wrote `Quiero una café` → the correction
   is dropped, the reply kept.
9. A reply word in neither the known lemmas nor the syllabus is in `new_words`; **Add to reviews**
   creates an item in `es.personal.conversation` with two new cards.
10. With cap 12, the twelfth turn's system prompt contains "This is the last turn: close the
    conversation politely and set \"end\" to true."; a thirteenth `conversation_turn` →
    `turn_cap_reached` and its message. A reply with `end: true` disables the input.
11. Charges of 300 (P6), 4,900 (P7) and 600 (P5) micros → "This conversation: $0.0058".
12. Summary, valid fixture → the summary, 2 mistakes and 3 new items saved as new cards; M2 (9
    items), M3 (61-word summary) → invalid; M4 (an item equal to an existing one) and M5 (a mistake
    not in any learner line) → only that entry dropped.
13. Summary invalid → each in-turn correction becomes an item (lemmas from the forms table);
    **Summarise again** makes exactly one request.
14. A 402 on a turn → the text stays in the input, the message and one link show; the conversation
    stays resumable; after a success needs-credit clears.
15. With `FailingNet` and no local provider, the Conversation tab shows "Conversations need a
    connection or a local model." and `conversation_start` is not offered.
    With AI not set up, the tab opens module 16's short AI panel first, before the consent dialog.
16. Spoken turn: `conversation_transcribe` makes one P6 request and returns the text; `conversation_turn`
    with `spoken: true` stores `input_mode = spoken`.
17. 5 learner turns and 3 goals done → 25 XP; the local date becomes active for the streak.
18. Resume after a restart: a conversation with 4 turns shows them, and the next request carries all 4
    exchanges.
19. Gate G5 (live): first delta p50 ≤ 2.5 s, ≥ 95% valid turns; gate G8 (live): a scripted daily
    learner costs ≤ $0.10 in the recommended configuration; results recorded in
    `scripts/gates/thresholds.toml` and the cost figures of PUBLIK-INTEGRATION §8 updated.
20. A backup exported after two conversations round-trips them exactly; a backup without the two
    arrays (made before this module) still imports, with no conversations.

## Status

Done (2026-12-15), apart from what is left below.

Left:

- Acceptance test 19: gates G5 and G8 are written (`live_g5`, `live_g8`) and their thresholds set,
  but they spend money from a publik balance and are the maintainer's to run
  (`scripts/gates/run --live G5`, `--live G8`); their results are not yet in
  `scripts/gates/thresholds.toml` and the cost figures of PUBLIK-INTEGRATION §8 are unchanged.
- The items a conversation saves are new cards of `<lang>.personal.conversation`, which is off the
  path (`ord` −1), so no lesson or review yet builds exercises for them; practising them is the next
  step (a way to learn that skill, and template exercises that accept words outside the
  syllabus).
