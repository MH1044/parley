# 22: Quick round

## Goal

One lesson in five ends with a quick round: eight pairs of words the learner has already met, to
match in 30 seconds. It is a change of pace, not a test: running out of time just ends the round
and counts what was matched, it never fails the lesson, takes nothing from the XP and writes
nothing to the cards or the review log. It can be skipped.

In testing, every lesson had the same shape from its first exercise to its last, and the one
surprise a learner asked for was a short, timed round now and then ("variety and surprise keep
lessons from feeling identical"). The "+5 perfect bonus" the same report asked for already exists
(module 15).

## Depends on

03 (`match_pairs`, the runner, XP), 04 (the lesson player), 15 (the lesson end), 17 (the
lesson's exercise order, which the round follows), 20 (the answer sounds and the reduced-motion
rule).

## Scope

1. **Which lessons.** A lesson started in learn mode (`lesson_start` with mode `learn`, whether
   built from templates, written by the AI, or stored from a course pack) gets a quick round when
   the learner has finished 4, 9, 14, ... lessons of the course's language so far, that is, when
   this one is the fifth, tenth, ... Reviews, practice, stories and placement never get one. The
   rule reads the count of finished lesson sessions of the language, so the same learner state
   always gives the same answer; quitting a lesson and starting it again does not move it.
2. **Which words.** The pairs are vocabulary items (not phrases or patterns, which are too long
   for a button) that the learner has met: items of the language with a card, plus the
   vocabulary items of the lesson itself (the learner has just seen them). Retired items are
   left out, and two pairs never share a target or a meaning, as in module 03's `match_pairs`.
   Which eight is drawn with the injected randomness, so a seeded test is stable. With fewer than
   eight such words there is no quick round.
3. **The round is the lesson's last exercise.** It is a `match_pairs` exercise with eight pairs
   and `timed_seconds: 30`, id `q1`, appended to the run after the lesson's own exercises and
   never stored with the lesson (a stored lesson replayed later gets its own rule again).
4. **Timer.** The learner presses **Start**; nothing is timed before that. The countdown is shown
   as seconds left. It runs only while the round is on screen and is paused while a dialog
   (Notes, Quit this lesson?, AI setup) is open. At 0 the round ends by itself. A screen reader is
   told "30 seconds" at the start and "10 seconds left" at 10; the changing figure is not read
   out each second. With reduced motion asked for, nothing animates: the bar is not drawn and
   the figure only changes. There is no setting to turn the timer off; **Skip** ends the round at
   any moment, before or during it.
5. **Matching.** Words are numbered 1 to 8 and meanings lettered A to H (keys work as in Match the
   pairs). A word and a meaning chosen in either order are checked at once: a right pair locks
   and takes the pair's colour and number; a wrong choice is let go, with a short "Not that one"
   line and a miss (not shown as a failure, not counted anywhere). There is no **Start over**.
   When all eight are made the round ends at once ("All 8 pairs").
6. **Grading and cards.** A quick round does not review any card, does not introduce an item,
   and writes nothing to the review log (I6 is unaffected). `exercise_submit` on it takes the
   right pairs made (`[i, i]`, a subset) and returns the grade `correct` when all eight were
   made and `almost` otherwise, with the message "{n} of 8 pairs". The answer is never
   `wrong`, so the lesson is still flawless. A round with no pair made is not submitted by the
   interface; the lesson end then has no line for it.
7. **XP.** None, for the round or its pairs. It would pay more per second than any other
   exercise, and the daily goal stays a measure of answers. It is not counted in "{correct} of
   {checked} correct", in `total`, in the session row's `exercises` or `correct`, in the words to
   watch, or in the perfect bonus. Quitting the lesson part way from the round pays for it as it
   does for any exercise: nothing.
8. **The lesson end.** `LessonSummary` gains `quick_round: { matched, pairs }` (left out of the
   JSON when the round was not played). The lesson end shows "Quick round: 6 of 8 pairs", or
   "Quick round: all 8 pairs".

## Files

- `crates/parley-core/src/exercise/{types.rs,run.rs,template.rs,check.rs}` (`timed_seconds` on
  `Body::MatchPairs`, the runner's quick-round path, the summary), `crates/parley-core/src/store/db.rs`
  (`finished_lessons(lang)`, `met_vocabulary(lang)`), `crates/parley-core/src/app/lesson.rs`
  (`quick_round` built when a lesson starts); the count grading is in the runner, not `grade.rs`
- `app/src/components/QuickRound.tsx`, `app/src/screens/Lesson/{Lesson,Summary}.tsx`,
  `app/src/api/commands.ts`, `app/src/strings/en.json`, `app/src/styles` for the round
- Docs: `README.md`, `docs/HANDBOOK.md`, `docs/ROADMAP.md`
- Tests: `crates/parley-core/tests/m22_quick_round.rs`, `app/src/test/m22/*.test.tsx`

## Interfaces

- `Body::MatchPairs` gains `timed_seconds: Option<u32>` (serde default, left out when none). The
  lesson format and `schemas/lesson.schema.json` do not change: a quick round is made when the
  lesson starts and is never stored or exchanged, so a stored lesson, a course pack and every AI
  response read exactly as before; `check.rs` refuses a lesson whose `match_pairs` has
  `timed_seconds`, so a written or imported lesson can never carry one. A timed `match_pairs`
  has exactly eight pairs, where an ordinary one keeps module 03's four or five.
- `LessonStarted.exercises` carries the round as its last exercise. No new command: the round
  is submitted with `exercise_submit`, and a timed `match_pairs` answered with a subset of its
  pairs is graded by count as above.
- `exercise::QuickRoundResult { matched: u32, pairs: u32 }` and `LessonSummary.quick_round:
  Option<QuickRoundResult>`.
- `Store::finished_lessons(lang) -> u32` and `Store::met_vocabulary(lang) -> Vec<ItemRow>`
  (items of the language with a card, not retired, kind vocabulary, in item id order).
- `exercise::quick_round(items, rng) -> Option<Exercise>` picks eight distinct pairs, or none.

## UI

- **Before Start**: "Quick round: match 8 pairs in 30 seconds. Nothing is lost if time runs out."
  with **Start** and **Skip**; the lesson's counter and Notes button stay.
- **During**: the countdown ("{n} s"), a bar that falls (not with reduced motion), the two
  columns, **Skip**. A live region says "30 seconds" and then "10 seconds left".
- **After**: "All 8 pairs" or "{n} of 8 pairs", a **Continue** button, which submits the pairs made
  (none made: nothing is submitted) and goes on to the lesson end. Time up shows "Time's up:
  {n} of 8 pairs".

## Messages

"Quick round: match 8 pairs in 30 seconds. Nothing is lost if time runs out."; **Start**;
**Skip**; "{n} seconds"; "30 seconds"; "10 seconds left"; "Not that one"; "All 8 pairs";
"{n} of 8 pairs"; "Time's up: {n} of 8 pairs"; **Continue**; "Quick round: {n} of 8 pairs";
"Quick round: all 8 pairs".

## Out of scope

- A setting to turn the quick round or the timer off, a longer or shorter timer, a quick round in
  reviews or on the path, and a quick round of sentences or listening.
- XP or streak effects, a high score, and anything that records a round beyond the lesson end's
  figure (the figure is not kept after the lesson end).
- A new command, a change to the lesson format, and any change to module 03's `match_pairs` for
  ordinary lessons.

## Design notes

- **Why the round touches no card.** Match the pairs reviews the card of the exercise's item
  after one all-or-nothing answer. A quick round is eight answers under time pressure on words
  the learner already knows; reviewing them would rate a guess under a clock as recall, and
  rating only some of them would be arbitrary. It is practice, so it is left out of scheduling.
- **Why no XP.** See Scope 7: it would be the cheapest XP in the app, and the report's other
  asks (the perfect bonus, the paused-lesson figure) already reward effort.
- **Why a count of finished lessons.** A lesson started again after a quit keeps its place, and a
  fresh install, a restored backup and the tests all see the same rule. The count is of the
  language, so a second course counts on its own.
- **Why `timed_seconds` and not a new type.** The interface already knows how to show pairs and
  the runner how to answer an exercise; a new `Body` variant would touch every exhaustive match
  in the core for no gain, and a field the validators refuse in stored lessons keeps the format
  closed.

## Acceptance tests

Core tests in `crates/parley-core/tests/m22_quick_round.rs` (seeded `SplitMix64`, fixed clock,
`FailingNet`); UI tests in `app/src/test/m22/`.

1. The count rule: with 0 to 3 finished lessons of the language `lesson_start` (learn) has no
   quick round; with 4 it has one as its last exercise; with 5 to 8 none; with 9 one. Another
   language's lessons do not count. A review, a practice and a story never have one.
2. The words: a learner with 20 met words gets eight pairs, all of them met words or the
   lesson's own, vocabulary only, no retired item, no repeated target or meaning, the same pairs
   for the same seed. With fewer than eight such words there is no round, and the lesson is as
   it was.
3. The round is not stored: the stored lesson (`lessons` row) has no `timed_seconds` and the same
   exercises as without the round; `check.rs` refuses a `match_pairs` with `timed_seconds`; a
   lesson stored before this module still loads.
4. Grading: all eight pairs submitted give `correct` with "8 of 8 pairs"; five give `almost`
   with "5 of 8 pairs"; no card is introduced or reviewed and the review log has the same rows
   as before the submit; a second submit is "already checked"; a timed round answered with a pair
   `[0, 3]` counts only the pairs `[i, i]`; the empty answer is refused.
5. Summary: after a lesson with the round answered 5 of 8, `correct`, `checked`, `total`, `xp`
   and `perfect_bonus` equal those of the same lesson without it (a flawless lesson keeps its
   +5), and `quick_round` is `{ matched: 5, pairs: 8 }`; a round not submitted leaves it out of
   the JSON; quitting from the round pays what the answers before it paid.
6. UI: the round shows its intro with **Start** and **Skip**; the countdown does not run before
   **Start**; with fake timers the figure falls once a second and the live region says "30
   seconds" at the start and "10 seconds left" once, at 10; at 0 the round ends with "Time's up";
   a dialog pauses it.
7. UI: a right choice locks a pair, a wrong one shows "Not that one" and leaves both sides free;
   all eight pairs end the round at once with "All 8 pairs"; keys 1 to 8 and A to H work.
8. UI: **Continue** submits exactly the pairs made, none made submits nothing; **Skip** before
   **Start** submits nothing; the lesson end shows "Quick round: 6 of 8 pairs".
9. UI: with reduced motion the bar is not drawn; without it the bar is.
10. Module 03's and 17's goldens and fixtures are unchanged, and the template lesson of every
    syllabus skill is unchanged (the round is made at lesson start, not by the composer).
11. With `FailingNet` every test above passes (I3); no hearts, energy or lesson limit is
    involved (I8).

## Status

Done (2026-12-18). Decisions made during implementation:

- The graded result of a partial round is `almost` (all eight `correct`), not `unchecked`: an
  unchecked answer can be decided later by "I was right" or the AI judge, which would review a
  card. `dont_know` and every other command that grades refuse a quick round.
- The round is made in `start_lesson_run`, after the lesson is stored, so the stored lesson never
  holds it; the runner keeps it out of every count through `LessonRun::counted`.
- **Skip** during the round goes to its result screen ("{n} of 8 pairs") rather than straight
  out, so the pairs made are still sent; **Skip** before **Start** leaves at once.
- Pair colours repeat after five (the page has five); the number is always shown.
- The lesson format, its schema and every golden are unchanged. Module 04's desktop test
  `t05` counts the verdicts of a lesson that now has a round; it leaves the round's verdict out,
  as the spec asks.
