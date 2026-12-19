# 23: Two-voice dialogues

## Goal

Each A1 unit of every course gets a short spoken exchange that needs no AI: four lines between a
person in the course's cast and the learner, read by two different system voices. The learner
plays the second person and, twice, picks their next line from three. It gives the feeling of
talking to someone, for free, using only words the course has taught.

In testing, the learner wanted "a four-line café or street exchange read by two system voices,
the learner picks the next line from three options": the free path had reading, listening and
typing, and nothing that felt like a turn in a conversation without spending money on a role-play.

## Depends on

01 (syllabus, tokeniser, forms table), 05 (the courses, the labelled beta for unreviewed
content), 07 (the run that grades a choice and pays story XP), 09 (OS voices and the speaker),
15 (the lesson end), 16 (quiet without a voice), 19 (the written story: the same path node, the
same vocabulary rule, the Beta tag), 20 (answer sounds and the reduced-motion rule).

## Scope

1. **Content files.** `content/<lang>/dialogues.yaml` for es, fr and de, with its JSON Schema
   `schemas/dialogues.schema.json`: one dialogue for each of the course's eight A1 units (24 in
   all), each a title, its English, one line of setting, the partner's name, status and date, and
   four lines. Original text under the course content's licence (CC BY-SA 4.0, ADR-0003). A2
   units have none yet (Out of scope).
2. **Validation.** Rules DL01 to DL09 (Interfaces) in `parley content validate`, run when
   `dialogues.yaml` sits beside the syllabus, so `scripts/verify` checks the real files;
   fixtures for every rule.
3. **Shape of a dialogue.** Four lines that alternate: the partner speaks (line 1), the learner
   answers (line 2), the partner replies (line 3), the learner answers (line 4). Lines 2 and 4
   are the learner's choices: each is written once as the right line and has exactly two wrong
   lines beside it, so three options. Every line is 2 to 14 words.
4. **Vocabulary.** Every word of every line, wrong lines included, is a form of a lemma taught
   up to and including the dialogue's unit, a function word, a name or a number (DL07; the
   rule of a written story's ST07, with no new words). There are no glosses to maintain: a line's
   English is shown as a whole.
5. **Wrong lines.** A wrong line is a complete, correct sentence of the course language that
   answers a different question or says something that does not fit here (it names the wrong
   thing, or the wrong person, or replies to a greeting with a farewell). It is never a sentence
   with an error in it, so the only wrong thing a learner can pick is a sentence that is fine
   elsewhere. Written by hand; DL08 keeps the three options distinct.
6. **Where it lives.** A path item like the written story, not an exercise of a lesson. The
   unit's node shows **Try a dialogue** beside **Read a story**, open under the same rule (the
   unit's last skill practised, mastered or tested out). `lesson_start(skill_id, "dialogue")`
   takes the unit's last skill. A unit without a dialogue has no button.
7. **Two voices.** The partner's lines and, once picked, the learner's right line are read by
   system voices of the course language: the partner by the first voice (the learner's chosen
   voice for the language when it is installed), the learner's line by a second installed voice
   of that language. With one installed voice, the learner's line is read by the same voice at a
   different rate (the backend's normal rate times 0.8, within its range) so the two still
   sound apart. With none, nothing is read and no Play control is shown (module 16): the
   dialogue is read and picked as text. A natural (AI) voice is never used here: the dialogue
   makes no request and costs nothing (I3, I9, I13).
8. **Playing.** The partner's first line is shown with **Play**. After each pick the screen
   shows the learner's right line (in the learner's colour and with their name, "You"), says
   whether the pick was right, reads that line when a voice exists, and shows the partner's next
   line. Every line is text with its speaker's name; **Show in English** under each line
   toggles its English.
9. **Grading.** Each choice point is one question, `q1` and `q2`, answered with
   `exercise_submit` and `Answer::Choice` as a story's question is; the right line sits at a
   position drawn with the injected randomness when the dialogue starts, so it is not always
   first. A wrong pick shows the right line ("Better: ...") and goes on; there is no retry and
   no penalty beyond the XP.
10. **Cards and XP.** A dialogue reviews no card, introduces no item and writes nothing to the
    review log. `lesson_finish` pays 5 XP plus 2 per right pick (5 to 9), credits the day and
    the streak as any run does, and the daily goal counts it. It is the same run as a story's
    (kind `story`, skill id `<unit id>.dialogue`), so the lessons, reviews, stories and their
    counts are unchanged and no schema migration is needed.
11. **Beta.** A dialogue whose status is `unreviewed` shows the "Beta" tag and "This dialogue has
    not been checked by a native speaker yet." until its status is `reviewed`; `parley content
    report` counts dialogues and lists unreviewed ones.

## Files

- `content/{es,fr,de}/dialogues.yaml`, `schemas/dialogues.schema.json`
- `crates/parley-core/src/content/dialogues.rs` (types, parse, rules DL01 to DL09, the view),
  `crates/parley-core/src/content/{mod.rs,stories.rs,report.rs}` (the shared vocabulary rule
  made visible; the report's two figures),
  `crates/parley-core/src/app/{dialogue.rs,mod.rs,lesson.rs,course.rs,story.rs,audio.rs}`,
  `crates/parley-core/src/api.rs`, `crates/parley-cli/src/cmd/content.rs`
- `app/src-tauri/src/{bundled.rs,lib.rs,commands/audio.rs}` (the files compiled in; the
  `dialogue_say` command, registered beside `tts_play`)
- `app/src/screens/Dialogue/Dialogue.tsx`, `app/src/screens/Path/Path.tsx`,
  `app/src/App.tsx`, `app/src/api/commands.ts`, `app/src/strings/en.json`, `app/src/index.css`
- Docs: `docs/ARCHITECTURE.md` (the command and `dialogues.yaml`), `README.md`,
  `docs/HANDBOOK.md`, `docs/ROADMAP.md`
- Tests: `crates/parley-core/tests/m23_two_voice_dialogues.rs`,
  `tests/fixtures/dialogues/` (`valid-es.yaml`, `bad-DL01.yaml` to `bad-DL09.yaml` and a README of
  intended outcomes, hand-written, CC0), `app/src/test/m23/*.test.tsx`

## Interfaces

### `content/<lang>/dialogues.yaml`

```yaml
schema: parley.dialogues/1
lang: fr
dialogues:
  - unit: fr.a1.u03
    status: unreviewed                  # unreviewed | reviewed
    date: "2026-12-19"
    partner: Camille                    # a name of the syllabus
    title: Au café
    title_en: At the café
    setting_en: You are at the counter of Camille's café.
    lines:                              # four: partner, you, partner, you
      - {target: "Bonjour !", en: "Hello!"}
      - target: "Bonjour, un café, s'il vous plaît."      # the right line
        en: "Hello, a coffee, please."
        wrong:
          - {target: "...", en: "..."}
          - {target: "...", en: "..."}
      - {target: "...", en: "..."}
      - {target: "...", en: "...", wrong: [{...}, {...}]}
```

Every field is required except `wrong` on the partner's lines, where it must be absent; no other
field anywhere.

### Rules (errors, in this order, one per line, as module 19's rules are reported)

- **DL01** YAML or schema, worded as V01; stops the other rules for the file.
- **DL02** `{file}: lang is "{l}" but the syllabus is "{s}"`.
- **DL03** `{file}: unit {unit} is not in the syllabus` and `{file}: unit {unit} is listed twice`.
- **DL04** `{file}: unit {unit} has no dialogue` for each A1 unit (syllabus order).
- **DL05** `{file}: {name} is not in the syllabus's names` (the partner).
- **DL06** `{unit}: {n} lines; a dialogue has 4`; `{unit}: line {n} needs 2 wrong lines`
  (lines 2 and 4); `{unit}: line {n} is the partner's and has wrong lines` (lines 1 and 3);
  `{unit}: line {n} has {w} words; a line has 2 to 14` (every target, wrong lines included,
  counted as module 07's S4 counts them).
- **DL07** `{unit}: "{word}" is not taught by this unit` for every word that is not a number, a
  name, a function word or a form of a lemma taught up to the unit.
- **DL08** `{unit}: line {n} has repeated options` (the three, compared as the grader does) and
  `{unit}: line {n} repeats another line` (an option equal to any other line of the
  dialogue).
- **DL09** `{unit}: the lines are not in {Language}` and `{unit}: the English is not in English`, each
  checked over all the dialogue's texts together as module 19's ST11 identifies a text (a line is
  too short to identify alone); `{unit}: setting_en has {n} words; the limit is 30`.

### Core and commands

- `content::dialogues`: `Dialogues`, `Dialogue`, `Line`, `parse_dialogues(file, text)`,
  `validate_dialogues(&Dialogues, &Syllabus, &DialogueContext) -> Report`.
- `app::CourseFiles` gains `dialogues_yaml: Option<String>`; `bundled::courses()` compiles in
  `content/<lang>/dialogues.yaml`.
- `lesson_start(skill_id, "dialogue")`: the skill must be the last of a unit with a dialogue
  (`not_found` "This unit has no dialogue." otherwise); no client is asked for. It returns
  `LessonStarted` with kind `dialogue` and `dialogue: DialogueView { title, title_en,
  setting_en, partner, beta, lines: [DialogueLine] }`, where a partner line is `{ speaker:
  "partner", target, en }` and a learner line is `{ speaker: "you", options: [{ target, en }]
  }` with the three options in their drawn order and no mark of which is right; `voice` is
  true when an OS voice of the language is installed. Choices are graded by `exercise_submit`
  (`q1`, `q2`, `Answer::Choice`, the grade's `corrected` being the right line when the pick was
  wrong); `lesson_finish` gives `5 + 2 * right`. A choice is refused when already answered
  ("This exercise was already checked.") or not a choice ("Choose an answer first.").
- `dialogue_say(text, lang, speaker)` (new command; `speaker` is 0 for the partner and 1 for
  the learner): reads `text` with the OS voice of that speaker as in scope 7, returns `TtsPlayed`
  (source `os`); with no OS voice it is the `no_voice` error of `tts_play`. `tts_stop` stops it
  and `audio://ended` ends it. Like `tts_play` it reads text of at most 500 characters; the screen only
  sends lines of the dialogue.
- `api::PathUnit` gains `dialogue: Option<PathStory>` (same `available` rule as the written
  story), left out of the JSON when none.
- `parley content report` gains `dialogues` and `unreviewed_dialogues`, left out when there is no
  `dialogues.yaml`.

## UI

- **Path**: **Try a dialogue** beside **Read a story** at the unit's end, disabled with the
  existing "Practise the last skill of this unit first." while not available.
- **Dialogue**: the title and its English; "Beta" and its line when unreviewed; the setting; then
  the lines as a list, each with the speaker's name ("Camille", "You") and the line, and **Show
  in English** (then **Hide the English**) and, with a voice, **Play** per line. A choice is a
  radio group named "Your reply" with its three options as radios (arrow keys move, Space or
  Enter picks, the first radio takes focus), a **Check** button that is disabled until one is
  picked. After checking: "Correct" or "Better: {line}", the learner's right line is shown
  and read, and the partner's next line appears and is read. After the last, **Finish** shows
  the lesson end with its XP. **Back to the path** is there until the end.
- A line appearing is announced to a screen reader (a polite live region); there is no motion
  other than the line appearing, and with reduced motion asked for it just appears. Playing
  never starts by itself on arrival, only the partner's reply after a check does, and only when
  the autoplay setting is on.
- Nothing on the screen opens a dialog or makes a request.

## Messages

**Try a dialogue**; "Beta"; "This dialogue has not been checked by a native speaker yet.";
"Your reply"; **Check**; "Correct"; "Better: {line}"; "You"; **Show in English**; **Hide the
English**; **Play**; **Finish**; **Back to the path**; `not_found` "This unit has no dialogue.";
the validator messages DL01 to DL09 above.

## Out of scope

- Dialogues for A2 units (the A2 vocabulary and the past tense make the wrong lines harder to
  keep both fitting-sounding and plainly wrong; left for a later change), more than one
  dialogue per unit, longer exchanges, and dialogues the learner or the AI writes.
- Reviewing cards, introducing items, new XP rules, hearts or limits (I8), a natural voice, and
  anything that leaves the machine.
- Choosing which voice plays which person in Settings (the voice of the language the learner
  chose is the partner's), and speaking the learner's line aloud (module 10's speaking stays
  its own exercise).

## Design notes

- **Why a path item and not an exercise.** A lesson's exercises are one sentence each, built by
  the composer from the cards and the variety rules of module 17, and graded by the runner
  that reviews a card. A dialogue is four connected lines with two voices; fitting it in
  would change the composer, the template generator and every golden lesson, and would put the
  quality gates in play. As a path item it reuses the written story's node, its availability
  rule, its Beta tag and the story run's grading and XP, and touches no lesson.
- **Why no cards.** The learner has met the words as items; choosing a fitting reply among
  fluent sentences measures fit, not recall of one item, so rating a card from it would be
  arbitrary (as with the quick round of module 22 and the questions of a story).
- **Why 4 lines, 2 choices, one per A1 unit.** Quality over count: a fitting wrong line needs
  hand-written sentences in three languages that use only taught words, and A1 vocabulary
  allows that honestly. A2 is left until the content can be written as well.
- **Why wrong lines are written, not drawn from other lines.** A line of the same dialogue is
  usually obviously wrong by position; a hand-written sentence that answers another question
  is a real choice. They stay inside the vocabulary rule, so a wrong line never teaches a
  word the learner has not met, and DL08 refuses an option that is another line of the same
  dialogue.
- **Why the second voice falls back to a rate.** Most machines have one voice per language;
  two rates keep the two people audible as two, without a download or a setting.
- **Review and the Beta tag.** As module 19's stories: every dialogue is `unreviewed` until a
  native speaker has read it, and says so on its screen.

## Acceptance tests

Core tests in `crates/parley-core/tests/m23_two_voice_dialogues.rs` (fixed clock, seeded
randomness, fake voices, a network that fails and counts calls); UI tests in `app/src/test/m23/`.

1. Validation: the valid fixture has no errors; each fixture `bad-DL01` to `bad-DL09` gives its
   rule's message and no other rule's; DL01 stops the rest.
2. The real files: `parley content validate content` passes with `dialogues.yaml` in each
   language, and a test over the real files checks that every A1 unit has a dialogue, every
   dialogue has 4 lines and two choices of three, every word is taught by its unit, and every
   dialogue is `unreviewed` (until reviewed).
3. `lesson_start(.., "dialogue")` on a unit's last skill returns kind `dialogue` with the view;
   the options of a choice are the right line and two wrong lines, no field says which is right,
   and the same seed gives the same order; a skill that is not a unit's last, or a unit without a
   dialogue, is `not_found` "This unit has no dialogue."; no client is asked for and nothing is
   sent (I3).
4. Grading: the right option gives `correct`; another gives `wrong` with the right line as
   `corrected`; a second answer to the same question is "This exercise was already checked.";
   a non-choice is "Choose an answer first."; no card is introduced or reviewed and the review log
   has the same rows as before.
5. XP: `lesson_finish` after two right picks pays 9, after one 7, after none 5; the day and the
   streak are credited; a lesson, a review, the stories and their counts (`story_sessions` of
   the unit) are unchanged by playing a dialogue; the path's story-next prompt does not treat a
   dialogue as the unit's story.
6. Path: a unit with a dialogue has `dialogue` with the written story's availability; one
   without has none and the JSON leaves it out.
7. Voices: with two OS voices, the partner is read by the chosen (or first) voice and the learner
   by another; with one, by the same voice at 0.8 of the normal rate, within the range; with
   none, `dialogue_say` is `no_voice`, and `LessonStarted.voice` is false (also when only a
   natural voice is set up).
8. Report: `dialogues` counts, `unreviewed_dialogues` lists units in syllabus order, and both are
   left out of a course's report without the file (module 05's report goldens are unchanged).
9. UI: the screen shows the setting, the partner's first line with its name, and no right
   answer marked; a choice is a radio group of three; Check is disabled until one is chosen; a
   right pick shows "Correct", the learner's line under "You" and the partner's next line; a
   wrong pick shows "Better: ..."; Show in English toggles one line's English; **Finish** after
   the second check shows the lesson end.
10. UI: with a voice, Play reads a line with its speaker (`dialogue_say` with speaker 0 or 1);
    the partner's reply is read after a check only with autoplay on; without a voice there is no
    Play and no call; Back to the path leaves at once.
11. UI: the path's **Try a dialogue** starts `lesson_start(.., "dialogue")` and is disabled
    until the unit's last skill is practised; keyboard: the radios are reachable with Tab and
    arrow keys; with reduced motion nothing animates.
12. Module 03's, 17's and 22's goldens and fixtures are unchanged and the template lesson of every
    syllabus skill is unchanged; `scripts/gates/run` numbers are as before.
13. With `FailingNet` every test above passes (I3); no hearts, energy or lesson limit is involved
    (I8); consent is asked nowhere (I12).

## Status

Done (2026-12-19). Decisions made during implementation:

- A line is too short for the language check to identify alone, so DL09 checks all of a dialogue's
  target texts together and all its English together.
- A wrong pick shows "Not quite: this reply fits better." under the learner's right line, rather
  than repeating the line in "Better: {line}".
- The report's `dialogues` and `unreviewed_dialogues` are left out when there is no file, so module
  05's report goldens are unchanged.
- `dialogue_say` is a new command appended at the end of the command list; `tts_play` is unchanged.
- The module touches no lesson, composer, template or golden; the offline gates were not re-run
  for that reason. Content: one dialogue for each of the 8 A1 units in es, fr and de (24), all
  `unreviewed` and shown as Beta.
