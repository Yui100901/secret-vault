//! Use only the public synthetic fixture, including its independent list and star orders.
use serde_json::Value;
use std::{env, fs, path::PathBuf};
use tempfile::tempdir;
use vault_core::{Error, Result, Vault};

const EXAMPLE: &[u8] = include_bytes!("fixtures/transfer/all.json");
const MASTER: &str = "Synthetic-master-01";
const BACKUP: &str = "Synthetic-transfer-only-02";

fn fixture(linked: bool) -> Value {
    let mut doc: Value = serde_json::from_slice(EXAMPLE).unwrap();
    if linked {
        doc["version"] = 2.into();
        doc["entries"][1]["loginLinks"] = serde_json::json!([
            {"provider": "Synthetic SSO", "accountId": doc["entries"][2]["id"]},
            {"provider": "Unlinked SSO", "accountId": null}
        ]);
    }
    doc
}

fn check(vault: &mut Vault, master: &str, linked: bool) -> Result<()> {
    let expected = fixture(linked);
    let bytes = vault.export("json", master, None, None)?;
    let actual: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(expected["version"], actual["version"]);
    assert_eq!(expected["layout"], actual["layout"]);
    assert!(expected["entries"] == actual["entries"], "field mismatch");
    let id = expected["layout"]["allIds"][0].as_str().unwrap();
    assert_eq!(vault.totp(id)?.code.len(), 6);
    for field in ["password", "key:0", "totp", "backupCodes", "sensitiveNote"] {
        assert_eq!(
            vault.reveal(id, field, "incorrect").err(),
            Some(Error::Auth)
        );
        assert!(!vault.reveal(id, field, master)?.is_empty());
    }
    Ok(())
}

#[test]
#[ignore = "uses an isolated installed application profile on a hosted CI runner"]
fn installed_vault() -> Result<()> {
    assert_eq!(env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(env::var("SV_TEST_RUNNER").as_deref(), Ok("github-hosted"));
    let db = PathBuf::from(env::var_os("SV_TEST_DATABASE").unwrap());
    assert!(db.is_absolute() && db.ends_with("vault.sqlite3"));
    let phase = env::var("SV_TEST_PHASE").unwrap();
    assert!(phase == "create" || (phase == "verify" && db.is_file()));
    let mut vault = Vault::open(&db)?;
    if phase == "create" {
        assert_eq!(vault.status(), "empty");
        vault.create(MASTER)?;
        vault.import(EXAMPLE, None)?;
        vault.lock();
    }
    assert_eq!(vault.status(), "locked");
    vault.unlock(MASTER)?;
    check(&mut vault, MASTER, false)?;
    let state = vault.list()?;
    let image = vault.snapshot(&state.version)?;
    let dir = tempdir().unwrap();
    let mut restored = Vault::open(&dir.path().join("snapshot-test.sqlite3"))?;
    let plan = restored.review_restore(None, None, &image, MASTER, || Ok(()))?;
    restored.confirm_restore(&plan.token, true, || Ok(()))?;
    assert_eq!(restored.status(), "locked");
    restored.unlock(MASTER)?;
    check(&mut restored, MASTER, false)
}

// Each relay job gets a fresh SQLite store. Only ciphertext crosses OS boundaries.
#[test]
fn encrypted_relay() -> Result<()> {
    relay(false)
}

#[test]
fn linked_encrypted_relay() -> Result<()> {
    relay(true)
}

fn relay(linked: bool) -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("vault.sqlite3"))?;
    let master = format!("Synthetic-{}-only-03", env::consts::OS);
    vault.create(&master)?;
    if let Some(input) = env::var_os("SV_RELAY_IN") {
        let encrypted = fs::read(input).unwrap();
        assert!(encrypted.starts_with(b"PVLTFILE"));
        assert_eq!(
            vault.import(&encrypted, Some("incorrect")).err(),
            Some(Error::Auth)
        );
        assert!(vault.list()?.entries.is_empty());
        let mut damaged = encrypted.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(vault.import(&damaged, Some(BACKUP)).is_err());
        assert!(vault.list()?.entries.is_empty());
        vault.import(&encrypted, Some(BACKUP))?;
    } else {
        let bytes = serde_json::to_vec(&fixture(linked)).unwrap();
        vault.import(&bytes, None)?;
    }
    check(&mut vault, &master, linked)?;
    let out = vault.export("encrypted", &master, Some(BACKUP), None)?;
    assert!(out.starts_with(b"PVLTFILE"));
    if let Some(dest) = env::var_os("SV_RELAY_OUT") {
        use std::io::Write;
        fs::File::create_new(dest).unwrap().write_all(&out).unwrap();
    }
    Ok(())
}
