//! Daily workflows on isolated SQLite files with synthetic credentials.
use tempfile::tempdir;
use vault_core::{Draft, Error, FieldEdit, KeyValue, LoginLink, Result, Transfer, Vault};

const MASTER: &str = "daily-test-master";
const FILE_PASS: &str = "daily-transfer-only";
const PASS: &str = "  00042\r\n密码  ";
const KEY: &str = "  0001\n\nkey  ";

fn key(value: &str) -> KeyValue {
    KeyValue {
        label: "API".into(),
        value: value.into(),
    }
}

#[test]
fn cold_reopen_at_personal_vault_sizes() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sizes");
    let mut vault = Vault::open(&path)?;
    vault.create(MASTER)?;
    let mut previous = 0;
    for size in [0, 1, 10, 50, 200] {
        if size > previous {
            let mut csv = String::from("name,username\n");
            for i in previous..size {
                csv.push_str(&format!("Mailbox,user-{i}\n"));
            }
            assert_eq!(vault.import(csv.as_bytes(), None)?.added, size - previous);
        }
        drop(vault);
        vault = Vault::open(&path)?;
        assert_eq!(vault.status(), "locked");
        let accounts = vault.unlock(MASTER)?.entries;
        assert_eq!(accounts.len(), size);
        for (i, account) in accounts.iter().enumerate() {
            assert_eq!(account.username, format!("user-{i}"));
        }
        previous = size;
    }
    Ok(())
}

#[test]
fn reopen_full_and_single_credential_records_after_contact_edit() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("accounts");
    let mut vault = Vault::open(&path)?;
    vault.create(MASTER)?;
    let mut full = Draft::default();
    full.name = "Mailbox".into();
    full.aliases = vec!["注册".into(), "Other".into()];
    full.urls = vec![
        "example.test".into(),
        "https://example.test:8443/mail".into(),
    ];
    full.username = "not-the-email".into();
    full.email = "first@example.test".into();
    full.phone = "+1 202-555-0100".into();
    full.note = "public".into();
    full.password = PASS.into();
    full.keys = vec![key(KEY), key("second")];
    full.totp = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into();
    full.backup_codes = vec!["0001".into(), "0002".into()];
    full.sensitive_note = "private".into();
    full.field_edits = [false, true]
        .map(|sensitive| FieldEdit {
            label: "region".into(),
            value: if sensitive { "private region" } else { "west" }.into(),
            sensitive,
            remove: false,
        })
        .to_vec();
    let id = vault.save(full.clone(), None, None)?.layout.all_ids[0].clone();

    let mut edit = full.clone();
    edit.email = "new@example.test".into();
    edit.keys.clear();
    edit.password.clear();
    edit.backup_codes.clear();
    edit.sensitive_note.clear();
    edit.totp.clear();
    edit.field_edits[1].value.clear();
    vault.save(edit.clone(), Some(&id), None)?;

    let mut password = Draft::default();
    password.password = PASS.into();
    let mut only_key = Draft::default();
    only_key.keys.push(key(KEY));
    let mut codes = Draft::default();
    codes.backup_codes.push("0004".into());
    for draft in [password, only_key, codes] {
        vault.save(draft, None, None)?;
    }
    drop(vault);

    let mut vault = Vault::open(&path)?;
    let state = vault.unlock(MASTER)?;
    assert_eq!(state.entries.len(), 4);
    let account = &state.entries[0];
    assert_eq!(account.name, full.name);
    assert_eq!(account.email, edit.email);
    assert_eq!(account.username, full.username);
    assert_eq!(account.aliases, full.aliases);
    assert_eq!(account.urls, full.urls);
    assert_eq!(account.phone, full.phone);
    assert_eq!(account.note, full.note);
    assert_eq!(account.fields[0].value, "west");
    assert!(account.fields[1].sensitive && account.fields[1].value.is_empty());
    let grant = vault.show(&id, "all", MASTER)?;
    for (field, value) in [
        ("password", PASS),
        ("key:0", KEY),
        ("key:1", "second"),
        ("totp", &full.totp),
        ("backupCodes", "0001\n0002"),
        ("sensitiveNote", "private"),
        ("field:1", "private region"),
    ] {
        assert!(vault.visible_value(&id, field, &grant.token)? == value);
    }
    for (entry, (field, value)) in
        state.entries[1..]
            .iter()
            .zip([("password", PASS), ("key:0", KEY), ("backup:0", "0004")])
    {
        let grant = vault.show(&entry.id, "all", MASTER)?;
        assert_eq!(grant.values.len(), 1);
        assert!(vault.visible_value(&entry.id, field, &grant.token)? == value);
    }
    Ok(())
}

#[test]
fn list_modes_and_favorite_changes_do_not_rewrite_content() -> Result<()> {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let mut vault = Vault::open(&source)?;
    vault.create(MASTER)?;
    let initial = vault
        .import(include_bytes!("fixtures/transfer/all.json"), None)?
        .state;
    let mut order = initial.layout.all_ids;
    let first = &order[0];
    let second = &order[1];
    for id in &order {
        vault.favorite(id, false)?;
    }
    let empty = vault.list()?;
    assert!(empty.layout.favorite_ids.is_empty());
    assert_eq!(empty.layout.all_ids, order);
    vault.favorite(first, true)?;
    vault.favorite(second, true)?;
    vault.favorite(first, false)?;
    vault.favorite(first, true)?;
    let starred = vault.favorite(first, true)?;
    assert_eq!(starred.layout.favorite_ids, [second.clone(), first.clone()]);
    let favorites = vec![first.clone(), second.clone()];
    vault.order("favorites", favorites.clone())?;
    order.rotate_left(1);
    vault.order("all", order.clone())?;
    vault.sort("all", "updatedDesc")?;
    vault.sort("favorites", "nameAsc")?;
    drop(vault);

    let mut vault = Vault::open(&source)?;
    vault.unlock(MASTER)?;
    let data = vault.export("encrypted", MASTER, Some(FILE_PASS), None)?;
    let mut target = Vault::open(&dir.path().join("target"))?;
    target.create(MASTER)?;
    target.import(&data, Some(FILE_PASS))?;
    for db in [&mut vault, &mut target] {
        let state = db.list()?;
        assert_eq!(state.layout.all_mode, "updatedDesc");
        assert_eq!(state.layout.favorites_mode, "nameAsc");
        assert_eq!(db.sort("all", "manual")?.layout.all_ids, order);
        assert_eq!(
            db.sort("favorites", "manual")?.layout.favorite_ids,
            favorites
        );
        for a in state.entries {
            let old = initial.entries.iter().find(|e| e.id == a.id).unwrap();
            assert_eq!(a.updated_at, old.updated_at);
        }
    }
    Ok(())
}

#[test]
fn unlink_cancel_and_delete_do_not_substitute_a_same_name_provider() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("links"))?;
    vault.create(MASTER)?;
    for email in ["one@example.test", "two@example.test"] {
        let mut draft = Draft::default();
        draft.name = "GitHub".into();
        draft.email = email.into();
        vault.save(draft, None, None)?;
    }
    let mut site = Draft::default();
    site.name = "Hugging Face".into();
    site.email = "site@example.test".into();
    site.password = PASS.into();
    site.keys.push(key(KEY));
    site.backup_codes.push("0003".into());
    site.login_links.push(LoginLink {
        provider: "GitHub".into(),
        account_id: None,
    });
    let ids = vault.save(site.clone(), None, None)?.layout.all_ids;
    let id = &ids[2];
    site.password.clear();
    site.keys.clear();
    site.backup_codes.clear();
    site.login_links[0].account_id = Some(ids[0].clone());
    vault.save(site.clone(), Some(id), None)?;
    site.login_links[0].account_id = Some(ids[1].clone());
    assert_eq!(
        vault
            .save_checked(site.clone(), Some(id), None, || Err(Error::Cancelled))
            .err(),
        Some(Error::Cancelled)
    );
    assert_eq!(
        vault.list()?.entries[2].login_links[0].account_id.as_ref(),
        Some(&ids[0])
    );
    vault.save(site.clone(), Some(id), None)?;
    let mut unlinked = site.clone();
    unlinked.login_links[0].account_id = None;
    let detached = vault.save(unlinked, Some(id), None)?;
    assert!(detached.entries[2].login_links[0].account_id.is_none());
    vault.save(site, Some(id), None)?;
    let after = vault.remove(&ids[1], MASTER)?;
    assert_eq!(after.entries[0].id, ids[0]);
    assert_eq!(after.entries[1].email, "site@example.test");
    assert!(after.entries[1].login_links[0].account_id.is_none());
    let grant = vault.show(id, "all", MASTER)?;
    for (field, value) in [("password", PASS), ("key:0", KEY), ("backup:0", "0003")] {
        assert!(vault.visible_value(id, field, &grant.token)? == value);
    }
    Ok(())
}

#[test]
fn opening_an_address_preserves_the_exact_copy_target() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("web"))?;
    vault.create(MASTER)?;
    let mut draft = Draft::default();
    draft.urls = vec![
        "EXAMPLE.test:9443/signin?a=1%20b&lang=zh#start".into(),
        format!("http://example.test:8181/{}?q=abc#test", "x".repeat(400)),
        "ftp://example.test/".into(),
        "https://user@example.test/".into(),
    ];
    let id = vault.save(draft.clone(), None, None)?.layout.all_ids[0].clone();
    assert_eq!(
        vault.website(&id, 0)?,
        "https://example.test:9443/signin?a=1%20b&lang=zh#start"
    );
    assert_eq!(vault.website(&id, 1)?, draft.urls[1]);
    for index in [2, 3] {
        assert_eq!(vault.website(&id, index), Err(Error::Invalid));
    }
    for (i, original) in draft.urls.iter().enumerate() {
        assert_eq!(&vault.reveal(&id, &format!("url:{i}"), "")?, original);
    }
    Ok(())
}

#[test]
fn delete_first_middle_and_last_codes_preserves_survivors_in_both_formats() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("codes"))?;
    vault.create(MASTER)?;
    let mut doc: Transfer =
        serde_json::from_slice(include_bytes!("fixtures/transfer/all.json")).unwrap();
    let mut codes = doc.entries[0].backup_codes.clone();
    codes.push(vault_core::BackupCode {
        value: "0003".into(),
        used_at: None,
    });
    for entry in &mut doc.entries {
        entry.backup_codes = codes.clone();
    }
    vault.import(&serde_json::to_vec(&doc).unwrap(), None)?;
    // A password grant or a preview of a different code must not disclose
    // which codes were previously used. The imported second code was used.
    let id = &doc.layout.all_ids[0];
    for field in ["password", "backup:0"] {
        let grant = vault.show(id, field, MASTER)?;
        assert!(grant.used_backups.is_empty());
        assert!(serde_json::to_value(&grant)
            .unwrap()
            .get("usedBackups")
            .is_none());
    }
    for field in ["all", "backupCodes", "backup:1"] {
        let grant = vault.show(id, field, MASTER)?;
        assert_eq!(grant.used_backups, [1]);
        assert!(vault.visible_value(id, "backup:1", &grant.token)? == codes[1].value);
    }
    for (position, id) in doc.layout.all_ids.iter().enumerate() {
        let mut edit = Draft::default();
        edit.remove_backups.push(position);
        vault.save(edit, Some(id), Some(MASTER))?;
        let mut expected = codes.clone();
        expected.remove(position);
        let grant = vault.show(id, "backupCodes", MASTER)?;
        for (i, code) in expected.iter().enumerate() {
            assert_eq!(grant.used_backups.contains(&i), code.used_at.is_some());
            assert!(vault.visible_value(id, &format!("backup:{i}"), &grant.token)? == code.value);
        }
    }
    for (format, pass) in [("json", None), ("encrypted", Some(FILE_PASS))] {
        let bytes = vault.export(format, MASTER, pass, None)?;
        let mut target = Vault::open(&dir.path().join(format))?;
        target.create(MASTER)?;
        target.import(&bytes, pass)?;
        let result: Transfer =
            serde_json::from_slice(&target.export("json", MASTER, None, None)?).unwrap();
        assert_eq!(result.entries.len(), 3);
        for (i, entry) in result.entries.iter().enumerate() {
            let mut expected = codes.clone();
            expected.remove(i);
            assert!(
                serde_json::to_vec(&entry.backup_codes).unwrap()
                    == serde_json::to_vec(&expected).unwrap()
            );
        }
    }
    Ok(())
}
