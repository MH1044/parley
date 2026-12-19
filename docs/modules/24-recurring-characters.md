# 24: Recurring characters

## Goal

Each course has one small cast, and the same people turn up wherever the course speaks to the
learner: on the unit banners, in the written stories, in the spoken dialogues and in the example
sentences of the lessons. Lucía and Pablo in Sevilla, Camille and Hugo in Lyon, Anna and Tom in
Hamburg. A name the learner has met on the path is the name they meet in a sentence, so the course
has somewhere to come back to and a little humour to come back for.

In testing, the learner asked for "one person (for example Léa in Lyon) who appears in exercises,
stories and unit banners". Modules 19 and 23 had already given each course its cast, its place and
its banners, but the three surfaces did not agree: a Spanish dialogue had the learner say "Me llamo
Pablo" while Pablo was Lucía's neighbour in the next one, the German dialogues put Anna behind a
café counter, a clothes-shop counter and a hotel desk although the stories make her a bicycle-shop
owner, and the lessons' example sentences used the same few names for nobody in particular.

## Depends on

01 (syllabus, `names`, the tokeniser), 03 (grading over the same sentences), 19 (the cast, the
banners and `stories.yaml`), 23 (the dialogues and their partners).

## Scope

1. **One cast, one source.** `content/<lang>/stories.yaml` stays the single place the course's
   people are defined. Its `cast` (the two recurring people) is unchanged; it gains an optional
   `locals` list: people the dialogues meet in one place each (a shop, a café counter, a hotel
   desk) who are not followed through the stories. Every cast and local name is one of the
   syllabus's `names`.
2. **Unit banners.** The banner each unit's story gives is the line the path shows under the unit's
   heading ("Lucía's bakery-café is in the centre of Seville. ..."). It must name a person of the
   cast, so that it says where they are. On the path the unit is a named region whose heading is
   the unit and whose accessible description is the banner, so a screen reader reads the two
   together.
3. **Dialogues keep to the cast.** A dialogue's partner is a person of the cast or a local. The
   learner is never called by a cast or local name (the learner has their own name in each
   course: Luis, Paul, Lukas), the partner may be addressed by name, and a local is the partner
   of one dialogue only, so a person has one place. The cast takes the dialogues that happen on
   their ground: Lucía the street (Sevilla) and the morning, Camille the street (Lyon) and the
   morning, Anna the street (Hamburg) and the morning; Pablo, Hugo and Tom their own. The shop, the
   hotel desk and, in German, the café counter are locals, each with one place.
4. **Exercise sentences.** The lessons' template exercises use the syllabus's authored example
   sentences. Where an example already carried a person, the generic name is swapped for the
   cast's when the sentence stays true to its teaching point: 9 of Spanish, 8 of French and 3 of
   German (Design notes). Grading is untouched: a name is a word like another to the normaliser
   and the validator, and a name of the course is in the syllabus's `names` as before. Sentences
   from the Tatoeba packs and AI lessons are untouched.
5. **Validation.** Rules ST12 and ST13 for `stories.yaml` and DL10 to DL12 for `dialogues.yaml`
   (Interfaces), in `parley content validate`, so `scripts/verify` checks the real files; the rules
   are tested over fixtures that carry one fault each.

## Files

- `content/{es,fr,de}/stories.yaml` (`locals`), `content/{es,fr,de}/dialogues.yaml` (partners,
  settings and the learner's name), `content/{es,fr,de}/syllabus.yaml` (the swapped examples;
  `names` in French and German for the new locals; no item ids change, so `ids.lock` is
  untouched), `schemas/stories.schema.json`
- `crates/parley-core/src/content/{stories.rs,dialogues.rs}`, `crates/parley-cli/src/cmd/content.rs`
- `app/src/screens/Path/Path.tsx` (the unit region and its description)
- Docs: `docs/HANDBOOK.md` (the validation sections), `docs/ARCHITECTURE.md` (`stories.yaml`),
  `docs/ROADMAP.md`
- Tests: `crates/parley-core/tests/m24_recurring_characters.rs`, `app/src/test/m24/banner.test.tsx`;
  `crates/parley-core/tests/m23_two_voice_dialogues.rs` gains `stories: None` on its context

## Interfaces

### `content/<lang>/stories.yaml`

```yaml
cast:                                   # unchanged: the two people of the stories
  - {name: Lucía, about_en: runs a small bakery-café in Seville}
  - {name: Pablo, about_en: her neighbour}
locals:                                 # optional: met in one place each, in the dialogues
  - {name: Laura, about_en: works in a clothes shop in Seville}
  - {name: Carmen, about_en: works at the desk of a small hotel in Valencia}
```

### Rules (errors, in rule order, as modules 19 and 23 report them)

- **ST05** (extended) every cast and local name is in the syllabus's names.
- **ST12** `{file}: {name} is listed twice in the cast` (in the cast, in the locals, or between
  them).
- **ST13** `{unit}: banner_en does not name anyone of the cast` (a possessive such as "Lucía's"
  names her; locals do not count).
- **DL10** `{file}: {name} is not in the cast of the stories` (a partner who is neither cast nor
  local).
- **DL11** `{unit}: line {n} names {name}, a person of the cast who is not the partner` (a
  learner's line, a wrong one included, that uses another person's name; the partner may be
  addressed).
- **DL12** `{unit}: {name} is already the partner of {other}; a local person has one place`.

DL10 to DL12 run only when `stories.yaml` sits beside `dialogues.yaml` (`DialogueContext` gains
`stories: Option<&Stories>`); a dialogues file without it keeps modules 23's rules.

## Messages

The validator messages above. No new UI string: the banner is module 19's text.

## Out of scope

- A third main character, character art, a name chosen by the learner, and a different cast in the
  A2 units (the A2 stories keep the pair).
- Names in the Tatoeba packs' sentences (a pack is built from a published corpus under its own
  licence and its names, Tom among them, are the corpus's) and in AI lessons and stories (their
  validators do not know a course's cast; a later change could pass it in the prompt, which is a
  new prompt version).
- Reworking the 1,565 syllabus examples to put the cast in each: most carry no person at all,
  and a name forced into a sentence about a table or a train teaches nothing.
- Spoken variety: the partner's voice is still module 23's first voice.

## Design notes

- **Why `locals`, not more cast.** A recurring person must recur. Seven of the eight dialogues of
  a course want a person at the counter, desk or street corner that the stories cannot give a
  place in every unit; making all of them cast would dilute the two people the learner is
  meant to come back to. Locals keep one job and one place each (DL12), so Carmen is the Valencia
  hotel desk wherever she appears, and the cast does everything else. The format change is one
  optional list in a content file compiled into the app, not a pack or course-pack format, so
  nothing published needs rebuilding.
- **Why validate the learner's name.** The right line of a dialogue is what the learner "says";
  saying "Me llamo Pablo" to Lucía and then meeting Pablo as her neighbour made the cast's names
  the learner's. DL11 asks only for names, so it is a check on tokens, not on meaning: "Mi madre
  se llama Ana" (Ana is neither cast nor local) stays a fine wrong line.
- **Why a possessive counts as naming (ST13).** The banners say "Lucía's bakery-café ..." and
  "Anna's bicycle shop ..."; those are the lines that say where the cast is, and they should not
  need a rewrite to pass.
- **The exercise sentences, honestly.** The syllabus has 518 examples in Spanish, 531 in
  French and 516 in German; the large majority have no person in them, and Spanish and French used
  only first names such as Ana, Luis, Marie and Paul for nobody in particular, German mostly
  Tom already. What changed: a first-name greeting (Buenas noches, Lucía), a place (Lucía es de
  Sevilla, Camille est de Lyon), an age, a language, a liking, and in French a pair (Hugo est aussi
  grand que Camille). First-person lines ("Me llamo Ana", "Je m'appelle Paul", "Ich bin Paul") stay,
  since the speaker is the learner, and so do relatives ("Mi madre se llama Ana": Carmen was
  swapped out because she is now the Valencia hotel desk; "Juan es mi hermano": Pablo is not the
  learner's brother). That is 20 of 1,565 (1.3%); under one example in ten carries a cast
  name in each course (a test keeps it modest). Quality over count: a name should appear where a
  person would plausibly be named.
- **Grading and the validator.** The tokeniser marks a capitalised word that is not a form as a
  name unless it starts the sentence, and the syllabus's `names` list admits any name in any
  example, story or dialogue; the normaliser ignores case and punctuation and keeps one name
  distinct from another. Swapping Ana for Lucía therefore needs no change in grading, the
  coverage rules or the ids (an example keeps its id; only its text changed). A learner who types
  "Lucia" for "Lucía" gets the same accent note as for any word.
- **Beta.** Every changed or new line stays `unreviewed` in its file and so shows as Beta; the
  swapped syllabus examples sit in units already listed unreviewed in `review.yaml`.
- **The path.** The banner is a plain paragraph already; the section becomes a labelled region
  with the banner as its description. Nothing is announced twice: the heading names the region and
  the paragraph, which is also its description, is read once with the unit.

## Acceptance tests

Core tests in `crates/parley-core/tests/m24_recurring_characters.rs`; UI test in
`app/src/test/m24/`.

1. The seed fixtures with a cast (and one local) pass ST05 to ST13 and DL02 to DL12.
2. ST12: a person in both the cast and the locals gives its message; ST05 also refuses a local who
   is not in the syllabus's names.
3. ST13: a banner without a cast name gives its message; a possessive is accepted.
4. DL10: a partner who is not in the cast or locals gives its message.
5. DL11: the learner called by a cast name gives its message; addressing the partner passes.
6. DL12: a local who is the partner of two dialogues gives its message.
7. Without `stories.yaml` the cast rules do not run.
8. The shipped casts are exactly Lucía and Pablo with Laura and Carmen (es), Camille and Hugo with
   Marie and Julie (fr), Anna and Tom with Maria, Sabine and Klaus (de); the shipped stories and
   dialogues pass every rule; every local is the partner of exactly one dialogue; every partner
   is cast or local.
9. The first Spanish dialogue's learner is "Luis", and no learner line of a Spanish dialogue names
   Pablo unless Pablo is the partner.
10. Each main person is in at least 3 examples of their course, fewer than one example in ten
    carries a cast name, and the seven spot-checked changed sentences are in their syllabus.
11. A name is a name: "Lucía" tokenises as one, the normaliser ignores case and punctuation around
    it and tells Lucía from Pablo.
12. UI: a unit's banner sits directly under its heading and is the region's accessible
    description; a unit without a banner has a name and no description.
13. `parley content validate content` passes; module 03's, 17's and 22's goldens and fixtures and
    the template lessons are unchanged; `scripts/gates/run` numbers are as before; no request is
    made (I3).

## Status

Done (2026-12-19). Offline gates after the change: G3 11000 of 11000 plan entries over 1000 lessons
(1.0000); grading p99 passes; the template-lesson time gate stays over its 200 ms limit at 259 ms on
es.a2.u06.s01, as it was before this module (261 ms, and 353 ms in module 17's notes), so this
module leaves it where it was. All changed content stays unreviewed (Beta) until a native speaker
reads it.
