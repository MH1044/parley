//! Two-voice dialogues (docs/modules/23-two-voice-dialogues.md): `content/<lang>/dialogues.yaml`,
//! one four-line dialogue for each A1 unit, checked by rules DL01 to DL12.
//!
//! A dialogue is course content, like a written story: written by hand, compiled into the app and
//! played with no AI, no consent and no cost. The partner (a person of the course's cast) speaks
//! first; the learner answers twice, each time by picking their line from three. Every word of
//! every line, the wrong lines included, is taught by the dialogue's unit or an earlier one, a
//! function word, a name or a number, so a wrong line never teaches a word the learner has not met.

use std::collections::HashSet;
use std::sync::OnceLock;

use jsonschema::Validator;
use serde::{Deserialize, Serialize};

use super::review::ReviewStatus;
use super::stories::{Stories, Vocabulary, language_name, word_count};
use super::syllabus::{Cefr, Syllabus};
use super::tokenise::tokenise;
use super::validate::Report;
use super::{ContentError, Forms, Lang, nfc, parse_yaml};
use crate::ai::{TextLang, is_language_in};
use crate::grading::normalise;

const DIALOGUES_SCHEMA: &str = include_str!("../../../../schemas/dialogues.schema.json");

/// The lines of a dialogue: the partner, the learner, the partner, the learner.
pub const DIALOGUE_LINES: usize = 4;
/// The wrong lines beside the right one at each of the learner's turns.
pub const WRONG_LINES: usize = 2;
/// The fewest and most words in a line.
pub const LINE_WORDS: (usize, usize) = (2, 14);
/// The longest a setting line may be, in words.
const SETTING_WORDS: usize = 30;

/// The compiled `schemas/dialogues.schema.json`.
pub fn dialogues_validator() -> &'static Validator {
    static VALIDATOR: OnceLock<Validator> = OnceLock::new();
    VALIDATOR.get_or_init(|| super::validator_from(DIALOGUES_SCHEMA))
}

/// A course's dialogues.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialogues {
    pub schema: String,
    pub lang: Lang,
    pub dialogues: Vec<Dialogue>,
}

/// One unit's dialogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialogue {
    pub unit: String,
    /// `unreviewed` until a native speaker has checked it; shown as Beta until then.
    pub status: ReviewStatus,
    pub date: String,
    /// The cast member the learner talks to, a name of the syllabus.
    pub partner: String,
    pub title: String,
    pub title_en: String,
    /// One English sentence about where the learner is, shown above the lines.
    pub setting_en: String,
    /// Partner, learner, partner, learner. A learner's line is the right one, with its wrong lines.
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub target: String,
    pub en: String,
    /// Two wrong lines on the learner's turns; none on the partner's.
    #[serde(default)]
    pub wrong: Vec<Spoken>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spoken {
    pub target: String,
    pub en: String,
}

/// Whether line `index` (from 0) is the learner's: the second and the fourth.
pub fn is_learner_line(index: usize) -> bool {
    index % 2 == 1
}

/// Parses `dialogues.yaml` text named `file`: YAML, then the schema, then the typed structure (DL01,
/// worded as V01).
pub fn parse_dialogues(file: &str, text: &str) -> Result<Dialogues, Vec<ContentError>> {
    parse_yaml(file, text, dialogues_validator())
}

/// What the dialogue rules need besides the dialogues and the syllabus.
pub struct DialogueContext<'a> {
    /// The dialogues file as typed, for messages.
    pub file: &'a str,
    pub forms: &'a Forms,
    /// Number words (`numbers.yaml`).
    pub numbers: &'a [String],
    /// The course's cast (module 24), when `stories.yaml` sits beside the dialogues; the cast
    /// rules DL10 to DL12 run only then.
    pub stories: Option<&'a Stories>,
}

/// Rules DL02 to DL12 over parsed dialogues (DL01 is [`parse_dialogues`]). Errors are in rule
/// order, then in file order.
pub fn validate_dialogues(
    dialogues: &Dialogues,
    syllabus: &Syllabus,
    ctx: &DialogueContext,
) -> Report {
    let mut errors = Vec::new();
    let file = ctx.file;
    let lang = syllabus.lang;

    // DL02
    if dialogues.lang != syllabus.lang {
        errors.push(format!(
            "{file}: lang is \"{}\" but the syllabus is \"{}\"",
            dialogues.lang.as_str(),
            syllabus.lang.as_str()
        ));
        return Report {
            errors,
            warnings: Vec::new(),
        };
    }

    // DL03
    let unit_index = |id: &str| syllabus.units.iter().position(|unit| unit.id == id);
    let mut seen = HashSet::new();
    for dialogue in &dialogues.dialogues {
        if unit_index(&dialogue.unit).is_none() {
            errors.push(format!(
                "{file}: unit {} is not in the syllabus",
                dialogue.unit
            ));
        } else if !seen.insert(dialogue.unit.as_str()) {
            errors.push(format!("{file}: unit {} is listed twice", dialogue.unit));
        }
    }

    // DL04
    for unit in syllabus.units.iter().filter(|unit| unit.cefr == Cefr::A1) {
        if !dialogues.dialogues.iter().any(|d| d.unit == unit.id) {
            errors.push(format!("{file}: unit {} has no dialogue", unit.id));
        }
    }

    // DL05
    let names: HashSet<String> = syllabus.names.iter().map(|n| nfc(n)).collect();
    let mut reported_names = HashSet::new();
    for dialogue in &dialogues.dialogues {
        if !names.contains(&nfc(&dialogue.partner))
            && reported_names.insert(dialogue.partner.clone())
        {
            errors.push(format!(
                "{file}: {} is not in the syllabus's names",
                dialogue.partner
            ));
        }
    }

    // The dialogues the later rules read: each with its unit, once.
    let mut placed = Vec::new();
    let mut counted = HashSet::new();
    for dialogue in &dialogues.dialogues {
        if let Some(i) = unit_index(&dialogue.unit)
            && counted.insert(i)
        {
            placed.push((dialogue, i));
        }
    }

    // DL06
    for (dialogue, _) in &placed {
        let unit = &dialogue.unit;
        if dialogue.lines.len() != DIALOGUE_LINES {
            errors.push(format!(
                "{unit}: {} lines; a dialogue has {DIALOGUE_LINES}",
                dialogue.lines.len()
            ));
        }
        for (i, line) in dialogue.lines.iter().enumerate() {
            let n = i + 1;
            if is_learner_line(i) {
                if line.wrong.len() != WRONG_LINES {
                    errors.push(format!("{unit}: line {n} needs {WRONG_LINES} wrong lines"));
                }
            } else if !line.wrong.is_empty() {
                errors.push(format!(
                    "{unit}: line {n} is the partner's and has wrong lines"
                ));
            }
            let texts = std::iter::once(line.target.as_str())
                .chain(line.wrong.iter().map(|w| w.target.as_str()));
            for text in texts {
                let words = word_count(lang, text);
                if words < LINE_WORDS.0 || words > LINE_WORDS.1 {
                    errors.push(format!(
                        "{unit}: line {n} has {words} words; a line has {} to {}",
                        LINE_WORDS.0, LINE_WORDS.1
                    ));
                }
            }
        }
    }

    // DL07
    for (dialogue, i) in &placed {
        let vocabulary = Vocabulary::up_to(syllabus, ctx.numbers, *i);
        let mut reported = HashSet::new();
        for line in &dialogue.lines {
            let texts = std::iter::once(line.target.as_str())
                .chain(line.wrong.iter().map(|w| w.target.as_str()));
            for text in texts {
                for token in tokenise(lang, text, ctx.forms) {
                    let fine = vocabulary.known.is_number(&token)
                        || vocabulary.known.is_name(&token)
                        || vocabulary.known.is_function(&token)
                        || vocabulary.is_taught(&token);
                    if !fine && reported.insert(token.norm.clone()) {
                        errors.push(format!(
                            "{}: \"{}\" is not taught by this unit",
                            dialogue.unit, token.surface
                        ));
                    }
                }
            }
        }
    }

    // DL08: the options of a turn are three different lines, and none is another line of the
    // dialogue.
    let key = |text: &str| normalise(lang, text);
    for (dialogue, _) in &placed {
        for (i, line) in dialogue.lines.iter().enumerate() {
            if !is_learner_line(i) {
                continue;
            }
            let options: Vec<String> = std::iter::once(line.target.as_str())
                .chain(line.wrong.iter().map(|w| w.target.as_str()))
                .map(key)
                .collect();
            let distinct: HashSet<&String> = options.iter().collect();
            if distinct.len() != options.len() {
                errors.push(format!(
                    "{}: line {} has repeated options",
                    dialogue.unit,
                    i + 1
                ));
            }
            let others: HashSet<String> = dialogue
                .lines
                .iter()
                .enumerate()
                .filter(|(j, _)| j != &i)
                .flat_map(|(_, other)| {
                    std::iter::once(other.target.as_str())
                        .chain(other.wrong.iter().map(|w| w.target.as_str()))
                })
                .map(key)
                .collect();
            if options.iter().any(|option| others.contains(option)) {
                errors.push(format!(
                    "{}: line {} repeats another line",
                    dialogue.unit,
                    i + 1
                ));
            }
        }
    }

    // DL09: a line is too short to identify on its own (the check passes anything under four
    // words and is unsure of a short sentence), so a dialogue's lines are checked together.
    let course = TextLang::from(lang);
    let name = language_name(lang);
    for (dialogue, _) in &placed {
        let unit = &dialogue.unit;
        let mut targets = vec![dialogue.title.as_str()];
        let mut english = vec![dialogue.title_en.as_str(), dialogue.setting_en.as_str()];
        for line in &dialogue.lines {
            targets.push(line.target.as_str());
            english.push(line.en.as_str());
            for wrong in &line.wrong {
                targets.push(wrong.target.as_str());
                english.push(wrong.en.as_str());
            }
        }
        if !is_language_in(&targets.join(" "), course, lang) {
            errors.push(format!("{unit}: the lines are not in {name}"));
        }
        if !is_language_in(&english.join(" "), TextLang::En, lang) {
            errors.push(format!("{unit}: the English is not in English"));
        }
        let words = word_count_en(&dialogue.setting_en);
        if words > SETTING_WORDS {
            errors.push(format!(
                "{unit}: setting_en has {words} words; the limit is {SETTING_WORDS}"
            ));
        }
    }

    if let Some(stories) = ctx.stories {
        check_cast(
            dialogues,
            stories,
            ctx,
            &placed_dialogues(&placed),
            &mut errors,
        );
    }

    Report {
        errors,
        warnings: Vec::new(),
    }
}

fn placed_dialogues<'a>(placed: &[(&'a Dialogue, usize)]) -> Vec<&'a Dialogue> {
    placed.iter().map(|(dialogue, _)| *dialogue).collect()
}

/// DL10 to DL12 (module 24): the dialogues keep to the course's cast, so a name means one person
/// from a story to a dialogue to an exercise.
fn check_cast(
    dialogues: &Dialogues,
    stories: &Stories,
    ctx: &DialogueContext,
    placed: &[&Dialogue],
    errors: &mut Vec<String>,
) {
    let file = ctx.file;
    let lang = dialogues.lang;
    let known: HashSet<String> = stories
        .cast
        .iter()
        .chain(&stories.locals)
        .map(|member| nfc(&member.name))
        .collect();

    // DL10: the partner is someone the course has introduced.
    let mut reported = HashSet::new();
    for dialogue in &dialogues.dialogues {
        if !known.contains(&nfc(&dialogue.partner)) && reported.insert(dialogue.partner.clone()) {
            errors.push(format!(
                "{file}: {} is not in the cast of the stories",
                dialogue.partner
            ));
        }
    }

    // DL11: the learner is not called by a name of the cast, since that name is somebody else in
    // the stories; the partner may be addressed by name.
    for dialogue in placed {
        let partner = nfc(&dialogue.partner);
        for (i, line) in dialogue.lines.iter().enumerate() {
            if !is_learner_line(i) {
                continue;
            }
            let texts = std::iter::once(line.target.as_str())
                .chain(line.wrong.iter().map(|w| w.target.as_str()));
            let mut said = HashSet::new();
            for text in texts {
                for token in tokenise(lang, text, ctx.forms) {
                    // A name at the start of a sentence is not told from a word by the
                    // tokeniser, so every token is compared with the cast.
                    let name = nfc(&token.surface);
                    if known.contains(&name) && name != partner && said.insert(name) {
                        errors.push(format!(
                            "{}: line {} names {}, a person of the cast who is not the partner",
                            dialogue.unit,
                            i + 1,
                            token.surface
                        ));
                    }
                }
            }
        }
    }

    // DL12: a local person is met in one place only.
    let locals: HashSet<String> = stories.locals.iter().map(|m| nfc(&m.name)).collect();
    let mut first: Vec<(String, &str)> = Vec::new();
    for dialogue in placed {
        let name = nfc(&dialogue.partner);
        if !locals.contains(&name) {
            continue;
        }
        if let Some((_, unit)) = first.iter().find(|(seen, _)| *seen == name) {
            errors.push(format!(
                "{}: {} is already the partner of {unit}; a local person has one place",
                dialogue.unit, dialogue.partner
            ));
        } else {
            first.push((name, dialogue.unit.as_str()));
        }
    }
}

fn word_count_en(text: &str) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    text.unicode_words().count()
}

/// A line as a dialogue screen shows it: the partner's with its text, the learner's as the three
/// options with no mark of the right one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "speaker", rename_all = "snake_case")]
pub enum DialogueLine {
    Partner { target: String, en: String },
    You { options: Vec<Spoken> },
}

/// A dialogue as `lesson_start` gives it (module 23).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueView {
    pub title: String,
    pub title_en: String,
    pub setting_en: String,
    pub partner: String,
    /// Still `unreviewed`: shown with the Beta tag.
    pub beta: bool,
    pub lines: Vec<DialogueLine>,
}
