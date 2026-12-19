//! The course the app ships with: every language's syllabus, forms table, number words and
//! written stories, two-voice dialogues and the pack lock, embedded at compile time from `content/`.

use std::collections::BTreeMap;

use parley_core::app::CourseFiles;
use parley_core::content::Lang;

/// The text of `content/packs.lock.toml`.
pub const PACKS_LOCK: &str = include_str!("../../../content/packs.lock.toml");

/// The bundled content of every language.
pub fn courses() -> BTreeMap<Lang, CourseFiles> {
    let course =
        |syllabus: &str, forms: &str, numbers: &str, stories: &str, dialogues: &str| CourseFiles {
            syllabus_yaml: syllabus.to_string(),
            forms_tsv: forms.to_string(),
            numbers_yaml: Some(numbers.to_string()),
            stories_yaml: Some(stories.to_string()),
            dialogues_yaml: Some(dialogues.to_string()),
        };
    BTreeMap::from([
        (
            Lang::Es,
            course(
                include_str!("../../../content/es/syllabus.yaml"),
                include_str!("../../../content/es/forms.tsv"),
                include_str!("../../../content/es/numbers.yaml"),
                include_str!("../../../content/es/stories.yaml"),
                include_str!("../../../content/es/dialogues.yaml"),
            ),
        ),
        (
            Lang::Fr,
            course(
                include_str!("../../../content/fr/syllabus.yaml"),
                include_str!("../../../content/fr/forms.tsv"),
                include_str!("../../../content/fr/numbers.yaml"),
                include_str!("../../../content/fr/stories.yaml"),
                include_str!("../../../content/fr/dialogues.yaml"),
            ),
        ),
        (
            Lang::De,
            course(
                include_str!("../../../content/de/syllabus.yaml"),
                include_str!("../../../content/de/forms.tsv"),
                include_str!("../../../content/de/numbers.yaml"),
                include_str!("../../../content/de/stories.yaml"),
                include_str!("../../../content/de/dialogues.yaml"),
            ),
        ),
    ])
}

/// The text of each language's `review.yaml`, for the About page's list of units still awaiting
/// native-speaker review.
pub fn review_files() -> [&'static str; 3] {
    [
        include_str!("../../../content/es/review.yaml"),
        include_str!("../../../content/fr/review.yaml"),
        include_str!("../../../content/de/review.yaml"),
    ]
}
