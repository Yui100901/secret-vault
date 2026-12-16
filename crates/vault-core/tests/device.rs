//! The synthetic device adapter releases a random secret only after the test
//! supplies a matching fixture. No real device credentials or user files.
use rusqlite::Connection;
use std::{cell::Cell, fs, path::Path};
use tempfile::tempdir;
use vault_core::{Draft, Error, Result, Vault};
use zeroize::Zeroizing;

const MASTER: &str = "test-only/master credential";
const WRONG: &str = "incorrect credential";
const SEALED: &str = "synthetic-native-sealed-blob";
const KEY: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const PASSWORD: &str = "synthetic/testing password";

fn enroll(v: &mut Vault) -> Result<(String, Zeroizing<String>)> {
    let version = v.list()?.version;
    let (id, secret) = Vault::device_material()?;
    assert_eq!(id.len(), 32);
    assert_eq!(secret.len(), 64);
    v.enable_device(&version, MASTER, &id, SEALED, &secret, || Ok(()))?;
    assert_eq!(v.status(), "locked");
    Ok((id, secret))
}

fn schema(path: &Path) -> Result<i64> {
    Ok(Connection::open(path)?.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

fn excludes(bytes: &[u8], secrets: &[&str]) {
    for secret in secrets {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
}

#[test]
fn device_unlock_can_use_totp_but_not_replace_master_authentication() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("existing.db");
    let mut v = Vault::open(&path)?;
    assert!(v.device_binding()?.is_none());
    assert!(v.unlock_device("unbound", "unbound").is_err());
    assert!(v.create("").is_err());
    v.create(MASTER)?;
    let mut draft = Draft::default();
    draft.name = "Example test".into();
    draft.password = PASSWORD.into();
    draft.totp = KEY.into();
    let entry = v.save(draft, None, None)?.layout.all_ids[0].clone();
    drop(v);
    assert_eq!(schema(&path)?, 2);
    let mut v = Vault::open(&path)?;
    let state = v.unlock(MASTER)?;
    assert!(v.device_binding()?.is_none());
    assert_eq!(v.verify_master(&state.version, WRONG), Err(Error::Auth));
    let (id, secret) = enroll(&mut v)?;
    assert_eq!(schema(&path)?, 3);
    drop(v);

    let mut v = Vault::open(&path)?;
    let slot = v.device_binding()?.unwrap();
    assert!(slot.id == id && slot.sealed == SEALED && !slot.blocked());
    let state = v.unlock_device(&id, &secret)?;
    assert_eq!(v.totp(&entry)?.code.len(), 6);
    assert!(v.list()?.entries[0].has_totp);
    excludes(&fs::read(&path).unwrap(), &[MASTER, &secret, KEY, PASSWORD]);
    excludes(
        &serde_json::to_vec(&state).unwrap(),
        &[&id, &secret, MASTER, SEALED, KEY, PASSWORD],
    );
    assert_eq!(v.show(&entry, "password", &secret).err(), Some(Error::Auth));
    assert_eq!(
        v.export("json", &secret, None, None).err(),
        Some(Error::Auth)
    );
    assert_eq!(v.remove(&entry, &secret).err(), Some(Error::Auth));
    assert_eq!(v.change_master(&secret, WRONG), Err(Error::Auth));
    assert_eq!(
        v.disable_device(&state.version, &secret, || Ok(())),
        Err(Error::Auth)
    );
    let mut draft = Draft::default();
    draft.name = "Replacement".into();
    draft.totp = "JBSWY3DPEHPK3PXP".into();
    assert_eq!(v.save(draft, Some(&entry), None).err(), Some(Error::Auth));
    assert!(v.reveal(&entry, "totp", MASTER)? == KEY);
    let snapshot = v.snapshot(&state.version)?;
    excludes(&snapshot, &[&id, &secret, SEALED, KEY, PASSWORD]);

    // A portable image remains usable with only its master password.
    let mut other = Vault::open(&dir.path().join("other.db"))?;
    let review = other.review_restore(None, None, &snapshot, MASTER, || Ok(()))?;
    other.confirm_restore(&review.token, true, || Ok(()))?;
    assert!(other.device_binding()?.is_none());
    assert!(other.unlock_device(&id, &secret).is_err());
    other.unlock(MASTER)?;
    assert!(other.reveal(&entry, "password", MASTER)? == PASSWORD);
    Ok(())
}

#[test]
fn consecutive_failures_and_system_lockout_require_password_even_after_restart() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("lockout.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    let (other, bad) = Vault::device_material()?;
    assert!(other != id && *bad != *secret);
    assert_eq!(v.record_device_failure(&other), Err(Error::Conflict));
    assert_eq!(
        v.unlock_device(&other, &secret).err(),
        Some(Error::Conflict)
    );
    assert_eq!(v.device_binding()?.unwrap().failures, 0);
    assert_eq!(v.unlock_device(&id, &bad).err(), Some(Error::Auth));
    assert!(!v.record_device_failure(&id)?);
    drop(v);

    let mut v = Vault::open(&path)?;
    assert_eq!(v.device_binding()?.unwrap().failures, 2);
    v.unlock_device(&id, &secret)?;
    assert_eq!(v.device_binding()?.unwrap().failures, 0);
    assert_eq!(v.record_device_failure(&id), Err(Error::Conflict));
    v.lock();
    let mut second = Vault::open(&path)?;
    assert!(!v.record_device_failure(&id)?);
    assert!(!second.record_device_failure(&id)?);
    assert_eq!(v.unlock_device(&id, &bad).err(), Some(Error::DeviceBlocked));
    assert!(second.record_device_failure(&id)?);
    drop((v, second));

    let mut v = Vault::open(&path)?;
    assert!(v.device_binding()?.unwrap().blocked());
    assert_eq!(
        v.unlock_device(&id, &secret).err(),
        Some(Error::DeviceBlocked)
    );
    assert_eq!(v.unlock(WRONG).err(), Some(Error::Auth));
    assert_eq!(v.device_binding()?.unwrap().failures, 3);
    assert_eq!(v.status(), "locked");
    v.unlock(MASTER)?;
    assert_eq!(v.device_binding()?.unwrap().failures, 0);
    v.lock();
    v.block_device(&id)?;
    assert_eq!(
        v.unlock_device(&id, &secret).err(),
        Some(Error::DeviceBlocked)
    );
    v.unlock(MASTER)?;
    v.lock();
    v.unlock_device(&id, &secret)?;
    Ok(())
}

#[test]
fn password_recovery_survives_a_repeated_system_lockout_and_a_cold_restart() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("retry.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    for _ in 0..2 {
        for expected in 1..=3 {
            assert_eq!(v.record_device_failure(&id)?, expected == 3);
            assert_eq!(v.device_binding()?.unwrap().failures, expected);
        }
        assert_eq!(v.unlock(WRONG).err(), Some(Error::Auth));
        assert_eq!(
            v.unlock_device(&id, &secret).err(),
            Some(Error::DeviceBlocked)
        );
        v.unlock(MASTER)?;
        drop(v);
        v = Vault::open(&path)?;
        assert_eq!(v.status(), "locked");
        for _ in 0..2 {
            v.report_biometric_lockout(&id)?;
            assert_eq!(v.device_binding()?.unwrap().failures, 0);
            assert_eq!(v.status(), "locked");
        }
    }
    v.unlock_device(&id, &secret)?;
    v.lock();
    // A real match has ended recovery. A new system lockout requires the master.
    v.report_biometric_lockout(&id)?;
    assert!(v.device_binding()?.unwrap().blocked());
    v.unlock(MASTER)?;
    v.lock();
    assert!(!v.record_device_failure(&id)?);
    assert_eq!(v.device_binding()?.unwrap().failures, 1);
    v.report_biometric_lockout(&id)?;
    assert!(v.device_binding()?.unwrap().blocked());
    Ok(())
}

#[test]
fn biometric_recovery_is_transactional_and_scoped_to_one_enrollment() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("legacy-v3.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (old, _) = enroll(&mut v)?;
    let db = Connection::open(&path)?;
    let has_flag = || {
        db.prepare("SELECT 1 FROM pragma_table_info('vault_device') WHERE name='master_reset'")?
            .exists([])
    };
    v.report_biometric_lockout(&old)?;
    assert_eq!(v.unlock(WRONG).err(), Some(Error::Auth));
    assert!(!has_flag()?);
    // Simulate a failed reset after ALTER TABLE but before the row update.
    db.execute_batch(
        "CREATE TRIGGER qa_abort BEFORE UPDATE ON vault_device
                      BEGIN SELECT RAISE(ABORT, 'test'); END;",
    )?;
    assert!(v.unlock(MASTER).is_err());
    assert_eq!(v.status(), "locked");
    assert!(v.device_binding()?.unwrap().blocked());
    assert!(!has_flag()?);
    db.execute_batch("DROP TRIGGER qa_abort")?;
    let version = v.unlock(MASTER)?.version;
    assert!(has_flag()?);
    assert_eq!(schema(&path)?, 3);
    assert_eq!(v.report_biometric_lockout(&old), Err(Error::Conflict));
    v.disable_device(&version, MASTER, || Ok(()))?;
    v.unlock(MASTER)?;
    let (new, _) = enroll(&mut v)?;
    assert_eq!(v.report_biometric_lockout(&old), Err(Error::Conflict));
    assert_eq!(v.device_binding()?.unwrap().failures, 0);
    v.report_biometric_lockout(&new)?;
    assert!(v.device_binding()?.unwrap().blocked());
    Ok(())
}

#[test]
fn failed_or_interrupted_configuration_keeps_the_previous_credentials() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("transaction.db");
    let mut v = Vault::open(&path)?;
    let old = v.create(MASTER)?;
    let (id, secret) = Vault::device_material()?;
    let version = v
        .import(include_bytes!("fixtures/transfer/all.json"), None)?
        .state
        .version;
    assert_eq!(
        v.enable_device(&old.version, MASTER, &id, SEALED, &secret, || Ok(())),
        Err(Error::Conflict)
    );
    assert_eq!(
        v.enable_device(&version, WRONG, &id, SEALED, &secret, || Ok(())),
        Err(Error::Auth)
    );
    assert!(v
        .enable_device(&version, MASTER, &id, "", &secret, || Ok(()))
        .is_err());
    let checks = Cell::new(0);
    // Inject a lock at the last check, after the schema and row writes.
    assert_eq!(
        v.enable_device(&version, MASTER, &id, SEALED, &secret, || {
            checks.set(checks.get() + 1);
            if checks.get() == 4 {
                Err(Error::Locked)
            } else {
                Ok(())
            }
        }),
        Err(Error::Locked)
    );
    assert_eq!(schema(&path)?, 2);
    assert!(v.device_binding()?.is_none());
    v.require_version(&version)?;
    v.enable_device(&version, MASTER, &id, SEALED, &secret, || Ok(()))?;
    let state = v.unlock_device(&id, &secret)?;
    let checks = Cell::new(0);
    assert_eq!(
        v.disable_device(&state.version, MASTER, || {
            checks.set(checks.get() + 1);
            if checks.get() == 3 {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        }),
        Err(Error::Cancelled)
    );
    v.lock();
    let state = v.unlock_device(&id, &secret)?;
    assert_eq!(state.entries.len(), 3);
    v.disable_device(&state.version, MASTER, || Ok(()))?;
    assert_eq!(v.status(), "locked");
    assert!(v.device_binding()?.is_none());
    assert!(v.unlock_device(&id, &secret).is_err());
    v.unlock(MASTER)?;
    let (new_id, new_secret) = enroll(&mut v)?;
    assert_eq!(v.record_device_failure(&id), Err(Error::Conflict));
    assert_eq!(v.unlock_device(&id, &secret).err(), Some(Error::Conflict));
    assert_eq!(v.device_binding()?.unwrap().failures, 0);
    v.unlock_device(&new_id, &new_secret)?;
    Ok(())
}

#[test]
fn restore_and_master_rotation_revoke_old_bindings_and_other_sessions() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("restore.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    let state = v.unlock_device(&id, &secret)?;
    let mut stale = Vault::open(&path)?;
    stale.unlock_device(&id, &secret)?;
    let copy = v.rollback_copy(&state.version, MASTER, || Ok(()))?;
    let bytes = copy.bytes().to_vec();
    excludes(&bytes, &[&id, &secret, SEALED]);
    let permit = v.authorize_restore(copy)?;
    let plan = v.review_restore(Some(&state.version), Some(&permit), &bytes, MASTER, || {
        Ok(())
    })?;
    assert_eq!(
        v.confirm_restore(&plan.token, true, || Err(Error::Locked)),
        Err(Error::Locked)
    );
    assert!(v.device_binding()?.is_some());
    v.confirm_restore(&plan.token, true, || Ok(()))?;
    assert!(v.device_binding()?.is_none());
    assert!(v.unlock_device(&id, &secret).is_err());
    assert_eq!(stale.list().err(), Some(Error::Locked));

    v.unlock(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    stale.unlock_device(&id, &secret)?;
    v.unlock_device(&id, &secret)?;
    assert_eq!(
        v.change_master_checked(MASTER, WRONG, || Err(Error::Cancelled)),
        Err(Error::Cancelled)
    );
    assert!(v.device_binding()?.is_some());
    v.change_master(MASTER, WRONG)?;
    assert_eq!(
        stale.export("json", MASTER, None, None).err(),
        Some(Error::Locked)
    );
    drop(v);
    let mut v = Vault::open(&path)?;
    assert!(v.device_binding()?.is_none());
    assert_eq!(v.unlock(MASTER).err(), Some(Error::Auth));
    assert!(v.unlock_device(&id, &secret).is_err());
    v.unlock(WRONG)?;
    Ok(())
}

#[test]
fn modified_platform_blob_cannot_unlock_or_break_the_password_fallback() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("tamper.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    Connection::open(&path)?.execute("UPDATE vault_device SET sealed='foreign-device'", [])?;
    assert_eq!(v.unlock_device(&id, &secret).err(), Some(Error::Auth));
    assert_eq!(v.status(), "locked");
    assert_eq!(v.device_binding()?.unwrap().failures, 1);
    let state = v.unlock(MASTER)?;
    v.disable_device(&state.version, MASTER, || Ok(()))?;
    assert!(v.device_binding()?.is_none());
    Ok(())
}

#[test]
fn malformed_device_metadata_is_blocked_but_password_can_remove_it() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("metadata.db");
    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let (id, secret) = enroll(&mut v)?;
    drop(v);
    Connection::open(&path)?.execute(
        "UPDATE vault_device SET binding_id='bad', sealed=CAST(x'80' AS TEXT), daily_box=x'00', failures=-1", []
    )?;
    let mut v = Vault::open(&path)?;
    let blocked = v.device_binding()?.unwrap();
    assert!(blocked.id.is_empty() && blocked.blocked());
    assert!(v.unlock_device(&id, &secret).is_err());
    let state = v.unlock(MASTER)?;
    assert!(v.device_binding()?.unwrap().blocked());
    v.disable_device(&state.version, MASTER, || Ok(()))?;
    assert!(v.device_binding()?.is_none());
    v.unlock(MASTER)?;
    Ok(())
}
