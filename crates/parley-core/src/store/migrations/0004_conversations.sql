-- Migration 4 (module 11): role-play conversations and their turns. The statements are
-- docs/ARCHITECTURE.md §4 verbatim, with one column more on the turns: the goals done as of a
-- partner turn, which the next request repeats in its history (docs/PUBLIK-INTEGRATION.md §6.9).
CREATE TABLE conversations (id TEXT PRIMARY KEY, lang TEXT NOT NULL, scenario_id TEXT NOT NULL,
  started_at INTEGER NOT NULL, ended_at INTEGER, turns INTEGER NOT NULL DEFAULT 0,
  goals_done TEXT NOT NULL DEFAULT '[]', cost_micros INTEGER NOT NULL DEFAULT 0, summary TEXT);
CREATE TABLE conversation_turns (conversation_id TEXT NOT NULL REFERENCES conversations(id),
  n INTEGER NOT NULL, role TEXT NOT NULL CHECK (role IN ('learner','partner')), text TEXT NOT NULL,
  text_en TEXT, correction TEXT, input_mode TEXT CHECK (input_mode IN ('typed','spoken')),
  goals_done TEXT,
  PRIMARY KEY (conversation_id, n));
