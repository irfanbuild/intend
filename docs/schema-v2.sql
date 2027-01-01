-- Intend v2. Adds check-in answers. Apply only to a v1 database.
BEGIN IMMEDIATE;
CREATE TABLE check_ins (
    id TEXT NOT NULL PRIMARY KEY,
    local_day TEXT NOT NULL REFERENCES days(local_day) ON DELETE CASCADE,
    at_ms INTEGER NOT NULL,
    offset_minutes INTEGER NOT NULL CHECK (offset_minutes BETWEEN -840 AND 840),
    answer TEXT NOT NULL CHECK (answer IN ('held','drifted','later')),
    note TEXT CHECK (note IS NULL OR (
      length(trim(note)) > 0 AND instr(note, char(10)) = 0 AND instr(note, char(13)) = 0
    ))
) WITHOUT ROWID;
CREATE INDEX check_ins_by_day ON check_ins(local_day, at_ms, id);
PRAGMA user_version = 2;
COMMIT;
