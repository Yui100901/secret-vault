-- Opt-in local enrollment only. Older clients must not silently ignore
-- this binding when restoring a snapshot or changing the master password.
CREATE TABLE vault_device (
    vault_slot INTEGER PRIMARY KEY CHECK (vault_slot = 1)
        REFERENCES vault_header(slot) ON DELETE CASCADE,
    -- Validate these local fields when reading. Malformed enrollment must
    -- disable device unlock without preventing master password recovery.
    binding_id TEXT NOT NULL,
    sealed TEXT NOT NULL,
    daily_box BLOB NOT NULL,
    failures INTEGER NOT NULL
) STRICT;

PRAGMA user_version = 3;
