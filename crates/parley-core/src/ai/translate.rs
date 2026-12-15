//! P11, sentence translation (docs/PUBLIK-INTEGRATION.md §6.13; docs/modules/12-photo-vocabulary-
//! and-your-media.md): a tapped transcript sentence and the one before it go to the fast tier, and
//! the English comes back under T1 to T3. A valid translation is cached for good, so a second tap
//! on the same sentence makes no request (I5); any failure stores nothing and counts one attempt,
//! so Try again is a new request.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

use super::cache::Cache;
use super::call::{RuleFailure, call_charged};
use super::client::{AiClient, AiError};
use super::langid::{TextLang, is_language_in};
use super::prompts::Prompt;
use crate::api::language_name;
use crate::content::Lang;

const TRANSLATE_PROMPT: &str = include_str!("../../../../prompts/translate.v1.md");
const TRANSLATE_SCHEMA: &str = include_str!("../../../../schemas/ai/translate.v1.schema.json");

/// The prompt id of P11.
pub const TRANSLATE_PROMPT_ID: &str = "translate.v1";

/// "Translations need a connection or a local model."
pub const TRANSLATE_OFFLINE: &str = "Translations need a connection or a local model.";

/// `prompts/translate.v1.md` and `schemas/ai/translate.v1.schema.json`, compiled in.
pub fn translate_prompt_file() -> &'static Prompt {
    static PROMPT: OnceLock<Prompt> = OnceLock::new();
    PROMPT.get_or_init(|| {
        Prompt::parse(TRANSLATE_PROMPT, TRANSLATE_SCHEMA)
            .expect("prompts/translate.v1.md is a valid prompt")
    })
}

/// A schema-valid P11 answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslateResponse {
    pub en: String,
}

/// {"lang", "sentence", "previous"} (§6.13).
pub fn translate_key_input(lang: Lang, sentence: &str, previous: &str) -> Value {
    json!({ "lang": lang.as_str(), "sentence": sentence, "previous": previous })
}

fn failure(rule: &str, detail: impl Into<String>) -> RuleFailure {
    RuleFailure {
        rule: rule.to_string(),
        detail: detail.into(),
    }
}

/// T2 and T3: the English is not empty and has at most 3 × the sentence's words + 10, and it is
/// English (told apart from the course language when it has four words or more).
fn check_translation(
    response: &TranslateResponse,
    lang: Lang,
    sentence: &str,
) -> Result<(), RuleFailure> {
    let words = response.en.unicode_words().count();
    if words == 0 {
        return Err(failure("T2", "the translation is empty"));
    }
    let limit = 3 * sentence.unicode_words().count() + 10;
    if words > limit {
        return Err(failure(
            "T2",
            format!("the translation has {words} words; the limit is {limit}"),
        ));
    }
    if !is_language_in(&response.en, TextLang::En, lang) {
        return Err(failure("T3", "the translation is not English"));
    }
    Ok(())
}

/// A translation, whether it came from the cache, and what the request was charged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    pub en: String,
    pub cached: bool,
    pub charge_micros: Option<i64>,
}

/// P11: `sentence` into English, with `previous` (the sentence before, or empty) as context.
pub fn translate_sentence(
    client: &dyn AiClient,
    cache: &Cache,
    lang: Lang,
    sentence: &str,
    previous: &str,
) -> Result<String, AiError> {
    translate_charged(client, cache, lang, sentence, previous)
        .0
        .map(|t| t.en)
}

/// [`translate_sentence`] with the request's charge beside its result, also for an answer that
/// fails T1 to T3.
pub fn translate_charged(
    client: &dyn AiClient,
    cache: &Cache,
    lang: Lang,
    sentence: &str,
    previous: &str,
) -> (Result<Translated, AiError>, Option<i64>) {
    let vars: BTreeMap<String, String> = [
        ("source_language_name", language_name(lang).to_string()),
        ("previous_json", previous.to_string()),
        ("sentence_json", sentence.to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let (called, charge) = call_charged::<TranslateResponse>(
        client,
        cache,
        translate_prompt_file(),
        &vars,
        &translate_key_input(lang, sentence, previous),
        &|response: &TranslateResponse| check_translation(response, lang, sentence),
    );
    let translated = called.map(|called| Translated {
        en: called.value.en.trim().to_string(),
        cached: called.cached,
        charge_micros: called.charge_micros,
    });
    (translated, charge)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(en: &str) -> TranslateResponse {
        TranslateResponse { en: en.into() }
    }

    #[test]
    fn t2_and_t3_reject_an_overlong_or_untranslated_answer() {
        let six = "Hoy vamos a hablar de comida.";
        let sixty = vec!["word"; 60].join(" ");
        assert!(
            check_translation(
                &response("Today we are going to talk about food."),
                Lang::Es,
                six
            )
            .is_ok()
        );
        assert_eq!(
            check_translation(&response(&sixty), Lang::Es, six)
                .unwrap_err()
                .rule,
            "T2"
        );
        assert_eq!(
            check_translation(&response(" "), Lang::Es, six)
                .unwrap_err()
                .rule,
            "T2"
        );
        assert_eq!(
            check_translation(
                &response("Hoy vamos a hablar de comida con mis amigos."),
                Lang::Es,
                six
            )
            .unwrap_err()
            .rule,
            "T3"
        );
    }
}
