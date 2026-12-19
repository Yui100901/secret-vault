//! SQLite sees only opaque envelopes, random identifiers and version metadata.
use crate::{crypto::Header, Error, Result};
use rusqlite::{params, Connection, ErrorCode, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub revision: u64,
    pub data: Vec<u8>,
}

/// Native-only enrollment data. Only availability and lockout state may be
/// projected to the UI. No serialization of the platform binding or key box.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceBinding {
    /// Empty only for an unreadable and therefore blocked local enrollment.
    /// Never pass such an alias to the platform.
    pub id: String,
    pub sealed: String,
    pub failures: u8,
}

impl DeviceBinding {
    pub fn blocked(&self) -> bool {
        self.failures >= 3
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct DeviceSlot {
    pub binding: DeviceBinding,
    pub daily_box: Vec<u8>,
}

pub(crate) enum DeviceFailure {
    Mismatch,
    Block,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub header: Header,
    pub device: Option<DeviceSlot>,
    pub layout: Row,
    pub entries: BTreeMap<[u8; 16], Row>,
}

pub(crate) struct Store {
    db: Connection,
}

impl From<rusqlite::Error> for Error {
    fn from(err: rusqlite::Error) -> Self {
        use rusqlite::Error as SqlError;
        // Never forward SQL, paths or bound values across the command boundary.
        match err {
            SqlError::InvalidColumnType(..)
            | SqlError::IntegralValueOutOfRange(..)
            | SqlError::FromSqlConversionFailure(..)
            | SqlError::QueryReturnedNoRows => Self::Corrupt,
            _ => match err.sqlite_error_code() {
                Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Conflict,
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::Corrupt,
                Some(ErrorCode::ConstraintViolation) => Self::Invalid,
                _ => Self::Storage,
            },
        }
    }
}

impl Store {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        // Treat the path as a filesystem path, never as a SQLite URI with options.
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF;
             PRAGMA foreign_keys=ON;
             PRAGMA temp_store=MEMORY;
             PRAGMA synchronous=EXTRA;
             PRAGMA secure_delete=ON;",
        )?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match version {
            0 => {
                let empty: bool =
                    tx.query_row("SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)", [], |r| {
                        r.get(0)
                    })?;
                if !empty {
                    return Err(Error::Corrupt);
                }
                tx.execute_batch(include_str!("../sql/001_init.sql"))?;
                tx.execute_batch(include_str!("../sql/002_layout.sql"))?;
            }
            2 | 3 => {
                let check: String = tx.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
                let valid: bool = tx.query_row(
                    "SELECT count(*)=3 FROM sqlite_schema WHERE type='table'
                     AND name IN ('vault_header','vault_layout','entries')",
                    [],
                    |r| r.get(0),
                )?;
                let has_device_table = tx
                    .prepare(
                        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='vault_device'",
                    )?
                    .exists([])?;
                if !valid
                    || (version == 3) != has_device_table
                    || check != "ok"
                    || tx.prepare("PRAGMA foreign_key_check")?.exists([])?
                {
                    return Err(Error::Corrupt);
                }
            }
            // A v1 database needs a real, encrypted layout from an unlocked session.
            _ => return Err(Error::Corrupt),
        }
        tx.commit()?;
        db.execute_batch("PRAGMA journal_mode=DELETE;")?;
        Ok(Self { db })
    }

    pub(crate) fn load(&self) -> Result<Option<Snapshot>> {
        // A deferred read transaction keeps all SELECTs on the same version.
        let tx = self.db.unchecked_transaction()?;
        let snapshot = read_snapshot(&tx)?;
        tx.commit()?;
        Ok(snapshot)
    }

    pub(crate) fn binding(&self) -> Result<Option<DeviceBinding>> {
        let tx = self.db.unchecked_transaction()?;
        let result = read_device(&tx)?.map(|device| device.binding);
        tx.commit()?;
        Ok(result)
    }

    /// Revoke other open sessions when the local policy or credentials change.
    pub(crate) fn credentials_current(
        &self,
        snapshot: &Snapshot,
        background_box: Option<&[u8]>,
    ) -> Result<bool> {
        let tx = self.db.unchecked_transaction()?;
        let valid = read_header(&tx)? == snapshot.header
            && read_device(&tx)? == snapshot.device
            && read_background(&tx)?.as_deref() == background_box;
        tx.commit()?;
        Ok(valid)
    }

    pub(crate) fn background_box(&self) -> Result<Option<Vec<u8>>> {
        read_background(&self.db)
    }

    pub(crate) fn set_background(
        &mut self,
        expected: &Snapshot,
        previous: Option<&[u8]>,
        sealed: &[u8],
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read_snapshot(&tx)?.as_ref() != Some(expected)
            || read_background(&tx)?.as_deref() != previous
        {
            return Err(Error::Conflict);
        }
        check()?;
        // Optional local data, independent of the device enrollment schema.
        // Replacing a vault deletes the old header and its preferences together.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS vault_background (
                vault_slot INTEGER PRIMARY KEY CHECK (vault_slot = 1)
                    REFERENCES vault_header(slot) ON DELETE CASCADE,
                settings_box BLOB NOT NULL
            ) STRICT;",
        )?;
        one(tx.execute(
            "INSERT INTO vault_background(vault_slot, settings_box) VALUES(1, ?1)
             ON CONFLICT(vault_slot) DO UPDATE SET settings_box=excluded.settings_box",
            [sealed],
        )?)?;
        if read_background(&tx)?.as_deref() != Some(sealed) {
            return Err(Error::Corrupt);
        }
        check()?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn device_failure(&mut self, id: &str, kind: DeviceFailure) -> Result<bool> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let device = read_device(&tx)?
            .filter(|d| d.binding.id == id)
            .ok_or(Error::Conflict)?;
        if device.binding.blocked() {
            return Ok(true);
        }
        let failures = match kind {
            DeviceFailure::Mismatch => device.binding.failures + 1,
            DeviceFailure::Block => 3,
        };
        one(tx.execute(
            "UPDATE vault_device SET failures=?1 WHERE vault_slot=1 AND binding_id=?2",
            params![failures, id],
        )?)?;
        tx.commit()?;
        Ok(failures >= 3)
    }

    /// Full replacement is never allowed through the normal row update path.
    /// Rollback journal protects the old vault until the final commit.
    pub(crate) fn replace(
        &mut self,
        expected: Option<&Snapshot>,
        new: &Snapshot,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read_snapshot(&tx)?.as_ref() != expected {
            return Err(Error::Conflict);
        }
        check()?;
        tx.execute_batch(
            "DELETE FROM entries; DELETE FROM vault_layout; DELETE FROM vault_header;",
        )?;
        initialize(&tx, new)?;
        if read_snapshot(&tx)?.as_ref() != Some(new) {
            return Err(Error::Corrupt);
        }
        check()?;
        tx.commit()?;
        Ok(())
    }

    #[cfg(test)]
    fn commit(&mut self, old: Option<&Snapshot>, new: &Snapshot) -> Result<()> {
        self.commit_checked(old, new, || Ok(()))
    }

    pub(crate) fn commit_checked(
        &mut self,
        old: Option<&Snapshot>,
        new: &Snapshot,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Also detects concurrent header rotation, deleted rows and layout-only edits.
        if read_snapshot(&tx)?.as_ref() != old {
            return Err(Error::Conflict);
        }
        check()?;
        match old {
            None => initialize(&tx, new)?,
            Some(previous) => update(&tx, previous, new)?,
        }
        // A lock can arrive while waiting for the writer or writing multiple rows.
        // Let the transaction roll back if authorization lapsed in either interval.
        check()?;
        tx.commit()?;
        Ok(())
    }
}

fn read_header(db: &Connection) -> Result<Header> {
    let header = db.query_row(
        "SELECT vault_id, salt, daily_box, reveal_box FROM vault_header
         WHERE slot=1 AND format_version=1 AND kdf_profile=1",
        [],
        |r| {
            Ok(Header {
                vault_id: r.get(0)?,
                salt: r.get(1)?,
                daily_box: r.get(2)?,
                reveal_box: r.get(3)?,
            })
        },
    )?;
    Ok(header)
}

fn read_background(db: &Connection) -> Result<Option<Vec<u8>>> {
    if !db
        .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='vault_background'")?
        .exists([])?
    {
        return Ok(None);
    }
    // Distinguish an unreadable envelope from never having saved preferences.
    // Reject oversized blobs before copying them into the process.
    Ok(db.query_row(
        "SELECT CASE WHEN length(settings_box) BETWEEN 41 AND 128 THEN settings_box ELSE X'' END
         FROM vault_background WHERE vault_slot=1",
        [],
        |r| r.get(0),
    ).optional()?)
}

fn read_device(db: &Connection) -> Result<Option<DeviceSlot>> {
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    match version {
        2 => return Ok(None),
        3 => (),
        _ => return Err(Error::Corrupt),
    }
    Ok(db
        .query_row(
            // v0.14.2 sometimes added master_reset to v3. Validate it if
            // present, but never use it to authorize or count a prompt.
            "SELECT * FROM vault_device WHERE vault_slot=1",
            [],
            |r| {
                // Validate borrowed fields before allocating or forwarding any alias.
                // Invalid enrollment can still be removed using the master password.
                let id = r.get_ref("binding_id")?.as_str().unwrap_or_default();
                let sealed = r.get_ref("sealed")?.as_str().unwrap_or_default();
                let daily_box = r.get_ref("daily_box")?.as_blob().unwrap_or_default();
                let failures = r.get_ref("failures")?.as_i64().unwrap_or(-1);
                let master_reset = match r.get_ref("master_reset") {
                    Ok(value) => value.as_i64().unwrap_or(-1),
                    Err(rusqlite::Error::InvalidColumnName(_)) => 0,
                    Err(err) => return Err(err),
                };
                if id.len() != 32
                    || crate::records::key(id).is_err()
                    || !(1..=4096).contains(&sealed.len())
                    || !(0..=3).contains(&failures)
                    || !(0..=1).contains(&master_reset)
                    || daily_box.len() != 168
                {
                    return Ok(DeviceSlot {
                        binding: DeviceBinding {
                            id: String::new(),
                            sealed: String::new(),
                            failures: 3,
                        },
                        daily_box: Vec::new(),
                    });
                }
                Ok(DeviceSlot {
                    binding: DeviceBinding {
                        id: id.into(),
                        sealed: sealed.into(),
                        failures: failures as u8,
                    },
                    daily_box: daily_box.to_vec(),
                })
            },
        )
        .optional()?)
}

fn read_snapshot(db: &Connection) -> Result<Option<Snapshot>> {
    let counts: (u64, u64, bool) = db.query_row(
        "SELECT (SELECT count(*) FROM vault_header), (SELECT count(*) FROM vault_layout),
                EXISTS (SELECT 1 FROM entries)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    match counts {
        (0, 0, false) => return Ok(None),
        (1, 1, _) => {}
        _ => return Err(Error::Corrupt),
    }
    let header = read_header(db)?;
    let device = read_device(db)?;
    let encrypted = |r: &rusqlite::Row<'_>| -> rusqlite::Result<Row> {
        Ok(Row {
            revision: r.get(0)?,
            data: r.get(1)?,
        })
    };
    let layout = db.query_row(
        "SELECT revision, layout_box FROM vault_layout WHERE vault_slot=1",
        [],
        encrypted,
    )?;
    let mut stmt = db.prepare("SELECT revision, record_box, id FROM entries")?;
    let entries = stmt
        .query_map([], |r| Ok((r.get(2)?, encrypted(r)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    Ok(Some(Snapshot {
        header,
        device,
        layout,
        entries,
    }))
}

fn one(rows: usize) -> Result<()> {
    if rows != 1 {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn initialize(db: &Connection, new: &Snapshot) -> Result<()> {
    let h = &new.header;
    one(db.execute(
        "INSERT INTO vault_header(slot, vault_id, format_version, kdf_profile, salt, daily_box, reveal_box)
         VALUES(1,?1,1,1,?2,?3,?4)",
        params![h.vault_id, h.salt, h.daily_box, h.reveal_box],
    )?)?;
    one(db.execute(
        "INSERT INTO vault_layout(vault_slot, revision, layout_box) VALUES(1,?1,?2)",
        params![new.layout.revision, new.layout.data],
    )?)?;
    for (id, row) in &new.entries {
        insert_entry(db, id, row)?;
    }
    Ok(())
}

fn insert_entry(db: &Connection, id: &[u8; 16], row: &Row) -> Result<()> {
    one(db.execute(
        "INSERT INTO entries(id, revision, record_box) VALUES(?1,?2,?3)",
        params![id, row.revision, row.data],
    )?)
}

fn update_device(
    db: &Connection,
    old: Option<&DeviceSlot>,
    new: Option<&DeviceSlot>,
) -> Result<()> {
    match (old, new) {
        (None, Some(d)) => {
            if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 2 {
                db.execute_batch(include_str!("../sql/003_device.sql"))?;
            }
            one(db.execute(
                "INSERT INTO vault_device(vault_slot, binding_id, sealed, daily_box, failures)
                 VALUES (1, ?1, ?2, ?3, 0)",
                params![d.binding.id, d.binding.sealed, d.daily_box],
            )?)
        }
        (Some(_), None) => one(db.execute("DELETE FROM vault_device WHERE vault_slot=1", [])?),
        // A successful unlock can clear consecutive failures for this binding only.
        (Some(a), Some(b))
            if a.binding.id == b.binding.id
                && a.binding.sealed == b.binding.sealed
                && a.daily_box == b.daily_box
                && b.binding.failures == 0 =>
        {
            one(db.execute("UPDATE vault_device SET failures=0 WHERE vault_slot=1", [])?)
        }
        _ => Err(Error::Invalid),
    }
}

fn update(db: &Connection, old: &Snapshot, new: &Snapshot) -> Result<()> {
    if old.device != new.device {
        if old.layout != new.layout || old.entries != new.entries {
            return Err(Error::Invalid);
        }
        update_device(db, old.device.as_ref(), new.device.as_ref())?;
        if read_device(db)? != new.device {
            return Err(Error::Corrupt);
        }
    }
    if old.header != new.header {
        let h = &new.header;
        if h.vault_id != old.header.vault_id
            || old.layout != new.layout
            || old.entries != new.entries
        {
            return Err(Error::Invalid);
        }
        return one(db.execute(
            "UPDATE vault_header SET salt=?1, daily_box=?2, reveal_box=?3
             WHERE slot=1 AND vault_id=?4",
            params![h.salt, h.daily_box, h.reveal_box, h.vault_id],
        )?);
    }

    // Entry membership and layout are one atomic change. The core validates
    // actual membership before sealing the layout, which is opaque here.
    if old.layout != new.layout {
        one(db.execute(
            "UPDATE vault_layout SET revision=?1, layout_box=?2
             WHERE vault_slot=1 AND revision=?3",
            params![new.layout.revision, new.layout.data, old.layout.revision],
        )?)?;
    } else if old.entries.keys().ne(new.entries.keys()) {
        return Err(Error::Invalid);
    }

    // Removing one provider also detaches its dependents in this transaction.
    // Ordinary edits still touch only one entry. Imports only insert new rows.
    let removed = old
        .entries
        .keys()
        .filter(|id| !new.entries.contains_key(*id))
        .count();
    if removed > 1 {
        return Err(Error::Invalid);
    }
    let mut edited = false;
    for (id, previous) in &old.entries {
        let next = new.entries.get(id);
        if next == Some(previous) {
            continue;
        }
        if edited && removed == 0 {
            return Err(Error::Invalid);
        }
        edited = true;
        match next {
            Some(row) => one(db.execute(
                "UPDATE entries SET revision=?1, record_box=?2 WHERE id=?3 AND revision=?4",
                params![row.revision, row.data, id, previous.revision],
            )?)?,
            None => one(db.execute(
                "DELETE FROM entries WHERE id=?1 AND revision=?2",
                params![id, previous.revision],
            )?)?,
        }
    }
    for (id, row) in &new.entries {
        if !old.entries.contains_key(id) {
            if edited || row.revision != 1 {
                return Err(Error::Invalid);
            }
            insert_entry(db, id, row)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_runtime_meets_the_bundled_version_floor() {
        // Check the linked runtime as well as the two workspace lockfiles.
        assert!(rusqlite::version_number() >= 3_054_000);
    }

    // Deliberately fake envelopes: these tests check storage semantics only.
    fn row(revision: u64, fill: u8) -> Row {
        Row {
            revision,
            data: vec![fill; 48],
        }
    }

    fn empty() -> Snapshot {
        Snapshot {
            device: None,
            header: Header {
                vault_id: [1; 16],
                salt: [2; 16],
                daily_box: vec![3; 168],
                reveal_box: vec![4; 72],
            },
            layout: row(1, 5),
            entries: BTreeMap::new(),
        }
    }

    #[test]
    fn two_connections_detect_creation_and_header_conflicts() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let mut a = Store::open(&path)?;
        let mut b = Store::open(&path)?;
        assert!(a.load()?.is_none() && b.load()?.is_none());
        let before = empty();
        a.commit(None, &before)?;
        assert_eq!(b.commit(None, &before), Err(Error::Conflict));
        assert!(b.load()?.as_ref() == Some(&before));
        let mut after = before.clone();
        after.header.salt = [6; 16];
        after.header.daily_box = vec![7; 168];
        after.header.reveal_box = vec![8; 72];
        a.commit(Some(&before), &after)?;
        let mut stale = before.clone();
        stale.layout = row(2, 9);
        assert_eq!(b.commit(Some(&before), &stale), Err(Error::Conflict));
        drop((a, b));
        assert!(Store::open(&path)?.load()?.as_ref() == Some(&after));
        Ok(())
    }

    #[test]
    fn batch_rollback_and_independent_revisions() -> Result<()> {
        let mut store = Store::open(Path::new(":memory:"))?;
        let base = empty();
        store.commit(None, &base)?;
        let mut batch = base.clone();
        batch.entries.insert([1; 16], row(1, 6));
        assert_eq!(store.commit(Some(&base), &batch), Err(Error::Invalid));
        batch.layout = row(2, 7);
        let mut too_short = row(1, 8);
        too_short.data.truncate(40);
        batch.entries.insert([2; 16], too_short);
        // Layout and the first entry have already been written in this transaction.
        assert_eq!(store.commit(Some(&base), &batch), Err(Error::Invalid));
        assert!(store.load()?.as_ref() == Some(&base));
        batch.entries.insert([2; 16], row(1, 8));
        store.commit(Some(&base), &batch)?;

        let mut edited = batch.clone();
        edited.entries.insert([1; 16], row(2, 6)); // reused nonce
        assert_eq!(store.commit(Some(&batch), &edited), Err(Error::Invalid));
        edited.entries.insert([1; 16], row(3, 9)); // skipped revision
        assert_eq!(store.commit(Some(&batch), &edited), Err(Error::Invalid));
        edited.entries.insert([1; 16], row(2, 9));
        store.commit(Some(&batch), &edited)?;
        let mut multiple = edited.clone();
        multiple.entries.insert([1; 16], row(3, 11));
        multiple.entries.insert([2; 16], row(2, 12));
        assert_eq!(store.commit(Some(&edited), &multiple), Err(Error::Invalid));
        multiple.entries.clear();
        multiple.layout = row(3, 13);
        assert_eq!(store.commit(Some(&edited), &multiple), Err(Error::Invalid));
        assert!(store.load()?.as_ref() == Some(&edited));
        let mut deleted = edited.clone();
        deleted.entries.remove(&[2; 16]);
        deleted.layout = row(3, 10);
        assert_eq!(store.commit(Some(&batch), &deleted), Err(Error::Conflict));
        store.commit(Some(&edited), &deleted)?;
        assert!(store.load()?.as_ref() == Some(&deleted));
        Ok(())
    }

    #[test]
    fn sqlite_full_rolls_back_import_and_replacement() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("limited.sqlite");
        let mut old = empty();
        old.entries.insert([1; 16], row(1, 6));
        let mut batch = old.clone();
        batch.layout = row(2, 7);
        batch.entries.insert([2; 16], row(1, 8));
        batch.entries.insert(
            [3; 16],
            Row {
                revision: 1,
                data: vec![9; 256 * 1024],
            },
        );
        let mut store = Store::open(&path)?;
        store.commit(None, &old)?;
        // Force real SQLITE_FULL without affecting other tests or filling a disk.
        store.db.execute_batch("PRAGMA max_page_count=12;")?;
        assert_eq!(store.commit(Some(&old), &batch), Err(Error::Storage));
        assert!(store.load()?.as_ref() == Some(&old));
        assert_eq!(
            store.replace(Some(&old), &batch, || Ok(())),
            Err(Error::Storage)
        );
        drop(store);
        let mut reopened = Store::open(&path)?;
        assert!(reopened.load()?.as_ref() == Some(&old));
        reopened.commit(Some(&old), &batch)?;
        assert!(reopened.load()?.as_ref() == Some(&batch));
        Ok(())
    }

    #[test]
    fn malformed_initial_write_and_partial_database_cannot_look_initialized() -> Result<()> {
        let mut store = Store::open(Path::new(":memory:"))?;
        let mut bad = empty();
        bad.layout.data.clear();
        assert_eq!(store.commit(None, &bad), Err(Error::Invalid));
        assert!(store.load()?.is_none());
        store.commit(None, &empty())?;
        store.db.execute("DELETE FROM vault_layout", [])?;
        assert!(matches!(store.load(), Err(Error::Corrupt)));
        Ok(())
    }
}
