//! Public API tests with real SQLite files, KDF and encryption. All data is fictional.
use serde_json::Value;
use tempfile::tempdir;
use vault_core::{Draft, Error, KeyValue, Result, Vault};

const MASTER: &str = " Demo master / 仅供测试 2026! ";
const WRONG: &str = "Wrong password for tests only";
const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const PASSWORD: &str = "  test-only,\"123\"  ";
const TOKEN: &str = "fake-api-token-2026";
const RECOVERY: &str = "0011-2233";
const PRIVATE: &str = "测试专用恢复提示";
const ALL: &[u8] = include_bytes!("fixtures/transfer/all.json");
const SELECTED: &[u8] = include_bytes!("fixtures/transfer/selected.json");

fn account() -> Draft {
    Draft {
        name: "测试账号".into(),
        aliases: vec!["主账户".into()],
        urls: vec!["https://example.test/login".into()],
        username: "someone@example.test".into(),
        email: String::new(),
        phone: "001 000 0000".into(),
        note: "普通备注".into(),
        password: PASSWORD.into(),
        keys: vec![KeyValue {
            label: "服务密钥".into(),
            value: TOKEN.into(),
        }],
        totp: SEED.into(),
        backup_codes: vec![RECOVERY.into(), "3344-5566".into()],
        sensitive_note: PRIVATE.into(),
        login_links: vec![],
        remove_backups: vec![],
        clear: vec![],
        remove_keys: vec![],
        field_edits: vec![],
    }
}

fn excludes(bytes: &[u8], values: &[&str]) {
    for value in values {
        assert!(
            !bytes.windows(value.len()).any(|w| w == value.as_bytes()),
            "unexpected plaintext in serialized data"
        );
    }
}

#[test]
fn create_reopen_reauthenticate_edit_and_lock() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("vault.sqlite");
    let secrets = [MASTER, "test-only,", TOKEN, SEED, RECOVERY, PRIVATE];
    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.status(), "empty");
    assert!(vault.create(MASTER)?.entries.is_empty());
    assert_eq!(vault.status(), "open");
    let saved = vault.save(account(), None, None)?;
    let id = &saved.layout.all_ids[0];
    let summary = serde_json::to_value(&saved).unwrap();
    assert_eq!(summary["entries"][0]["hasPassword"], true);
    assert_eq!(summary["entries"][0]["backupCount"], 2);
    assert_eq!(summary["entries"][0]["keyLabels"][0], "服务密钥");
    excludes(&serde_json::to_vec(&saved).unwrap(), &secrets);
    drop(vault);
    let disk = std::fs::read(&path).unwrap();
    excludes(&disk, &secrets);
    excludes(&disk, &["someone@example.test", "普通备注", "测试账号"]);

    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.status(), "locked");
    assert_eq!(vault.unlock(MASTER.trim()).err(), Some(Error::Auth));
    assert_eq!(vault.list().err(), Some(Error::Locked));
    assert_eq!(vault.unlock(MASTER)?.layout.all_ids, saved.layout.all_ids);

    // Reading a code needs only a daily session. Reading the seed must reauthenticate.
    let otp = serde_json::to_value(vault.totp(id)?).unwrap();
    let code = otp["code"].as_str().unwrap();
    assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
    assert_eq!(otp["expiresAt"].as_u64().unwrap() % 30, 0);
    excludes(&serde_json::to_vec(&otp).unwrap(), &secrets);
    assert_eq!(vault.reveal(id, "totp", WRONG).err(), Some(Error::Auth));
    assert_eq!(vault.reveal(id, "totp", MASTER)?, SEED);
    assert_eq!(vault.reveal(id, "password", WRONG).err(), Some(Error::Auth));

    // Blank secret fields in the edit form retain the previous protected values.
    let mut edit = Draft::default();
    edit.username = "updated@example.test".into();
    edit.name = "更名后的账号".into();
    vault.save(edit.clone(), Some(id), None)?;
    assert_eq!(vault.reveal(id, "password", MASTER)?, PASSWORD);
    assert_eq!(vault.reveal(id, "key:0", MASTER)?, TOKEN);
    assert!(vault.reveal(id, "backupCodes", MASTER)?.contains(RECOVERY));
    assert_eq!(vault.reveal(id, "sensitiveNote", MASTER)?, PRIVATE);
    edit.password = "New test-only password".into();
    assert!(vault.save(edit.clone(), Some(id), None).is_err());
    vault.save(edit, Some(id), Some(MASTER))?;
    assert_eq!(
        vault.reveal(id, "password", MASTER)?,
        "New test-only password"
    );
    vault.lock();
    assert_eq!(vault.status(), "locked");
    assert_eq!(vault.totp(id).err(), Some(Error::Locked));
    assert_eq!(
        vault.reveal(id, "password", MASTER).err(),
        Some(Error::Locked)
    );
    assert_eq!(
        vault.export("json", MASTER, None, None).err(),
        Some(Error::Locked)
    );
    Ok(())
}

#[test]
fn all_and_favorites_keep_distinct_manual_orders() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("orders.sqlite"))?;
    vault.create(MASTER)?;
    let mut malformed: Value = serde_json::from_slice(ALL).unwrap();
    malformed["layout"]["allIds"][1] = malformed["layout"]["allIds"][0].clone();
    assert!(vault
        .import(&serde_json::to_vec(&malformed).unwrap(), None)
        .is_err());
    assert!(vault.list()?.entries.is_empty());

    vault.import(ALL, None)?;
    let initial = vault.list()?;
    let ids = &initial.layout.all_ids;
    assert_eq!(ids.len(), 3);
    let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
    assert_eq!(initial.layout.favorite_ids, [c.clone(), a.clone()]);
    vault.favorite(c, false)?;
    let starred = vault.favorite(c, true)?;
    assert_eq!(&starred.layout.all_ids, ids);
    assert_eq!(starred.layout.favorite_ids, [a.clone(), c.clone()]);

    let manual = vec![b.clone(), a.clone(), c.clone()];
    let favorites = vec![c.clone(), a.clone()];
    let reordered = vault.order("all", manual.clone())?;
    assert_eq!(reordered.layout.favorite_ids, starred.layout.favorite_ids);
    assert!(vault
        .order("favorites", vec![a.clone(), a.clone()])
        .is_err());
    assert!(vault.order("all", favorites.clone()).is_err());
    vault.sort("all", "nameAsc")?;
    assert!(vault.order("all", ids.clone()).is_err());
    let changed = vault.order("favorites", favorites.clone())?;
    assert_eq!(changed.layout.all_ids, manual);
    assert_eq!(changed.layout.all_mode, "nameAsc");
    vault.sort("favorites", "updatedDesc")?;
    vault.lock();
    let restored = vault.unlock(MASTER)?;
    assert_eq!(restored.layout.favorites_mode, "updatedDesc");
    assert_eq!(restored.layout.all_mode, "nameAsc");
    assert_eq!(restored.layout.favorite_ids, favorites);
    assert_eq!(vault.sort("all", "manual")?.layout.all_ids, manual);
    assert_eq!(vault.remove(c, WRONG).err(), Some(Error::Auth));
    assert_eq!(vault.list()?.entries.len(), 3);
    let deleted = vault.remove(c, MASTER)?;
    assert_eq!(deleted.layout.all_ids, [b.clone(), a.clone()]);
    assert_eq!(deleted.layout.favorite_ids, std::slice::from_ref(a));
    Ok(())
}

#[test]
fn browser_import_is_repeatable_and_preserves_exact_credentials() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut vault = Vault::open(&dir.path().join("browser.sqlite"))?;
    vault.create(MASTER)?;
    let fixtures: &[(&[u8], usize, usize)] = &[
        (include_bytes!("fixtures/csv/01-chromium.csv"), 3, 3),
        (include_bytes!("fixtures/csv/02-edge-like.csv"), 2, 1),
        (include_bytes!("fixtures/csv/03-firefox.csv"), 1, 1),
        (include_bytes!("fixtures/csv/04-aliases.csv"), 2, 0),
    ];
    for &(bytes, added, skipped) in fixtures {
        let result = serde_json::to_value(vault.import(bytes, None)?).unwrap();
        assert_eq!(result["added"], added);
        assert_eq!(result["skipped"], skipped);
        excludes(
            &serde_json::to_vec(&result).unwrap(),
            &["TEST_ONLY_", "test,only", "第一行"],
        );
    }
    vault.import(fixtures[0].0, None)?;
    assert!(vault
        .import(include_bytes!("fixtures/csv/05-needs-mapping.csv"), None)
        .is_err());
    assert_eq!(vault.list()?.entries.len(), 8);
    let bytes = vault.export("csv", MASTER, None, None)?;
    excludes(
        &bytes,
        &["第一行", "TEST_ONLY_C", "TEST_ONLY_F", "TEST_ONLY_H"],
    );
    let mut reader = csv::Reader::from_reader(bytes.as_slice());
    let records = reader.records().collect::<csv::Result<Vec<_>>>().unwrap();
    assert_eq!(records.len(), 8);
    let passwords: Vec<_> = records.iter().map(|r| &r[3]).collect();
    for expected in ["  test,only\"01  ", "000042", "  0123"] {
        assert!(passwords.contains(&expected));
    }
    Ok(())
}

#[test]
fn protected_subset_round_trips_between_vaults_and_rejects_damage() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut source = Vault::open(&dir.path().join("source.sqlite"))?;
    source.create(MASTER)?;
    source.import(ALL, None)?;
    let expected: Value = serde_json::from_slice(SELECTED).unwrap();
    let ids: Vec<String> = serde_json::from_value(expected["layout"]["allIds"].clone()).unwrap();
    assert_eq!(
        source.export("json", WRONG, None, None).err(),
        Some(Error::Auth)
    );
    let pass = "Separate file password, sample only";
    let mut encrypted = source.export("encrypted", MASTER, Some(pass), Some(&ids))?;
    assert!(encrypted.starts_with(b"PVLTFILE"));
    excludes(
        &encrypted,
        &[MASTER, pass, SEED, "demo-lin", "DEMO_KEY_NOT_REAL"],
    );

    let mut dst = Vault::open(&dir.path().join("restored.sqlite"))?;
    dst.create(WRONG)?;
    assert_eq!(
        dst.import(&encrypted, Some(MASTER)).err(),
        Some(Error::Auth)
    );
    *encrypted.last_mut().unwrap() ^= 1;
    assert!(dst.import(&encrypted, Some(pass)).is_err());
    assert!(dst.list()?.entries.is_empty());
    *encrypted.last_mut().unwrap() ^= 1;
    dst.import(&encrypted, Some(pass))?;
    let exported = dst.export("json", WRONG, None, None)?;
    let restored: Value = serde_json::from_slice(&exported).unwrap();
    assert_eq!(restored["layout"], expected["layout"]);
    assert_eq!(restored["entries"], expected["entries"]);

    // The fixture was encrypted outside this implementation.
    let mut external = Vault::open(&dir.path().join("external.sqlite"))?;
    external.create(MASTER)?;
    external.import(
        include_bytes!("fixtures/transfer/selected.pvault"),
        Some("DEMO-ONLY.2026-fake"),
    )?;
    assert_eq!(external.list()?.layout.all_ids, ids);
    assert_eq!(external.reveal(&ids[0], "totp", MASTER)?, SEED);
    Ok(())
}

#[test]
fn change_master_locks_and_keeps_existing_fields() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rotate.sqlite");
    let mut vault = Vault::open(&path)?;
    vault.create(MASTER)?;
    let state = vault.save(account(), None, None)?;
    let id = &state.layout.all_ids[0];
    let fresh = "New test-only master password";
    assert_eq!(vault.change_master(WRONG, fresh), Err(Error::Auth));
    assert_eq!(vault.change_master(MASTER, "short"), Err(Error::Invalid));
    vault.change_master(MASTER, fresh)?;
    assert_eq!(vault.status(), "locked");
    drop(vault);
    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.unlock(MASTER).err(), Some(Error::Auth));
    vault.unlock(fresh)?;
    assert_eq!(vault.reveal(id, "password", fresh)?, PASSWORD);
    assert_eq!(vault.reveal(id, "totp", fresh)?, SEED);
    Ok(())
}

#[test]
fn interrupted_import_and_stale_writer_leave_no_partial_data() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("conflict.sqlite");
    let mut first = Vault::open(&path)?;
    first.create(MASTER)?;
    let mut second = Vault::open(&path)?;
    second.unlock(MASTER)?;
    let count = std::cell::Cell::new(0);
    let cancelled = first.import_checked(ALL, None, || {
        count.set(count.get() + 1);
        if count.get() >= 3 {
            Err(Error::Locked)
        } else {
            Ok(())
        }
    });
    assert_eq!(cancelled.err(), Some(Error::Locked));
    assert!(first.list()?.entries.is_empty());
    first.save(account(), None, None)?;
    assert_eq!(second.import(ALL, None).err(), Some(Error::Conflict));
    assert_eq!(second.unlock(MASTER)?.entries.len(), 1);
    Ok(())
}

#[test]
fn ordinary_edits_can_fill_an_empty_secret_without_echoing_it() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("daily.db"))?;
    v.create(MASTER)?;
    let mut draft = Draft::default();
    draft.username = "user@example.test".into();
    let id = v.save(draft, None, None)?.layout.all_ids[0].clone();
    v.lock();
    v.unlock(MASTER)?;
    v.favorite(&id, true)?;
    v.sort("favorites", "nameAsc")?;
    let added = v.save(account(), Some(&id), None)?;
    let mut edit = Draft::default();
    edit.name = "ordinary edit".into();
    edit.note = "public note".into();
    let updated = v.save(edit, Some(&id), None)?;
    for state in [added, updated, v.list()?] {
        assert!(state.entries[0].has_totp && state.entries[0].has_password);
        excludes(
            &serde_json::to_vec(&state).unwrap(),
            &["test-only,", TOKEN, SEED, RECOVERY, PRIVATE],
        );
    }
    assert_eq!(v.totp(&id)?.code.len(), 6);
    assert_eq!(v.show(&id, "totp", WRONG).err(), Some(Error::Auth));
    assert!(v.reveal(&id, "totp", MASTER)? == SEED);
    Ok(())
}

#[test]
fn direct_copy_of_same_label_keys_does_not_create_a_grant() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("copy.db"))?;
    v.create(MASTER)?;
    let mut entry = account();
    entry.keys.push(KeyValue {
        label: entry.keys[0].label.clone(),
        value: "second-only".into(),
    });
    let state = v.save(entry, None, None)?;
    let id = &state.layout.all_ids[0];
    for (field, value) in [
        ("key:0", TOKEN),
        ("key:1", "second-only"),
        ("password", PASSWORD),
        ("totp", SEED),
        ("sensitiveNote", PRIVATE),
    ] {
        assert!(v.reveal(id, field, MASTER)? == value);
        assert_eq!(v.reveal(id, field, WRONG).err(), Some(Error::Auth));
        assert_eq!(v.visible_value(id, field, "").err(), Some(Error::Expired));
    }
    Ok(())
}

fn expect_separate_authorization(v: &mut Vault, id: &str) -> Result<()> {
    let ids = [id.to_owned()];
    let version = v.list()?.version;
    assert_eq!(v.remove(id, WRONG).err(), Some(Error::Auth));
    for (format, file_password) in [("json", None), ("csv", None), ("encrypted", Some(MASTER))] {
        assert_eq!(
            v.export(format, WRONG, file_password, Some(&ids)).err(),
            Some(Error::Auth)
        );
    }
    let mut clear = Draft::default();
    clear.clear.push("totp".into());
    let mut remove = Draft::default();
    remove.remove_backups.push(0);
    for edit in [clear, remove] {
        assert_eq!(v.save(edit, Some(id), None).err(), Some(Error::Auth));
    }
    assert_eq!(v.change_master(WRONG, MASTER), Err(Error::Auth));
    assert_eq!(v.save(account(), Some(id), None).err(), Some(Error::Auth));
    v.require_version(&version)
}

#[test]
fn account_scoped_display_is_not_edit_or_export_permission() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("show.db"))?;
    v.create(MASTER)?;
    let ids = v.import(ALL, None)?.state.layout.all_ids;
    let first = &ids[0];
    expect_separate_authorization(&mut v, first)?;
    let grant = v.show(first, "password", MASTER)?;
    assert_eq!(grant.values.len(), 1);
    assert_eq!(
        v.visible_value(first, "password", &grant.token)?,
        "  DEMO,\"only\"  "
    );
    for (id, field) in [(first, "key:0"), (first, "totp"), (&ids[1], "password")] {
        assert_eq!(
            v.visible_value(id, field, &grant.token),
            Err(Error::Expired)
        );
    }
    expect_separate_authorization(&mut v, first)?;
    assert_eq!(v.show(first, "all", WRONG).err(), Some(Error::Auth));
    assert_eq!(
        v.visible_value(first, "password", &grant.token),
        Err(Error::Expired)
    );
    let grant = v.show(first, "all", MASTER)?;
    assert_eq!(grant.values.len(), 7);
    for (name, value) in &grant.values {
        assert_eq!(&v.visible_value(first, name, &grant.token)?, value);
    }
    assert_eq!(
        v.visible_value(first, "backupCodes", &grant.token)?,
        "0012-0034\n0000-0002"
    );
    assert_eq!(
        v.visible_value(first, "key:0", "invalid"),
        Err(Error::Expired)
    );
    assert_eq!(
        v.visible_value(&ids[1], "password", &grant.token),
        Err(Error::Expired)
    );
    expect_separate_authorization(&mut v, first)?;
    v.save(account(), Some(first), Some(MASTER))?;
    assert_eq!(
        v.visible_value(first, "password", &grant.token),
        Err(Error::Expired)
    );
    let grant = v.show(first, "backup:0", MASTER)?;
    assert_eq!(v.visible_value(first, "backup:0", &grant.token)?, RECOVERY);
    assert_eq!(
        v.visible_value(first, "backupCodes", &grant.token),
        Err(Error::Expired)
    );
    v.conceal();
    assert_eq!(
        v.visible_value(first, "backup:0", &grant.token),
        Err(Error::Expired)
    );
    let grant = v.show(first, "all", MASTER)?;
    v.lock();
    assert_eq!(
        v.visible_value(first, "password", &grant.token),
        Err(Error::Locked)
    );
    v.unlock(MASTER)?;
    assert_eq!(
        v.visible_value(first, "password", &grant.token),
        Err(Error::Expired)
    );
    Ok(())
}

#[test]
fn remove_backup_rows_reseals_survivors_and_preserves_status() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("rows.db"))?;
    v.create(MASTER)?;
    let mut doc: Value = serde_json::from_slice(ALL).unwrap();
    doc["entries"][0]["backupCodes"]
        .as_array_mut()
        .unwrap()
        .insert(1, serde_json::json!({"value":"0000-middle","usedAt":null}));
    let id = v
        .import(&serde_json::to_vec(&doc).unwrap(), None)?
        .state
        .layout
        .all_ids[0]
        .clone();
    let mut draft = Draft::default();
    draft.email = "mail@example.test".into();
    draft.remove_backups = vec![1];
    assert_eq!(
        v.save(draft.clone(), Some(&id), Some(WRONG)).err(),
        Some(Error::Auth)
    );
    v.save(draft.clone(), Some(&id), Some(MASTER))?;
    v.lock();
    v.unlock(MASTER)?;
    let export: Value = serde_json::from_slice(&v.export("json", MASTER, None, None)?).unwrap();
    let original: Value = serde_json::from_slice(ALL).unwrap();
    assert_eq!(
        export["entries"][0]["backupCodes"],
        original["entries"][0]["backupCodes"]
    );
    assert_eq!(
        v.reveal(&id, "backupCodes", MASTER)?,
        "0012-0034\n0000-0002"
    );
    let encrypted = v.export("encrypted", MASTER, Some("backup-password"), None)?;
    for (n, bytes, password) in [
        (1, serde_json::to_vec(&export).unwrap(), None),
        (2, encrypted.to_vec(), Some("backup-password")),
    ] {
        let mut restored = Vault::open(&dir.path().join(format!("restore-{n}")))?;
        restored.create(MASTER)?;
        restored.import(&bytes, password)?;
        let codes = restored.show(&id, "backupCodes", MASTER)?;
        assert_eq!(
            restored.visible_value(&id, "backup:1", &codes.token)?,
            "0000-0002"
        );
        let json: Value =
            serde_json::from_slice(&restored.export("json", MASTER, None, None)?).unwrap();
        assert_eq!(
            json["entries"][0]["backupCodes"],
            original["entries"][0]["backupCodes"]
        );
    }
    for indices in [vec![2], vec![0, 0]] {
        draft.remove_backups = indices;
        assert_eq!(
            v.save(draft.clone(), Some(&id), Some(MASTER)).err(),
            Some(Error::Invalid)
        );
    }
    draft.remove_backups = vec![0];
    draft.backup_codes = vec!["0099".into()];
    assert_eq!(
        v.save(draft.clone(), Some(&id), Some(MASTER)).err(),
        Some(Error::Invalid)
    );
    draft.backup_codes.clear();
    v.save(draft.clone(), Some(&id), Some(MASTER))?;
    assert_eq!(v.reveal(&id, "backup:0", MASTER)?, "0000-0002");
    v.save(draft.clone(), Some(&id), Some(MASTER))?;
    assert_eq!(v.list()?.entries[0].backup_count, 0);
    draft.remove_backups.clear();
    draft.backup_codes = vec!["0099".into(), "0001".into()];
    v.save(draft.clone(), Some(&id), None)?;
    draft.backup_codes = vec!["0002".into()];
    v.save(draft, Some(&id), Some(MASTER))?;
    assert_eq!(v.reveal(&id, "backupCodes", MASTER)?, "0002");
    let mut last = Draft::default();
    last.remove_backups = vec![1];
    // Reuse the original dummy record to test removing the last position.
    let mut fresh = Vault::open(&dir.path().join("last"))?;
    fresh.create(MASTER)?;
    fresh.import(ALL, None)?;
    fresh.save(last, Some(&id), Some(MASTER))?;
    assert_eq!(fresh.reveal(&id, "backupCodes", MASTER)?, "0012-0034");
    assert_eq!(v.reveal(&id, "key:0", MASTER)?, "DEMO_KEY_NOT_REAL");
    Ok(())
}

#[test]
fn login_links_survive_full_restore_but_never_include_or_guess_providers() -> Result<()> {
    use vault_core::LoginLink;
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("links.db"))?;
    v.create(MASTER)?;
    let mut site = Draft::default();
    site.email = "user@example.test".into();
    site.urls.push("service.test".into());
    site.keys.push(KeyValue {
        label: "read".into(),
        value: "site-only".into(),
    });
    let site_id = v.save(site.clone(), None, None)?.layout.all_ids[0].clone();
    let provider = v.save(account(), None, None)?.layout.all_ids[1].clone();
    site.login_links.push(LoginLink {
        provider: "GitHub".into(),
        account_id: Some(site_id.clone()),
    });
    site.keys.clear();
    assert_eq!(
        v.save(site.clone(), Some(&site_id), None).err(),
        Some(Error::Invalid)
    );
    site.login_links[0].account_id = Some(provider.clone());
    site.login_links.push(site.login_links[0].clone());
    assert_eq!(
        v.save(site.clone(), Some(&site_id), None).err(),
        Some(Error::Invalid)
    );
    site.login_links.pop();
    site.login_links.push(LoginLink {
        provider: "Custom".into(),
        account_id: None,
    });
    v.save(site, Some(&site_id), None)?;
    let mut renamed = account();
    renamed.name = "GitHub (personal)".into();
    renamed.keys.clear();
    renamed.password.clear();
    renamed.totp.clear();
    renamed.backup_codes.clear();
    renamed.sensitive_note.clear();
    v.save(renamed, Some(&provider), None)?;
    v.lock();
    let state = v.unlock(MASTER)?;
    assert_eq!(
        state.entries[0].login_links[0].account_id.as_ref(),
        Some(&provider)
    );
    assert_eq!(state.entries[1].name, "GitHub (personal)");
    let single = v.export("json", MASTER, None, Some(std::slice::from_ref(&site_id)))?;
    excludes(
        &single,
        &[&provider, PASSWORD, TOKEN, "someone@example.test"],
    );
    let partial: Value = serde_json::from_slice(&single).unwrap();
    assert_eq!(partial["version"], 2);
    assert!(partial["entries"][0]["loginLinks"][0]["accountId"].is_null());
    for format in ["encrypted", "json"] {
        let password = (format == "encrypted").then_some("file-password");
        let bytes = v.export(format, MASTER, password, None)?;
        let mut target = Vault::open(&dir.path().join(format))?;
        target.create(MASTER)?;
        let restored = target.import(&bytes, password)?.state;
        assert_eq!(
            restored.entries[0].login_links[0].account_id.as_ref(),
            Some(&provider)
        );
        assert_eq!(target.import(&bytes, password)?.skipped, 2);
        assert_eq!(target.reveal(&site_id, "key:0", MASTER)?, "site-only");
        let mut conflict = Vault::open(&dir.path().join(format!("conflict-{format}")))?;
        conflict.create(MASTER)?;
        conflict.save(account(), None, None)?;
        let imported = conflict.import(&bytes, password)?;
        assert_eq!(imported.skipped, 1);
        assert!(imported.state.entries[1].login_links[0]
            .account_id
            .is_none());
    }
    v.remove(&provider, MASTER)?;
    v.lock();
    let state = v.unlock(MASTER)?;
    assert_eq!(state.entries.len(), 1);
    assert!(state.entries[0].login_links[0].account_id.is_none());
    assert_eq!(v.reveal(&site_id, "key:0", MASTER)?, "site-only");
    Ok(())
}

#[test]
fn opening_website_resolves_only_a_stored_web_address() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("website.db"))?;
    v.create(MASTER)?;
    let mut draft = account();
    draft.urls = vec![
        "example.test/a?lang=zh#start",
        "http://localhost:8181/a",
        "ftp://example.test/start",
        "https://user@example.test/",
        "custom://test",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let id = v.save(draft, None, None)?.layout.all_ids[0].clone();
    assert_eq!(v.website(&id, 0)?, "https://example.test/a?lang=zh#start");
    assert_eq!(v.website(&id, 1)?, "http://localhost:8181/a");
    for i in 2..=5 {
        assert_eq!(v.website(&id, i), Err(Error::Invalid));
    }
    v.lock();
    assert_eq!(v.website(&id, 0), Err(Error::Locked));
    Ok(())
}

#[test]
fn remove_and_reseal_indexed_fields_without_losing_values() -> Result<()> {
    use vault_core::FieldEdit;
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("fields"))?;
    v.create(MASTER)?;
    let field = |name: &str, value: &str, sensitive, remove| FieldEdit {
        label: name.into(),
        value: value.into(),
        sensitive,
        remove,
    };
    let mut draft = account();
    let multiline = "  0004\n\n 003\r\n ";
    draft.password = multiline.into();
    draft.keys = ["first", "middle", multiline]
        .map(|value| KeyValue {
            label: "same".into(),
            value: value.into(),
        })
        .to_vec();
    draft.field_edits = vec![
        field("first", "ordinary", false, false),
        field("two", TOKEN, true, false),
        field("three", PRIVATE, true, false),
    ];
    let state = v.save(draft, None, None)?;
    let id = &state.layout.all_ids[0];
    assert_eq!(v.reveal(id, "password", MASTER)?, multiline);
    assert_eq!(v.reveal(id, "plain:0", "")?, "ordinary");
    assert!(v.reveal(id, "plain:1", "").is_err());
    excludes(
        &serde_json::to_vec(&state).unwrap(),
        &[TOKEN, PRIVATE, multiline],
    );
    let mut change = Draft::default();
    change.name = "saved".into();
    change.remove_keys = vec![1];
    change.clear = vec!["password".into(), "totp".into(), "sensitiveNote".into()];
    change.field_edits = vec![
        field("first", "", false, true),
        field("two", "", true, false),
        field("now visible", "", false, false),
    ];
    v.show(id, "all", MASTER)?;
    for master in [None, Some(WRONG)] {
        assert!(v.save(change.clone(), Some(id), master).is_err());
    }
    for positions in [vec![1, 1], vec![3]] {
        let mut invalid = change.clone();
        invalid.remove_keys = positions;
        assert!(v.save(invalid, Some(id), Some(MASTER)).is_err());
    }
    let mut invalid = change.clone();
    invalid.password = "conflicting".into();
    assert!(v.save(invalid, Some(id), Some(MASTER)).is_err());
    v.save(change, Some(id), Some(MASTER))?;
    v.lock();
    let state = v.unlock(MASTER)?;
    let a = &state.entries[0];
    assert!(!a.has_password && !a.has_totp && !a.has_sensitive_note);
    assert!(v.totp(id).is_err());
    assert_eq!(v.reveal(id, "field:0", MASTER)?, TOKEN);
    assert_eq!(v.reveal(id, "plain:1", "")?, PRIVATE);
    assert_eq!(v.reveal(id, "key:0", MASTER)?, "first");
    assert_eq!(v.reveal(id, "key:1", MASTER)?, multiline);
    let backup = v.export("encrypted", MASTER, Some(WRONG), None)?;
    let mut dest = Vault::open(&dir.path().join("dest"))?;
    dest.create(MASTER)?;
    let result = dest.import(&backup, Some(WRONG))?;
    let copied = &result.state.layout.all_ids[0];
    assert_eq!(dest.reveal(copied, "key:1", MASTER)?, multiline);
    assert_eq!(dest.reveal(copied, "field:0", MASTER)?, TOKEN);
    Ok(())
}

#[test]
fn confirmation_is_scoped_to_session_state_and_real_disk() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("version");
    let mut first = Vault::open(&path)?;
    first.create(MASTER)?;
    let saved = first.save(account(), None, None)?;
    let id = &saved.layout.all_ids[0];
    let review = &saved.version;
    first.require_version(review)?;
    let mut newer = account();
    newer.backup_codes.swap(0, 1);
    let latest = first.save(newer, Some(id), Some(MASTER))?;
    assert_eq!(first.require_version(review).err(), Some(Error::Conflict));
    let cancel = || Err(Error::Locked);
    assert!(first
        .save_checked(account(), Some(id), Some(MASTER), cancel)
        .is_err());
    assert!(first.change_master_checked(MASTER, WRONG, cancel).is_err());
    assert!(first.remove_checked(id, MASTER, cancel).is_err());
    first.require_version(&latest.version)?;
    assert_eq!(first.reveal(id, "backup:0", MASTER)?, "3344-5566");
    first.lock();
    let reopened = first.unlock(MASTER)?;
    assert!(first.require_version(&latest.version).is_err());
    first.require_version(&reopened.version)?;
    let mut second = Vault::open(&path)?;
    second.unlock(MASTER)?;
    second.favorite(id, true)?;
    assert_eq!(
        first.require_version(&reopened.version).err(),
        Some(Error::Conflict)
    );
    assert_eq!(first.remove(id, MASTER).err(), Some(Error::Conflict));
    assert_eq!(second.list()?.layout.favorite_ids[0], *id);
    Ok(())
}

#[test]
fn review_csv_mapping_conflicts_and_selection() -> Result<()> {
    use vault_core::ImportOutcome::{Done, Review};
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("review"))?;
    let version = v.create(MASTER)?.version;
    let csv = include_bytes!("fixtures/csv/01-chromium.csv");
    let Review(plan) = v.preview_import(&version, csv, None, || Ok(()))? else {
        panic!()
    };
    assert_eq!((plan.total, plan.added), (6, 3));
    assert_eq!(
        plan.issues
            .iter()
            .map(|p| (p.row, p.reason))
            .collect::<Vec<_>>(),
        [(4, "duplicate"), (5, "conflict"), (6, "invalid")]
    );
    excludes(
        &serde_json::to_vec(&plan).unwrap(),
        &["test,only", "TEST_ONLY", "000042", "第一行"],
    );
    assert!(v.list()?.entries.is_empty());
    assert!(v
        .confirm_import(&plan.token, None, &[4], || Ok(()))
        .is_err());
    let Done(done) = v.confirm_import(&plan.token, None, &[5], || Ok(()))? else {
        panic!()
    };
    assert_eq!(done.added, 4);
    assert!(v.confirm_import(&plan.token, None, &[], || Ok(())).is_err());
    let unknown = include_bytes!("fixtures/csv/05-needs-mapping.csv");
    let Review(map) = v.preview_import(&done.state.version, unknown, None, || Ok(()))? else {
        panic!()
    };
    let Review(review) = v.confirm_import(&map.token, map.mapping.as_deref(), &[], || Ok(()))?
    else {
        panic!()
    };
    assert_eq!(review.added, 1);
    assert_eq!(v.list()?.entries.len(), 4);
    let Done(done) = v.confirm_import(&review.token, None, &[], || Ok(()))? else {
        panic!()
    };
    assert_eq!(done.state.entries[4].name, "自定义格式");
    let Review(stale) = v.preview_import(&done.state.version, csv, None, || Ok(()))? else {
        panic!()
    };
    v.favorite(&done.state.layout.all_ids[0], true)?;
    assert!(v
        .confirm_import(&stale.token, None, &[], || Ok(()))
        .is_err());
    let ids = &done.state.layout.all_ids;
    v.favorite(&ids[2], true)?;
    let selected = [ids[0].clone(), ids[2].clone()];
    let bytes = v.export("json", MASTER, None, Some(&selected))?;
    excludes(&bytes, &[&ids[1], "TEST_ONLY_B"]);
    let mut into = Vault::open(&dir.path().join("target"))?;
    into.create(MASTER)?;
    let x = into.save(account(), None, None)?.layout.all_ids[0].clone();
    into.favorite(&x, true)?;
    let state = into.import(&bytes, None)?.state;
    assert_eq!(
        state.layout.all_ids,
        [x.clone(), ids[0].clone(), ids[2].clone()]
    );
    assert_eq!(
        state.layout.favorite_ids,
        [x, ids[0].clone(), ids[2].clone()]
    );
    Ok(())
}

#[test]
fn import_duplicate_pairs_map_links_to_new_ids() -> Result<()> {
    use vault_core::{
        ImportOutcome::{Done, Review},
        LoginLink,
    };
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("pairs"))?;
    v.create(MASTER)?;
    let provider = v.save(account(), None, None)?.layout.all_ids[0].clone();
    let mut site = Draft::default();
    site.login_links.push(LoginLink {
        provider: "GitHub".into(),
        account_id: Some(provider.clone()),
    });
    let s = v.save(site, None, None)?;
    let data = v.export("encrypted", MASTER, Some(WRONG), None)?;
    let Review(plan) = v.preview_import(&s.version, &data, Some(WRONG), || Ok(()))? else {
        panic!()
    };
    let Done(r) = v.confirm_import(&plan.token, None, &[1, 2], || Ok(()))? else {
        panic!()
    };
    assert_eq!(r.added, 2);
    assert_ne!(r.state.layout.all_ids[2], provider);
    assert_eq!(
        r.state.entries[3].login_links[0].account_id.as_ref(),
        Some(&r.state.layout.all_ids[2])
    );
    assert_eq!(
        r.state.entries[1].login_links[0].account_id.as_ref(),
        Some(&provider)
    );
    let Review(plan) = v.preview_import(&r.state.version, &data, Some(WRONG), || Ok(()))? else {
        panic!()
    };
    let Done(r) = v.confirm_import(&plan.token, None, &[2], || Ok(()))? else {
        panic!()
    };
    assert_eq!(r.state.entries[4].login_links[0].account_id, None);
    Ok(())
}

#[test]
fn snapshot_roundtrip_preserves_layout_links_and_previous_master() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut src = Vault::open(&dir.path().join("source"))?;
    src.create(MASTER)?;
    let id = src.save(account(), None, None)?.layout.all_ids[0].clone();
    let mut site = Draft::default();
    site.name = "Hugging Face".into();
    site.login_links.push(vault_core::LoginLink {
        provider: "GitHub".into(),
        account_id: Some(id.clone()),
    });
    let site = src.save(site, None, None)?.layout.all_ids[1].clone();
    src.favorite(&site, true)?;
    src.order("all", vec![site.clone(), id.clone()])?;
    src.sort("all", "nameAsc")?;
    let expected = src.sort("favorites", "updatedDesc")?;
    let image = src.snapshot(&expected.version)?;
    excludes(
        &image,
        &[
            MASTER,
            SEED,
            PASSWORD,
            RECOVERY,
            PRIVATE,
            TOKEN,
            "Hugging Face",
            "GitHub",
        ],
    );
    assert_eq!(src.import(&image, None).err(), Some(Error::UseRestore));
    src.change_master(MASTER, WRONG)?;
    assert_eq!(src.snapshot(&expected.version).err(), Some(Error::Locked));

    let path = dir.path().join("new-device");
    let mut dst = Vault::open(&path)?;
    let review = dst.review_restore(None, None, &image, MASTER, || Ok(()))?;
    assert_eq!(review.accounts, 2);
    assert_eq!(dst.status(), "empty");
    assert_eq!(
        dst.confirm_restore(&review.token, false, || Ok(())),
        Err(Error::Cancelled)
    );
    dst.confirm_restore(&review.token, true, || Ok(()))?;
    assert_eq!(dst.status(), "locked");
    drop(dst);
    let mut dst = Vault::open(&path)?;
    assert_eq!(dst.unlock(WRONG).err(), Some(Error::Auth));
    let actual = dst.unlock(MASTER)?;
    assert_eq!(
        serde_json::to_value(&actual.layout).unwrap(),
        serde_json::to_value(&expected.layout).unwrap()
    );
    assert_eq!(
        actual.entries[0].login_links[0].account_id.as_deref(),
        Some(id.as_str())
    );
    assert_eq!(dst.reveal(&id, "password", MASTER)?, PASSWORD);
    assert_eq!(dst.reveal(&id, "key:0", MASTER)?, TOKEN);
    assert_eq!(dst.reveal(&id, "backup:0", MASTER)?, RECOVERY);
    assert_eq!(dst.reveal(&id, "totp", MASTER)?, SEED);
    Ok(())
}

#[test]
fn restore_authenticates_both_vaults_and_can_roll_back() -> Result<()> {
    use std::cell::Cell;
    let dir = tempdir().unwrap();
    let mut source = Vault::open(&dir.path().join("source"))?;
    source.create(MASTER)?;
    let state = source.import(ALL, None)?.state;
    let bytes = source.snapshot(&state.version)?;
    let path = dir.path().join("current");
    let mut v = Vault::open(&path)?;
    v.create(WRONG)?;
    let current = v.save(account(), None, None)?;
    let version = &current.version;
    let id = &current.layout.all_ids[0];
    let grant = v.show(id, "password", WRONG)?;
    assert_eq!(
        v.review_restore(None, None, &bytes, MASTER, || Ok(()))
            .err(),
        Some(Error::Conflict)
    );
    assert_eq!(
        v.review_restore(Some(version), None, &bytes, MASTER, || Ok(()))
            .err(),
        Some(Error::Auth)
    );
    assert_eq!(
        v.rollback_copy(version, MASTER, || Ok(())).err(),
        Some(Error::Auth)
    );
    let old = v.rollback_copy(version, WRONG, || Ok(()))?;
    let saved = old.bytes().to_vec();
    let permit = v.authorize_restore(old)?;
    let review = v.review_restore(Some(version), Some(&permit), &bytes, MASTER, || Ok(()))?;
    let attempts = Cell::new(0);
    assert_eq!(
        v.confirm_restore(&review.token, true, || {
            attempts.set(attempts.get() + 1);
            if attempts.get() == 2 {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        }),
        Err(Error::Cancelled)
    );
    let mut independent = Vault::open(&path)?;
    assert_eq!(
        independent.unlock(WRONG)?.layout.all_ids,
        current.layout.all_ids
    );
    v.confirm_restore(&review.token, true, || Ok(()))?;
    assert_eq!(v.status(), "locked");
    assert_eq!(
        v.visible_value(id, "password", &grant.token).err(),
        Some(Error::Locked)
    );
    assert_eq!(
        v.confirm_restore(&review.token, true, || Ok(())),
        Err(Error::Conflict)
    );
    assert_eq!(v.unlock(MASTER)?.layout.all_ids, state.layout.all_ids);
    let mut recover = Vault::open(&dir.path().join("isolated"))?;
    let review = recover.review_restore(None, None, &saved, WRONG, || Ok(()))?;
    recover.confirm_restore(&review.token, true, || Ok(()))?;
    assert_eq!(
        recover.unlock(WRONG)?.layout.all_ids,
        current.layout.all_ids
    );
    assert_eq!(recover.reveal(id, "password", WRONG)?, PASSWORD);
    Ok(())
}

#[test]
fn restore_denies_damage_cancellation_and_concurrent_creation() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut src = Vault::open(&dir.path().join("source"))?;
    let state = src.create(MASTER)?;
    let bytes = src.snapshot(&state.version)?;
    let path = dir.path().join("empty");
    let mut v = Vault::open(&path)?;
    let mut invalid = bytes.clone();
    invalid[290] ^= 1;
    for (data, master, expected) in [
        (ALL, MASTER, Error::UseImport),
        (b"PVLTSNP2".as_slice(), MASTER, Error::Unsupported),
        (&bytes[..64], MASTER, Error::BadSnapshot),
        (&bytes, WRONG, Error::BadSnapshot),
        (&invalid, MASTER, Error::BadSnapshot),
        (&bytes[..bytes.len() - 1], MASTER, Error::BadSnapshot),
    ] {
        assert_eq!(
            v.review_restore(None, None, data, master, || Ok(())).err(),
            Some(expected)
        );
        assert_eq!(v.status(), "empty");
    }
    let review = v.review_restore(None, None, &bytes, MASTER, || Ok(()))?;
    v.cancel_restore(&review.token);
    assert_eq!(
        v.confirm_restore(&review.token, true, || Ok(())),
        Err(Error::Conflict)
    );
    let review = v.review_restore(None, None, &bytes, MASTER, || Ok(()))?;
    let mut second = Vault::open(&path)?;
    second.create(WRONG)?;
    assert_eq!(
        v.confirm_restore(&review.token, true, || Ok(())),
        Err(Error::Conflict)
    );
    second.unlock(WRONG)?;
    Ok(())
}

#[test]
fn empty_locked_and_reopened_vaults_enforce_their_own_access_boundaries() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("boundaries.sqlite");
    let mut vault = Vault::open(&path)?;
    for bad in ["", "1234567", "密码本测试用例"] {
        assert_eq!(vault.create(bad).err(), Some(Error::Invalid));
        assert_eq!(vault.status(), "empty");
    }
    vault.create(MASTER)?;
    let saved = vault.save(account(), None, None)?;
    let id = &saved.layout.all_ids[0];
    let grant = vault.show(id, "password", MASTER)?;
    vault.lock();
    assert_eq!(vault.create(WRONG).err(), Some(Error::Conflict));
    assert_eq!(vault.status(), "locked");
    assert_eq!(vault.touch(), Err(Error::Locked));
    assert_eq!(vault.list().err(), Some(Error::Locked));
    assert_eq!(vault.totp(id).err(), Some(Error::Locked));
    assert_eq!(
        vault.show(id, "password", MASTER).err(),
        Some(Error::Locked)
    );
    assert_eq!(
        vault.visible_value(id, "password", &grant.token).err(),
        Some(Error::Locked)
    );
    assert_eq!(vault.save(account(), None, None).err(), Some(Error::Locked));
    assert_eq!(vault.favorite(id, true).err(), Some(Error::Locked));
    assert_eq!(vault.remove(id, MASTER).err(), Some(Error::Locked));
    assert_eq!(vault.snapshot(&saved.version).err(), Some(Error::Locked));
    for format in ["csv", "json", "encrypted"] {
        assert_eq!(
            vault.export(format, MASTER, Some(WRONG), None).err(),
            Some(Error::Locked)
        );
    }

    let reopened = vault.unlock(MASTER)?;
    assert_ne!(reopened.version, saved.version);
    assert_eq!(vault.require_version(&saved.version), Err(Error::Conflict));
    assert_eq!(
        vault.visible_value(id, "password", &grant.token).err(),
        Some(Error::Expired)
    );
    drop(vault);
    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.create(WRONG).err(), Some(Error::Conflict));
    assert_eq!(vault.unlock(WRONG).err(), Some(Error::Auth));
    assert_eq!(vault.status(), "locked");
    let recovered = vault.unlock(MASTER)?;
    assert_eq!(recovered.layout.all_ids, saved.layout.all_ids);
    assert!(recovered.layout.favorite_ids.is_empty());
    assert_eq!(vault.reveal(id, "password", MASTER)?, PASSWORD);
    Ok(())
}
