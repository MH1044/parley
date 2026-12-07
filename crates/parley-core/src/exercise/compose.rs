//! The lesson composer: which items a lesson practises, in which order, and with which exercise
//! type (docs/modules/03-exercise-engine-and-grading.md, Design notes). Deterministic: the plan
//! depends only on the store and `now_ms`.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::types::ExerciseType;
use crate::content::{ItemKind, Lang};
use crate::grading::normalise;
use crate::grading::normalise::words;
use crate::srs::{Facet, due_queue, retrievability};
use crate::store::{ItemRow, Store, StoreError};

/// What the device can do: play audio, record from a microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Capabilities {
    pub audio_out: bool,
    pub mic: bool,
}

/// What a lesson is composed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeRequest {
    pub lang: Lang,
    pub skill_id: String,
    /// The most entries of the plan (the `lesson_length` setting).
    pub lesson_length: usize,
    /// The most items the lesson introduces (the `new_items_per_lesson` setting).
    pub new_items_per_lesson: usize,
    pub capabilities: Capabilities,
}

/// One planned exercise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanEntry {
    /// The entry's place in the plan, from 1.
    pub n: u32,
    pub item_id: String,
    pub facet: Facet,
    pub kind: ExerciseType,
    /// The item's target.
    pub focus: String,
    /// The item is introduced by this lesson.
    pub new: bool,
}

/// A lesson plan.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Plan {
    pub entries: Vec<PlanEntry>,
}

/// How many entries a capability turns into its audio type.
const AUDIO_ENTRIES: usize = 2;
/// The longest focus, in words, a `speak` entry may have.
const SPEAK_MAX_WORDS: usize = 8;
/// The fewest distinct vocabulary items a `match_pairs` entry needs.
const PAIR_ITEMS: usize = 4;
/// The most entries whose focus is a word the lesson does not introduce (module 17); a word it
/// introduces keeps module 03's intro, productive entry and `match_pairs`.
pub const OLD_WORD_ENTRIES: usize = 2;

/// The exercise type for a card: receptive vocabulary `pick_meaning`; receptive phrase or
/// pattern `translate_to_en`; productive vocabulary `fill_gap`, or `translate_to_target` when
/// its lemma has a space; productive phrase or pattern `translate_to_target`.
pub(crate) fn kind_for(item: &ItemRow, facet: Facet) -> ExerciseType {
    match (item.kind, facet) {
        (ItemKind::Vocab, Facet::Receptive) => ExerciseType::PickMeaning,
        (_, Facet::Receptive) => ExerciseType::TranslateToEn,
        (ItemKind::Vocab, Facet::Productive) => {
            let multiword = item
                .lemmas
                .first()
                .is_some_and(|lemma| lemma.chars().any(char::is_whitespace));
            if multiword {
                ExerciseType::TranslateToTarget
            } else {
                ExerciseType::FillGap
            }
        }
        (_, Facet::Productive) => ExerciseType::TranslateToTarget,
    }
}

/// The two types a class of entry alternates between, in plan order (module 17, Design notes):
/// receptive vocabulary `pick_meaning` then `translate_to_en`; productive vocabulary `fill_gap`
/// then `translate_to_target`; receptive phrase or pattern `translate_to_en` then `pick_meaning`;
/// productive phrase or pattern `translate_to_target` only.
fn rotation_of(kind: ItemKind, facet: Facet) -> [ExerciseType; 2] {
    use ExerciseType::*;
    match (kind == ItemKind::Vocab, facet) {
        (true, Facet::Receptive) => [PickMeaning, TranslateToEn],
        (true, Facet::Productive) => [FillGap, TranslateToTarget],
        (false, Facet::Receptive) => [TranslateToEn, PickMeaning],
        (false, Facet::Productive) => [TranslateToTarget, TranslateToTarget],
    }
}

/// The types of a plan's entries, given in plan order: each class (vocabulary or phrase and
/// pattern, receptive or productive) takes the type its previous entry did not; an item's first
/// exercise of the lesson, when it is receptive vocabulary, is always `pick_meaning`, the
/// gentlest, and a multiword lemma's productive entry always `translate_to_target`, as
/// [`kind_for`] gives it.
#[derive(Default)]
struct Rotation {
    last: HashMap<(bool, Facet), ExerciseType>,
    met: HashSet<String>,
}

impl Rotation {
    fn next(&mut self, item: &ItemRow, facet: Facet) -> ExerciseType {
        let vocab = item.kind == ItemKind::Vocab;
        let [first, second] = rotation_of(item.kind, facet);
        let kind = if vocab && facet == Facet::Receptive && !self.met.contains(&item.id) {
            ExerciseType::PickMeaning
        } else if kind_for(item, facet) == ExerciseType::TranslateToTarget {
            ExerciseType::TranslateToTarget
        } else if self.last.get(&(vocab, facet)) == Some(&first) {
            second
        } else {
            first
        };
        self.last.insert((vocab, facet), kind);
        self.met.insert(item.id.clone());
        kind
    }

    /// An entry whose type is set (a `match_pairs`) still meets its item.
    fn meet(&mut self, item_id: &str) {
        self.met.insert(item_id.to_string());
    }
}

/// The most exercises of one type in a row that the run rule leaves, where it can move another
/// in between (module 17).
pub const MAX_RUN: usize = 3;

/// What the run rule knows of one exercise of a lesson, planned or made.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    pub item_id: String,
    pub facet: Facet,
    pub kind: ExerciseType,
    /// For a `match_pairs`, the other items whose words it shows.
    pub partners: Vec<String>,
}

/// How many steps of `order` ask a direction whose other direction is among the previous
/// [`REVERSE_GAP`] steps, and how many `match_pairs` partners have no step before their
/// `match_pairs`.
fn faults(steps: &[Step], order: &[usize]) -> (usize, usize) {
    let opposite = |a: &Step, b: &Step| {
        a.item_id == b.item_id
            && a.facet != b.facet
            && a.kind != ExerciseType::MatchPairs
            && b.kind != ExerciseType::MatchPairs
    };
    let mut close = 0;
    let mut unmet = 0;
    for (i, &k) in order.iter().enumerate() {
        let start = i.saturating_sub(REVERSE_GAP);
        if order[start..i]
            .iter()
            .any(|&p| opposite(&steps[p], &steps[k]))
        {
            close += 1;
        }
        unmet += steps[k]
            .partners
            .iter()
            .filter(|partner| !order[..i].iter().any(|&p| steps[p].item_id == **partner))
            .count();
    }
    (close, unmet)
}

/// The run rule (module 17, Design notes): walking the steps in order, one that would be the
/// fourth of a type in a row has the nearest later step of another type moved in front of it,
/// when the move passes no step of the moved step's own item (so an item's first exercise stays
/// first), leaves no `match_pairs` partner unmet that was met, and brings no direction within
/// [`REVERSE_GAP`] of its other direction; with no such step the run stays. The order, as
/// indexes into `steps`.
pub(crate) fn run_order(steps: &[Step]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..steps.len()).collect();
    let mut i = MAX_RUN;
    while i < order.len() {
        let kind = steps[order[i]].kind;
        if order[i - MAX_RUN..i].iter().all(|&k| steps[k].kind == kind) {
            let (close, unmet) = faults(steps, &order);
            let found = (i + 1..order.len()).find_map(|j| {
                let moved = &steps[order[j]];
                if moved.kind == kind
                    || order[i..j]
                        .iter()
                        .any(|&k| steps[k].item_id == moved.item_id)
                {
                    return None;
                }
                let mut trial = order.clone();
                let step = trial.remove(j);
                trial.insert(i, step);
                let (c, u) = faults(steps, &trial);
                (c <= close && u <= unmet).then_some(trial)
            });
            if let Some(trial) = found {
                order = trial;
            }
        }
        i += 1;
    }
    order
}

/// The other items a `match_pairs` entry at `k` will show, as the template finds them: the
/// vocabulary items after its item's first entry, in plan order, whose target and first meaning
/// differ from those already taken, up to four pairs with its own.
fn pair_partners(
    entries: &[PlanEntry],
    k: usize,
    rows: &HashMap<String, ItemRow>,
    lang: Lang,
) -> Vec<String> {
    const PAIRS: usize = 4;
    let key = |row: &ItemRow| {
        (
            normalise(lang, &row.target),
            normalise(lang, row.en.first().map_or("", String::as_str)),
        )
    };
    let Some(own) = rows.get(&entries[k].item_id) else {
        return Vec::new();
    };
    let mut seen = vec![key(own)];
    let mut partners = Vec::new();
    let start = entries
        .iter()
        .position(|e| e.item_id == entries[k].item_id)
        .map_or(0, |i| i + 1);
    for entry in &entries[start..] {
        if seen.len() == PAIRS {
            break;
        }
        let Some(row) = rows.get(&entry.item_id) else {
            continue;
        };
        if row.kind != ItemKind::Vocab {
            continue;
        }
        let (target, english) = key(row);
        if target.is_empty()
            || english.is_empty()
            || seen.iter().any(|(t, e)| *t == target || *e == english)
        {
            continue;
        }
        seen.push((target, english));
        partners.push(entry.item_id.clone());
    }
    partners
}

/// A card the fill may take: its retrievability, its place in the syllabus, its facet, its item.
type FillCard = (f64, usize, Facet, String);

/// How far apart two skills' syllabus places are, so a later skill's items sort after an
/// earlier one's when retrievability ties.
const SKILL_STRIDE: usize = 100_000;

/// The cards of `ids` the fill may take (the item's syllabus position plus `base`), leaving out
/// (item, facet) pairs already planned.
fn fill_cards(
    store: &Store,
    ids: &[String],
    base: usize,
    planned: &HashSet<(String, Facet)>,
    now_ms: i64,
) -> Result<Vec<FillCard>, StoreError> {
    let mut cards = Vec::new();
    for (position, id) in ids.iter().enumerate() {
        for facet in Facet::ALL {
            if planned.contains(&(id.clone(), facet)) {
                continue;
            }
            if let Some(card) = store.card(id, facet)? {
                cards.push((
                    retrievability(&card, now_ms),
                    base + position,
                    facet,
                    id.clone(),
                ));
            }
        }
    }
    Ok(cards)
}

/// The store's items, read once each.
struct Items<'a> {
    store: &'a Store,
    rows: HashMap<String, ItemRow>,
}

impl Items<'_> {
    fn get(&mut self, id: &str) -> Result<&ItemRow, StoreError> {
        if !self.rows.contains_key(id) {
            let row = self.store.item(id)?;
            self.rows.insert(id.to_string(), row);
        }
        Ok(&self.rows[id])
    }
}

/// A plan entry before numbering.
struct Draft {
    item_id: String,
    facet: Facet,
    kind: ExerciseType,
    focus: String,
    new: bool,
}

/// How many exercises at least separate an item's two directions: a sentence just translated
/// into English is not asked back into the course language within the next three exercises,
/// whose answer would still be on screen in the learner's mind.
pub const REVERSE_GAP: usize = 3;

/// Whether two entries of the same item ask its two directions (receptive and productive), so
/// the second would be answered from the first. `match_pairs` shows words side by side and is
/// not a direction.
fn mirrors(a: &PlanEntry, b: &PlanEntry) -> bool {
    a.item_id == b.item_id
        && a.facet != b.facet
        && a.kind != ExerciseType::MatchPairs
        && b.kind != ExerciseType::MatchPairs
}

/// How many entries ask a direction whose other direction is among the previous
/// [`REVERSE_GAP`] entries.
fn close_mirrors(entries: &[PlanEntry]) -> usize {
    (0..entries.len())
        .filter(|&i| {
            let start = i.saturating_sub(REVERSE_GAP);
            entries[start..i]
                .iter()
                .any(|prev| mirrors(prev, &entries[i]))
        })
        .count()
}

/// How many steps the search for an order with no close directions may take before the plan
/// falls back to the greedy order and its repairs; a lesson of 20 entries needs far fewer.
const SEARCH_STEPS: usize = 20_000;

/// An order of `left` after `placed` in which no direction is within [`REVERSE_GAP`] of its other
/// direction and each item's entries keep their order, trying the entries in plan order at every
/// place, so the first order found is the one closest to the plan; none when there is none or the
/// search runs out of steps.
fn arrange(
    left: Vec<PlanEntry>,
    placed: Vec<PlanEntry>,
    budget: &mut usize,
) -> Option<Vec<PlanEntry>> {
    if left.is_empty() {
        return Some(placed);
    }
    for k in 0..left.len() {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let recent = &placed[placed.len().saturating_sub(REVERSE_GAP)..];
        if left[..k].iter().any(|e| e.item_id == left[k].item_id)
            || recent.iter().any(|prev| mirrors(prev, &left[k]))
        {
            continue;
        }
        let mut rest = left.clone();
        let chosen = rest.remove(k);
        let mut next = placed.clone();
        next.push(chosen);
        if let Some(found) = arrange(rest, next, budget) {
            return Some(found);
        }
    }
    None
}

/// Spaces out an item's two directions (added after testing, 2026-12-03; module 17's variety
/// rules), so a sentence just translated is not asked back within [`REVERSE_GAP`] exercises.
/// A bounded search finds the order closest to the plan with no such pair, keeping each item's
/// entries in their order; when it finds none, the plan is taken in order, each place skipping
/// entries that would be that close to their other direction, and then, while two directions
/// are still that close, the later one moves to the nearest later place, or
/// failing that the earlier one to the nearest earlier place, that leaves fewer such pairs in
/// the plan; the earlier one never moves in front of another entry of its own item, so an item's
/// first exercise stays first. A plan that cannot be improved (a short review of one card's two
/// directions) stays as it is. Entries are renumbered from 1.
pub fn space_out_mirrors(entries: &mut Vec<PlanEntry>) {
    if close_mirrors(entries) == 0 {
        return;
    }
    let mut budget = SEARCH_STEPS;
    if let Some(found) = arrange(entries.clone(), Vec::new(), &mut budget) {
        *entries = found;
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.n = i as u32 + 1;
        }
        return;
    }
    // First, in plan order: each place takes the first entry left that is its item's next one
    // and asks no direction whose other one is among the previous REVERSE_GAP places; when every
    // entry left would, the first one left.
    let mut left: Vec<PlanEntry> = std::mem::take(entries);
    while !left.is_empty() {
        let recent = &entries[entries.len().saturating_sub(REVERSE_GAP)..];
        let pick = (0..left.len())
            .find(|&k| {
                !left[..k].iter().any(|e| e.item_id == left[k].item_id)
                    && !recent.iter().any(|prev| mirrors(prev, &left[k]))
            })
            .unwrap_or(0);
        entries.push(left.remove(pick));
    }
    let mut count = close_mirrors(entries);
    'improve: while count > 0 {
        for i in 0..entries.len() {
            let start = i.saturating_sub(REVERSE_GAP);
            let Some(partner) = (start..i).find(|&j| mirrors(&entries[j], &entries[i])) else {
                continue;
            };
            // The later direction, further on.
            for target in i + 1..entries.len() {
                let mut trial = entries.clone();
                let moved = trial.remove(i);
                trial.insert(target, moved);
                let after = close_mirrors(&trial);
                if after < count {
                    *entries = trial;
                    count = after;
                    continue 'improve;
                }
            }
            // The earlier direction, further back, never in front of its own item's entries.
            for target in (0..partner).rev() {
                if entries[target..partner]
                    .iter()
                    .any(|e| e.item_id == entries[partner].item_id)
                {
                    break;
                }
                let mut trial = entries.clone();
                let moved = trial.remove(partner);
                trial.insert(target, moved);
                let after = close_mirrors(&trial);
                if after < count {
                    *entries = trial;
                    count = after;
                    continue 'improve;
                }
            }
        }
        break;
    }
    for (i, entry) in entries.iter_mut().enumerate() {
        entry.n = i as u32 + 1;
    }
}

/// The plan of a lesson of `req.skill_id` at `now_ms`:
///
/// 1. New items: the skill's first `new_items_per_lesson` items (syllabus order) with no cards,
///    each with its receptive intro, in order.
/// 2. When at least 4 distinct vocabulary items are among the new items and the due cards'
///    items, a receptive `match_pairs` entry for the first vocabulary item among the new items,
///    then among the due cards in queue order.
/// 3. The due cards (`due_queue`, at most `lesson_length`), alternating with the productive
///    entries of the new items (in order) until both run out.
/// 4. Fill: the cards of the skill's introduced items not already planned as (item, facet), by
///    retrievability at `now_ms` ascending, then the item's syllabus position, receptive first;
///    once every item of the skill is introduced, this skill's card and then the earlier
///    skills' card, in turn, each list in that order (module 17).
///
/// A word the lesson does not introduce is the focus of at most [`OLD_WORD_ENTRIES`] entries (a
/// `match_pairs` counting once, for its own item): a due card or a fill card past that is left
/// out, and the plan is shorter rather than padded (module 17).
///
/// Then each class of entry alternates its two types in plan order ([`Rotation`], module 17).
/// Last, an item's two directions are spaced at least [`REVERSE_GAP`] exercises apart
/// ([`space_out_mirrors`]), and no more than [`MAX_RUN`] exercises of one type are left in a row
/// where another can be moved in between ([`run_order`]).
///
/// The plan stops at `lesson_length` entries. With `audio_out` the first 2 `translate_to_en`
/// entries become `listen_type`; with `mic` the first 2 `translate_to_target` entries of phrase or
/// pattern items whose focus has at most 8 words become `speak`. An entry is `new` when its item
/// is one of the lesson's new items.
pub fn compose(req: &ComposeRequest, store: &Store, now_ms: i64) -> Result<Plan, StoreError> {
    let mut items = Items {
        store,
        rows: HashMap::new(),
    };
    let skill_items = store.item_ids(&req.skill_id)?;
    let mut new_items: Vec<String> = Vec::new();
    for id in &skill_items {
        if new_items.len() == req.new_items_per_lesson {
            break;
        }
        if store.card(id, Facet::Receptive)?.is_none()
            && store.card(id, Facet::Productive)?.is_none()
        {
            new_items.push(id.clone());
        }
    }
    let due = due_queue(store, req.lang, now_ms, req.lesson_length)?;

    let mut drafts: Vec<Draft> = Vec::new();
    let draft = |items: &mut Items, id: &str, facet: Facet, kind: Option<ExerciseType>| {
        let row = items.get(id)?;
        let new = new_items.iter().any(|n| n == id);
        Ok::<Draft, StoreError>(Draft {
            item_id: id.to_string(),
            facet,
            kind: kind.unwrap_or_else(|| kind_for(row, facet)),
            focus: row.target.clone(),
            new,
        })
    };

    // How many entries each item is the focus of; a word the lesson does not introduce has room
    // for at most OLD_WORD_ENTRIES (module 17), a match_pairs counting once, for its own item.
    let mut focus: HashMap<String, usize> = HashMap::new();
    let has_room = |focus: &HashMap<String, usize>, id: &str| {
        new_items.iter().any(|n| n == id) || focus.get(id).copied().unwrap_or(0) < OLD_WORD_ENTRIES
    };

    // 1. The receptive intros of the new items.
    for id in &new_items {
        drafts.push(draft(&mut items, id, Facet::Receptive, None)?);
        *focus.entry(id.clone()).or_default() += 1;
    }

    // 2. A match_pairs entry when there are enough vocabulary items.
    let mut vocab: Vec<String> = Vec::new();
    for id in new_items.iter().chain(due.iter().map(|card| &card.item_id)) {
        if items.get(id)?.kind == ItemKind::Vocab && !vocab.contains(id) {
            vocab.push(id.clone());
        }
    }
    if vocab.len() >= PAIR_ITEMS {
        drafts.push(draft(
            &mut items,
            &vocab[0],
            Facet::Receptive,
            Some(ExerciseType::MatchPairs),
        )?);
        *focus.entry(vocab[0].clone()).or_default() += 1;
    }

    // 3. Due cards, alternating with the productive entries of the new items.
    let mut due_iter = due.iter();
    let mut new_iter = new_items.iter();
    loop {
        let card = due_iter.next();
        if let Some(card) = card
            && has_room(&focus, &card.item_id)
        {
            drafts.push(draft(&mut items, &card.item_id, card.facet, None)?);
            *focus.entry(card.item_id.clone()).or_default() += 1;
        }
        let id = new_iter.next();
        if let Some(id) = id {
            drafts.push(draft(&mut items, id, Facet::Productive, None)?);
            *focus.entry(id.clone()).or_default() += 1;
        }
        if card.is_none() && id.is_none() {
            break;
        }
    }

    // 4. Fill with introduced cards not planned, the least remembered first: this skill's, and
    // once every item of the skill is introduced, in turn with the cards of every earlier skill
    // of the course (module 17), skipping words with no room left.
    let planned: HashSet<(String, Facet)> = drafts
        .iter()
        .map(|d| (d.item_id.clone(), d.facet))
        .collect();
    let mut this_skill = fill_cards(store, &skill_items, 0, &planned, now_ms)?;
    let mut introduced = true;
    for id in &skill_items {
        if store.card(id, Facet::Receptive)?.is_none()
            && store.card(id, Facet::Productive)?.is_none()
        {
            introduced = false;
            break;
        }
    }
    let mut earlier: Vec<FillCard> = Vec::new();
    if introduced {
        for (n, skill) in store.skills(req.lang)?.iter().enumerate() {
            if skill.id == req.skill_id {
                break;
            }
            let ids = store.item_ids(&skill.id)?;
            earlier.extend(fill_cards(
                store,
                &ids,
                (n + 1) * SKILL_STRIDE,
                &planned,
                now_ms,
            )?);
        }
    }
    for list in [&mut this_skill, &mut earlier] {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    }
    let (mut mine, mut theirs) = (this_skill.into_iter(), earlier.into_iter());
    let mut turn_mine = true;
    while drafts.len() < req.lesson_length {
        let next = |list: &mut std::vec::IntoIter<FillCard>| {
            list.find(|(_, _, _, id)| has_room(&focus, id))
        };
        let picked = if turn_mine {
            next(&mut mine).or_else(|| next(&mut theirs))
        } else {
            next(&mut theirs).or_else(|| next(&mut mine))
        };
        let Some((_, _, facet, id)) = picked else {
            break;
        };
        drafts.push(draft(&mut items, &id, facet, None)?);
        *focus.entry(id).or_default() += 1;
        turn_mine = !turn_mine;
    }
    drafts.truncate(req.lesson_length);

    // Each class alternates its types, in plan order (module 17).
    let mut rotation = Rotation::default();
    for d in drafts.iter_mut() {
        if d.kind == ExerciseType::MatchPairs {
            rotation.meet(&d.item_id);
        } else {
            d.kind = rotation.next(items.get(&d.item_id)?, d.facet);
        }
    }

    // Capabilities.
    if req.capabilities.audio_out {
        for d in drafts
            .iter_mut()
            .filter(|d| d.kind == ExerciseType::TranslateToEn)
            .take(AUDIO_ENTRIES)
        {
            d.kind = ExerciseType::ListenType;
        }
    }
    if req.capabilities.mic {
        let mut turned = 0;
        for d in drafts.iter_mut() {
            if turned == AUDIO_ENTRIES {
                break;
            }
            if d.kind != ExerciseType::TranslateToTarget {
                continue;
            }
            let phrase = items.get(&d.item_id)?.kind != ItemKind::Vocab;
            if phrase && words(&normalise(req.lang, &d.focus)).len() <= SPEAK_MAX_WORDS {
                d.kind = ExerciseType::Speak;
                turned += 1;
            }
        }
    }

    let mut entries: Vec<PlanEntry> = drafts
        .into_iter()
        .enumerate()
        .map(|(i, d)| PlanEntry {
            n: i as u32 + 1,
            item_id: d.item_id,
            facet: d.facet,
            kind: d.kind,
            focus: d.focus,
            new: d.new,
        })
        .collect();
    space_out_mirrors(&mut entries);
    let steps: Vec<Step> = entries
        .iter()
        .enumerate()
        .map(|(k, e)| Step {
            item_id: e.item_id.clone(),
            facet: e.facet,
            kind: e.kind,
            partners: if e.kind == ExerciseType::MatchPairs {
                pair_partners(&entries, k, &items.rows, req.lang)
            } else {
                Vec::new()
            },
        })
        .collect();
    let mut slots: Vec<Option<PlanEntry>> = entries.into_iter().map(Some).collect();
    let entries: Vec<PlanEntry> = run_order(&steps)
        .into_iter()
        .enumerate()
        .filter_map(|(i, k)| {
            slots[k].take().map(|mut entry| {
                entry.n = i as u32 + 1;
                entry
            })
        })
        .collect();
    Ok(Plan { entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::parse_syllabus;
    use crate::content::test_support::{EXAMPLE_SYLLABUS, example_forms};
    use crate::srs::{DAY_MS, Rating, SrsParams, Verdict};
    use crate::store::ReviewContext;

    const SKILL: &str = "es.a1.u01.s01";

    fn started() -> Store {
        let mut store = Store::open_in_memory().unwrap();
        let syllabus = parse_syllabus("valid-es.yaml", EXAMPLE_SYLLABUS).unwrap();
        store.start_course(&syllabus, &example_forms(), 0).unwrap();
        store
    }

    fn request(audio_out: bool, mic: bool) -> ComposeRequest {
        ComposeRequest {
            lang: Lang::Es,
            skill_id: SKILL.into(),
            lesson_length: 12,
            new_items_per_lesson: 5,
            capabilities: Capabilities { audio_out, mic },
        }
    }

    fn plan_entry(item: &str, facet: Facet, kind: ExerciseType) -> PlanEntry {
        PlanEntry {
            n: 0,
            item_id: item.into(),
            facet,
            kind,
            focus: item.into(),
            new: false,
        }
    }

    /// A sentence's two directions back to back are spaced three apart; other items keep their
    /// order, and an item's first exercise stays first.
    #[test]
    fn mirrors_are_spaced_out() {
        use ExerciseType::{FillGap, PickMeaning, TranslateToEn, TranslateToTarget};
        let mut entries = vec![
            plan_entry("a", Facet::Receptive, TranslateToEn),
            plan_entry("a", Facet::Productive, TranslateToTarget),
            plan_entry("b", Facet::Receptive, TranslateToEn),
            plan_entry("b", Facet::Productive, TranslateToTarget),
            plan_entry("c", Facet::Receptive, PickMeaning),
            plan_entry("d", Facet::Productive, FillGap),
            plan_entry("e", Facet::Receptive, PickMeaning),
        ];
        space_out_mirrors(&mut entries);
        let order: Vec<(&str, Facet)> = entries
            .iter()
            .map(|e| (e.item_id.as_str(), e.facet))
            .collect();
        for (i, a) in entries.iter().enumerate() {
            for b in &entries[i + 1..(i + 1 + REVERSE_GAP).min(entries.len())] {
                assert!(!mirrors(a, b), "{order:?}");
            }
        }
        let first_a = order
            .iter()
            .position(|o| *o == ("a", Facet::Receptive))
            .unwrap();
        let second_a = order
            .iter()
            .position(|o| *o == ("a", Facet::Productive))
            .unwrap();
        assert!(first_a < second_a, "{order:?}");
        assert_eq!(
            entries.iter().map(|e| e.n).collect::<Vec<_>>(),
            (1..=7).collect::<Vec<u32>>()
        );
        // Nothing to move them in front of: the plan stays as it is.
        let mut short = vec![
            plan_entry("a", Facet::Receptive, TranslateToEn),
            plan_entry("a", Facet::Productive, TranslateToTarget),
        ];
        space_out_mirrors(&mut short);
        assert_eq!(short[0].facet, Facet::Receptive);
    }

    fn step(item: &str, facet: Facet, kind: ExerciseType) -> Step {
        Step {
            item_id: item.into(),
            facet,
            kind,
            partners: Vec::new(),
        }
    }

    fn kinds(steps: &[Step], order: &[usize]) -> Vec<ExerciseType> {
        order.iter().map(|&k| steps[k].kind).collect()
    }

    /// A fourth of a type in a row has the nearest later step of another type moved in front of
    /// it; a lesson whose remaining steps share one type keeps its run.
    #[test]
    fn the_run_rule_breaks_a_fourth_in_a_row() {
        use ExerciseType::{FillGap, PickMeaning, TranslateToEn};
        use Facet::{Productive, Receptive};
        let steps = vec![
            step("a", Receptive, TranslateToEn),
            step("b", Receptive, TranslateToEn),
            step("c", Receptive, TranslateToEn),
            step("d", Receptive, TranslateToEn),
            step("e", Receptive, TranslateToEn),
            step("f", Receptive, PickMeaning),
            step("g", Productive, FillGap),
        ];
        let order = run_order(&steps);
        assert_eq!(order, [0, 1, 2, 5, 3, 4, 6]);
        assert_eq!(
            kinds(&steps, &order),
            [
                TranslateToEn,
                TranslateToEn,
                TranslateToEn,
                PickMeaning,
                TranslateToEn,
                TranslateToEn,
                FillGap
            ]
        );
        let same: Vec<Step> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|id| step(id, Receptive, PickMeaning))
            .collect();
        assert_eq!(run_order(&same), [0, 1, 2, 3, 4]);
    }

    /// The run rule never moves a step in front of another of its own item, never brings a
    /// direction within three of its other direction, and never shows a pair's word before the
    /// word is met; the next step that can move does.
    #[test]
    fn the_run_rule_keeps_first_exercises_directions_and_pairs() {
        use ExerciseType::{FillGap, MatchPairs, PickMeaning, TranslateToTarget};
        use Facet::{Productive, Receptive};
        // The fourth intro cannot be broken: the pairs (showing b and d) would come before d's
        // intro, a's productive step would pass the pairs of its own item, and d's would come
        // before d's intro. In front of the fifth, the pairs can go.
        let mut pairs = step("a", Receptive, MatchPairs);
        pairs.partners = vec!["b".into(), "d".into()];
        let steps = vec![
            step("a", Receptive, PickMeaning),
            step("b", Receptive, PickMeaning),
            step("c", Receptive, PickMeaning),
            step("d", Receptive, PickMeaning),
            step("e", Receptive, PickMeaning),
            pairs,
            step("a", Productive, FillGap),
            step("d", Productive, TranslateToTarget),
        ];
        assert_eq!(run_order(&steps), [0, 1, 2, 3, 5, 4, 6, 7]);
    }

    /// Each class alternates its two types in plan order; an item's first receptive vocabulary
    /// exercise is pick_meaning, and a phrase's productive one translate_to_target.
    #[test]
    fn each_class_alternates_its_types() {
        use ExerciseType::*;
        let row = |id: &str, kind: ItemKind| ItemRow {
            id: id.into(),
            lang: Lang::Es,
            skill_id: SKILL.into(),
            kind,
            target: id.into(),
            en: vec![id.into()],
            lemmas: vec![id.into()],
            retired: false,
        };
        let mut rotation = Rotation::default();
        let (a, b, c) = (
            row("a", ItemKind::Vocab),
            row("b", ItemKind::Vocab),
            row("c", ItemKind::Vocab),
        );
        let (x, y) = (row("x", ItemKind::Phrase), row("y", ItemKind::Phrase));
        assert_eq!(rotation.next(&a, Facet::Productive), FillGap);
        assert_eq!(rotation.next(&x, Facet::Receptive), TranslateToEn);
        assert_eq!(rotation.next(&b, Facet::Productive), TranslateToTarget);
        assert_eq!(rotation.next(&y, Facet::Receptive), PickMeaning);
        assert_eq!(rotation.next(&c, Facet::Productive), FillGap);
        // a and b were met by their productive entries, so their receptive ones take the
        // class's turns: pick_meaning, then translate_to_en.
        assert_eq!(rotation.next(&a, Facet::Receptive), PickMeaning);
        assert_eq!(rotation.next(&b, Facet::Receptive), TranslateToEn);
        // A word met for the first time is always pick_meaning.
        let d = row("d", ItemKind::Vocab);
        assert_eq!(rotation.next(&d, Facet::Receptive), PickMeaning);
        assert_eq!(rotation.next(&x, Facet::Productive), TranslateToTarget);
        assert_eq!(rotation.next(&y, Facet::Productive), TranslateToTarget);
    }

    /// (item, facet, kind, new) of each entry, the item without its skill prefix.
    fn summary(plan: &Plan) -> Vec<(String, Facet, ExerciseType, bool)> {
        plan.entries
            .iter()
            .map(|e| {
                let short = e.item_id.trim_start_matches("es.a1.u01.s01#").to_string();
                (short, e.facet, e.kind, e.new)
            })
            .collect()
    }

    fn entry(
        id: &str,
        facet: Facet,
        kind: ExerciseType,
        new: bool,
    ) -> (String, Facet, ExerciseType, bool) {
        (id.to_string(), facet, kind, new)
    }

    #[test]
    fn a_first_lesson_introduces_five_words_with_pairs() {
        use ExerciseType::*;
        use Facet::*;
        let store = started();
        let plan = compose(&request(false, false), &store, 0).unwrap();
        // Module 17: the productive entries alternate fill_gap and translate_to_target, and the
        // run rule moves the pairs in front of the fifth intro. Nothing can go in front of the
        // fourth: a productive entry there would be within three of its own intro, or in front
        // of it, and the pairs would show día before its intro; so four intros stay in a row.
        assert_eq!(
            summary(&plan),
            [
                entry("l:hola", Receptive, PickMeaning, true),
                entry("l:adiós", Receptive, PickMeaning, true),
                entry("l:bueno", Receptive, PickMeaning, true),
                entry("l:día", Receptive, PickMeaning, true),
                entry("l:hola", Receptive, MatchPairs, true),
                entry("l:noche", Receptive, PickMeaning, true),
                entry("l:hola", Productive, FillGap, true),
                entry("l:adiós", Productive, TranslateToTarget, true),
                entry("l:bueno", Productive, FillGap, true),
                entry("l:día", Productive, TranslateToTarget, true),
                entry("l:noche", Productive, FillGap, true),
            ]
        );
        let ns: Vec<u32> = plan.entries.iter().map(|e| e.n).collect();
        assert_eq!(ns, (1..=11).collect::<Vec<u32>>());
        assert_eq!(plan.entries[3].focus, "el día");
        assert_eq!(compose(&request(true, true), &store, 0).unwrap(), plan);
    }

    #[test]
    fn a_second_lesson_fills_with_the_skill_s_cards_and_audio_turns_two_entries() {
        use ExerciseType::*;
        use Facet::*;
        let mut store = started();
        for id in store.item_ids(SKILL).unwrap().iter().take(5) {
            store.introduce(id, 0).unwrap();
        }
        let plan = compose(&request(false, false), &store, 0).unwrap();
        // Module 17: the sentences' receptive entries alternate translate_to_en and
        // pick_meaning, and the vocabulary's productive ones fill_gap and translate_to_target.
        let expected = vec![
            entry("l:tal", Receptive, PickMeaning, true),
            entry("l:gracias", Receptive, PickMeaning, true),
            entry("e:1", Receptive, TranslateToEn, true),
            entry("e:2", Receptive, PickMeaning, true),
            entry("e:3", Receptive, TranslateToEn, true),
            entry("l:tal", Productive, FillGap, true),
            entry("l:gracias", Productive, TranslateToTarget, true),
            // The fill's two cards of hola, back to back at the end, are spaced out: its
            // receptive card comes in front of the sentences' productive entries.
            entry("l:hola", Receptive, PickMeaning, false),
            entry("e:1", Productive, TranslateToTarget, true),
            entry("e:2", Productive, TranslateToTarget, true),
            entry("e:3", Productive, TranslateToTarget, true),
            entry("l:hola", Productive, FillGap, false),
        ];
        assert_eq!(summary(&plan), expected);
        let both = compose(&request(true, true), &store, 0).unwrap();
        let mut turned = expected;
        turned[2].2 = ListenType;
        turned[4].2 = ListenType;
        turned[8].2 = Speak;
        turned[9].2 = Speak;
        assert_eq!(summary(&both), turned);
    }

    /// A word the lesson does not introduce is the focus of at most two entries: with no new
    /// words and every card due, the first due word gets the pairs and one direction, its other
    /// direction is left out, and the plan is shorter rather than padded.
    #[test]
    fn an_old_word_is_the_focus_of_at_most_two_entries() {
        let mut store = started();
        let ctx = ReviewContext {
            exercise_type: "pick_meaning".into(),
            verdict: Verdict::Correct,
            response_ms: None,
            session_id: "s".into(),
        };
        let p = SrsParams::default();
        let ids = store.item_ids(SKILL).unwrap();
        for id in ids.iter().take(5) {
            store.introduce(id, 0).unwrap();
            for facet in Facet::ALL {
                store.review(id, facet, Rating::Again, 0, &ctx, &p).unwrap();
            }
        }
        let mut req = request(false, false);
        req.new_items_per_lesson = 0;
        let plan = compose(&req, &store, DAY_MS).unwrap();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for entry in &plan.entries {
            *counts.entry(entry.item_id.as_str()).or_default() += 1;
        }
        assert!(
            counts.values().all(|&n| n <= OLD_WORD_ENTRIES),
            "{counts:?}"
        );
        assert_eq!(
            plan.entries
                .iter()
                .filter(|e| e.kind == ExerciseType::MatchPairs)
                .count(),
            1
        );
        // The pairs and nine of the ten due directions; nothing else is left to fill.
        assert_eq!(plan.entries.len(), 10);
    }

    /// Once every item of the skill is introduced, the fill takes this skill's least known card,
    /// then an earlier skill's, in turn; before that, this skill's alone.
    #[test]
    fn the_fill_brings_back_earlier_skills_once_the_skill_is_introduced() {
        let mut syllabus = parse_syllabus("valid-es.yaml", EXAMPLE_SYLLABUS).unwrap();
        let mut second = syllabus.units[0].skills[0].clone();
        second.id = "es.a1.u01.s02".into();
        second.requires = vec![];
        syllabus.units[0].skills.push(second);
        let mut store = Store::open_in_memory().unwrap();
        store.start_course(&syllabus, &example_forms(), 0).unwrap();
        let ctx = ReviewContext {
            exercise_type: "pick_meaning".into(),
            verdict: Verdict::Correct,
            response_ms: None,
            session_id: "s".into(),
        };
        let earlier = store.item_ids(SKILL).unwrap();
        store.introduce(&earlier[0], 0).unwrap();
        store
            .review(
                &earlier[0],
                Facet::Receptive,
                Rating::Good,
                0,
                &ctx,
                &SrsParams::default(),
            )
            .unwrap();
        let skill = "es.a1.u01.s02";
        let ids = store.item_ids(skill).unwrap();
        for id in &ids {
            store.introduce(id, 0).unwrap();
        }
        let req = ComposeRequest {
            lang: Lang::Es,
            skill_id: skill.into(),
            lesson_length: 4,
            new_items_per_lesson: 5,
            capabilities: Capabilities::default(),
        };
        let chosen = |plan: &Plan| -> HashSet<(String, Facet)> {
            plan.entries
                .iter()
                .map(|e| (e.item_id.clone(), e.facet))
                .collect()
        };
        let plan = compose(&req, &store, DAY_MS).unwrap();
        // This skill's first word (never reviewed, both directions at recall 0) and the earlier
        // skill's: its unreviewed productive card, then its receptive one.
        let expected: HashSet<(String, Facet)> = [
            (ids[0].clone(), Facet::Receptive),
            (earlier[0].clone(), Facet::Productive),
            (ids[0].clone(), Facet::Productive),
            (earlier[0].clone(), Facet::Receptive),
        ]
        .into_iter()
        .collect();
        assert_eq!(chosen(&plan), expected);
        assert!(plan.entries.iter().all(|e| !e.new));
        // With one item of the skill not introduced yet, the fill stays in the skill.
        let mut store = Store::open_in_memory().unwrap();
        store.start_course(&syllabus, &example_forms(), 0).unwrap();
        store.introduce(&earlier[0], 0).unwrap();
        for id in &ids[..ids.len() - 1] {
            store.introduce(id, 0).unwrap();
        }
        let mut req = req;
        req.new_items_per_lesson = 1;
        req.lesson_length = 6;
        let plan = compose(&req, &store, DAY_MS).unwrap();
        assert!(
            plan.entries
                .iter()
                .all(|e| e.item_id.starts_with("es.a1.u01.s02#")),
            "{:?}",
            chosen(&plan)
        );
    }

    #[test]
    fn due_cards_alternate_with_the_new_productive_entries() {
        use ExerciseType::*;
        use Facet::*;
        let mut store = started();
        let ctx = ReviewContext {
            exercise_type: "pick_meaning".into(),
            verdict: Verdict::Correct,
            response_ms: None,
            session_id: "s".into(),
        };
        let p = SrsParams::default();
        let ids = store.item_ids(SKILL).unwrap();
        for id in ids.iter().take(5) {
            store.introduce(id, 0).unwrap();
        }
        // Two cards reviewed Again on day 0 are due on day 1.
        store
            .review(&ids[3], Receptive, Rating::Again, 0, &ctx, &p)
            .unwrap();
        store
            .review(&ids[4], Productive, Rating::Again, 0, &ctx, &p)
            .unwrap();
        let mut req = request(false, false);
        req.new_items_per_lesson = 2;
        req.lesson_length = 7;
        let plan = compose(&req, &store, DAY_MS).unwrap();
        // tal and gracias are new and día and noche due: four vocabulary items give a
        // match_pairs entry for tal. The due cards tie on retrievability and due time, so día
        // comes before noche by item id; they alternate with the productive entries.
        assert_eq!(
            summary(&plan),
            [
                entry("l:tal", Receptive, PickMeaning, true),
                entry("l:gracias", Receptive, PickMeaning, true),
                entry("l:tal", Receptive, MatchPairs, true),
                entry("l:día", Receptive, PickMeaning, false),
                entry("l:tal", Productive, FillGap, true),
                entry("l:noche", Productive, TranslateToTarget, false),
                entry("l:gracias", Productive, FillGap, true),
            ]
        );
        req.lesson_length = 4;
        assert_eq!(compose(&req, &store, DAY_MS).unwrap().entries.len(), 4);
    }
}
