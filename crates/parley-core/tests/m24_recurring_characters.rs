//! Acceptance tests of module 24, recurring characters, in the core
//! (docs/modules/24-recurring-characters.md).
//!
//! The cast rules ST12, ST13 and DL10 to DL12 run over the seed course with copies of the module 19
//! and 23 fixtures that carry one fault each; the shipped files of all three languages are checked
//! against their own syllabi, and the shipped syllabus examples are read for the cast. Expected
//! values come from the spec (Scope, Interfaces and Design notes).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use parley_core::content::{
    DialogueContext, Dialogues, Forms, Lang, Stories, StoryContext, Syllabus, TokenKind,
    load_numbers, parse_dialogues, parse_stories, parse_syllabus, tokenise, validate_dialogues,
    validate_stories,
};
use parley_core::grading::normalise;

fn repo_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if let Ok(text) = fs::read_to_string(dir.join("Cargo.toml"))
            && text.contains("[workspace]")
        {
            return dir;
        }
        assert!(dir.pop(), "no workspace Cargo.toml above the crate");
    }
}

fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|e| panic!("{relative} could not be read: {e}"))
}

/// A course folder's parts.
struct Course {
    syllabus: Syllabus,
    forms: Forms,
    numbers: Vec<String>,
    exclude: Vec<String>,
}

fn course(dir: &str) -> Course {
    let syllabus = parse_syllabus("syllabus.yaml", &read(&format!("{dir}/syllabus.yaml")))
        .unwrap_or_else(|e| panic!("{dir} syllabus: {e:?}"));
    let forms = Forms::load_tsv(read(&format!("{dir}/forms.tsv")).as_bytes()).unwrap();
    let numbers = load_numbers(&read(&format!("{dir}/numbers.yaml"))).unwrap();
    let exclude = fs::read_to_string(repo_root().join(format!("{dir}/exclude.txt")))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Course {
        syllabus,
        forms,
        numbers,
        exclude,
    }
}

fn story_errors(course: &Course, stories: &Stories) -> Vec<String> {
    let ctx = StoryContext {
        file: "stories.yaml",
        forms: &course.forms,
        numbers: &course.numbers,
        exclude: &course.exclude,
    };
    validate_stories(stories, &course.syllabus, &ctx).errors
}

fn dialogue_errors(
    course: &Course,
    dialogues: &Dialogues,
    stories: Option<&Stories>,
) -> Vec<String> {
    let ctx = DialogueContext {
        file: "dialogues.yaml",
        forms: &course.forms,
        numbers: &course.numbers,
        stories,
    };
    validate_dialogues(dialogues, &course.syllabus, &ctx).errors
}

fn shipped(lang: &str) -> (Course, Stories, Dialogues) {
    let dir = format!("content/{lang}");
    let stories = parse_stories("stories.yaml", &read(&format!("{dir}/stories.yaml")))
        .unwrap_or_else(|e| panic!("{lang} stories: {e:?}"));
    let dialogues = parse_dialogues("dialogues.yaml", &read(&format!("{dir}/dialogues.yaml")))
        .unwrap_or_else(|e| panic!("{lang} dialogues: {e:?}"));
    (course(&dir), stories, dialogues)
}

// ---------------------------------------------------------------------------------------------
// The rules over the seed course.
// ---------------------------------------------------------------------------------------------

const SEED: &str = "tests/fixtures/seed-course/es";

/// The module 19 stories fixture with one local person (Carmen) added; its cast is Ana and Pablo.
fn seed_stories(edit: impl Fn(String) -> String) -> Stories {
    let text = read("tests/fixtures/stories/valid-es.yaml").replace(
        "glosses:",
        "locals:\n  - {name: Carmen, about_en: works in a shop}\nglosses:",
    );
    parse_stories("stories.yaml", &edit(text)).expect("the stories fixture parses")
}

/// The module 23 dialogues fixture with the learner called Luis, who is not in the cast.
fn seed_dialogues(edit: impl Fn(String) -> String) -> Dialogues {
    let text = read("tests/fixtures/dialogues/valid-es.yaml")
        .replace("Hola, Ana. Me llamo Pablo.", "Hola, Ana. Me llamo Luis.");
    parse_dialogues("dialogues.yaml", &edit(text)).expect("the dialogues fixture parses")
}

fn seed_errors(stories: &Stories, dialogues: &Dialogues) -> Vec<String> {
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    dialogue_errors(&seed, dialogues, Some(stories))
}

#[test]
fn the_fixtures_with_a_cast_pass_every_rule() {
    let stories = seed_stories(|t| t);
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    assert_eq!(story_errors(&seed, &stories), Vec::<String>::new());
    assert_eq!(
        seed_errors(&stories, &seed_dialogues(|t| t)),
        Vec::<String>::new()
    );
}

/// ST12: a person listed twice, in the cast or between the cast and the locals.
#[test]
fn st12_a_person_is_listed_once() {
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    let stories = seed_stories(|t| t.replace("name: Carmen", "name: Pablo"));
    assert_eq!(
        story_errors(&seed, &stories),
        ["stories.yaml: Pablo is listed twice in the cast"]
    );
}

/// ST12 also covers a local who is not in the syllabus's names (ST05 over the locals).
#[test]
fn st05_covers_the_locals() {
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    let stories = seed_stories(|t| t.replace("name: Carmen", "name: Hugo"));
    assert_eq!(
        story_errors(&seed, &stories),
        ["stories.yaml: Hugo is not in the syllabus's names"]
    );
}

/// ST13: a unit's banner names a person of the cast.
#[test]
fn st13_a_banner_names_the_cast() {
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    let stories = seed_stories(|t| {
        t.replace(
            "banner_en: Ana lives in Seville.",
            "banner_en: Someone lives in Seville.",
        )
    });
    assert_eq!(
        story_errors(&seed, &stories),
        ["es.a1.u01: banner_en does not name anyone of the cast"]
    );
    // A possessive counts: the second fixture banner is "Ana's brother Pablo joins her ...".
    assert_eq!(
        story_errors(&seed, &seed_stories(|t| t)),
        Vec::<String>::new()
    );
}

/// DL10: the partner is somebody the cast file introduces.
#[test]
fn dl10_the_partner_is_in_the_cast() {
    let stories = seed_stories(|t| t);
    let dialogues = seed_dialogues(|t| t.replace("partner: Pablo", "partner: Luis"));
    let errors = seed_errors(&stories, &dialogues);
    assert_eq!(
        errors[0],
        "dialogues.yaml: Luis is not in the cast of the stories"
    );
}

/// DL11: the learner is not called by the name of a person of the cast.
#[test]
fn dl11_the_learner_has_a_name_of_their_own() {
    let stories = seed_stories(|t| t);
    let dialogues =
        seed_dialogues(|t| t.replace("Hola, Ana. Me llamo Luis.", "Hola, Ana. Me llamo Pablo."));
    assert_eq!(
        seed_errors(&stories, &dialogues),
        ["es.a1.u01: line 2 names Pablo, a person of the cast who is not the partner"]
    );
    // The partner may be addressed by name: "Hola, Ana." is in the valid fixture.
    assert_eq!(
        seed_errors(&stories, &seed_dialogues(|t| t)),
        Vec::<String>::new()
    );
}

/// DL12: a local person has one place, so at most one dialogue.
#[test]
fn dl12_a_local_person_has_one_place() {
    let stories = seed_stories(|t| t);
    let dialogues = seed_dialogues(|t| {
        t.replace("partner: Ana", "partner: Carmen")
            .replace("partner: Pablo", "partner: Carmen")
    });
    let errors = seed_errors(&stories, &dialogues);
    assert!(
        errors.contains(
            &"es.a1.u02: Carmen is already the partner of es.a1.u01; a local person has one place"
                .to_string()
        ),
        "{errors:?}"
    );
}

/// Without a stories file the cast rules do not run, so a course with dialogues only still loads.
#[test]
fn the_cast_rules_need_the_stories_file() {
    let dialogues = seed_dialogues(|t| t.replace("partner: Pablo", "partner: Luis"));
    let mut seed = course(SEED);
    seed.exclude = vec!["vale".to_string()];
    assert_eq!(
        dialogue_errors(&seed, &dialogues, None),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------------------------
// The shipped courses.
// ---------------------------------------------------------------------------------------------

const MAIN: [(&str, [&str; 2]); 3] = [
    ("es", ["Lucía", "Pablo"]),
    ("fr", ["Camille", "Hugo"]),
    ("de", ["Anna", "Tom"]),
];
const LOCALS: [(&str, &[&str]); 3] = [
    ("es", &["Laura", "Carmen"]),
    ("fr", &["Marie", "Julie"]),
    ("de", &["Maria", "Sabine", "Klaus"]),
];

#[test]
fn the_shipped_casts_are_as_the_spec_says() {
    for (lang, expected) in MAIN {
        let (_, stories, _) = shipped(lang);
        let cast: Vec<&str> = stories.cast.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(cast, expected, "{lang}");
    }
    for (lang, expected) in LOCALS {
        let (_, stories, _) = shipped(lang);
        let locals: Vec<&str> = stories.locals.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(locals, expected, "{lang}");
    }
}

#[test]
fn the_shipped_files_pass_the_cast_rules() {
    for lang in ["es", "fr", "de"] {
        let (course, stories, dialogues) = shipped(lang);
        assert_eq!(
            story_errors(&course, &stories),
            Vec::<String>::new(),
            "{lang}"
        );
        assert_eq!(
            dialogue_errors(&course, &dialogues, Some(&stories)),
            Vec::<String>::new(),
            "{lang}"
        );
    }
}

/// Every local person is met in exactly one dialogue, and every dialogue's partner is in the cast
/// or the locals: the cast file is the one source of the people's names.
#[test]
fn every_local_person_has_one_dialogue() {
    for lang in ["es", "fr", "de"] {
        let (_, stories, dialogues) = shipped(lang);
        for local in &stories.locals {
            let met = dialogues
                .dialogues
                .iter()
                .filter(|d| d.partner == local.name)
                .count();
            assert_eq!(met, 1, "{lang}: {}", local.name);
        }
        let known: BTreeSet<&str> = stories
            .cast
            .iter()
            .chain(&stories.locals)
            .map(|m| m.name.as_str())
            .collect();
        for dialogue in &dialogues.dialogues {
            assert!(
                known.contains(dialogue.partner.as_str()),
                "{lang} {}",
                dialogue.unit
            );
        }
    }
}

/// The learner of the first Spanish dialogue is no longer called Pablo, who is Lucía's neighbour.
#[test]
fn the_spanish_learner_is_not_called_pablo() {
    let (_, _, dialogues) = shipped("es");
    let first = &dialogues.dialogues[0];
    assert_eq!(first.unit, "es.a1.u01");
    assert_eq!(first.lines[1].target, "Hola, Lucía. Me llamo Luis.");
    for dialogue in &dialogues.dialogues {
        for line in dialogue.lines.iter().filter(|l| !l.wrong.is_empty()) {
            let texts = std::iter::once(&line.target).chain(line.wrong.iter().map(|w| &w.target));
            for text in texts {
                assert!(
                    dialogue.partner == "Pablo" || !text.contains("Pablo"),
                    "{}: {text}",
                    dialogue.unit
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The exercise sentences.
// ---------------------------------------------------------------------------------------------

/// The syllabus examples that name a person of the cast, per language, as the spec's Design notes
/// count them: the cast is in a few, and nobody else is called by a cast person's name.
#[test]
fn the_cast_appears_in_the_syllabus_examples() {
    for (lang, main) in MAIN {
        let (course, _, _) = shipped(lang);
        let language: Lang = course.syllabus.lang;
        let mut with_cast = 0usize;
        let mut total = 0usize;
        for name in main {
            let mut found = 0usize;
            for unit in &course.syllabus.units {
                for skill in &unit.skills {
                    for example in &skill.examples {
                        if tokenise(language, &example.target, &course.forms)
                            .iter()
                            .any(|t| t.surface == name)
                        {
                            found += 1;
                        }
                    }
                }
            }
            assert!(found >= 3, "{lang}: {name} is in {found} examples");
        }
        for unit in &course.syllabus.units {
            for skill in &unit.skills {
                for example in &skill.examples {
                    total += 1;
                    if tokenise(language, &example.target, &course.forms)
                        .iter()
                        .any(|t| main.contains(&t.surface.as_str()))
                    {
                        with_cast += 1;
                    }
                }
            }
        }
        // Names are a small part of the course: under one example in ten.
        assert!(with_cast * 10 < total, "{lang}: {with_cast} of {total}");
    }
}

/// The sentences that were changed to the cast read as intended (spot checks, one per language and
/// in each a first-name greeting, a statement and a sentence with two people).
#[test]
fn the_changed_examples_read_as_written() {
    let wanted = [
        ("es", "Buenas noches, Lucía."),
        ("es", "A Pablo le gusta mucho el cine."),
        ("es", "Mi madre se llama Ana."),
        ("fr", "Salut, Camille !"),
        ("fr", "Hugo est aussi grand que Camille, mais plus jeune."),
        ("de", "Guten Abend, Tom."),
        ("de", "Tom hat meine Telefonnummer."),
    ];
    for (lang, target) in wanted {
        let (course, _, _) = shipped(lang);
        let all: Vec<&str> = course
            .syllabus
            .units
            .iter()
            .flat_map(|u| &u.skills)
            .flat_map(|s| &s.examples)
            .map(|e| e.target.as_str())
            .collect();
        assert!(all.contains(&target), "{lang}: {target}");
    }
}

/// A name is graded as a name: the tokeniser marks it, and the normaliser that every grade starts
/// from ignores case and punctuation around it but keeps one person distinct from another.
#[test]
fn names_are_names_to_the_grader() {
    let (course, _, _) = shipped("es");
    let tokens = tokenise(Lang::Es, "Buenas noches, Lucía.", &course.forms);
    let lucia = tokens.iter().find(|t| t.surface == "Lucía").unwrap();
    assert_eq!(lucia.kind, TokenKind::Name);
    assert_eq!(
        normalise(Lang::Es, "BUENAS NOCHES, LUCÍA!"),
        normalise(Lang::Es, "Buenas noches, Lucía.")
    );
    assert_ne!(
        normalise(Lang::Es, "Buenas noches, Pablo."),
        normalise(Lang::Es, "Buenas noches, Lucía.")
    );
}
