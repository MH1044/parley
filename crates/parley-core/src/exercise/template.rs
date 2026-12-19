//! The template generator: every exercise type from the syllabus and sentence packs, without AI,
//! deterministic for a seed (docs/modules/03-exercise-engine-and-grading.md, Design notes). It is
//! the offline course, and fills the gaps an AI lesson leaves.

use super::check::{Allowed, CheckCtx, check_exercise, max_words};
use super::compose::{Plan, PlanEntry, Step, run_order};
use super::types::{Body, Exercise, ExerciseType, Lesson, Origin};
use super::wordbank::word_bank;
use crate::content::{
    Cefr, Example, Forms, Item, ItemKind, Lang, Lemma, Syllabus, TaughtForms, Token, nfc, tokenise,
};
use crate::env::{Rng, below, shuffle};
use crate::grading::normalise;
use crate::grading::normalise::words;
use crate::store::ItemRow;

/// What the generator draws on.
#[derive(Clone, Copy, Debug)]
pub struct TemplateCtx<'a> {
    pub syllabus: &'a Syllabus,
    pub forms: &'a Forms,
    /// Every item of the syllabus (`derive_items`), for distractors and pairs.
    pub items: &'a [Item],
    pub allowed: &'a Allowed,
    /// Sentence-pack sentences a `fill_gap` may use, besides the syllabus examples.
    pub sentences: &'a [Example],
    /// The lesson's skill.
    pub skill_id: &'a str,
    /// The item ids of the lesson plan, in order.
    pub plan_items: &'a [String],
}

impl TemplateCtx<'_> {
    /// The position of a skill in syllabus order.
    fn skill_position(&self, skill_id: &str) -> Option<usize> {
        self.syllabus
            .skills()
            .position(|(_, skill)| skill.id == skill_id)
    }

    /// The CEFR level of the lesson's skill, which sets the longest main text.
    fn level(&self) -> Option<Cefr> {
        self.syllabus
            .skills()
            .find(|(_, skill)| skill.id == self.skill_id)
            .map(|(_, skill)| skill.cefr)
    }

    /// The syllabus lemma written `text` (its first occurrence).
    fn lemma(&self, text: &str) -> Option<&Lemma> {
        let text = nfc(text);
        self.syllabus
            .skills()
            .flat_map(|(_, skill)| skill.lemmas.iter())
            .find(|lemma| nfc(&lemma.lemma) == text)
    }
}

/// Vocabulary goes with vocabulary; phrases and patterns go together.
fn same_group(a: ItemKind, b: ItemKind) -> bool {
    (a == ItemKind::Vocab) == (b == ItemKind::Vocab)
}

/// Three distractors and the gloss, shuffled: the first glosses of other items of the same group
/// in the item's skill, then in earlier skills, never equal (normal form) to an accepted English
/// answer of the item or to each other; up to 3 at random from the same skill, the rest at
/// random from earlier skills. Fewer than 3 in all: none.
fn pick_meaning(item: &Item, ctx: &TemplateCtx, rng: &mut dyn Rng) -> Option<Body> {
    let gloss = item.en.first()?;
    let lang = item.lang;
    let own = ctx.skill_position(&item.skill)?;
    let mut taken: Vec<String> = item
        .accepted
        .to_en
        .iter()
        .chain(&item.en)
        .map(|en| normalise(lang, en))
        .collect();
    let mut pool = |earlier: bool| -> Vec<String> {
        let mut found = Vec::new();
        for other in ctx.items {
            if other.id == item.id || !same_group(other.kind, item.kind) {
                continue;
            }
            let Some(position) = ctx.skill_position(&other.skill) else {
                continue;
            };
            let wanted = if earlier {
                position < own
            } else {
                position == own
            };
            let Some(first) = other.en.first() else {
                continue;
            };
            let norm = normalise(lang, first);
            if wanted && !norm.is_empty() && !taken.contains(&norm) {
                taken.push(norm);
                found.push(first.clone());
            }
        }
        found
    };
    let mut same = pool(false);
    let mut earlier = pool(true);
    if same.len() + earlier.len() < 3 {
        return None;
    }
    shuffle(&mut same, rng);
    same.truncate(3);
    let rest = 3 - same.len();
    if rest > 0 {
        shuffle(&mut earlier, rng);
        earlier.truncate(rest);
    } else {
        earlier.clear();
    }
    let mut options: Vec<String> = vec![gloss.clone()];
    options.extend(same);
    options.extend(earlier);
    shuffle(&mut options, rng);
    let answer_index = options.iter().position(|option| option == gloss)? as u32;
    Some(Body::PickMeaning {
        prompt_target: item.target.clone(),
        options,
        answer_index,
    })
}

/// The byte offset of `tokens[index]` in `text`: tokens come in text order and each surface is a
/// substring of the text, so each is found after the one before it.
fn token_offset(text: &str, tokens: &[Token], index: usize) -> Option<usize> {
    let mut cursor = 0;
    for (i, token) in tokens.iter().enumerate() {
        let at = cursor + text[cursor..].find(&token.surface)?;
        if i == index {
            return Some(at);
        }
        cursor = at + token.surface.len();
    }
    None
}

/// A sentence with a form of the item's lemma gapped: one at random among the examples of every
/// skill up to and including the lesson's and the pack sentences that contain a form of the
/// lemma, whose tokens are all allowed and that have at most `max_words` words. The first such
/// token becomes `___`. Single-word vocabulary lemmas only.
fn fill_gap(item: &Item, ctx: &TemplateCtx, rng: &mut dyn Rng) -> Option<Body> {
    if item.kind != ItemKind::Vocab {
        return None;
    }
    let lemma_text = item.lemmas.first()?;
    if lemma_text.chars().any(char::is_whitespace) {
        return None;
    }
    let taught = TaughtForms::of(ctx.lemma(lemma_text)?);
    let limit = max_words(ctx.level().unwrap_or(item.cefr));
    let lang = item.lang;
    let examples: Vec<(&str, Option<&str>)> = match ctx.skill_position(ctx.skill_id) {
        Some(last) => ctx
            .syllabus
            .skills()
            .take(last + 1)
            .flat_map(|(_, skill)| skill.examples.iter())
            .map(|example| {
                (
                    example.target.as_str(),
                    example.en.first().map(String::as_str),
                )
            })
            .collect(),
        None => Vec::new(),
    };
    let candidates: Vec<(&str, Option<&str>, Vec<Token>)> = examples
        .into_iter()
        .chain(ctx.sentences.iter().map(|example| {
            (
                example.target.as_str(),
                example.en.first().map(String::as_str),
            )
        }))
        .filter_map(|(text, en)| {
            let tokens = tokenise(lang, text, ctx.forms);
            let usable = tokens.iter().any(|token| taught.matches(token))
                && tokens.iter().all(|token| ctx.allowed.allows(token))
                && words(&normalise(lang, text)).len() <= limit;
            usable.then_some((text, en, tokens))
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let (text, sentence_en, tokens) = &candidates[below(rng, candidates.len())];
    let index = tokens.iter().position(|token| taught.matches(token))?;
    let surface = &tokens[index].surface;
    let at = token_offset(text, tokens, index)?;
    let sentence = format!("{}___{}", &text[..at], &text[at + surface.len()..]);
    Some(Body::FillGap {
        sentence,
        answer: surface.clone(),
        full_sentence: text.to_string(),
        hint_en: item.en.first()?.clone(),
        sentence_en: sentence_en.map(str::to_string),
    })
}

/// Four pairs: the item and the next vocabulary items of the plan, with distinct targets and
/// glosses, in random order, and the order their English sides are shown in (`english_order`).
/// Fewer than 4: none.
fn match_pairs(item: &Item, ctx: &TemplateCtx, rng: &mut dyn Rng) -> Option<Body> {
    const PAIRS: usize = 4;
    if item.kind != ItemKind::Vocab {
        return None;
    }
    let lang = item.lang;
    let start = ctx
        .plan_items
        .iter()
        .position(|id| *id == item.id)
        .map_or(0, |i| i + 1);
    let mut pairs: Vec<[String; 2]> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut add = |candidate: &Item, pairs: &mut Vec<[String; 2]>| {
        let Some(gloss) = candidate.en.first() else {
            return;
        };
        let target = normalise(lang, &candidate.target);
        let english = normalise(lang, gloss);
        if target.is_empty() || english.is_empty() {
            return;
        }
        if seen.iter().any(|(t, e)| *t == target || *e == english) {
            return;
        }
        seen.push((target, english));
        pairs.push([candidate.target.clone(), gloss.clone()]);
    };
    add(item, &mut pairs);
    for id in &ctx.plan_items[start.min(ctx.plan_items.len())..] {
        if pairs.len() == PAIRS {
            break;
        }
        if let Some(other) = ctx
            .items
            .iter()
            .find(|other| other.id == *id && other.kind == ItemKind::Vocab)
        {
            add(other, &mut pairs);
        }
    }
    if pairs.len() < PAIRS {
        return None;
    }
    shuffle(&mut pairs, rng);
    let english_order = Some(english_order(pairs.len(), rng));
    Some(Body::MatchPairs {
        pairs,
        english_order,
        timed_seconds: None,
    })
}

/// How many pairs a quick round shows, and how long it lasts (module 22).
pub const QUICK_ROUND_PAIRS: usize = 8;
pub const QUICK_ROUND_SECONDS: u32 = 30;

/// A quick round (module 22): a timed `match_pairs` of eight pairs drawn from `words`, the
/// vocabulary the learner has met, with distinct targets and glosses on each side, and the order
/// the English sides are shown in. Its id is `q1`, its item the first pair's. Fewer than eight
/// usable words: none.
pub fn quick_round(words: &[ItemRow], rng: &mut dyn Rng) -> Option<Exercise> {
    let mut candidates: Vec<&ItemRow> = words
        .iter()
        .filter(|word| word.kind == ItemKind::Vocab && !word.retired)
        .collect();
    shuffle(&mut candidates, rng);
    let mut pairs: Vec<[String; 2]> = Vec::new();
    let mut item_ids: Vec<&str> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for word in candidates {
        let Some(gloss) = word.en.first() else {
            continue;
        };
        let target = normalise(word.lang, &word.target);
        let english = normalise(word.lang, gloss);
        if target.is_empty()
            || english.is_empty()
            || seen.iter().any(|(t, e)| *t == target || *e == english)
        {
            continue;
        }
        seen.push((target, english));
        pairs.push([word.target.clone(), gloss.clone()]);
        item_ids.push(&word.id);
        if pairs.len() == QUICK_ROUND_PAIRS {
            break;
        }
    }
    if pairs.len() < QUICK_ROUND_PAIRS {
        return None;
    }
    let english_order = Some(english_order(pairs.len(), rng));
    Some(Exercise {
        id: "q1".to_string(),
        item_id: item_ids[0].to_string(),
        facet: ExerciseType::MatchPairs.facet(),
        origin: Origin::Template,
        body: Body::MatchPairs {
            pairs,
            english_order,
            timed_seconds: Some(QUICK_ROUND_SECONDS),
        },
    })
}

/// The order a `match_pairs` exercise shows the English sides of its `n` pairs in, as pair
/// indexes: the indexes shuffled with `rng`, and, when the shuffle leaves them in the pairs' own
/// order, turned by 1 to n − 1 places (drawn), so the meanings never line up with their words.
/// Fewer than 2 pairs have only the one order.
pub fn english_order(n: usize, rng: &mut dyn Rng) -> Vec<u32> {
    let mut order: Vec<u32> = (0..n as u32).collect();
    if n < 2 {
        return order;
    }
    shuffle(&mut order, rng);
    let fixed: Vec<usize> = (0..n).filter(|&at| order[at] as usize == at).collect();
    if fixed.len() == n {
        // The pairs' own order: turned by a drawn step, as before.
        order.rotate_left(1 + below(rng, n - 1));
    } else if fixed.len() == 1 {
        // One pair on its own row (added after testing, 2026-12-03: word 1 sat beside its
        // meaning A): it changes places with the next row, which then holds neither its own.
        let at = fixed[0];
        order.swap(at, (at + 1) % n);
    } else if fixed.len() > 1 {
        // Several on their own rows: they pass their meanings round among themselves.
        let first = order[fixed[0]];
        for k in 0..fixed.len() - 1 {
            order[fixed[k]] = order[fixed[k + 1]];
        }
        order[fixed[fixed.len() - 1]] = first;
    }
    order
}

/// Whether `order` can show the English sides of `n` pairs: every pair index once, and none on
/// its own pair's row (with fewer than 2 pairs, the one order there is). Until testing showed a
/// word beside its own meaning (2026-12-03), only the pairs' own order as a whole was ruled out.
pub fn is_english_order(order: &[u32], n: usize) -> bool {
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    let every_index = sorted.len() == n
        && sorted
            .iter()
            .enumerate()
            .all(|(at, &index)| index as usize == at);
    every_index
        && (n < 2
            || order
                .iter()
                .enumerate()
                .all(|(at, &index)| index as usize != at))
}

/// Gives a `match_pairs` exercise without a usable `english_order` one drawn with `rng`: an AI
/// exercise, an imported one, or one stored before exercises carried the order. A usable order and
/// every other type are left as they are.
pub fn give_english_order(ex: &mut Exercise, rng: &mut dyn Rng) {
    if let Body::MatchPairs {
        pairs,
        english_order: order,
        ..
    } = &mut ex.body
        && !order
            .as_deref()
            .is_some_and(|given| is_english_order(given, pairs.len()))
    {
        *order = Some(english_order(pairs.len(), rng));
    }
}

/// One template exercise of `kind` for `item`, or none when the item cannot give one (no
/// distractors, no sentence, too few pairs). Its facet is the type's; its id is left empty for
/// the lesson to number.
pub fn template(
    item: &Item,
    kind: ExerciseType,
    ctx: &TemplateCtx,
    rng: &mut dyn Rng,
) -> Option<Exercise> {
    let gloss = item.en.first();
    let body = match kind {
        ExerciseType::PickMeaning => pick_meaning(item, ctx, rng)?,
        ExerciseType::TranslateToTarget => Body::TranslateToTarget {
            prompt_en: gloss?.clone(),
            target: item.target.clone(),
            accepted: item.accepted.to_target.clone(),
            tiles: Some(word_bank(
                &item.target,
                item.lang,
                ctx.allowed,
                ctx.forms,
                rng,
            )),
        },
        ExerciseType::TranslateToEn => Body::TranslateToEn {
            prompt_target: item.target.clone(),
            accepted: item.accepted.to_en.clone(),
        },
        ExerciseType::ListenType => Body::ListenType {
            text: item.target.clone(),
            accepted: item.accepted.to_target.clone(),
        },
        ExerciseType::Speak => Body::Speak {
            text: item.target.clone(),
            prompt_en: gloss?.clone(),
        },
        ExerciseType::FillGap => fill_gap(item, ctx, rng)?,
        ExerciseType::MatchPairs => match_pairs(item, ctx, rng)?,
    };
    Some(Exercise {
        id: String::new(),
        item_id: item.id.clone(),
        facet: kind.facet(),
        origin: Origin::Template,
        body,
    })
}

/// The types tried for a plan entry: its own, then its fallbacks.
fn attempts(kind: ExerciseType) -> &'static [ExerciseType] {
    use ExerciseType::*;
    match kind {
        MatchPairs => &[MatchPairs, PickMeaning, TranslateToEn],
        PickMeaning => &[PickMeaning, TranslateToEn],
        FillGap => &[FillGap, TranslateToTarget],
        ListenType => &[ListenType, TranslateToEn],
        Speak => &[Speak, TranslateToTarget],
        TranslateToTarget => &[TranslateToTarget],
        TranslateToEn => &[TranslateToEn],
    }
}

/// The template lesson of a plan: one exercise per entry, id `e{n}`, the entry's type tried
/// first and then its fallbacks (`match_pairs` → `pick_meaning` → `translate_to_en`;
/// `pick_meaning` → `translate_to_en`; `fill_gap` → `translate_to_target`; `listen_type` →
/// `translate_to_en`; `speak` → `translate_to_target`), keeping the first that passes
/// `check_exercise` with the entry's item's lemmas as focus and the lesson's earlier exercises as
/// `seen`. An entry with none is dropped. `max_words` comes from the lesson skill's level. Last,
/// the run rule walks the exercises made (module 17), since a fallback can make a new run of one
/// type; an exercise keeps its id `e{n}` wherever it moves.
pub fn template_lesson(plan: &Plan, ctx: &TemplateCtx, seq: u32, rng: &mut dyn Rng) -> Lesson {
    let mut made: Vec<Exercise> = Vec::new();
    let mut seen: Vec<(ExerciseType, String)> = Vec::new();
    for entry in &plan.entries {
        if let Some(ex) = template_for_entry(entry, ctx, &seen, rng) {
            seen_push(&mut seen, ctx.syllabus.lang, &ex);
            made.push(ex);
        }
    }
    let steps: Vec<Step> = made
        .iter()
        .map(|ex| Step {
            item_id: ex.item_id.clone(),
            facet: ex.facet,
            kind: ex.kind(),
            partners: shown_partners(ex, ctx),
        })
        .collect();
    let mut slots: Vec<Option<Exercise>> = made.into_iter().map(Some).collect();
    let exercises: Vec<Exercise> = run_order(&steps)
        .into_iter()
        .filter_map(|k| slots[k].take())
        .collect();
    Lesson {
        schema: Lesson::SCHEMA.to_string(),
        lang: ctx.syllabus.lang,
        skill_id: ctx.skill_id.to_string(),
        seq,
        origin: Origin::Template,
        exercises,
        ai: None,
    }
}

/// The other items of the plan whose words a `match_pairs` exercise shows; none for another type.
fn shown_partners(ex: &Exercise, ctx: &TemplateCtx) -> Vec<String> {
    let Body::MatchPairs { pairs, .. } = &ex.body else {
        return Vec::new();
    };
    pairs
        .iter()
        .filter_map(|[target, _]| {
            ctx.items
                .iter()
                .find(|item| {
                    item.id != ex.item_id
                        && item.target == *target
                        && ctx.plan_items.contains(&item.id)
                })
                .map(|item| item.id.clone())
        })
        .collect()
}

/// Adds an exercise's type and normalised first main text to `seen` (L7's memory).
pub(crate) fn seen_push(seen: &mut Vec<(ExerciseType, String)>, lang: Lang, ex: &Exercise) {
    if let Some(first) = ex.targets().first() {
        seen.push((ex.kind(), normalise(lang, first)));
    }
}

/// The lemmas of the syllabus an item practises, as L9's focus.
pub(crate) fn focus_of(syllabus: &Syllabus, item: &Item) -> Vec<Lemma> {
    item.lemmas
        .iter()
        .filter_map(|lemma| {
            let text = nfc(lemma);
            syllabus
                .skills()
                .flat_map(|(_, skill)| skill.lemmas.iter())
                .find(|found| nfc(&found.lemma) == text)
                .cloned()
        })
        .collect()
}

/// The exercise `template_lesson` gives one plan entry after the exercises of `seen`: the entry's
/// type, then its fallbacks, the first that passes `check_exercise`; id `e{n}` and the entry's
/// facet. None when the item is unknown or no type gives a passing exercise.
pub(crate) fn template_for_entry(
    entry: &PlanEntry,
    ctx: &TemplateCtx,
    seen: &[(ExerciseType, String)],
    rng: &mut dyn Rng,
) -> Option<Exercise> {
    let item = ctx.items.iter().find(|item| item.id == entry.item_id)?;
    let limit = max_words(ctx.level().unwrap_or(Cefr::A1));
    let focus = focus_of(ctx.syllabus, item);
    let check = CheckCtx {
        lang: ctx.syllabus.lang,
        forms: ctx.forms,
        allowed: ctx.allowed,
        max_words: limit,
        focus: &focus,
        seen,
    };
    let mut ex = attempts(entry.kind).iter().find_map(|&kind| {
        template(item, kind, ctx, rng).filter(|ex| check_exercise(ex, &check).is_ok())
    })?;
    ex.id = format!("e{}", entry.n);
    ex.facet = entry.facet;
    Some(ex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::test_support::{EXAMPLE_SYLLABUS, example_forms};
    use crate::content::{Lang, derive_items, parse_syllabus, schema_errors};
    use crate::env::SplitMix64;
    use crate::exercise::compose::{Capabilities, ComposeRequest, compose};
    use crate::srs::Facet;
    use crate::store::Store;

    const SKILL: &str = "es.a1.u01.s01";

    struct Fixture {
        syllabus: Syllabus,
        forms: Forms,
        items: Vec<Item>,
        allowed: Allowed,
    }

    fn fixture() -> Fixture {
        let syllabus = parse_syllabus("valid-es.yaml", EXAMPLE_SYLLABUS).unwrap();
        let forms = example_forms();
        let items = derive_items(&syllabus, &forms);
        let allowed = Allowed::for_skill(&syllabus, &[], SKILL);
        Fixture {
            syllabus,
            forms,
            items,
            allowed,
        }
    }

    impl Fixture {
        fn ctx<'a>(&'a self, plan_items: &'a [String]) -> TemplateCtx<'a> {
            TemplateCtx {
                syllabus: &self.syllabus,
                forms: &self.forms,
                items: &self.items,
                allowed: &self.allowed,
                sentences: &[],
                skill_id: SKILL,
                plan_items,
            }
        }

        fn item(&self, short: &str) -> &Item {
            let id = format!("{SKILL}#{short}");
            self.items.iter().find(|item| item.id == id).unwrap()
        }
    }

    #[test]
    fn pick_meaning_never_offers_an_accepted_gloss_twice() {
        let f = fixture();
        let item = f.item("l:gracias");
        for seed in 0..50 {
            let ex = template(
                item,
                ExerciseType::PickMeaning,
                &f.ctx(&[]),
                &mut SplitMix64::new(seed),
            )
            .unwrap();
            let Body::PickMeaning {
                prompt_target,
                options,
                answer_index,
            } = &ex.body
            else {
                panic!("{ex:?}");
            };
            assert_eq!(prompt_target, "gracias");
            assert_eq!(options[*answer_index as usize], "thank you");
            let others: Vec<&String> = options
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != *answer_index as usize)
                .map(|(_, o)| o)
                .collect();
            assert_eq!(others.len(), 3);
            for other in others {
                assert!(other != "thank you" && other != "thanks", "{options:?}");
            }
            assert_eq!(ex.facet, Facet::Receptive);
        }
        // A phrase takes its distractors from the skill's three other phrases.
        let phrase = f.item("e:1");
        let ex = template(
            phrase,
            ExerciseType::PickMeaning,
            &f.ctx(&[]),
            &mut SplitMix64::new(0),
        )
        .unwrap();
        let Body::PickMeaning { mut options, .. } = ex.body else {
            panic!()
        };
        options.sort();
        assert_eq!(
            options,
            [
                "Good morning.",
                "Good night, Ana.",
                "Goodbye, thank you.",
                "Hi, how are you?"
            ]
        );
        let mut first = f.items.clone();
        first.retain(|item| item.kind == ItemKind::Vocab && item.id != f.item("l:hola").id);
        first.truncate(2);
        let few = TemplateCtx {
            items: &first,
            ..f.ctx(&[])
        };
        assert!(
            template(
                f.item("l:hola"),
                ExerciseType::PickMeaning,
                &few,
                &mut SplitMix64::new(0)
            )
            .is_none(),
            "fewer than three distractors"
        );
    }

    #[test]
    fn fill_gap_blanks_the_first_form_of_the_lemma() {
        let f = fixture();
        let ex = template(
            f.item("l:día"),
            ExerciseType::FillGap,
            &f.ctx(&[]),
            &mut SplitMix64::new(3),
        )
        .unwrap();
        assert_eq!(
            ex.body,
            Body::FillGap {
                sentence: "Buenos ___.".into(),
                answer: "días".into(),
                full_sentence: "Buenos días.".into(),
                hint_en: "day".into(),
                sentence_en: Some("Good morning.".into()),
            }
        );
        assert_eq!(ex.facet, Facet::Productive);
        let none = template(
            f.item("e:1"),
            ExerciseType::FillGap,
            &f.ctx(&[]),
            &mut SplitMix64::new(3),
        );
        assert!(none.is_none(), "phrases have no gap");
        let ex = template(
            f.item("l:hola"),
            ExerciseType::FillGap,
            &f.ctx(&[]),
            &mut SplitMix64::new(3),
        )
        .unwrap();
        let Body::FillGap {
            sentence, answer, ..
        } = &ex.body
        else {
            panic!()
        };
        assert_eq!(
            (sentence.as_str(), answer.as_str()),
            ("___, ¿qué tal?", "Hola")
        );
    }

    #[test]
    fn match_pairs_takes_the_next_words_of_the_plan() {
        let f = fixture();
        let ids: Vec<String> = [
            "l:hola", "l:adiós", "e:1", "l:hola", "l:bueno", "l:día", "l:noche",
        ]
        .iter()
        .map(|s| format!("{SKILL}#{s}"))
        .collect();
        let ex = template(
            f.item("l:hola"),
            ExerciseType::MatchPairs,
            &f.ctx(&ids),
            &mut SplitMix64::new(1),
        )
        .unwrap();
        let Body::MatchPairs {
            pairs,
            english_order,
            ..
        } = &ex.body
        else {
            panic!()
        };
        let mut targets: Vec<&str> = pairs.iter().map(|p| p[0].as_str()).collect();
        targets.sort();
        assert_eq!(targets, ["adiós", "bueno", "el día", "hola"]);
        assert!(pairs.contains(&["el día".to_string(), "day".to_string()]));
        let order = english_order
            .as_deref()
            .expect("the English sides have an order");
        assert!(is_english_order(order, pairs.len()), "{order:?}");
        let short: Vec<String> = ids[..3].to_vec();
        let none = template(
            f.item("l:hola"),
            ExerciseType::MatchPairs,
            &f.ctx(&short),
            &mut SplitMix64::new(1),
        );
        assert!(none.is_none(), "fewer than 4 words");
    }

    /// A source whose every draw makes `shuffle` keep five items or fewer in their order.
    struct Unshuffled;

    impl Rng for Unshuffled {
        fn next_u64(&mut self) -> u64 {
            // 59 leaves 4 over 5, 3 over 4, 2 over 3 and 1 over 2: each item swaps with itself.
            59
        }
    }

    #[test]
    fn the_english_order_is_never_the_pairs_order() {
        for n in 2..=5usize {
            let own: Vec<u32> = (0..n as u32).collect();
            for seed in 0..300u64 {
                let order = english_order(n, &mut SplitMix64::new(seed));
                let mut sorted = order.clone();
                sorted.sort_unstable();
                assert_eq!(sorted, own, "n {n} seed {seed}: every pair once");
                assert_ne!(order, own, "n {n} seed {seed}: not the pairs' order");
                assert!(
                    order.iter().enumerate().all(|(at, &i)| i as usize != at),
                    "n {n} seed {seed}: no meaning on its own word's row: {order:?}"
                );
                assert!(is_english_order(&order, n));
                assert_eq!(
                    order,
                    english_order(n, &mut SplitMix64::new(seed)),
                    "n {n} seed {seed}: the same seed gives the same order"
                );
            }
            let order = english_order(n, &mut Unshuffled);
            assert!(
                is_english_order(&order, n),
                "n {n}: a shuffle that keeps the pairs' order is turned: {order:?}"
            );
        }
        // Drawn, not fixed: every one of the 9 orders of four pairs with no meaning on its own
        // word's row turns up.
        let seen: std::collections::BTreeSet<Vec<u32>> = (0..2_000u64)
            .map(|seed| english_order(4, &mut SplitMix64::new(seed)))
            .collect();
        assert_eq!(seen.len(), 9);
        assert!(!is_english_order(&[0, 1, 2, 3], 4), "the pairs' own order");
        assert!(!is_english_order(&[1, 0, 2], 4), "a pair missing");
        assert!(!is_english_order(&[1, 1, 2, 3], 4), "a pair twice");
        assert!(!is_english_order(&[4, 0, 1, 2], 4), "no pair 4");
        assert!(
            !is_english_order(&[1, 0, 2, 3], 4),
            "two meanings on their own rows"
        );
        assert!(
            !is_english_order(&[0, 2, 3, 1], 4),
            "the first word beside its meaning"
        );
        assert!(is_english_order(&[1, 0, 3, 2], 4));
        assert!(is_english_order(&[1, 2, 3, 0], 4));
    }

    #[test]
    fn an_exercise_without_a_usable_english_order_gets_one() {
        let pairs: Vec<[String; 2]> = (0..4).map(|i| [format!("t{i}"), format!("e{i}")]).collect();
        let exercise = |english_order: Option<Vec<u32>>| Exercise {
            id: "e1".into(),
            item_id: format!("{SKILL}#l:hola"),
            facet: Facet::Receptive,
            origin: Origin::CoursePack,
            body: Body::MatchPairs {
                pairs: pairs.clone(),
                english_order,
                timed_seconds: None,
            },
        };
        for given in [
            None,
            Some(vec![0, 1, 2, 3]),
            Some(vec![1, 2]),
            Some(vec![7, 0, 1, 2]),
        ] {
            let mut ex = exercise(given.clone());
            give_english_order(&mut ex, &mut SplitMix64::new(5));
            let Body::MatchPairs { english_order, .. } = &ex.body else {
                panic!()
            };
            let order = english_order.as_deref().expect("an order is given");
            assert!(is_english_order(order, 4), "{given:?} became {order:?}");
        }
        let mut kept = exercise(Some(vec![3, 2, 1, 0]));
        give_english_order(&mut kept, &mut SplitMix64::new(5));
        assert_eq!(
            kept,
            exercise(Some(vec![3, 2, 1, 0])),
            "a usable order stays"
        );
        let mut other = Exercise {
            body: Body::Speak {
                text: "hola".into(),
                prompt_en: "hello".into(),
            },
            ..exercise(None)
        };
        let before = other.clone();
        give_english_order(&mut other, &mut SplitMix64::new(5));
        assert_eq!(other, before, "other types are left as they are");
    }

    #[test]
    fn a_template_lesson_numbers_its_exercises_and_matches_the_schema() {
        let f = fixture();
        let mut store = Store::open_in_memory().unwrap();
        store.start_course(&f.syllabus, &f.forms, 0).unwrap();
        let request = ComposeRequest {
            lang: Lang::Es,
            skill_id: SKILL.into(),
            lesson_length: 12,
            new_items_per_lesson: 5,
            capabilities: Capabilities::default(),
        };
        let plan = compose(&request, &store, 0).unwrap();
        let ids: Vec<String> = plan.entries.iter().map(|e| e.item_id.clone()).collect();
        let lesson = template_lesson(&plan, &f.ctx(&ids), 1, &mut SplitMix64::new(9));
        assert_eq!(lesson.exercises.len(), plan.entries.len());
        for (ex, entry) in lesson.exercises.iter().zip(&plan.entries) {
            assert_eq!(ex.id, format!("e{}", entry.n));
            assert_eq!(
                (ex.item_id.as_str(), ex.facet),
                (entry.item_id.as_str(), entry.facet)
            );
        }
        // The run rule moved the pairs in front of the fifth intro (module 17).
        assert_eq!(lesson.exercises[4].kind(), ExerciseType::MatchPairs);
        let again = template_lesson(&plan, &f.ctx(&ids), 1, &mut SplitMix64::new(9));
        assert_eq!(lesson, again);
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../../../schemas/lesson.schema.json")).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        let value = serde_json::to_value(&lesson).unwrap();
        assert_eq!(schema_errors(&validator, &value), Vec::<String>::new());
        assert!(value["exercises"][4]["english_order"].is_array());
        let mut broken = value.clone();
        broken["exercises"][4]["english_order"] = serde_json::json!([0, 0, 1, 2]);
        assert!(!schema_errors(&validator, &broken).is_empty());
        let mut broken = value.clone();
        broken["exercises"][0]["options"] = serde_json::json!(["a", "b"]);
        assert!(!schema_errors(&validator, &broken).is_empty());
        let mut broken = value;
        broken["exercises"][0]["extra"] = serde_json::json!(1);
        assert!(!schema_errors(&validator, &broken).is_empty());
    }

    #[test]
    fn an_entry_falls_back_to_a_type_that_passes() {
        let f = fixture();
        let plan = Plan {
            entries: vec![crate::exercise::compose::PlanEntry {
                n: 1,
                item_id: format!("{SKILL}#l:hola"),
                facet: Facet::Receptive,
                kind: ExerciseType::MatchPairs,
                focus: "hola".into(),
                new: true,
            }],
        };
        let ids = vec![format!("{SKILL}#l:hola")];
        let lesson = template_lesson(&plan, &f.ctx(&ids), 1, &mut SplitMix64::new(0));
        assert_eq!(lesson.exercises.len(), 1);
        assert_eq!(lesson.exercises[0].kind(), ExerciseType::PickMeaning);
    }
}
