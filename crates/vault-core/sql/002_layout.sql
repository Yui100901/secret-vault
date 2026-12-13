-- Only the schema changes to version 2. The cryptographic format stays at 1.
CREATE TABLE vault_layout (
    vault_slot INTEGER PRIMARY KEY NOT NULL DEFAULT 1 CHECK (vault_slot = 1)
                   REFERENCES vault_header(slot) ON DELETE RESTRICT,
    revision   INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    layout_box BLOB NOT NULL CHECK (length(layout_box) BETWEEN 41 AND 1048576)
) STRICT, WITHOUT ROWID;

CREATE TRIGGER layout_update_guard
BEFORE UPDATE ON vault_layout
FOR EACH ROW WHEN NEW.vault_slot <> OLD.vault_slot
              OR NEW.revision <> OLD.revision + 1
              OR substr(NEW.layout_box, 1, 24) = substr(OLD.layout_box, 1, 24)
BEGIN
    SELECT RAISE(ABORT, 'invalid_layout_update');
END;

PRAGMA user_version = 2;
