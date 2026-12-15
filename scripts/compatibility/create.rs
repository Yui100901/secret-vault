use std::{env, fs, path::PathBuf};
use vault_core::{Result, Vault};
#[test]
fn create_fixture_in_v020() -> Result<()> {
    let root = PathBuf::from(env::var_os("SV_COMPAT_DIR").unwrap());
    let src = include_bytes!("fixtures/transfer/all.json");
    let db = root.join("original.sqlite");
    assert!(!db.exists());
    let mut v = Vault::open(&db)?;
    v.create("legacy-example-2026")?;
    let mut input: serde_json::Value = serde_json::from_slice(src).unwrap();
    input["version"] = 2.into();
    input["entries"][1]["loginLinks"] =
        serde_json::json!([{"provider":"test","accountId":input["entries"][0]["id"]}]);
    assert_eq!(
        v.import(&serde_json::to_vec(&input).unwrap(), None)?.added,
        3
    );
    let master = "legacy-example-2026";
    fs::write(
        root.join("old.pvault"),
        v.export("encrypted", master, Some("old-backup-example"), None)?,
    )
    .unwrap();
    fs::write(root.join("old.json"), v.export("json", master, None, None)?).unwrap();
    drop(v);
    println!("Source SQLite {}", rusqlite::version());
    Ok(())
}
