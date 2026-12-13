-- The caller holds one IMMEDIATE transaction and only binds encrypted envelopes.
CREATE TABLE vault_header (
    slot           INTEGER PRIMARY KEY CHECK (slot = 1),
    vault_id       BLOB NOT NULL UNIQUE CHECK (length(vault_id) = 16),
    format_version INTEGER NOT NULL CHECK (format_version = 1),
    kdf_profile    INTEGER NOT NULL CHECK (kdf_profile = 1),
    salt           BLOB NOT NULL CHECK (length(salt) = 16),
    daily_box      BLOB NOT NULL CHECK (length(daily_box) = 168),
    reveal_box     BLOB NOT NULL CHECK (length(reveal_box) = 72),
    CHECK (substr(daily_box, 1, 24) <> substr(reveal_box, 1, 24))
) STRICT;

CREATE TABLE entries (
    id         BLOB PRIMARY KEY NOT NULL CHECK (length(id) = 16),
    vault_slot INTEGER NOT NULL DEFAULT 1 CHECK (vault_slot = 1)
                   REFERENCES vault_header(slot) ON DELETE RESTRICT,
    revision   INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    record_box BLOB NOT NULL CHECK (length(record_box) BETWEEN 41 AND 1048576)
) STRICT, WITHOUT ROWID;

CREATE TRIGGER entry_update_guard
BEFORE UPDATE ON entries
FOR EACH ROW WHEN NEW.id IS NOT OLD.id
              OR NEW.vault_slot <> OLD.vault_slot
              OR NEW.revision <> OLD.revision + 1
              OR substr(NEW.record_box, 1, 24) = substr(OLD.record_box, 1, 24)
BEGIN
    SELECT RAISE(ABORT, 'invalid_entry_update');
END;

PRAGMA user_version = 1;
