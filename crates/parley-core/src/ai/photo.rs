//! P9, photo to vocabulary (docs/PUBLIK-INTEGRATION.md §6.11; docs/modules/12-photo-vocabulary-and-
//! your-media.md): the prompt's values, the request with the prepared JPEG as an image part, and
//! the validation V1 to V6.
//!
//! V1 (the schema, one to twelve objects) rejects the whole answer; V2 to V6 each drop only the
//! object that fails them, and an answer with no object left is rejected like a V1 failure: "The AI
//! answer could not be used." The valid answer is cached as the model gave it, under the prepared
//! JPEG's SHA-256, so the same photo and language never spend twice (I5); the filtering is done
//! again on every read, so it never depends on what was stored. The photo itself is only in
//! memory, for the one request (I13).

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cache::Cache;
use super::call::{Called, RuleFailure, call_charged_with};
use super::client::{AiClient, AiError, ProviderKind, image_part};
use super::prompts::Prompt;
use crate::api::language_name;
use crate::content::{Cefr, Forms, Gender, Lang};
use crate::grading::normalise;
use crate::image_prep::PreparedJpeg;

const PHOTO_PROMPT: &str = include_str!("../../../../prompts/photo_vocab.v1.md");
const PHOTO_SCHEMA: &str = include_str!("../../../../schemas/ai/photo_vocab.v1.schema.json");

/// The prompt id of P9.
pub const PHOTO_PROMPT_ID: &str = "photo_vocab.v1";

/// "Photo words need a connection or a local vision model."
pub const PHOTO_OFFLINE: &str = "Photo words need a connection or a local vision model.";

/// "This local model can't read images. Choose a vision model in Settings > AI."
pub const LOCAL_NO_IMAGES: &str =
    "This local model can't read images. Choose a vision model in Settings > AI.";

/// An object at or above this confidence is shown ticked; one below it is shown unticked.
pub const TICK_CONFIDENCE: f64 = 0.5;

/// `prompts/photo_vocab.v1.md` and `schemas/ai/photo_vocab.v1.schema.json`, compiled in.
pub fn photo_prompt_file() -> &'static Prompt {
    static PROMPT: OnceLock<Prompt> = OnceLock::new();
    PROMPT.get_or_init(|| {
        Prompt::parse(PHOTO_PROMPT, PHOTO_SCHEMA)
            .expect("prompts/photo_vocab.v1.md is a valid prompt")
    })
}

/// One object of a P9 answer as the model gave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawObject {
    pub en: String,
    pub target: String,
    pub article: String,
    pub gender: String,
    pub plural: String,
    pub confidence: f64,
}

/// A schema-valid P9 answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoResponse {
    pub objects: Vec<RawObject>,
}

/// A word found in a photo, after V2 to V6.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoWord {
    pub en: String,
    /// The noun with its definite article: `die Tasse`.
    pub target: String,
    pub article: String,
    /// `m`, `f` or `n` (German only).
    pub gender: String,
    /// The plural with its article: `die Tassen`.
    pub plural: String,
    pub confidence: f64,
    /// Confidence of at least 0.5: shown ticked; the rest are shown unticked.
    pub ticked: bool,
}

/// What a photo's course language and the learner give the prompt.
#[derive(Debug, Clone)]
pub struct PhotoCtx {
    pub lang: Lang,
    pub cefr: Cefr,
    /// The course's variety (`Standard French of France`).
    pub variety: String,
}

/// The genders a language allows: es and fr "m, f"; de "m, f, n".
fn gender_values(lang: Lang) -> &'static str {
    match lang {
        Lang::De => "m, f, n",
        Lang::Es | Lang::Fr => "m, f",
    }
}

impl PhotoCtx {
    /// The placeholder values of §6.11.
    pub fn vars(&self) -> BTreeMap<String, String> {
        [
            ("target_language_name", language_name(self.lang).to_string()),
            ("cefr", self.cefr.as_str().to_string()),
            ("gender_values", gender_values(self.lang).to_string()),
            ("variety", self.variety.clone()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }
}

/// {"lang", "image_sha256"} (§6.11): the SHA-256 of the processed JPEG.
pub fn photo_key_input(lang: Lang, image_sha256: &str) -> Value {
    json!({ "lang": lang.as_str(), "image_sha256": image_sha256 })
}

fn is_vowel(c: char) -> bool {
    "aeiouyàâäæáéèêëíîïóôöœúùûüÿ".contains(c)
}

/// The noun after its article: `die Tasse` → `Tasse`, `l'arbre` → `arbre`.
fn noun_of(target: &str, article: &str) -> Option<String> {
    let lower_target = target.to_lowercase();
    let lower_article = article.to_lowercase();
    // Compare on lower case but cut the original by the same number of chars, so the noun keeps
    // its capital (German nouns).
    let rest = lower_target.strip_prefix(&lower_article)?;
    let cut = target.chars().count() - rest.chars().count();
    let noun: String = target.chars().skip(cut).collect();
    let apostrophe = article.ends_with('\'') || article.ends_with('\u{2019}');
    let noun = if apostrophe {
        noun
    } else {
        noun.strip_prefix(char::is_whitespace)?.to_string()
    };
    let noun = noun.trim().to_string();
    (!noun.is_empty()).then_some(noun)
}

/// V4: the article agrees with the gender (es m→el, f→la or el before a stressed a- or ha- noun;
/// fr m→le, f→la, either as l' before a vowel or mute h; de m→der, f→die, n→das).
fn article_agrees(lang: Lang, gender: &str, article: &str, noun: &str) -> bool {
    let article = article.to_lowercase().replace('\u{2019}', "'");
    let first = noun.to_lowercase().chars().next().unwrap_or(' ');
    match lang {
        Lang::De => matches!(
            (gender, article.as_str()),
            ("m", "der") | ("f", "die") | ("n", "das")
        ),
        Lang::Es => {
            let stressed_a = {
                let lower = noun.to_lowercase();
                lower.starts_with('a') || lower.starts_with("ha")
            };
            matches!((gender, article.as_str()), ("m", "el") | ("f", "la"))
                || (gender == "f" && article == "el" && stressed_a)
        }
        Lang::Fr => {
            let elides = is_vowel(first) || first == 'h';
            match (gender, article.as_str()) {
                ("m", "le") | ("f", "la") => !is_vowel(first),
                ("m" | "f", "l'") => elides,
                _ => false,
            }
        }
    }
}

/// V6: where the forms table knows the noun's gender and it differs, the object is wrong.
fn gender_matches_forms(forms: &Forms, noun: &str, gender: &str) -> bool {
    let known = forms
        .gender_of(noun)
        .or_else(|| forms.gender_of(&noun.to_lowercase()));
    match known {
        Some(known) => Gender::parse(gender) == Some(known),
        None => true,
    }
}

/// V2 to V6 over the objects of a schema-valid answer: the objects that pass, in order, with the
/// ticks set. An answer where none pass is a V1 failure of the caller.
pub fn check_objects(lang: Lang, forms: &Forms, objects: &[RawObject]) -> Vec<PhotoWord> {
    let allowed = gender_values(lang);
    let mut seen: HashSet<String> = HashSet::new();
    let mut words = Vec::new();
    for object in objects {
        // V3: the gender is one the language has.
        if !allowed.split(", ").any(|g| g == object.gender) {
            continue;
        }
        // V5: the target starts with the article.
        let Some(noun) = noun_of(&object.target, &object.article) else {
            continue;
        };
        // V4: the article agrees with the gender.
        if !article_agrees(lang, &object.gender, &object.article, &noun) {
            continue;
        }
        // V6: the forms table, where it knows the noun, agrees with the gender.
        if !gender_matches_forms(forms, &noun, &object.gender) {
            continue;
        }
        // V2: duplicates by normalised target.
        if !seen.insert(normalise(lang, &object.target)) {
            continue;
        }
        words.push(PhotoWord {
            en: object.en.trim().to_string(),
            target: object.target.trim().to_string(),
            article: object.article.trim().to_string(),
            gender: object.gender.clone(),
            plural: object.plural.trim().to_string(),
            confidence: object.confidence,
            ticked: object.confidence >= TICK_CONFIDENCE,
        });
    }
    words
}

fn failure(rule: &str, detail: impl Into<String>) -> RuleFailure {
    RuleFailure {
        rule: rule.to_string(),
        detail: detail.into(),
    }
}

/// The words found, whether they came from the cache and what the request was charged.
pub type PhotoFound = Called<Vec<PhotoWord>>;

/// P9: the prepared photo goes in the one request as an image part after the prompt's text; the
/// answer is checked by V1 to V6 and cached as the model gave it.
pub fn photo_words(
    client: &dyn AiClient,
    cache: &Cache,
    ctx: &PhotoCtx,
    img: &PreparedJpeg,
    forms: &Forms,
) -> Result<Vec<PhotoWord>, AiError> {
    photo_words_charged(client, cache, ctx, img, forms)
        .0
        .map(|found| found.value)
}

/// [`photo_words`] with the request's charge beside its result, also for an answer that fails its
/// checks.
pub fn photo_words_charged(
    client: &dyn AiClient,
    cache: &Cache,
    ctx: &PhotoCtx,
    img: &PreparedJpeg,
    forms: &Forms,
) -> (Result<PhotoFound, AiError>, Option<i64>) {
    let (called, charge) = call_charged_with::<PhotoResponse>(
        client,
        cache,
        photo_prompt_file(),
        &ctx.vars(),
        &photo_key_input(ctx.lang, &img.sha256),
        &[image_part(&img.jpeg)],
        &|response: &PhotoResponse| {
            if check_objects(ctx.lang, forms, &response.objects).is_empty() {
                Err(failure("V2", "no object passes V2 to V6"))
            } else {
                Ok(())
            }
        },
    );
    let found = called.map(|called| PhotoFound {
        value: check_objects(ctx.lang, forms, &called.value.objects),
        cached: called.cached,
        charge_micros: called.charge_micros,
    });
    (found, charge)
}

/// Whether an error is a local server refusing the image part: a 400, 415 or 422 from a model
/// that cannot read images.
pub fn local_rejects_images(error: &AiError) -> bool {
    matches!(
        error,
        AiError::Provider {
            provider: ProviderKind::Local,
            code: 400 | 415 | 422,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms() -> Forms {
        Forms::load_tsv(
            "# source: hand-written; sha256: -; date: 2026-12-15\n\
             Tisch\tTisch\tnoun\tm\tcanonical\n\
             Tasse\tTasse\tnoun\tf\tcanonical\n"
                .as_bytes(),
        )
        .unwrap()
    }

    fn object(target: &str, article: &str, gender: &str) -> RawObject {
        RawObject {
            en: "thing".into(),
            target: target.into(),
            article: article.into(),
            gender: gender.into(),
            plural: String::new(),
            confidence: 0.9,
        }
    }

    #[test]
    fn nouns_are_cut_from_their_articles() {
        assert_eq!(noun_of("die Tasse", "die").as_deref(), Some("Tasse"));
        assert_eq!(noun_of("l'arbre", "l'").as_deref(), Some("arbre"));
        assert_eq!(
            noun_of("l\u{2019}arbre", "l\u{2019}").as_deref(),
            Some("arbre")
        );
        assert_eq!(noun_of("Tasse", "die"), None);
        assert_eq!(noun_of("dietasse", "die"), None);
    }

    #[test]
    fn the_rules_drop_only_the_failing_object() {
        let objects = [
            object("die Tasse", "die", "f"),
            object("das Tisch", "das", "m"),
            object("die Tasse", "die", "f"),
            object("der Tisch", "der", "m"),
            object("die Tisch", "die", "f"),
        ];
        let words = check_objects(Lang::De, &forms(), &objects);
        let targets: Vec<&str> = words.iter().map(|w| w.target.as_str()).collect();
        assert_eq!(targets, ["die Tasse", "der Tisch"]);
    }

    #[test]
    fn articles_agree_per_language() {
        let none = Forms::default();
        assert_eq!(
            check_objects(Lang::Es, &none, &[object("el agua", "el", "f")]).len(),
            1
        );
        assert!(check_objects(Lang::Es, &none, &[object("el mesa", "el", "f")]).is_empty());
        assert_eq!(
            check_objects(Lang::Fr, &none, &[object("l'arbre", "l'", "m")]).len(),
            1
        );
        assert!(check_objects(Lang::Fr, &none, &[object("le arbre", "le", "m")]).is_empty());
        assert_eq!(
            check_objects(Lang::Fr, &none, &[object("le livre", "le", "m")]).len(),
            1
        );
        assert!(check_objects(Lang::Es, &none, &[object("el libro", "el", "n")]).is_empty());
    }

    #[test]
    fn low_confidence_is_unticked() {
        let mut low = object("der Tisch", "der", "m");
        low.confidence = 0.4;
        let words = check_objects(Lang::De, &Forms::default(), &[low]);
        assert!(!words[0].ticked);
    }
}
