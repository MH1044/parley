//! Written stories (docs/modules/19-offline-stories-and-characters.md): `content/<lang>/stories.yaml`,
//! one story per unit with the course's recurring cast, checked by rules ST01 to ST13, and the
//! reading view that gives every word of a story its English.
//!
//! Stories are course content, like the syllabus: written by hand, compiled into the app and read
//! with no AI, no consent and no cost. Their coverage is exact (every word is taught by the unit or
//! earlier, a glossed function word, a name, a number or one of the story's few new words), unlike
//! an AI story's 92 in 100, since a hand-written text can always be fixed.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use jsonschema::Validator;
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use super::items::TaughtForms;
use super::review::ReviewStatus;
use super::syllabus::{Cefr, Syllabus, Unit};
use super::tokenise::{Token, TokenKind, tokenise};
use super::validate::{Known, Report};
use super::{ContentError, Forms, Lang, Numbers, nfc, nfc_lower, parse_yaml};
use crate::ai::{StoryQuestion, TextLang, is_language_in};
use crate::grading::normalise;

const STORIES_SCHEMA: &str = include_str!("../../../../schemas/stories.schema.json");

/// The compiled `schemas/stories.schema.json`.
pub fn stories_validator() -> &'static Validator {
    static VALIDATOR: OnceLock<Validator> = OnceLock::new();
    VALIDATOR.get_or_init(|| super::validator_from(STORIES_SCHEMA))
}

/// A course's written stories.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stories {
    pub schema: String,
    pub lang: Lang,
    /// The recurring people of the course, followed through its stories.
    pub cast: Vec<CastMember>,
    /// People the dialogues meet in one place each (a shop, a hotel desk), who are not followed
    /// through the stories (module 24). Absent in a file written before it.
    #[serde(default)]
    pub locals: Vec<CastMember>,
    /// The English of the function words (and number words) the stories use, by word.
    pub glosses: BTreeMap<String, Vec<String>>,
    pub stories: Vec<WrittenStory>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastMember {
    pub name: String,
    pub about_en: String,
}

/// One unit's story.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenStory {
    pub unit: String,
    /// One English sentence or two about the cast and the unit's theme, shown on the path.
    pub banner_en: String,
    /// `unreviewed` until a native speaker has checked it; shown as Beta until then.
    pub status: ReviewStatus,
    pub date: String,
    pub title: String,
    pub title_en: String,
    /// Words the unit does not teach, each glossed: at most 4 at A1 and 6 at A2.
    #[serde(default)]
    pub new_words: Vec<NewWord>,
    pub paragraphs: Vec<Paragraph>,
    pub questions: Vec<StoryQuestion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWord {
    pub word: String,
    pub en: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paragraph {
    pub target: String,
    pub en: String,
}

/// Parses `stories.yaml` text named `file`: YAML, then the schema, then the typed structure (ST01,
/// worded as V01).
pub fn parse_stories(file: &str, text: &str) -> Result<Stories, Vec<ContentError>> {
    parse_yaml(file, text, stories_validator())
}

/// What the story rules need besides the stories and the syllabus.
pub struct StoryContext<'a> {
    /// The stories file as typed, for messages.
    pub file: &'a str,
    pub forms: &'a Forms,
    /// Number words (`numbers.yaml`).
    pub numbers: &'a [String],
    /// Lemmas never taught (`exclude.txt`).
    pub exclude: &'a [String],
}

/// The shape of a unit's story: its paragraphs, word range, questions and new-word limit.
struct Shape {
    paragraphs: usize,
    min_words: usize,
    max_words: usize,
    questions: usize,
    new_words: usize,
}

/// A1 units 1 and 2 have short stories (few words are taught by then); other A1 stories 80 to 120
/// words in 3 paragraphs; A2 stories 120 to 180 words in 4.
fn shape(cefr: Cefr, a1_index: Option<usize>) -> Shape {
    match cefr {
        Cefr::A1 => Shape {
            paragraphs: 3,
            min_words: if a1_index.is_some_and(|i| i < 2) {
                40
            } else {
                80
            },
            max_words: if a1_index.is_some_and(|i| i < 2) {
                90
            } else {
                120
            },
            questions: 3,
            new_words: 4,
        },
        Cefr::A2 => Shape {
            paragraphs: 4,
            min_words: 120,
            max_words: 180,
            questions: 4,
            new_words: 6,
        },
    }
}

/// Words as module 07's check S4 counts them.
pub(super) fn word_count(lang: Lang, text: &str) -> usize {
    normalise(lang, text).unicode_words().count()
}

/// The longest a banner may be, in words.
const BANNER_WORDS: usize = 30;

/// What a story may use: the taught forms of every skill up to and including its unit, the known
/// words of the syllabus, and the story's own new words.
pub(super) struct Vocabulary<'a> {
    pub(super) known: Known,
    taught: Vec<(TaughtForms, &'a super::syllabus::Lemma)>,
}

impl<'a> Vocabulary<'a> {
    pub(super) fn up_to(
        syllabus: &'a Syllabus,
        numbers: &[String],
        unit_index: usize,
    ) -> Vocabulary<'a> {
        let taught = syllabus.units[..=unit_index]
            .iter()
            .flat_map(|unit| unit.skills.iter())
            .flat_map(|skill| skill.lemmas.iter())
            .map(|lemma| (TaughtForms::of(lemma), lemma))
            .collect();
        Vocabulary {
            known: Known::new(syllabus, numbers),
            taught,
        }
    }

    fn lemma_of(&self, token: &Token) -> Option<&'a super::syllabus::Lemma> {
        self.taught
            .iter()
            .find(|(forms, _)| forms.matches(token))
            .map(|(_, lemma)| *lemma)
    }

    pub(super) fn is_taught(&self, token: &Token) -> bool {
        self.lemma_of(token).is_some()
    }
}

/// Whether `token` is the new word `word` (its surface, or a form the forms table gives it).
fn is_new_word(token: &Token, word: &str) -> bool {
    token.norm == nfc_lower(word) || token.lemma_keys.iter().any(|key| nfc(key) == nfc(word))
}

/// The gloss of a function or number word: by its normal form, its surface or a lemma key.
fn gloss_of<'g>(glosses: &'g BTreeMap<String, Vec<String>>, token: &Token) -> Option<&'g [String]> {
    let lookup = |key: &str| {
        glosses
            .iter()
            .find(|(word, _)| nfc_lower(word) == nfc_lower(key))
            .map(|(_, en)| en.as_slice())
    };
    lookup(&token.norm)
        .or_else(|| lookup(&token.surface))
        .or_else(|| token.lemma_keys.iter().find_map(|key| lookup(key)))
}

pub(super) fn language_name(lang: Lang) -> &'static str {
    crate::api::language_name(lang)
}

/// Rules ST02 to ST13 over parsed stories (ST01 is [`parse_stories`]). Errors are in rule order,
/// then in file order.
pub fn validate_stories(stories: &Stories, syllabus: &Syllabus, ctx: &StoryContext) -> Report {
    let mut errors = Vec::new();
    let file = ctx.file;
    let lang = syllabus.lang;

    // ST02
    if stories.lang != syllabus.lang {
        errors.push(format!(
            "{file}: lang is \"{}\" but the syllabus is \"{}\"",
            stories.lang.as_str(),
            syllabus.lang.as_str()
        ));
        return Report {
            errors,
            warnings: Vec::new(),
        };
    }

    // ST03
    let unit_index = |id: &str| syllabus.units.iter().position(|unit| unit.id == id);
    let mut seen = HashSet::new();
    for story in &stories.stories {
        if unit_index(&story.unit).is_none() {
            errors.push(format!(
                "{file}: unit {} is not in the syllabus",
                story.unit
            ));
        } else if !seen.insert(story.unit.as_str()) {
            errors.push(format!("{file}: unit {} is listed twice", story.unit));
        }
    }

    // ST04
    for unit in &syllabus.units {
        if !stories.stories.iter().any(|story| story.unit == unit.id) {
            errors.push(format!("{file}: unit {} has no story", unit.id));
        }
    }

    // ST05
    let names: HashSet<String> = syllabus.names.iter().map(|n| nfc(n)).collect();
    for member in stories.cast.iter().chain(&stories.locals) {
        if !names.contains(&nfc(&member.name)) {
            errors.push(format!(
                "{file}: {} is not in the syllabus's names",
                member.name
            ));
        }
    }

    // ST12
    let mut listed = HashSet::new();
    for member in stories.cast.iter().chain(&stories.locals) {
        if !listed.insert(nfc(&member.name)) {
            errors.push(format!(
                "{file}: {} is listed twice in the cast",
                member.name
            ));
        }
    }

    // The stories the later rules read: each with its unit, once.
    let mut placed: Vec<(&WrittenStory, usize, &Unit)> = Vec::new();
    let mut counted = HashSet::new();
    for story in &stories.stories {
        if let Some(i) = unit_index(&story.unit)
            && counted.insert(i)
        {
            placed.push((story, i, &syllabus.units[i]));
        }
    }
    let a1_position = |i: usize| {
        syllabus.units[..=i]
            .iter()
            .filter(|unit| unit.cefr == Cefr::A1)
            .count()
            .checked_sub(1)
            .filter(|_| syllabus.units[i].cefr == Cefr::A1)
    };

    // ST06
    for (story, i, unit) in &placed {
        let shape = shape(unit.cefr, a1_position(*i));
        let level = unit.cefr.as_str();
        if story.paragraphs.len() != shape.paragraphs {
            errors.push(format!(
                "{}: {} paragraphs; {level} stories have {}",
                story.unit,
                story.paragraphs.len(),
                shape.paragraphs
            ));
        }
        let words: usize = story
            .paragraphs
            .iter()
            .map(|p| word_count(lang, &p.target))
            .sum();
        if words < shape.min_words || words > shape.max_words {
            errors.push(format!(
                "{}: {words} words; this story needs {} to {}",
                story.unit, shape.min_words, shape.max_words
            ));
        }
    }

    // ST07 and the tokens ST08 and ST09 read.
    let mut tokens_of: Vec<Vec<Token>> = Vec::new();
    for (story, i, _) in &placed {
        let vocabulary = Vocabulary::up_to(syllabus, ctx.numbers, *i);
        let tokens: Vec<Token> = story
            .paragraphs
            .iter()
            .flat_map(|p| tokenise(lang, &p.target, ctx.forms))
            .collect();
        let mut reported = HashSet::new();
        for token in &tokens {
            let fine = vocabulary.known.is_number(token)
                || vocabulary.known.is_name(token)
                || vocabulary.known.is_function(token)
                || vocabulary.is_taught(token)
                || story
                    .new_words
                    .iter()
                    .any(|new| is_new_word(token, &new.word));
            if !fine && reported.insert(token.norm.clone()) {
                errors.push(format!(
                    "{}: \"{}\" is not taught by this unit and is not a new word",
                    story.unit, token.surface
                ));
            }
        }
        tokens_of.push(tokens);
    }

    // ST08
    let exclude: HashSet<String> = ctx.exclude.iter().map(|w| nfc_lower(w)).collect();
    for ((story, i, unit), tokens) in placed.iter().zip(&tokens_of) {
        let shape = shape(unit.cefr, a1_position(*i));
        if story.new_words.len() > shape.new_words {
            errors.push(format!(
                "{}: {} new words; the limit is {}",
                story.unit,
                story.new_words.len(),
                shape.new_words
            ));
        }
        let vocabulary = Vocabulary::up_to(syllabus, ctx.numbers, *i);
        for new in &story.new_words {
            if !tokens.iter().any(|token| is_new_word(token, &new.word)) {
                errors.push(format!(
                    "{}: new word \"{}\" is not in the story",
                    story.unit, new.word
                ));
            }
            let as_tokens = tokenise(lang, &new.word, ctx.forms);
            if as_tokens
                .iter()
                .any(|token| vocabulary.is_taught(token) || vocabulary.known.is_function(token))
            {
                errors.push(format!(
                    "{}: \"{}\" is already taught; it is not a new word",
                    story.unit, new.word
                ));
            }
            if exclude.contains(&nfc_lower(&new.word)) {
                errors.push(format!(
                    "{}: \"{}\" is on the exclude list",
                    story.unit, new.word
                ));
            }
        }
    }

    // ST09: every function word a story uses has a gloss, unless the unit or an earlier one
    // teaches it as a lemma (its English then comes from the syllabus). Number words need none:
    // the reading view shows their digits.
    let mut asked = HashSet::new();
    for ((_, i, _), tokens) in placed.iter().zip(&tokens_of) {
        let vocabulary = Vocabulary::up_to(syllabus, ctx.numbers, *i);
        let known = &vocabulary.known;
        for token in tokens {
            if known.is_function(token)
                && !known.is_name(token)
                && !vocabulary.is_taught(token)
                && gloss_of(&stories.glosses, token).is_none()
                && asked.insert(token.norm.clone())
            {
                errors.push(format!("{file}: \"{}\" needs a gloss", token.norm));
            }
        }
    }

    // ST10
    for (story, i, unit) in &placed {
        let shape = shape(unit.cefr, a1_position(*i));
        let level = unit.cefr.as_str();
        if story.questions.len() != shape.questions {
            errors.push(format!(
                "{}: {} questions; {level} stories have {}",
                story.unit,
                story.questions.len(),
                shape.questions
            ));
        }
        for (q, question) in story.questions.iter().enumerate() {
            let options: HashSet<String> = question
                .options
                .iter()
                .map(|o| normalise(Lang::Es, o))
                .collect();
            if options.len() != question.options.len() {
                errors.push(format!(
                    "{}: question {} has repeated options",
                    story.unit,
                    q + 1
                ));
            }
            if question.paragraph as usize >= story.paragraphs.len() {
                errors.push(format!(
                    "{}: question {} points to paragraph {}, which does not exist",
                    story.unit,
                    q + 1,
                    question.paragraph
                ));
            }
            if question.answer_index as usize >= question.options.len() {
                errors.push(format!(
                    "{}: question {} has no option {}",
                    story.unit,
                    q + 1,
                    question.answer_index
                ));
            }
        }
    }

    // ST11
    let course = TextLang::from(lang);
    let name = language_name(lang);
    for (story, _, _) in &placed {
        let mut target_texts: Vec<(&str, &str)> = vec![("title", story.title.as_str())];
        for paragraph in &story.paragraphs {
            target_texts.push(("paragraph", paragraph.target.as_str()));
        }
        for (field, text) in target_texts {
            if !is_language_in(text, course, lang) {
                errors.push(format!("{}: {field} is not in {name}", story.unit));
            }
        }
        let mut english: Vec<(&str, &str)> = vec![
            ("title_en", story.title_en.as_str()),
            ("banner_en", story.banner_en.as_str()),
        ];
        for paragraph in &story.paragraphs {
            english.push(("en", paragraph.en.as_str()));
        }
        for question in &story.questions {
            english.push(("question_en", question.question_en.as_str()));
            for option in &question.options {
                english.push(("an option", option.as_str()));
            }
        }
        for (field, text) in english {
            if !is_language_in(text, TextLang::En, lang) {
                errors.push(format!("{}: {field} is not in English", story.unit));
            }
        }
        let banner = story.banner_en.unicode_words().count();
        if banner > BANNER_WORDS {
            errors.push(format!(
                "{}: banner_en has {banner} words; the limit is {BANNER_WORDS}",
                story.unit
            ));
        }
    }

    // ST13: a unit's banner is how the path says where the cast is, so it names one of them.
    for (story, _, _) in &placed {
        let named = story.banner_en.unicode_words().any(|word| {
            let word = word.trim_end_matches("'s").trim_end_matches("’s");
            stories
                .cast
                .iter()
                .any(|member| nfc(&member.name) == nfc(word))
        });
        if !named {
            errors.push(format!(
                "{}: banner_en does not name anyone of the cast",
                story.unit
            ));
        }
    }

    Report {
        errors,
        warnings: Vec::new(),
    }
}

/// One piece of a paragraph in the reading view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Span {
    /// Spaces and punctuation between words.
    Text {
        text: String,
    },
    /// A word with its English: from the syllabus lemma it is a form of, the story's new words, or
    /// the file's glosses. `lemma` is the citation form when it differs from the word.
    Word {
        surface: String,
        lemma: Option<String>,
        en: String,
    },
    Name {
        surface: String,
    },
    /// A number, written in digits or as a word; `digits` is its value when it is known.
    Number {
        surface: String,
        digits: Option<String>,
    },
}

/// A written story as the reading screen shows it: each paragraph as spans, each paragraph's
/// English, and whether it is still Beta.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub paragraphs: Vec<Vec<Span>>,
    pub paragraphs_en: Vec<String>,
    pub beta: bool,
}

/// The reading view of `story`: every word of every paragraph with its English. A form of several
/// lemmas takes the first one taught, in syllabus order; a lemma's English is its first two
/// meanings.
pub fn reading_view(
    story: &WrittenStory,
    stories: &Stories,
    syllabus: &Syllabus,
    forms: &Forms,
    numbers: &[String],
    number_words: &Numbers,
) -> Reading {
    let lang = syllabus.lang;
    let unit_index = syllabus
        .units
        .iter()
        .position(|unit| unit.id == story.unit)
        .unwrap_or(syllabus.units.len().saturating_sub(1));
    let vocabulary = Vocabulary::up_to(syllabus, numbers, unit_index);
    let paragraphs = story
        .paragraphs
        .iter()
        .map(|paragraph| {
            let text = paragraph.target.as_str();
            let mut spans = Vec::new();
            let mut at = 0;
            for token in tokenise(lang, text, forms) {
                let Some(found) = text[at..].find(&token.surface) else {
                    continue;
                };
                let start = at + found;
                if start > at {
                    spans.push(Span::Text {
                        text: text[at..start].to_string(),
                    });
                }
                spans.push(span_of(&token, story, stories, &vocabulary, number_words));
                at = start + token.surface.len();
            }
            if at < text.len() {
                spans.push(Span::Text {
                    text: text[at..].to_string(),
                });
            }
            spans
        })
        .collect();
    Reading {
        paragraphs,
        paragraphs_en: story.paragraphs.iter().map(|p| p.en.clone()).collect(),
        beta: story.status == ReviewStatus::Unreviewed,
    }
}

fn span_of(
    token: &Token,
    story: &WrittenStory,
    stories: &Stories,
    vocabulary: &Vocabulary,
    number_words: &Numbers,
) -> Span {
    let surface = token.surface.clone();
    if vocabulary.known.is_name(token) {
        return Span::Name { surface };
    }
    if token.kind == TokenKind::Number {
        return Span::Number {
            digits: Some(surface.clone()),
            surface,
        };
    }
    // A function word that is also part of a number ("y" in "treinta y dos") reads as the word.
    if let Some(en) = gloss_of(&stories.glosses, token)
        && vocabulary.known.is_function(token)
    {
        return Span::Word {
            surface,
            lemma: None,
            en: meanings(en),
        };
    }
    if vocabulary.known.is_number(token) {
        let digits = number_words
            .words
            .iter()
            .position(|word| nfc_lower(word) == token.norm)
            .map(|n| n.to_string());
        return Span::Number { surface, digits };
    }
    if let Some(new) = story
        .new_words
        .iter()
        .find(|new| is_new_word(token, &new.word))
    {
        let lemma = (nfc_lower(&new.word) != token.norm).then(|| new.word.clone());
        return Span::Word {
            surface,
            lemma,
            en: meanings(&new.en),
        };
    }
    if let Some(lemma) = vocabulary.lemma_of(token) {
        let citation = (nfc_lower(&lemma.lemma) != token.norm).then(|| lemma.lemma.clone());
        return Span::Word {
            surface,
            lemma: citation,
            en: meanings(&lemma.en),
        };
    }
    if let Some(en) = gloss_of(&stories.glosses, token) {
        return Span::Word {
            surface,
            lemma: None,
            en: meanings(en),
        };
    }
    // Rules ST07 and ST09 leave no word without English in a valid file.
    Span::Word {
        surface,
        lemma: None,
        en: String::new(),
    }
}

/// The first two meanings, joined: "to look for, to fetch".
fn meanings(en: &[String]) -> String {
    en.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
}
