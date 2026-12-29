-- Intend v1. Run on a new database only. Set the first three pragmas on each open.
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 350;
PRAGMA synchronous = EXTRA;
PRAGMA journal_mode = DELETE;

BEGIN IMMEDIATE;
CREATE TABLE days (
    local_day TEXT NOT NULL PRIMARY KEY
      CHECK (local_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    intention TEXT CHECK (intention IS NULL OR
      (length(trim(intention)) > 0 AND instr(intention, char(10)) = 0
       AND instr(intention, char(13)) = 0)),
    reflection TEXT CHECK (reflection IS NULL OR length(trim(reflection)) > 0),
    closed_ms INTEGER,
    updated_ms INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE thoughts (
    id TEXT NOT NULL PRIMARY KEY,
    local_day TEXT NOT NULL REFERENCES days(local_day) ON DELETE CASCADE,
    captured_ms INTEGER NOT NULL,
    offset_minutes INTEGER NOT NULL CHECK (offset_minutes BETWEEN -840 AND 840),
    body TEXT NOT NULL CHECK (length(trim(body)) > 0)
) WITHOUT ROWID;
CREATE INDEX thoughts_by_day ON thoughts(local_day, captured_ms, id);

-- One resumable draft per surface. A draft never creates a day on its own.
CREATE TABLE drafts (
    surface TEXT NOT NULL PRIMARY KEY CHECK (surface IN ('capture','intention','reflection')),
    local_day TEXT NOT NULL,
    id TEXT NOT NULL UNIQUE,
    started_ms INTEGER NOT NULL,
    offset_minutes INTEGER NOT NULL CHECK (offset_minutes BETWEEN -840 AND 840),
    body TEXT NOT NULL CHECK (length(body) > 0),
    updated_ms INTEGER NOT NULL
) WITHOUT ROWID;
PRAGMA user_version = 1;
COMMIT;
