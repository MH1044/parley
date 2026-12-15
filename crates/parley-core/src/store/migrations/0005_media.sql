-- Migration 5 (module 12): imported audio and video files and their transcripts. The statements are
-- docs/ARCHITECTURE.md §4 verbatim, with one column more on `media`: whether the sentence times
-- were interpolated by characters (labelled "approximate timing"). `path` is local only: never
-- logged and never in a backup.
CREATE TABLE media (id TEXT PRIMARY KEY, lang TEXT NOT NULL, title TEXT NOT NULL, file_sha256 TEXT NOT NULL,
  path TEXT,
  duration_ms INTEGER NOT NULL, chunks_total INTEGER NOT NULL, chunks_done INTEGER NOT NULL DEFAULT 0,
  provider TEXT, approximate INTEGER NOT NULL DEFAULT 0, imported_at INTEGER NOT NULL);
CREATE TABLE media_sentences (media_id TEXT NOT NULL REFERENCES media(id), n INTEGER NOT NULL,
  start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL, text TEXT NOT NULL, translation TEXT, item_id TEXT,
  PRIMARY KEY (media_id, n));
