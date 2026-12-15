//! Conversations in the store (docs/modules/11-conversation-roleplay.md): a role-play's rows and
//! turns, its cost, and the learner's own items, which live in a personal skill of the course
//! (`<lang>.personal.conversation`) that the syllabus does not list.
//!
//! A conversation and its session share one id, so the day it counts on and the XP it earns are
//! the session's (module 03). Turns are numbered in the order they were said: the partner's
//! opening is turn 0, then the learner's turn 1, the partner's answer 2, and so on, so a
//! conversation's request history is its turns in order.

use rusqlite::{OptionalExtension, Row, params};
use serde_json::Value;

use super::{Store, StoreError};
use crate::content::{Lang, nfc_lower};
use crate::env::LocalDate;

/// The skill the items of conversations belong to, for a language.
pub fn personal_conversation_skill(lang: Lang) -> String {
    format!("{}.personal.conversation", lang.as_str())
}

/// A conversation as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct ConversationRow {
    pub id: String,
    pub lang: Lang,
    pub scenario_id: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// The learner's turns so far.
    pub turns: u32,
    pub goals_done: Vec<String>,
    pub cost_micros: i64,
    pub summary: Option<Value>,
}

/// One turn of a conversation as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnRow {
    pub n: u32,
    /// `learner` or `partner`.
    pub role: String,
    pub text: String,
    pub text_en: Option<String>,
    /// The correction of a learner's turn, as the model gave it.
    pub correction: Option<Value>,
    /// `typed` or `spoken`, on a learner's turn.
    pub input_mode: Option<String>,
    /// The goals done as of a partner's turn.
    pub goals_done: Option<Vec<String>>,
}

/// A learner turn and the partner's answer, written together.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnPair {
    pub learner_text: String,
    pub spoken: bool,
    pub correction: Option<Value>,
    pub reply: String,
    pub reply_en: String,
    pub goals_done: Vec<String>,
    pub end: bool,
    pub now_ms: i64,
}

/// An item to add to the personal skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItem {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub en: Vec<String>,
    pub lemmas: Vec<String>,
    pub cefr: String,
    pub source_ref: String,
}

const CONVERSATION_COLUMNS: &str =
    "id, lang, scenario_id, started_at, ended_at, turns, goals_done, cost_micros, summary";

fn json_error(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}

fn conversation_from_row(row: &Row<'_>) -> rusqlite::Result<ConversationRow> {
    let lang: String = row.get(1)?;
    let goals: String = row.get(6)?;
    let summary: Option<String> = row.get(8)?;
    Ok(ConversationRow {
        id: row.get(0)?,
        lang: lang.parse().map_err(|_| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                format!("unknown language {lang}").into(),
            )
        })?,
        scenario_id: row.get(2)?,
        started_at: row.get(3)?,
        ended_at: row.get(4)?,
        turns: row.get(5)?,
        goals_done: serde_json::from_str(&goals).map_err(json_error)?,
        cost_micros: row.get(7)?,
        summary: summary
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(json_error)?,
    })
}

fn turn_from_row(row: &Row<'_>) -> rusqlite::Result<TurnRow> {
    let correction: Option<String> = row.get(4)?;
    let goals: Option<String> = row.get(6)?;
    Ok(TurnRow {
        n: row.get(0)?,
        role: row.get(1)?,
        text: row.get(2)?,
        text_en: row.get(3)?,
        correction: correction
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(json_error)?,
        input_mode: row.get(5)?,
        goals_done: goals
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(json_error)?,
    })
}

fn to_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("JSON serialises")
}

/// The personal skill's row, created when it is not there. `ord` −1 keeps it off the path.
pub(super) fn ensure_personal_skill(
    conn: &rusqlite::Connection,
    skill_id: &str,
    lang: &str,
) -> Result<(), StoreError> {
    // The title follows the id's last part: `photo` is Photos, `media` is Your media.
    let title = match skill_id.rsplit('.').next() {
        Some("photo") => "Photos",
        Some("media") => "Your media",
        _ => "Conversations",
    };
    conn.execute(
        "INSERT INTO skills (id, lang, unit_id, ord, kind, cefr, title)
         VALUES (?1, ?2, 'personal', -1, 'personal', 'A1', ?3)
         ON CONFLICT (id) DO NOTHING",
        params![skill_id, lang, title],
    )?;
    Ok(())
}

/// The answers a review of a conversation item accepts: the target one way, each translation the
/// other (`source` content, so a restore writes them again from the item).
pub(super) fn ensure_item_answers(
    conn: &rusqlite::Connection,
    item_id: &str,
    target: &str,
    en: &[String],
    now_ms: i64,
) -> Result<(), StoreError> {
    let put = |direction: &str, display: &str| -> Result<(), StoreError> {
        conn.execute(
            "INSERT INTO accepted_answers (item_id, direction, norm, display, source, created_at)
             VALUES (?1, ?2, ?3, ?4, 'content', ?5)
             ON CONFLICT (item_id, direction, norm) DO NOTHING",
            params![item_id, direction, nfc_lower(display), display, now_ms],
        )?;
        Ok(())
    };
    put("to_target", target)?;
    for answer in en {
        put("to_en", answer)?;
    }
    Ok(())
}

impl Store {
    /// Starts a conversation: its session (`conversation`), its row and the partner's opening as
    /// turn 0, in one transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn start_conversation(
        &mut self,
        id: &str,
        lang: Lang,
        scenario_id: &str,
        opening: &str,
        opening_en: &str,
        now_ms: i64,
        local_date: LocalDate,
    ) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO sessions (id, lang, kind, skill_id, started_at, local_date)
             VALUES (?1, ?2, 'conversation', NULL, ?3, ?4)",
            params![id, lang.as_str(), now_ms, local_date],
        )?;
        tx.execute(
            "INSERT INTO conversations (id, lang, scenario_id, started_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, lang.as_str(), scenario_id, now_ms],
        )?;
        tx.execute(
            "INSERT INTO conversation_turns (conversation_id, n, role, text, text_en, goals_done)
             VALUES (?1, 0, 'partner', ?2, ?3, '[]')",
            params![id, opening, opening_en],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A conversation by id.
    pub fn conversation(&self, id: &str) -> Result<Option<ConversationRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {CONVERSATION_COLUMNS} FROM conversations WHERE id = ?1"),
                [id],
                conversation_from_row,
            )
            .optional()?)
    }

    /// The conversation of this scenario that was started and not ended, the latest first.
    pub fn unfinished_conversation(
        &self,
        lang: Lang,
        scenario_id: &str,
    ) -> Result<Option<ConversationRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations
                     WHERE lang = ?1 AND scenario_id = ?2 AND ended_at IS NULL
                     ORDER BY started_at DESC, id DESC LIMIT 1"
                ),
                params![lang.as_str(), scenario_id],
                conversation_from_row,
            )
            .optional()?)
    }

    /// A conversation's turns in order.
    pub fn conversation_turns(&self, id: &str) -> Result<Vec<TurnRow>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT n, role, text, text_en, correction, input_mode, goals_done
             FROM conversation_turns WHERE conversation_id = ?1 ORDER BY n",
        )?;
        let turns = statement
            .query_map([id], turn_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(turns)
    }

    /// Writes a learner's turn and the partner's answer, counts the turn and merges the goals
    /// done, in one transaction. The goals only grow (a goal never becomes undone).
    pub fn add_turn_pair(&mut self, id: &str, pair: &TurnPair) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        let next: i64 = tx.query_row(
            "SELECT COALESCE(MAX(n), -1) + 1 FROM conversation_turns WHERE conversation_id = ?1",
            [id],
            |row| row.get(0),
        )?;
        let correction = pair.correction.as_ref().map(to_json);
        tx.execute(
            "INSERT INTO conversation_turns
               (conversation_id, n, role, text, text_en, correction, input_mode, goals_done)
             VALUES (?1, ?2, 'learner', ?3, NULL, ?4, ?5, NULL)",
            params![
                id,
                next,
                pair.learner_text,
                correction,
                if pair.spoken { "spoken" } else { "typed" }
            ],
        )?;
        tx.execute(
            "INSERT INTO conversation_turns
               (conversation_id, n, role, text, text_en, correction, input_mode, goals_done)
             VALUES (?1, ?2, 'partner', ?3, ?4, NULL, NULL, ?5)",
            params![
                id,
                next + 1,
                pair.reply,
                pair.reply_en,
                to_json(&pair.goals_done)
            ],
        )?;
        tx.execute(
            "UPDATE conversations SET turns = turns + 1, goals_done = ?2 WHERE id = ?1",
            params![id, to_json(&pair.goals_done)],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Marks the conversation ended at `now_ms`.
    pub fn mark_conversation_ended(&mut self, id: &str, now_ms: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE conversations SET ended_at = COALESCE(ended_at, ?2) WHERE id = ?1",
            params![id, now_ms],
        )?;
        Ok(())
    }

    /// Stores the summary of a conversation (a JSON object).
    pub fn set_conversation_summary(
        &mut self,
        id: &str,
        summary: &Value,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE conversations SET summary = ?2 WHERE id = ?1",
            params![id, to_json(summary)],
        )?;
        Ok(())
    }

    /// The normal forms of the targets of the course's items that are not retired, so an item
    /// equal to one the learner has is not added twice.
    pub fn item_targets(&self, lang: Lang) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT target FROM items WHERE lang = ?1 AND retired = 0")?;
        let targets = statement
            .query_map([lang.as_str()], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(targets)
    }

    /// The ids of the items added from conversations in a language, retired ones too.
    pub fn conversation_item_ids(&self, lang: Lang) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT id FROM items WHERE lang = ?1 AND source_kind = 'conversation'")?;
        let ids = statement
            .query_map([lang.as_str()], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    /// How many items were added from a source (a conversation id), counting retired ones, for
    /// numbering the next.
    pub fn items_from(&self, source_ref: &str) -> Result<u32, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM items WHERE source_kind = 'conversation' AND source_ref = ?1",
            [source_ref],
            |row| row.get(0),
        )?;
        Ok(count as u32)
    }

    /// The items added from a conversation, in the order they were added, with whether each is
    /// still active.
    pub fn conversation_items(&self, source_ref: &str) -> Result<Vec<(String, bool)>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, retired FROM items WHERE source_kind = 'conversation' AND source_ref = ?1
             ORDER BY rowid",
        )?;
        let rows = statement
            .query_map([source_ref], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? == 0))
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Adds the items to the language's personal conversation skill (made on first use), each with
    /// its two new cards and the answers a review accepts, in one transaction. Items whose id
    /// exists are left as they are. The ids of the items now present.
    pub fn add_conversation_items(
        &mut self,
        lang: Lang,
        items: &[NewItem],
        now_ms: i64,
    ) -> Result<Vec<String>, StoreError> {
        self.add_personal_items(lang, "conversation", items, now_ms)
    }

    /// [`Store::add_conversation_items`] for any source of the learner's own items: `source_kind`
    /// is `conversation`, `photo` or `media`, and the skill is `<lang>.personal.<source_kind>`.
    pub fn add_personal_items(
        &mut self,
        lang: Lang,
        source_kind: &str,
        items: &[NewItem],
        now_ms: i64,
    ) -> Result<Vec<String>, StoreError> {
        let skill = format!("{}.personal.{source_kind}", lang.as_str());
        let tx = self.conn.transaction()?;
        ensure_personal_skill(&tx, &skill, lang.as_str())?;
        let mut ids = Vec::new();
        for item in items {
            tx.execute(
                "INSERT INTO items (id, lang, skill_id, kind, target, en, lemmas, cefr, source_kind,
                   source_ref, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?11, ?9, ?10)
                 ON CONFLICT (id) DO NOTHING",
                params![
                    item.id,
                    lang.as_str(),
                    skill,
                    item.kind,
                    item.target,
                    to_json(&item.en),
                    to_json(&item.lemmas),
                    item.cefr,
                    item.source_ref,
                    now_ms,
                    source_kind
                ],
            )?;
            ensure_item_answers(&tx, &item.id, &item.target, &item.en, now_ms)?;
            super::db::introduce_in(&tx, &item.id)?;
            ids.push(item.id.clone());
        }
        tx.commit()?;
        Ok(ids)
    }

    /// Retires or restores an item of a conversation (the learner's ticks on the summary).
    pub fn set_item_retired(&mut self, item_id: &str, retired: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE items SET retired = ?2 WHERE id = ?1 AND source_kind = 'conversation'",
            params![item_id, i64::from(retired)],
        )?;
        Ok(())
    }

    /// The active items of conversations, as a review needs them.
    pub fn personal_items(&self, lang: Lang) -> Result<Vec<NewItem>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, kind, target, en, lemmas, cefr FROM items
             WHERE lang = ?1 AND source_kind = 'conversation' AND retired = 0 ORDER BY rowid",
        )?;
        let rows = statement
            .query_map([lang.as_str()], |row| {
                let en: String = row.get(3)?;
                let lemmas: String = row.get(4)?;
                Ok(NewItem {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    target: row.get(2)?,
                    en: serde_json::from_str(&en).map_err(json_error)?,
                    lemmas: serde_json::from_str(&lemmas).map_err(json_error)?,
                    cefr: row.get(5)?,
                    source_ref: String::new(),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Every conversation row and turn, in id order, for a backup.
    pub(super) fn conversations_for_dump(&self) -> Result<Vec<ConversationRow>, StoreError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {CONVERSATION_COLUMNS} FROM conversations ORDER BY id"
        ))?;
        let rows = statement
            .query_map([], conversation_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }
}
