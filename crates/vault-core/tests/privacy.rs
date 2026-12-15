//! Check app-controlled boundaries with synthetic markers only. Plaintext
//! exports stay in memory. No failed assertion prints a marker or a payload.
use data_encoding::BASE64_NOPAD;
use std::{fs, path::Path};
use tempfile::tempdir;
use vault_core::{Draft, Error, FieldEdit, ImportOutcome, KeyValue, Result, Vault};

const MASTER: &str = "fixture-vault-passphrase";
const FILE_PASSWORD: &str = "fixture-transfer-passphrase";
const PASSWORD: &str = "fixture-account-password";
const EXCLUDED: &str = "fixture-unselected-password";
const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const KEY: &str = "fixture-key-value";
const CODE: &str = "0001-fixture-backup";
const NOTE: &str = "虚构的敏感备注内容";
const CUSTOM: &str = "fixture-custom-value";

fn contains(data: &[u8], needle: &[u8]) -> bool {
    data.windows(needle.len()).any(|window| window == needle)
}

fn check(data: &[u8], allowed: &[&str]) {
    for marker in [
        MASTER,
        FILE_PASSWORD,
        PASSWORD,
        EXCLUDED,
        SEED,
        KEY,
        CODE,
        NOTE,
        CUSTOM,
    ] {
        let wide: Vec<u8> = marker.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = BASE64_NOPAD.encode(marker.as_bytes());
        assert!(
            contains(data, marker.as_bytes()) == allowed.contains(&marker),
            "unexpected plaintext scope"
        );
        assert!(
            !contains(data, &wide) && !contains(data, encoded.as_bytes()),
            "unexpected encoded marker"
        );
    }
}

fn check_files(dir: &Path) {
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        assert!(path.is_file(), "unexpected directory in fixture");
        check(&fs::read(path).unwrap(), &[]);
    }
}

#[test]
fn display_export_and_recovery_only_expose_authorized_values() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("source.sqlite");
    let mut source = Vault::open(&path)?;
    source.create(MASTER)?;
    let mut draft = Draft::default();
    draft.urls.push("https://example.test".into());
    draft.password = PASSWORD.into();
    draft.keys.push(KeyValue {
        label: "API".into(),
        value: KEY.into(),
    });
    draft.backup_codes.push(CODE.into());
    draft.totp = SEED.into();
    draft.sensitive_note = NOTE.into();
    draft.field_edits.push(FieldEdit {
        label: "private".into(),
        value: CUSTOM.into(),
        sensitive: true,
        remove: false,
    });
    let id = source.save(draft, None, None)?.layout.all_ids[0].clone();
    let mut other = Draft::default();
    other.urls.push("https://other.test".into());
    other.password = EXCLUDED.into();
    let state = source.save(other, None, None)?;
    check(&serde_json::to_vec(&state).unwrap(), &[]);

    let grant = source.show(&id, "field:0", MASTER)?;
    check(&serde_json::to_vec(&grant).unwrap(), &[CUSTOM]);
    assert!(source.visible_value(&id, "field:0", &grant.token)? == CUSTOM);
    source.conceal();
    let error = source.visible_value(&id, "field:0", &grant.token).err();
    assert_eq!(error, Some(Error::Expired));
    check(&serde_json::to_vec(&error).unwrap(), &[]);

    // Positive controls ensure each marker is actually present in the selected
    // record, and that the second account is excluded from both export paths.
    let selected = Some(std::slice::from_ref(&id));
    let values = [PASSWORD, SEED, KEY, CODE, NOTE, CUSTOM];
    check(&source.export("csv", MASTER, None, selected)?, &[PASSWORD]);
    let json = source.export("json", MASTER, None, selected)?;
    check(&json, &values);
    let encrypted = source.export("encrypted", MASTER, Some(FILE_PASSWORD), selected)?;
    check(&encrypted, &[]);
    let snapshot = source.snapshot(&state.version)?;
    check(&snapshot, &[]);
    fs::write(dir.path().join("selected.pvault"), &encrypted).unwrap();
    fs::write(dir.path().join("all.svault"), &snapshot).unwrap();

    // A headerless file can put any secret in the first line. Only mapping
    // hints, counts and an opaque token may be sent back for review.
    let csv = format!("{KEY},{PASSWORD}\n{CUSTOM},{EXCLUDED}");
    for bytes in [csv.as_bytes(), json.as_slice()] {
        let ImportOutcome::Review(preview) =
            source.preview_import(&state.version, bytes, None, || Ok(()))?
        else {
            panic!("expected review");
        };
        check(&serde_json::to_vec(&preview).unwrap(), &[]);
        source.dismiss_import(&preview.token)?;
    }
    source.require_version(&state.version)?;
    source.lock();
    drop(source);
    check_files(dir.path());

    let mut target = Vault::open(&dir.path().join("target.sqlite"))?;
    let failure = target
        .review_restore(None, None, &snapshot, FILE_PASSWORD, || Ok(()))
        .err();
    assert_eq!(failure, Some(Error::BadSnapshot));
    check(&serde_json::to_vec(&failure).unwrap(), &[]);
    let review = target.review_restore(None, None, &snapshot, MASTER, || Ok(()))?;
    check(&serde_json::to_vec(&review).unwrap(), &[]);
    assert_eq!(review.accounts, 2);
    target.cancel_restore(&review.token);
    assert_eq!(target.status(), "empty");
    target.create(MASTER)?;
    let imported = target.import(&encrypted, Some(FILE_PASSWORD))?;
    assert_eq!(imported.added, 1);
    check(&serde_json::to_vec(&imported).unwrap(), &[]);
    check(&target.export("json", MASTER, None, None)?, &values);
    drop(target);
    check_files(dir.path());
    Ok(())
}
