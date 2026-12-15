//! Imported media in the store (docs/modules/12-photo-vocabulary-and-your-media.md): a file's row,
//! its sentences with their times, translations and saved items, and how many of its chunks are
//! transcribed. The file itself is never stored or copied; `path` is where it was found, kept for
//! **Play from here** and never written to a backup.

use rusqlite::{OptionalExtension, Row, params};

use super::{Store, StoreError};
use crate::content::Lang;

/// A media file as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaRow {
    pub id: String,
    pub lang: Lang,
    pub title: String,
    pub file_sha256: String,
    /// Where the file was imported from; local only.
    pub path: Option<String>,
    pub duration_ms: i64,
    pub chunks_total: u32,
    pub chunks_done: u32,
    /// The provider that transcribed the last chunk: `publik`, `own_key` or `local`.
    pub provider: Option<String>,
    /// Sentence times were interpolated by characters (`approximate timing`).
    pub approximate: bool,
    pub imported_at: i64,
}

/// One sentence of a transcript as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceRow {
    pub n: u32,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub translation: Option<String>,
    pub item_id: Option<String>,
}

/// A sentence to add: its times and text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSentence {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

const MEDIA_COLUMNS: &str = "id, lang, title, file_sha256, path, duration_ms, chunks_total, \
     chunks_done, provider, approximate, imported_at";

fn media_from_row(row: &Row<'_>) -> rusqlite::Result<MediaRow> {
    let lang: String = row.get(1)?;
    Ok(MediaRow {
        id: row.get(0)?,
        lang: lang.parse().map_err(|_| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                format!("unknown language {lang}").into(),
            )
        })?,
        title: row.get(2)?,
        file_sha256: row.get(3)?,
        path: row.get(4)?,
        duration_ms: row.get(5)?,
        chunks_total: row.get(6)?,
        chunks_done: row.get(7)?,
        provider: row.get(8)?,
        approximate: row.get::<_, i64>(9)? != 0,
        imported_at: row.get(10)?,
    })
}

fn sentence_from_row(row: &Row<'_>) -> rusqlite::Result<SentenceRow> {
    Ok(SentenceRow {
        n: row.get(0)?,
        start_ms: row.get(1)?,
        end_ms: row.get(2)?,
        text: row.get(3)?,
        translation: row.get(4)?,
        item_id: row.get(5)?,
    })
}

impl Store {
    /// Adds a media file's row (no sentences yet).
    pub fn media_insert(&mut self, row: &MediaRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO media (id, lang, title, file_sha256, path, duration_ms, chunks_total,
               chunks_done, provider, approximate, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                row.id,
                row.lang.as_str(),
                row.title,
                row.file_sha256,
                row.path,
                row.duration_ms,
                row.chunks_total,
                row.chunks_done,
                row.provider,
                i64::from(row.approximate),
                row.imported_at
            ],
        )?;
        Ok(())
    }

    pub fn media(&self, id: &str) -> Result<Option<MediaRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {MEDIA_COLUMNS} FROM media WHERE id = ?1"),
                [id],
                media_from_row,
            )
            .optional()?)
    }

    /// The file of this language with this content, if it was imported before.
    pub fn media_by_sha(&self, lang: Lang, sha256: &str) -> Result<Option<MediaRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {MEDIA_COLUMNS} FROM media WHERE lang = ?1 AND file_sha256 = ?2"),
                params![lang.as_str(), sha256],
                media_from_row,
            )
            .optional()?)
    }

    /// The files of a language, newest first.
    pub fn media_list(&self, lang: Lang) -> Result<Vec<MediaRow>, StoreError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {MEDIA_COLUMNS} FROM media WHERE lang = ?1 ORDER BY imported_at DESC, id"
        ))?;
        let rows = statement
            .query_map([lang.as_str()], media_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Where the file was found now (a file imported again), or none.
    pub fn media_set_path(&mut self, id: &str, path: Option<&str>) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE media SET path = ?2 WHERE id = ?1",
            params![id, path],
        )?;
        Ok(())
    }

    /// Adds the sentences of the next chunk (`chunk` is its 0-based index and must equal the
    /// number done) and counts the chunk done, in one transaction, so a chunk is never half
    /// written. A chunk that is already counted is left as it is.
    pub fn media_add_chunk(
        &mut self,
        id: &str,
        chunk: u32,
        provider: &str,
        approximate: bool,
        sentences: &[NewSentence],
    ) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        let done: u32 =
            tx.query_row("SELECT chunks_done FROM media WHERE id = ?1", [id], |row| {
                row.get(0)
            })?;
        if done != chunk {
            return Ok(());
        }
        let first: i64 = tx.query_row(
            "SELECT COUNT(*) FROM media_sentences WHERE media_id = ?1",
            [id],
            |row| row.get(0),
        )?;
        for (offset, sentence) in sentences.iter().enumerate() {
            tx.execute(
                "INSERT INTO media_sentences (media_id, n, start_ms, end_ms, text)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    id,
                    first + offset as i64,
                    sentence.start_ms,
                    sentence.end_ms,
                    sentence.text
                ],
            )?;
        }
        tx.execute(
            "UPDATE media SET chunks_done = chunks_done + 1, provider = ?2,
               approximate = MAX(approximate, ?3) WHERE id = ?1",
            params![id, provider, i64::from(approximate)],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn media_sentences(&self, id: &str) -> Result<Vec<SentenceRow>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT n, start_ms, end_ms, text, translation, item_id FROM media_sentences
             WHERE media_id = ?1 ORDER BY n",
        )?;
        let rows = statement
            .query_map([id], sentence_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn media_sentence(&self, id: &str, n: u32) -> Result<Option<SentenceRow>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT n, start_ms, end_ms, text, translation, item_id FROM media_sentences
                 WHERE media_id = ?1 AND n = ?2",
                params![id, n],
                sentence_from_row,
            )
            .optional()?)
    }

    pub fn media_set_translation(
        &mut self,
        id: &str,
        n: u32,
        translation: &str,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE media_sentences SET translation = ?3 WHERE media_id = ?1 AND n = ?2",
            params![id, n, translation],
        )?;
        Ok(())
    }

    pub fn media_set_sentence_item(
        &mut self,
        id: &str,
        n: u32,
        item_id: &str,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE media_sentences SET item_id = ?3 WHERE media_id = ?1 AND n = ?2",
            params![id, n, item_id],
        )?;
        Ok(())
    }

    /// The ids of the learner's items of one source (`photo` or `media`) in a language, retired
    /// ones too.
    pub fn personal_item_ids(
        &self,
        lang: Lang,
        source_kind: &str,
    ) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT id FROM items WHERE lang = ?1 AND source_kind = ?2")?;
        let ids = statement
            .query_map(params![lang.as_str(), source_kind], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    /// Every media row, in id order, for a backup.
    pub(super) fn media_for_dump(&self) -> Result<Vec<MediaRow>, StoreError> {
        let mut statement = self
            .conn
            .prepare(&format!("SELECT {MEDIA_COLUMNS} FROM media ORDER BY id"))?;
        let rows = statement
            .query_map([], media_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }
}
