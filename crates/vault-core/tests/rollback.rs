//! Release withdrawal drill. Work only on closed, synthetic database copies.
use serde_json::{json, Value};
use std::{fs, path::Path};
use tempfile::tempdir;
use vault_core::{Draft, Error, Result, Vault};

const ORIGINAL: &str = "fixture-before-upgrade";
const ROTATED: &str = "fixture-after-upgrade";

fn restore(path: &Path, image: &[u8], master: &str) -> Result<Vault> {
    let mut target = Vault::open(path)?;
    assert_eq!(target.status(), "empty");
    let plan = target.review_restore(None, None, image, master, || Ok(()))?;
    assert_eq!(plan.accounts, 3);
    target.confirm_restore(&plan.token, true, || Ok(()))?;
    drop(target);
    let mut reopened = Vault::open(path)?;
    assert_eq!(reopened.status(), "locked");
    reopened.unlock(master)?;
    Ok(reopened)
}

// The snapshot can be authentic and have the right account count even after
// losing data. Compare with the original fixture, excluding only export time.
fn matches_fixture(vault: &mut Vault, master: &str, expected: &Value) -> Result<bool> {
    let bytes = vault.export("json", master, None, None)?;
    let actual: Value = serde_json::from_slice(&bytes).unwrap();
    Ok(actual["entries"] == expected["entries"] && actual["layout"] == expected["layout"])
}

#[test]
fn isolate_incompatible_and_incomplete_upgrades_and_recover_the_verified_backup() -> Result<()> {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = root.join("original.sqlite");
    let archive = root.join("verified.svault");
    let mut fixture: Value =
        serde_json::from_slice(include_bytes!("fixtures/transfer/all.json")).unwrap();
    fixture["version"] = 2.into();
    fixture["entries"][2]["loginLinks"] =
        json!([{"provider":"Example", "accountId":fixture["entries"][0]["id"]}]);
    let mut source = Vault::open(&original)?;
    source.create(ORIGINAL)?;
    let state = source
        .import(&serde_json::to_vec(&fixture).unwrap(), None)?
        .state;
    let backup = source.snapshot(&state.version)?;
    fs::write(&archive, &backup).unwrap();
    drop(source);
    let pristine = fs::read(&original).unwrap();
    let mut reference = restore(
        &root.join("preflight.sqlite"),
        &fs::read(&archive).unwrap(),
        ORIGINAL,
    )?;
    assert!(matches_fixture(&mut reference, ORIGINAL, &fixture)?);

    // A rollback build that cannot read an upgraded schema must stop.
    let incompatible = root.join("incompatible.sqlite");
    fs::copy(&original, &incompatible).unwrap();
    rusqlite::Connection::open(&incompatible)?.pragma_update(None, "user_version", 9999)?;
    let unsupported = fs::read(&incompatible).unwrap();
    assert_eq!(Vault::open(&incompatible).err(), Some(Error::Corrupt));
    assert!(fs::read(&incompatible).unwrap() == unsupported);

    // Simulate a lost provider association on a working copy after rotation.
    let working = root.join("upgraded.sqlite");
    fs::copy(&original, &working).unwrap();
    let mut upgraded = Vault::open(&working)?;
    upgraded.unlock(ORIGINAL)?;
    upgraded.change_master(ORIGINAL, ROTATED)?;
    let accounts = upgraded.unlock(ROTATED)?.entries;
    let mut edit = Draft::default();
    edit.name = accounts[2].name.clone();
    let changed = upgraded.save(edit, Some(&accounts[2].id), None)?;
    let latest = upgraded.snapshot(&changed.version)?;
    drop(upgraded);
    let evidence = fs::read(&working).unwrap();
    let mut suspect = restore(&root.join("suspect.sqlite"), &latest, ROTATED)?;
    assert!(suspect.list()?.entries[2].login_links.is_empty());
    assert!(!matches_fixture(&mut suspect, ROTATED, &fixture)?);

    let mut recovered = restore(
        &root.join("recovered.sqlite"),
        &fs::read(&archive).unwrap(),
        ORIGINAL,
    )?;
    assert!(matches_fixture(&mut recovered, ORIGINAL, &fixture)?);
    let provider = &state.layout.all_ids[0];
    let site = &recovered.list()?.entries[2];
    assert!(site.login_links[0].account_id.as_ref() == Some(provider));

    // Compare codes for the same period even if a 30-second boundary intervenes.
    let before = reference.totp(provider)?;
    let code = recovered.totp(provider)?;
    let after = reference.totp(provider)?;
    assert!([before, after]
        .iter()
        .any(|sample| sample.expires_at == code.expires_at
            && sample.code == code.code
            && code.code.len() == 6));
    assert!(fs::read(&original).unwrap() == pristine);
    assert!(fs::read(&archive).unwrap() == backup);
    assert!(fs::read(&working).unwrap() == evidence);
    Ok(())
}
