//! Synthetic vaults and a test-only device binding. No platform credentials.
use rusqlite::Connection;
use serde_json::json;
use std::cell::Cell;
use tempfile::tempdir;
use vault_core::{BackgroundSettings, Error, Result, Vault};

const MASTER: &str = "test-only/fixture master";
const CUSTOM: BackgroundSettings = BackgroundSettings {
    hide_password: false,
    lock_seconds: 120,
};

#[test]
fn only_supported_settings_cross_the_command_boundary() {
    assert_eq!(
        serde_json::to_value(BackgroundSettings::default()).unwrap(),
        json!({"hidePassword": true, "lockSeconds": 30})
    );
    for seconds in [0, 15, 30, 60, 120, 300] {
        for hide in [true, false] {
            let value = json!({"hidePassword":hide, "lockSeconds":seconds});
            let settings = serde_json::from_value::<BackgroundSettings>(value).unwrap();
            assert_eq!(settings.lock_seconds, seconds);
            assert_eq!(settings.hide_password, hide);
        }
    }
    for value in [
        json!({"hidePassword":false, "lockSeconds":-1}),
        json!({"hidePassword":false, "lockSeconds":17}),
        json!({"hidePassword":false, "lockSeconds":301}),
        json!({"hidePassword":"true", "lockSeconds":60}),
        json!({"hidePassword":false, "lockSeconds":60, "extra":true}),
        json!({"lockSeconds":30}),
    ] {
        assert!(serde_json::from_value::<BackgroundSettings>(value).is_err());
    }
}

#[test]
fn changes_require_the_current_version_and_master_and_revoke_open_sessions() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut vault = Vault::open(&path)?;
    let initial = vault.create(MASTER)?;
    assert_eq!(initial.background, BackgroundSettings::default());
    let version = &initial.version;
    assert_eq!(
        vault.set_background("stale", MASTER, CUSTOM, || Ok(())),
        Err(Error::Conflict)
    );
    assert_eq!(
        vault.set_background(version, "wrong", CUSTOM, || Ok(())),
        Err(Error::Auth)
    );
    let invalid = BackgroundSettings {
        lock_seconds: 600,
        ..CUSTOM
    };
    assert_eq!(
        vault.set_background(version, MASTER, invalid, || Ok(())),
        Err(Error::Invalid)
    );

    // A lock after the write but before commit must roll back the transaction.
    let calls = Cell::new(0);
    assert_eq!(
        vault.set_background(version, MASTER, CUSTOM, || {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                Err(Error::Locked)
            } else {
                Ok(())
            }
        }),
        Err(Error::Locked)
    );
    let mut other = Vault::open(&path)?;
    assert_eq!(other.unlock(MASTER)?.background, initial.background);
    vault.set_background(version, MASTER, CUSTOM, || Ok(()))?;
    assert_eq!(vault.status(), "locked");
    assert_eq!(vault.background_settings(), None);
    assert_eq!(other.touch(), Err(Error::Locked));
    drop(vault);

    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.unlock(MASTER)?.background, CUSTOM);
    assert_eq!(vault.background_settings(), Some(CUSTOM));
    let db = Connection::open(&path)?;
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?,
        2
    );
    let envelope: Vec<u8> = db.query_row("SELECT settings_box FROM vault_background", [], |r| {
        r.get(0)
    })?;
    assert!(!envelope
        .windows(b"hidePassword".len())
        .any(|s| s == b"hidePassword"));
    Ok(())
}

#[test]
fn local_policy_survives_enrollment_and_key_rotation_but_is_excluded_from_snapshots() -> Result<()>
{
    const NEW: &str = "test-only/changed master";
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("source.db"))?;
    let version = vault.create(MASTER)?.version;
    vault.set_background(&version, MASTER, CUSTOM, || Ok(()))?;
    let version = vault.unlock(MASTER)?.version;
    let (id, secret) = Vault::device_material()?;
    vault.enable_device(&version, MASTER, &id, "synthetic-binding", &secret, || {
        Ok(())
    })?;
    assert_eq!(vault.unlock_device(&id, &secret)?.background, CUSTOM);
    vault.change_master(MASTER, NEW)?;
    let state = vault.unlock(NEW)?;
    assert_eq!(state.background, CUSTOM);
    let saved = vault.rollback_copy(&state.version, NEW, || Ok(()))?;
    let bytes = saved.bytes().to_vec();
    let mut target = Vault::open(&dir.path().join("target.db"))?;
    let plan = target.review_restore(None, None, &bytes, NEW, || Ok(()))?;
    target.confirm_restore(&plan.token, true, || Ok(()))?;
    assert_eq!(
        target.unlock(NEW)?.background,
        BackgroundSettings::default()
    );

    // Replacing an existing vault also removes its local preference row.
    let permit = vault.authorize_restore(saved)?;
    let plan = vault.review_restore(Some(&state.version), Some(&permit), &bytes, NEW, || Ok(()))?;
    vault.confirm_restore(&plan.token, true, || Ok(()))?;
    assert_eq!(vault.unlock(NEW)?.background, BackgroundSettings::default());
    Ok(())
}

#[test]
fn damaged_preferences_fail_closed_and_can_be_saved_again() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("damaged.db");
    let mut vault = Vault::open(&path)?;
    let version = vault.create(MASTER)?.version;
    vault.set_background(&version, MASTER, CUSTOM, || Ok(()))?;
    let db = Connection::open(&path)?;
    for bytes in [80, 4096] {
        db.execute(
            "UPDATE vault_background SET settings_box=zeroblob(?1)",
            [bytes],
        )?;
        let state = vault.unlock(MASTER)?;
        assert!(state.background.hide_password);
        assert_eq!(state.background.lock_seconds, 0);
        vault.set_background(&state.version, MASTER, CUSTOM, || Ok(()))?;
        assert_eq!(vault.unlock(MASTER)?.background, CUSTOM);
        vault.lock();
    }
    Ok(())
}
