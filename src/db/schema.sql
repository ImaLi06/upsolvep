-- Database schema (see docs/schema.puml).
--
-- - Tables are STRICT: SQLite rejects values of the wrong type.
-- - Booleans and enums are INTEGER with a CHECK constraint.
-- - ON DELETE rules:
--     problem deleted      -> its problem_topic rows are deleted
--     contest deleted      -> problem.contest_id becomes NULL
--     saved_filter deleted -> its category/topic rows are deleted
--     note deleted         -> its topic/problem links are deleted
--     problem/topic deleted -> their note links are deleted (not the notes)
--     platform/category    -> cannot be deleted while referenced
-- - Changing an existing table later needs a migration (PRAGMA user_version);
--   CREATE TABLE IF NOT EXISTS does not alter tables that already exist.

-- Seeded, read-only from the app

CREATE TABLE IF NOT EXISTS platform (
  id    INTEGER PRIMARY KEY,
  name  TEXT    NOT NULL UNIQUE CHECK (name <> ''),
  color INTEGER CHECK (color BETWEEN 0 AND 0xFFFFFF)
) STRICT;

CREATE TABLE IF NOT EXISTS category (
  id   INTEGER PRIMARY KEY,
  name TEXT    NOT NULL UNIQUE CHECK (name <> ''),
  icon TEXT    CHECK (icon <> '')
) STRICT;

CREATE TABLE IF NOT EXISTS topic (
  id          INTEGER PRIMARY KEY,
  name        TEXT    NOT NULL UNIQUE CHECK (name <> ''),
  category_id INTEGER NOT NULL REFERENCES category (id) ON DELETE RESTRICT
) STRICT;

-- Created by the user

CREATE TABLE IF NOT EXISTS contest (
  id   INTEGER PRIMARY KEY,
  name TEXT    NOT NULL CHECK (name <> ''),
  year INTEGER NOT NULL CHECK (year > 0),
  url  TEXT,
  UNIQUE (name, year)
) STRICT;

CREATE TABLE IF NOT EXISTS problem (
  id          INTEGER PRIMARY KEY,
  name        TEXT    NOT NULL CHECK (name <> ''),
  url         TEXT    NOT NULL,
  platform_id INTEGER NOT NULL REFERENCES platform (id) ON DELETE RESTRICT,
  contest_id  INTEGER REFERENCES contest (id) ON DELETE SET NULL,
  solved      INTEGER NOT NULL DEFAULT 0 CHECK (solved IN (0, 1))
) STRICT;

CREATE TABLE IF NOT EXISTS problem_topic (
  problem_id INTEGER NOT NULL REFERENCES problem (id) ON DELETE CASCADE,
  topic_id   INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
  PRIMARY KEY (problem_id, topic_id)
) STRICT;

-- Filters: one default (seeded) + user-saved ones

CREATE TABLE IF NOT EXISTS saved_filter (
  id         INTEGER PRIMARY KEY,
  name       TEXT    NOT NULL UNIQUE CHECK (name <> ''),
  is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
  status     INTEGER NOT NULL DEFAULT 0 CHECK (status IN (0, 1, 2))
) STRICT;

CREATE TABLE IF NOT EXISTS saved_filter_category (
  filter_id   INTEGER NOT NULL REFERENCES saved_filter (id) ON DELETE CASCADE,
  category_id INTEGER NOT NULL REFERENCES category (id) ON DELETE CASCADE,
  PRIMARY KEY (filter_id, category_id)
) STRICT;

CREATE TABLE IF NOT EXISTS saved_filter_topic (
  filter_id INTEGER NOT NULL REFERENCES saved_filter (id) ON DELETE CASCADE,
  topic_id  INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
  PRIMARY KEY (filter_id, topic_id)
) STRICT;

-- Notes: independent of problems and topics. Links are optional, and deleting
-- a problem or a topic only deletes its links, never the note.

CREATE TABLE IF NOT EXISTS note (
  id         INTEGER PRIMARY KEY,
  title      TEXT    NOT NULL CHECK (title <> ''),
  body       TEXT    NOT NULL DEFAULT '',   -- Markdown, with LaTeX formulas
  created_at INTEGER NOT NULL,              -- Unix time, in seconds
  updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS note_topic (
  note_id  INTEGER NOT NULL REFERENCES note (id) ON DELETE CASCADE,
  topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
  PRIMARY KEY (note_id, topic_id)
) STRICT;

CREATE TABLE IF NOT EXISTS note_problem (
  note_id    INTEGER NOT NULL REFERENCES note (id) ON DELETE CASCADE,
  problem_id INTEGER NOT NULL REFERENCES problem (id) ON DELETE CASCADE,
  PRIMARY KEY (note_id, problem_id)
) STRICT;

-- At most one default filter
CREATE UNIQUE INDEX IF NOT EXISTS saved_filter_one_default
  ON saved_filter (is_default) WHERE is_default = 1;

-- Foreign key lookups (the composite PKs already cover their first column)
CREATE INDEX IF NOT EXISTS topic_category ON topic (category_id);
CREATE INDEX IF NOT EXISTS problem_platform ON problem (platform_id);
CREATE INDEX IF NOT EXISTS problem_contest ON problem (contest_id);
CREATE INDEX IF NOT EXISTS problem_topic_topic ON problem_topic (topic_id);
CREATE INDEX IF NOT EXISTS saved_filter_category_category
  ON saved_filter_category (category_id);
CREATE INDEX IF NOT EXISTS saved_filter_topic_topic
  ON saved_filter_topic (topic_id);
CREATE INDEX IF NOT EXISTS note_topic_topic ON note_topic (topic_id);
CREATE INDEX IF NOT EXISTS note_problem_problem ON note_problem (problem_id);
