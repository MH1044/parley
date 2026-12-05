//! The line a result shows besides its verdict (docs/modules/20-warmth.md, Scope 1 and 2): praise
//! that names what the learner did when Parley knows it, and for a wrong answer what the answer
//! is and that the word will come back. The runner chooses it; the interface turns it into the
//! en.json line `feedback.{kind}` (plain: `feedback.plain.{variant}`). `parley grade` gives none.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Which line a result shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    /// Right after a miss of the same item earlier in the session: "You got it this time."
    CameBack,
    /// Right on a card with 2 or more lapses, or a recall below one half: "Nice, that one was
    /// tricky."
    Tricky,
    /// Right, with the noun's article: "Right, and the article too."
    Article,
    /// Right, with every accent: "Right, accents and all."
    Accents,
    /// Right, one of five plain lines by `variant`.
    Plain,
    /// Wrong, a word shown in the course language: "La viande is meat."
    Meaning,
    /// Wrong, a word asked from English: "Meat is la viande."
    Word,
    /// Wrong, a gap: "The missing word is viande."
    Gap,
    /// Wrong, a sentence: "A correct answer: Je mange de la viande."
    Answer,
    /// Wrong, a match: "Here are the pairs:".
    Pairs,
}

/// The result's line: its kind, the plain variant (0 to 4), the words it names and whether "You'll
/// see it again soon." follows (the card was reviewed Again, which brings it back within a day).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    pub kind: FeedbackKind,
    pub variant: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    pub again_soon: bool,
}

/// The plain variant of an exercise: the first byte of SHA-256 of `{session_id}/{exercise_id}`
/// modulo 5, moved on by one when it equals the session's previous plain variant, so two plain
/// lines in a row never repeat. Session ids come from the injected randomness, so a seeded run
/// gives the same lines every time.
pub fn plain_variant(session_id: &str, exercise_id: &str, previous: Option<u8>) -> u8 {
    let digest = Sha256::digest(format!("{session_id}/{exercise_id}").as_bytes());
    let variant = digest[0] % 5;
    if previous == Some(variant) {
        (variant + 1) % 5
    } else {
        variant
    }
}

/// `text` with its first letter in upper case, to open a line.
pub fn sentence_start(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_variant_is_fixed_and_never_repeats() {
        let v = plain_variant("s-1", "e1", None);
        assert!(v < 5);
        assert_eq!(v, plain_variant("s-1", "e1", None), "the same every time");
        assert_eq!(plain_variant("s-1", "e1", Some(v)), (v + 1) % 5);
        assert_eq!(sentence_start("la viande"), "La viande");
        assert_eq!(sentence_start("été"), "Été");
    }
}
