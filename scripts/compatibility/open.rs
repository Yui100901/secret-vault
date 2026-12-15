use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use vault_core::{Error, Result, Vault};
fn compare(v: &mut Vault, password: &str, original: &Value) -> Result<()> {
    let copy: Value = serde_json::from_slice(&v.export("json", password, None, None)?).unwrap();
    assert_eq!(copy["version"], 2);
    assert!(copy["entries"] == original["entries"]);
    assert!(copy["layout"] == original["layout"]);
    let id = original["layout"]["allIds"][0].as_str().unwrap();
    assert_eq!(v.totp(id)?.code.len(), 6);
    assert!(
        v.reveal(id, "password", password)? == original["entries"][0]["password"].as_str().unwrap()
    );
    Ok(())
}
#[test]
fn open_v020_and_restore() -> Result<()> {
    let root = PathBuf::from(env::var_os("SV_COMPAT_DIR").unwrap());
    let src = root.join("original.sqlite");
    let original = fs::read(&src).unwrap();
    let expected: Value =
        serde_json::from_slice(&fs::read(root.join("old.json")).unwrap()).unwrap();
    let db = root.join("upgrade.sqlite");
    assert!(!db.exists());
    fs::copy(&src, &db).unwrap();
    let old = "legacy-example-2026";
    let new = "rotated-example-2026";
    let mut v = Vault::open(&db)?;
    assert_eq!(v.status(), "locked");
    assert_eq!(v.unlock("wrong-password").err(), Some(Error::Auth));
    let s = v.unlock(old)?;
    compare(&mut v, old, &expected)?;
    let snapshot = v.snapshot(&s.version)?;
    v.change_master(old, new)?;
    drop(v);
    let mut v = Vault::open(&db)?;
    assert_eq!(v.unlock(old).err(), Some(Error::Auth));
    v.unlock(new)?;
    compare(&mut v, new, &expected)?;
    let encrypted = v.export("encrypted", new, Some("new-backup-example"), None)?;
    let mut recovery = Vault::open(&root.join("recovered.sqlite"))?;
    let review = recovery.review_restore(None, None, &snapshot, old, || Ok(()))?;
    recovery.confirm_restore(&review.token, true, || Ok(()))?;
    drop(recovery);
    let mut recovery = Vault::open(&root.join("recovered.sqlite"))?;
    recovery.unlock(old)?;
    compare(&mut recovery, old, &expected)?;
    let legacy = fs::read(root.join("old.pvault")).unwrap();
    for (bytes, key) in [
        (&legacy[..], "old-backup-example"),
        (&encrypted[..], "new-backup-example"),
    ] {
        let mut target = Vault::open(Path::new(":memory:"))?;
        target.create("isolated-fixture")?;
        assert_eq!(target.import(bytes, Some(key))?.added, 3);
        compare(&mut target, "isolated-fixture", &expected)?;
    }
    assert!(original == fs::read(&src).unwrap());
    println!("Destination SQLite {}. PASS v0.2.0 locked DB, full v2 fields and links, orders, TOTP, password change, reopen, old and new encrypted files, isolated snapshot, original unchanged",rusqlite::version());
    Ok(())
}
