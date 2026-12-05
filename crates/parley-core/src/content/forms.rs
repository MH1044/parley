//! The forms table: inflected form to lemma (`content/<lang>/forms.tsv` and a pack's `forms`
//! table), with the lookups the tokeniser and the validator need.
//!
//! Format: the first line is the comment `# source: {file}; sha256: {hex}; date: {YYYY-MM-DD}`,
//! then one row per form, no column-name line: `form<TAB>lemma<TAB>pos<TAB>gender<TAB>tags`.
//! Blank lines and `#` lines are skipped.

use std::collections::HashMap;
use std::io::Read;

use serde::{Deserialize, Serialize};

use super::syllabus::Gender;
use super::{ContentError, Lang};

/// One row of a forms table.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FormRow {
    pub form: String,
    pub lemma: String,
    pub pos: String,
    /// The lemma's gender, for nouns only.
    pub gender: Option<Gender>,
    /// The form's tags, joined by single spaces (`feminine plural`).
    pub tags: String,
}

/// A loaded forms table with indexes by form and by lemma.
#[derive(Clone, Debug, Default)]
pub struct Forms {
    rows: Vec<FormRow>,
    by_form: HashMap<String, Vec<usize>>,
    by_lemma: HashMap<String, Vec<usize>>,
}

impl Forms {
    /// Reads a TSV forms table. A line without exactly five columns is refused:
    /// `forms.tsv: line {n}: expected 5 tab-separated columns`.
    pub fn load_tsv(mut r: impl Read) -> Result<Forms, ContentError> {
        let mut text = String::new();
        r.read_to_string(&mut text)
            .map_err(|e| ContentError(format!("forms.tsv: {e}")))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut rows = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let n = index + 1;
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() != 5 {
                return Err(ContentError(format!(
                    "forms.tsv: line {n}: expected 5 tab-separated columns"
                )));
            }
            let gender = match columns[3] {
                "" => None,
                text => Some(Gender::parse(text).ok_or_else(|| {
                    ContentError(format!(
                        "forms.tsv: line {n}: gender must be m, f, n or empty"
                    ))
                })?),
            };
            rows.push(FormRow {
                form: columns[0].to_string(),
                lemma: columns[1].to_string(),
                pos: columns[2].to_string(),
                gender,
                tags: columns[4].to_string(),
            });
        }
        Ok(Forms::from_rows(rows))
    }

    /// A table from rows in the order given.
    pub fn from_rows(rows: Vec<FormRow>) -> Forms {
        let mut by_form: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_lemma: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            by_form.entry(row.form.clone()).or_default().push(index);
            by_lemma.entry(row.lemma.clone()).or_default().push(index);
        }
        Forms {
            rows,
            by_form,
            by_lemma,
        }
    }

    /// Every row, in the order loaded.
    pub fn rows(&self) -> &[FormRow] {
        &self.rows
    }

    /// Whether the table has no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The lemmas `form` is a form of, sorted and deduplicated; empty when the form is unknown.
    pub fn lemmas_of(&self, form: &str) -> Vec<&str> {
        let mut lemmas: Vec<&str> = self
            .by_form
            .get(form)
            .map(|indexes| {
                indexes
                    .iter()
                    .map(|&i| self.rows[i].lemma.as_str())
                    .collect()
            })
            .unwrap_or_default();
        lemmas.sort_unstable();
        lemmas.dedup();
        lemmas
    }

    /// Whether every analysis of `form` is a tense of written narrative, the passé simple
    /// (tagged `historic`) or the imperfect subjunctive; false for a form the table lacks. French
    /// lessons leave out pack sentences with such a word (added after testing, 2026-12-03).
    pub fn only_literary(&self, form: &str) -> bool {
        self.by_form.get(form).is_some_and(|indexes| {
            !indexes.is_empty()
                && indexes.iter().all(|&i| {
                    let tags = &self.rows[i].tags;
                    tags.contains("historic")
                        || (tags.contains("imperfect") && tags.contains("subjunctive"))
                })
        })
    }

    /// A verb's present forms as a form card teaches them before the verb is first asked (added
    /// after testing, 2026-12-03): "je peux", "tu peux", "nous pouvons" (es "yo puedo", "tú
    /// puedes", "nosotros podemos"; de "ich kann", "du kannst", "wir können"). A person comes from
    /// the table's present, non-subjunctive row for it, written in the language's letters. The
    /// table keeps one row a form, so a form that is also another person has only that person's
    /// row: French "tu" then takes "je"'s form when it ends in -s or -x (je peux, tu peux), German
    /// "ich" takes "er"'s form when it does not end in -t (er kann, ich kann), German "du" takes
    /// it when it ends in -st, -ßt, -zt or -xt (er heißt, du heißt), and German "wir" is the
    /// infinitive. Empty when fewer than two persons are known, or `lemma` is not a verb of
    /// the table.
    pub fn present_card(&self, lang: Lang, lemma: &str) -> Vec<String> {
        let letters: &str = match lang {
            Lang::Es => "áéíóúüñ",
            Lang::Fr => "àâæçéèêëîïôœùûüÿ",
            Lang::De => "äöüß",
        };
        let written = |form: &str| {
            !form.is_empty()
                && form
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || letters.contains(c))
        };
        let rows: Vec<&FormRow> = self
            .by_lemma
            .get(lemma)
            .map(|indexes| indexes.iter().map(|&i| &self.rows[i]).collect())
            .unwrap_or_default();
        let slot = |person: &str, number: &str| -> Option<&str> {
            rows.iter()
                .filter(|row| row.pos == "verb" && written(&row.form))
                .find(|row| {
                    let tags: Vec<&str> = row.tags.split_whitespace().collect();
                    tags.contains(&"present")
                        && tags.contains(&person)
                        && tags.contains(&number)
                        && !tags.iter().any(|tag| {
                            matches!(
                                *tag,
                                "subjunctive"
                                    | "imperative"
                                    | "participle"
                                    | "gerund"
                                    | "multiword-construction"
                                    | "reflexive"
                                    | "vos-form"
                                    | "formal"
                            )
                        })
                })
                .map(|row| row.form.as_str())
        };
        let mut first = slot("first-person", "singular").map(str::to_string);
        let mut second = slot("second-person", "singular").map(str::to_string);
        let mut plural = slot("first-person", "plural").map(str::to_string);
        match lang {
            Lang::Fr => {
                if second.is_none()
                    && let Some(je) = &first
                    && (je.ends_with('s') || je.ends_with('x'))
                {
                    second = Some(je.clone());
                }
            }
            Lang::De => {
                let er = slot("third-person", "singular");
                if first.is_none()
                    && let Some(er) = er
                    && !er.ends_with('t')
                {
                    first = Some(er.to_string());
                }
                if second.is_none()
                    && let Some(er) = er
                    && ["st", "ßt", "zt", "xt"].iter().any(|end| er.ends_with(end))
                {
                    second = Some(er.to_string());
                }
                if plural.is_none() && !rows.is_empty() && written(lemma) {
                    plural = Some(lemma.to_string());
                }
            }
            Lang::Es => {}
        }
        let pronouns: [&str; 3] = match lang {
            Lang::Es => ["yo", "tú", "nosotros"],
            Lang::Fr => ["je", "tu", "nous"],
            Lang::De => ["ich", "du", "wir"],
        };
        let known: Vec<String> = [first, second, plural]
            .into_iter()
            .zip(pronouns)
            .filter_map(|(form, pronoun)| {
                let form = form?;
                // French "je" is "j'" before a vowel or a mute h: j'ai, j'habite.
                let elided = lang == Lang::Fr
                    && pronoun == "je"
                    && form
                        .chars()
                        .next()
                        .is_some_and(|c| "aâàeéèêiîoôuûhœ".contains(c));
                Some(if elided {
                    format!("j'{form}")
                } else {
                    format!("{pronoun} {form}")
                })
            })
            .collect();
        if known.len() < 2 { Vec::new() } else { known }
    }

    /// The gender of the noun rows of `noun` (the lemma), when any carries one.
    pub fn gender_of(&self, noun: &str) -> Option<Gender> {
        self.by_lemma
            .get(noun)?
            .iter()
            .map(|&i| &self.rows[i])
            .filter(|row| row.pos == "noun")
            .find_map(|row| row.gender)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "# source: hand-written; sha256: -; date: 2026-10-01\n\
        buenas\tbueno\tadj\t\tfeminine plural\n\
        buenos\tbueno\tadj\t\tmasculine plural\n\
        noches\tnoche\tnoun\tf\tplural\n\
        fue\tir\tverb\t\tpreterite third-person singular\n\
        fue\tser\tverb\t\tpreterite third-person singular\n\
        mesa\tmesa\tnoun\tf\tcanonical\n\
        Tisch\tTisch\tnoun\tm\tcanonical\n";

    /// The form card's persons: the table's own rows, and the fallbacks for a form the table keeps
    /// under another person.
    #[test]
    fn a_present_card_takes_three_persons() {
        let fr = Forms::load_tsv(
            "# source: hand-written; sha256: -; date: 2026-12-05\n\
             peux\tpouvoir\tverb\t\tfirst-person indicative present singular\n\
             pø\tpouvoir\tverb\t\tfirst-person indicative present singular\n\
             pouvons\tpouvoir\tverb\t\tfirst-person indicative plural present\n\
             puissions\tpouvoir\tverb\t\tfirst-person plural present subjunctive\n\
             ai\tavoir\tverb\t\tfirst-person indicative present singular\n\
             as\tavoir\tverb\t\tindicative present second-person singular\n\
             avons\tavoir\tverb\t\tfirst-person indicative plural present\n\
             parle\tparler\tverb\t\tfirst-person indicative present singular\n"
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            fr.present_card(Lang::Fr, "pouvoir"),
            ["je peux", "tu peux", "nous pouvons"]
        );
        assert_eq!(
            fr.present_card(Lang::Fr, "avoir"),
            ["j'ai", "tu as", "nous avons"]
        );
        assert!(
            fr.present_card(Lang::Fr, "parler").is_empty(),
            "one person is not a card"
        );
        assert!(fr.present_card(Lang::Fr, "venu").is_empty());

        let de = Forms::load_tsv(
            "# source: hand-written; sha256: -; date: 2026-12-05\n\
             kann\tkönnen\tverb\t\tpresent singular third-person\n\
             kannst\tkönnen\tverb\t\tindicative present second-person singular\n\
             könnt\tkönnen\tverb\t\tindicative plural present second-person\n\
             wohnt\twohnen\tverb\t\tpresent singular third-person\n\
             wohnst\twohnen\tverb\t\tpresent second-person singular\n\
             heiße\theißen\tverb\t\tfirst-person present singular\n\
             heißt\theißen\tverb\t\tpresent singular third-person\n"
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            de.present_card(Lang::De, "können"),
            ["ich kann", "du kannst", "wir können"]
        );
        assert_eq!(
            de.present_card(Lang::De, "wohnen"),
            ["du wohnst", "wir wohnen"],
            "er wohnt is not ich's form"
        );
        assert_eq!(
            de.present_card(Lang::De, "heißen"),
            ["ich heiße", "du heißt", "wir heißen"]
        );

        let es = Forms::load_tsv(
            "# source: hand-written; sha256: -; date: 2026-12-05\n\
             puedo\tpoder\tverb\t\tfirst-person present singular\n\
             puedes\tpoder\tverb\t\tindicative informal present second-person singular\n\
             podés\tpoder\tverb\t\tindicative informal present second-person singular vos-form\n\
             podemos\tpoder\tverb\t\tfirst-person indicative plural present\n"
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(
            es.present_card(Lang::Es, "poder"),
            ["yo puedo", "tú puedes", "nosotros podemos"]
        );
    }

    #[test]
    fn a_form_is_literary_only_when_every_analysis_is() {
        let forms = Forms::load_tsv(
            "# source: hand-written; sha256: -; date: 2026-12-03\n\
             fut\têtre\tverb\t\thistoric indicative past singular third-person\n\
             prissent\tprendre\tverb\t\timperfect plural subjunctive third-person\n\
             pris\tprendre\tverb\t\tparticiple past\n\
             pris\tprendre\tverb\t\tfirst-person historic indicative past singular\n\
             prend\tprendre\tverb\t\tindicative present singular third-person\n"
                .as_bytes(),
        )
        .unwrap();
        assert!(forms.only_literary("fut"));
        assert!(forms.only_literary("prissent"));
        assert!(!forms.only_literary("pris"), "also a past participle");
        assert!(!forms.only_literary("prend"));
        assert!(!forms.only_literary("zzz"), "unknown");
    }

    #[test]
    fn lookups_are_sorted_and_deduplicated() {
        let forms = Forms::load_tsv(TABLE.as_bytes()).unwrap();
        assert_eq!(forms.rows().len(), 7);
        assert_eq!(forms.lemmas_of("buenas"), ["bueno"]);
        assert_eq!(forms.lemmas_of("fue"), ["ir", "ser"]);
        assert!(forms.lemmas_of("zzz").is_empty());
        assert_eq!(forms.gender_of("mesa"), Some(Gender::F));
        assert_eq!(forms.gender_of("Tisch"), Some(Gender::M));
        assert_eq!(forms.gender_of("bueno"), None);
    }

    #[test]
    fn a_short_line_is_refused_with_its_number() {
        let err = Forms::load_tsv("# header\n\nbuenas\tbueno\tadj\n".as_bytes()).unwrap_err();
        assert_eq!(err.0, "forms.tsv: line 3: expected 5 tab-separated columns");
    }

    #[test]
    fn default_is_empty() {
        let forms = Forms::default();
        assert!(forms.is_empty());
        assert!(forms.lemmas_of("x").is_empty());
    }

    #[test]
    fn a_gender_outside_m_f_n_is_refused_with_its_line() {
        let bad =
            "# source: hand-written; sha256: -; date: 2026-10-01\nmesa\tmesa\tnoun\tx\tcanonical\n";
        let err = Forms::load_tsv(bad.as_bytes()).expect_err("gender x is refused");
        assert_eq!(err.0, "forms.tsv: line 2: gender must be m, f, n or empty");
    }
}
