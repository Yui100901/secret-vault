//! End-to-end transfer checks with the same preview and confirmation API as the app.
//! Fixtures are synthetic. Never print transfer documents or secret values on failure.
use serde_json::{json, Value};
use tempfile::tempdir;
use vault_core::{
    Draft, Error,
    ImportOutcome::{Done, Review},
    Result, Vault,
};

const SOURCE: &str = "source master test only";
const TARGET: &str = "destination master test only";
const FILE: &str = "independent transport test only";
const ALL: &[u8] = include_bytes!("fixtures/transfer/all.json");

fn document(v: &mut Vault, master: &str) -> Result<Value> {
    let mut doc: Value = serde_json::from_slice(&v.export("json", master, None, None)?).unwrap();
    doc.as_object_mut().unwrap().remove("exportedAt");
    Ok(doc)
}

#[test]
fn five_browser_files_classify_fourteen_rows_and_reimport_without_writes() -> Result<()> {
    let expected: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_slice(include_bytes!("fixtures/csv-expected.json")).unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("browser.sqlite");
    let mut v = Vault::open(&path)?;
    v.create(TARGET)?;
    let mut counts = [0_usize; 5];
    let mut files = Vec::new();
    for (filename, classes) in expected {
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/csv")
                .join(filename),
        )
        .unwrap();
        let version = v.list()?.version;
        let mut actual = vec!["new"; classes.len()];
        let outcome = v.preview_import(&version, &bytes, None, || Ok(()))?;
        match outcome {
            Done(result) => {
                // A standard file with no issues needs no extra user confirmation.
                assert_eq!((result.added, result.skipped), (classes.len(), 0));
            }
            Review(plan) => {
                assert_eq!(plan.total, classes.len());
                v.require_version(&version)?;
                if plan.mapping.is_some() {
                    actual.fill("mapping_required");
                    v.dismiss_import(&plan.token)?;
                    v.require_version(&version)?;
                    // A separate vault exercises both confirmation steps.
                    let mut empty = Vault::open(&dir.path().join("mapping.sqlite"))?;
                    let initial = empty.create(TARGET)?;
                    let Review(map) =
                        empty.preview_import(&initial.version, &bytes, None, || Ok(()))?
                    else {
                        panic!()
                    };
                    let Review(rows) =
                        empty.confirm_import(&map.token, map.mapping.as_deref(), &[], || Ok(()))?
                    else {
                        panic!()
                    };
                    empty.require_version(&initial.version)?;
                    let Done(done) = empty.confirm_import(&rows.token, None, &[], || Ok(()))?
                    else {
                        panic!()
                    };
                    assert_eq!(done.added, 1);
                    let doc = document(&mut empty, TARGET)?;
                    let item = &doc["entries"][0];
                    assert!(
                        item["name"] == "自定义格式"
                            && item["username"] == "demo"
                            && item["password"] == "TEST_ONLY_MANUAL"
                            && item["sensitiveNote"] == "自定义列"
                            && item["note"] == ""
                    );
                } else {
                    for item in &plan.issues {
                        actual[item.row - 1] = match item.reason {
                            "duplicate" => "batch_duplicate",
                            reason => reason,
                        };
                    }
                    let Done(result) = v.confirm_import(&plan.token, None, &[], || Ok(()))? else {
                        panic!()
                    };
                    assert_eq!(
                        (result.added, result.skipped),
                        (plan.added, plan.issues.len())
                    );
                }
            }
        }
        assert_eq!(actual, classes);
        for class in actual {
            let i = [
                "new",
                "batch_duplicate",
                "conflict",
                "invalid",
                "mapping_required",
            ]
            .iter()
            .position(|&name| name == class)
            .unwrap();
            counts[i] += 1;
        }
        if classes[0] != "mapping_required" {
            files.push(bytes);
        }
    }
    assert_eq!(counts, [8, 1, 3, 1, 1]);
    let mut edit = Draft::default();
    let state = v.list()?;
    let first = &state.entries[0];
    edit.name = first.name.clone();
    edit.username = first.username.clone();
    edit.urls = first.urls.clone();
    edit.totp = "JBSWY3DPEHPK3PXP".into();
    edit.backup_codes.push("000042".into());
    v.save(edit, Some(&first.id), None)?;
    let version = v.favorite(&first.id, true)?.version;
    let before = document(&mut v, TARGET)?;
    assert!(
        before["entries"][0]["sensitiveNote"] == "第一行\n第二行，含 \"引号\""
            && before["entries"][0]["note"] == ""
            && before["entries"][2]["password"] == "000042"
    );
    for bytes in files {
        let Review(plan) = v.preview_import(&version, &bytes, None, || Ok(()))? else {
            panic!()
        };
        let Done(result) = v.confirm_import(&plan.token, None, &[], || Ok(()))? else {
            panic!()
        };
        assert_eq!((result.added, result.skipped), (0, plan.total));
        v.require_version(&version)?;
    }
    drop(v);
    let mut reopened = Vault::open(&path)?;
    reopened.unlock(TARGET)?;
    assert!(document(&mut reopened, TARGET)? == before);
    Ok(())
}

#[test]
fn mixed_csv_headers_need_confirmation_before_any_fields_are_discarded() -> Result<()> {
    let mut v = Vault::open(std::path::Path::new(":memory:"))?;
    let initial = v.create(TARGET)?;
    // A single recognized username used to trigger automatic import, silently
    // losing a localized password, URL, note and any unrecognized columns.
    let bytes =
        "名称,网址,username,密码,备注,custom\n邮箱,mail.example.test,user, 00042 ,私密,0123";
    let Review(map) = v.preview_import(&initial.version, bytes.as_bytes(), None, || Ok(()))? else {
        panic!("partially recognized headers need review")
    };
    let mut columns = map.mapping.unwrap();
    assert_eq!(columns, ["name", "url", "username", "password", "note", ""]);
    for bad in ["username", "unrecognized"] {
        columns[5] = bad.into();
        assert_eq!(
            v.confirm_import(&map.token, Some(&columns), &[], || Ok(()))
                .err(),
            Some(Error::Invalid)
        );
        v.require_version(&initial.version)?;
    }
    columns[5] = "phone".into();
    let Review(rows) = v.confirm_import(&map.token, Some(&columns), &[], || Ok(()))? else {
        panic!()
    };
    v.require_version(&initial.version)?;
    assert_eq!(rows.added, 1);
    let Done(done) = v.confirm_import(&rows.token, None, &[], || Ok(()))? else {
        panic!()
    };
    assert_eq!(done.added, 1);
    let entry = &document(&mut v, TARGET)?["entries"][0];
    assert!(
        entry["name"] == "邮箱"
            && entry["urls"] == json!(["mail.example.test"])
            && entry["username"] == "user"
            && entry["password"] == " 00042 "
            && entry["sensitiveNote"] == "私密"
            && entry["phone"] == "0123"
    );
    Ok(())
}

#[test]
fn csv_selection_emits_only_the_eligible_row_and_five_browser_columns() -> Result<()> {
    let mut v = Vault::open(std::path::Path::new(":memory:"))?;
    v.create(SOURCE)?;
    let mut source: Value = serde_json::from_slice(&linked()).unwrap();
    let note = "中文, \"普通备注\"\n第二行";
    source["entries"][0]["note"] = json!(note);
    source["entries"][0]["loginLinks"] =
        json!([{"provider":"Example","accountId":source["entries"][1]["id"]}]);
    source["entries"][1]["password"] = Value::Null;
    source["entries"][2]["password"] = json!("no-url");
    let ids = v
        .import(&serde_json::to_vec(&source).unwrap(), None)?
        .state
        .layout
        .all_ids;
    let mut excluded = Draft::default();
    excluded.password = "not-selected".into();
    excluded.urls = vec!["https://other.example.test".into()];
    let state = v.save(excluded, None, None)?;
    assert_eq!(
        v.export("csv", TARGET, None, Some(&ids)).err(),
        Some(Error::Auth)
    );
    assert_eq!(
        v.export("csv", SOURCE, None, Some(&ids[1..])).err(),
        Some(Error::Invalid)
    );
    let bytes = v.export("csv", SOURCE, None, Some(&ids))?;
    let mut reader = csv::Reader::from_reader(bytes.as_slice());
    assert!(reader
        .headers()
        .unwrap()
        .iter()
        .eq(["name", "url", "username", "password", "note"]));
    let mut rows = reader.records();
    assert!(rows.next().unwrap().unwrap().iter().eq([
        "GitHub",
        "https://mail.example.test/",
        "demo-lin",
        "  000042\nsecond line  ",
        note
    ]));
    assert!(rows.next().is_none());
    v.require_version(&state.version)?;
    v.lock();
    assert_eq!(
        v.export("csv", SOURCE, None, Some(&ids)).err(),
        Some(Error::Locked)
    );
    Ok(())
}

#[test]
fn transferring_an_empty_layout_preserves_modes_and_retry_is_a_no_op() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut source = Vault::open(std::path::Path::new(":memory:"))?;
    source.create(SOURCE)?;
    source.sort("all", "updatedDesc")?;
    source.sort("favorites", "nameAsc")?;
    for (format, password) in [("json", None), ("encrypted", Some(FILE))] {
        let data = source.export(format, SOURCE, password, None)?;
        let path = dir.path().join(format);
        let mut target = Vault::open(&path)?;
        let initial = target.create(TARGET)?;
        let Done(result) = target.preview_import(&initial.version, &data, password, || Ok(()))?
        else {
            panic!()
        };
        assert_eq!((result.added, result.skipped), (0, 0));
        assert_ne!(result.state.version, initial.version);
        target.import(&data, password)?;
        target.require_version(&result.state.version)?;
        drop(target);
        let mut reopened = Vault::open(&path)?;
        let layout = reopened.unlock(TARGET)?.layout;
        assert_eq!(layout.all_mode, "updatedDesc");
        assert_eq!(layout.favorites_mode, "nameAsc");
        // Imported modes never replace a populated target's own preferences.
        reopened.import(b"username\nfirst", None)?;
        let existing = reopened.sort("all", "manual")?;
        reopened.import(&data, password)?;
        reopened.require_version(&existing.version)?;
    }
    Ok(())
}

// Two providers share a name and origin, but have different credentials and email addresses.
fn linked() -> Vec<u8> {
    let mut doc: Value = serde_json::from_slice(ALL).unwrap();
    doc["version"] = json!(2);
    doc["entries"][0]["name"] = json!("GitHub");
    doc["entries"][1]["name"] = json!("GitHub");
    doc["entries"][0]["password"] = json!("  000042\nsecond line  ");
    doc["entries"][0]["totp"]["digits"] = json!(8);
    doc["entries"][0]["totp"]["period"] = json!(60);
    doc["entries"][2]["name"] = json!("Hugging Face");
    doc["entries"][2]["loginLinks"] =
        json!([{"provider":"GitHub","accountId":doc["entries"][0]["id"]}]);
    doc["layout"]["allMode"] = json!("updatedDesc");
    doc["layout"]["favoritesMode"] = json!("nameAsc");
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn clock_rollback_preserves_transfer_after_edits_and_provider_removal() -> Result<()> {
    // Fractional seconds must be compared as instants. A trailing 'Z' sorts
    // after '.', even though the whole second precedes the fractional instant.
    let created = "2099-01-01T00:00:00Z";
    let updated = "2099-01-01T00:00:00.125Z";
    let mut doc: Value = serde_json::from_slice(&linked()).unwrap();
    for i in [1, 2] {
        doc["entries"][i]["createdAt"] = json!(created);
        doc["entries"][i]["updatedAt"] = json!(updated);
    }
    let mut source = Vault::open(std::path::Path::new(":memory:"))?;
    source.create(SOURCE)?;
    let ids = source
        .import(&serde_json::to_vec(&doc).unwrap(), None)?
        .state
        .layout
        .all_ids;
    let mut edit = Draft::default();
    edit.username = "edited".into();
    source.save(edit, Some(&ids[1]), None)?;
    source.remove(&ids[0], SOURCE)?;
    let expected = document(&mut source, SOURCE)?;
    assert_eq!(expected["entries"][0]["username"], "edited");
    assert_eq!(
        expected["entries"][1]["loginLinks"][0],
        json!({"provider":"GitHub","accountId":null})
    );
    for i in [0, 1] {
        assert_eq!(expected["entries"][i]["createdAt"], created);
        assert_eq!(expected["entries"][i]["updatedAt"], updated);
    }
    for (format, password) in [("json", None), ("encrypted", Some(FILE))] {
        let bytes = source.export(format, SOURCE, password, None)?;
        let mut target = Vault::open(std::path::Path::new(":memory:"))?;
        target.create(TARGET)?;
        assert_eq!(target.import(&bytes, password)?.added, 2);
        assert!(document(&mut target, TARGET)? == expected);
    }
    Ok(())
}

#[test]
fn transfer_scope_passwords_and_layout_survive_restart() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut src = Vault::open(&dir.path().join("source"))?;
    src.create(SOURCE)?;
    let ids = src.import(&linked(), None)?.state.layout.all_ids;
    let [a, b, c] = ids.as_slice() else { panic!() };
    let subset = [c.clone(), a.clone()]; // Click order must not replace saved order.
    let source = document(&mut src, SOURCE)?;
    let only_site = src.export("json", SOURCE, None, Some(std::slice::from_ref(c)))?;
    let mut site_target = Vault::open(std::path::Path::new(":memory:"))?;
    site_target.create(TARGET)?;
    let imported = site_target.import(&only_site, None)?;
    assert_eq!(imported.added, 1);
    assert!(imported.state.entries[0].login_links[0]
        .account_id
        .is_none());
    let single: Value = serde_json::from_slice(&only_site).unwrap();
    assert!(single["entries"][0]["loginLinks"] == json!([{"provider":"GitHub","accountId":null}]));
    for excluded in [a.as_str(), b, "000042", "SAMPLE-TWO", "DEMO_KEY_NOT_REAL"] {
        assert!(!only_site
            .windows(excluded.len())
            .any(|w| w == excluded.as_bytes()));
    }
    assert_eq!(
        src.export("encrypted", FILE, Some(FILE), Some(&subset))
            .err(),
        Some(Error::Auth)
    );
    for (format, password) in [("json", None), ("encrypted", Some(FILE))] {
        let data = src.export(format, SOURCE, password, Some(&subset))?;
        for existing in [false, true] {
            let path = dir.path().join(format!("{format}-{existing}"));
            let mut dst = Vault::open(&path)?;
            dst.create(TARGET)?;
            let mut all = vec![a.clone(), c.clone()];
            let mut favorites = vec![c.clone(), a.clone()];
            if existing {
                let mut x = Draft::default();
                x.username = "only X".into();
                let id = dst.save(x, None, None)?.layout.all_ids[0].clone();
                dst.favorite(&id, true)?;
                all.insert(0, id.clone());
                favorites.insert(0, id);
            }
            if password.is_some() {
                assert_eq!(dst.import(&data, Some(TARGET)).err(), Some(Error::Auth));
            }
            let imported = dst.import(&data, password)?;
            assert_eq!(imported.added, 2);
            assert_eq!(dst.import(&data, password)?.added, 0);
            dst.require_version(&imported.state.version)?;
            drop(dst);
            let mut dst = Vault::open(&path)?;
            let state = dst.unlock(TARGET)?;
            assert_eq!(state.layout.all_ids, all);
            assert_eq!(state.layout.favorite_ids, favorites);
            assert_eq!(
                state.layout.all_mode,
                if existing { "manual" } else { "updatedDesc" }
            );
            assert_eq!(
                state.layout.favorites_mode,
                if existing { "manual" } else { "nameAsc" }
            );
            let actual = document(&mut dst, TARGET)?;
            assert_eq!(actual["version"], 2);
            let offset = usize::from(existing);
            assert!(actual["entries"][offset] == source["entries"][0]);
            assert!(actual["entries"][offset + 1] == source["entries"][2]);
            assert!(!actual.to_string().contains(b));
        }
    }
    Ok(())
}

#[test]
fn same_name_and_site_only_conflict_with_the_matching_login() -> Result<()> {
    let login = |username: &str, password: &str| {
        let mut draft = Draft::default();
        draft.name = "Work".into();
        draft.urls = vec!["https://work.example.test/login".into()];
        draft.username = username.into();
        draft.password = password.into();
        draft
    };
    let dir = tempdir().unwrap();
    let mut src = Vault::open(&dir.path().join("source"))?;
    src.create(SOURCE)?;
    src.save(login("bob", "incoming-b"), None, None)?;
    let incoming = src
        .save(login("alice", "incoming-a"), None, None)?
        .layout
        .all_ids;
    let source = document(&mut src, SOURCE)?;

    for (format, password) in [("json", None), ("encrypted", Some(FILE))] {
        let data = src.export(format, SOURCE, password, None)?;
        let path = dir.path().join(format);
        let mut dst = Vault::open(&path)?;
        dst.create(TARGET)?;
        dst.save(login("carol", "local-c"), None, None)?;
        let local = dst
            .save(login("alice", "local-a"), None, None)?
            .layout
            .all_ids;
        let version = dst.favorite(&local[1], true)?.version;
        let before = document(&mut dst, TARGET)?;
        let Review(plan) = dst.preview_import(&version, &data, password, || Ok(()))? else {
            panic!("Expected a choice for Alice only")
        };
        assert_eq!((plan.total, plan.added, plan.issues.len()), (2, 1, 1));
        let issue = &plan.issues[0];
        assert_eq!((issue.row, issue.reason), (2, "conflict"));
        assert_eq!(issue.target.as_ref(), Some(&local[1]));
        dst.require_version(&version)?;
        let Done(skipped) = dst.confirm_import(&plan.token, None, &[], || Ok(()))? else {
            panic!()
        };
        assert_eq!((skipped.added, skipped.skipped), (1, 1));
        assert_eq!(&skipped.state.layout.all_ids[2..], &incoming[..1]);

        // Reimport: Bob now matches by ID. Keep only Alice's incoming copy.
        let Review(plan) =
            dst.preview_import(&skipped.state.version, &data, password, || Ok(()))?
        else {
            panic!()
        };
        assert_eq!(
            plan.issues
                .iter()
                .map(|i| (i.row, i.reason))
                .collect::<Vec<_>>(),
            [(1, "sameId"), (2, "conflict")]
        );
        let Done(kept) = dst.confirm_import(&plan.token, None, &[2], || Ok(()))? else {
            panic!()
        };
        assert_eq!((kept.added, kept.skipped), (1, 1));
        drop(dst);
        let mut dst = Vault::open(&path)?;
        let state = dst.unlock(TARGET)?;
        assert_eq!(state.layout.favorite_ids, [local[1].clone()]);
        assert_eq!(state.layout.all_ids, [local, incoming.clone()].concat());
        let after = document(&mut dst, TARGET)?;
        for i in 0..2 {
            assert!(after["entries"][i] == before["entries"][i]);
            assert!(after["entries"][i + 2] == source["entries"][i]);
        }
    }
    Ok(())
}

#[test]
fn same_name_totp_only_accounts_coexist_and_reimport_targets_the_source_id() -> Result<()> {
    let otp = |seed: &str| {
        let mut draft = Draft::default();
        draft.name = "Work".into();
        draft.totp = seed.into();
        draft
    };
    let dir = tempdir().unwrap();
    let mut src = Vault::open(&dir.path().join("source"))?;
    src.create(SOURCE)?;
    let incoming = src.save(otp("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"), None, None)?;
    let id = &incoming.layout.all_ids[0];
    for (format, password) in [("json", None), ("encrypted", Some(FILE))] {
        let data = src.export(format, SOURCE, password, None)?;
        let path = dir.path().join(format);
        let mut dst = Vault::open(&path)?;
        dst.create(TARGET)?;
        let local = dst.save(otp("JBSWY3DPEHPK3PXP"), None, None)?;
        let Done(first) = dst.preview_import(&local.version, &data, password, || Ok(()))? else {
            panic!("A shared display name alone must not block an import")
        };
        assert_eq!((first.added, first.skipped), (1, 0));
        let Review(plan) = dst.preview_import(&first.state.version, &data, password, || Ok(()))?
        else {
            panic!()
        };
        assert_eq!(plan.issues.len(), 1);
        assert_eq!(plan.issues[0].reason, "sameId");
        assert_eq!(plan.issues[0].target.as_ref(), Some(id));
        let Done(retry) = dst.confirm_import(&plan.token, None, &[], || Ok(()))? else {
            panic!()
        };
        assert_eq!((retry.added, retry.skipped), (0, 1));
        dst.require_version(&first.state.version)?;
        drop(dst);
        let mut dst = Vault::open(&path)?;
        let state = dst.unlock(TARGET)?;
        let original = &local.layout.all_ids[0];
        assert_eq!(state.layout.all_ids, [original.clone(), id.clone()]);
        assert!(dst.reveal(original, "totp", TARGET)? == "JBSWY3DPEHPK3PXP");
        assert!(dst.reveal(id, "totp", TARGET)? == "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }
    Ok(())
}

#[test]
fn same_id_beats_same_identity_and_only_new_copies_are_linked() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("target"))?;
    v.create(TARGET)?;
    let data = linked();
    let ids = v.import(&data, None)?.state.layout.all_ids;
    let original = document(&mut v, TARGET)?;
    let version = v.list()?.version;
    let Review(plan) = v.preview_import(&version, &data, None, || Ok(()))? else {
        panic!()
    };
    let Done(result) = v.confirm_import(&plan.token, None, &[1, 3], || Ok(()))? else {
        panic!()
    };
    let added = &result.state.layout.all_ids[3..];
    assert_eq!(added.len(), 2);
    assert_eq!(
        &result.state.layout.favorite_ids[2..],
        [added[1].clone(), added[0].clone()]
    );
    assert_eq!(
        result.state.entries[4].login_links[0].account_id.as_ref(),
        Some(&added[0])
    );
    let after = document(&mut v, TARGET)?;
    for i in 0..3 {
        assert!(after["entries"][i] == original["entries"][i]);
    }
    v.sort("all", "manual")?;
    let mut reordered = result.state.layout.all_ids.clone();
    reordered.swap(0, 3);
    let version = v.order("all", reordered)?.version;
    let Review(plan) = v.preview_import(&version, &data, None, || Ok(()))? else {
        panic!()
    };
    assert_eq!(plan.issues.len(), 3);
    for (i, issue) in plan.issues.iter().enumerate() {
        assert_eq!(issue.reason, "sameId");
        assert_eq!(issue.target.as_ref(), Some(&ids[i]));
    }
    let Done(result) = v.confirm_import(&plan.token, None, &[3], || Ok(()))? else {
        panic!()
    };
    let pending = &result.state.entries[5].login_links[0];
    assert!(pending.provider == "GitHub" && pending.account_id.is_none());
    Ok(())
}

#[test]
fn old_and_new_snapshots_and_a_transfer_keep_separate_passwords() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut source = Vault::open(&dir.path().join("source"))?;
    source.create(SOURCE)?;
    let before = source.import(&linked(), None)?.state;
    let expected = document(&mut source, SOURCE)?;
    let old = source.snapshot(&before.version)?;
    let transfer = source.export("encrypted", SOURCE, Some(FILE), None)?;
    source.change_master(SOURCE, TARGET)?;
    assert_eq!(source.unlock(SOURCE).err(), Some(Error::Auth));
    let after = source.unlock(TARGET)?;
    let new = source.snapshot(&after.version)?;
    for (name, bytes, correct, incorrect) in [
        ("before", old, SOURCE, TARGET),
        ("after", new, TARGET, SOURCE),
    ] {
        let path = dir.path().join(name);
        let mut target = Vault::open(&path)?;
        assert_eq!(
            target
                .review_restore(None, None, &bytes, incorrect, || Ok(()))
                .err(),
            Some(Error::BadSnapshot)
        );
        let review = target.review_restore(None, None, &bytes, correct, || Ok(()))?;
        target.confirm_restore(&review.token, true, || Ok(()))?;
        assert_eq!(target.status(), "locked");
        drop(target);
        let mut reopened = Vault::open(&path)?;
        reopened.unlock(correct)?;
        assert!(document(&mut reopened, correct)? == expected);
    }
    let mut target = Vault::open(&dir.path().join("transfer"))?;
    target.create(TARGET)?;
    assert_eq!(
        target.import(&transfer, Some(SOURCE)).err(),
        Some(Error::Auth)
    );
    target.import(&transfer, Some(FILE))?;
    assert!(document(&mut target, TARGET)? == expected);
    Ok(())
}

#[test]
fn malformed_input_never_enters_mapping_or_writes_to_the_target() -> Result<()> {
    let dir = tempdir().unwrap();
    let data = linked();
    let doc: Value = serde_json::from_slice(&data).unwrap();
    let mut duplicate = doc.clone();
    duplicate["entries"][1]["id"] = doc["entries"][0]["id"].clone();
    let mut no_layout = doc.clone();
    no_layout.as_object_mut().unwrap().remove("layout");
    let mut bad_ref = doc.clone();
    bad_ref["entries"][2]["loginLinks"][0]["accountId"] = doc["entries"][2]["id"].clone();
    let mut dangling = doc.clone();
    dangling["entries"][2]["loginLinks"][0]["accountId"] = json!("f".repeat(32));
    let mut invalid_favorite = doc.clone();
    invalid_favorite["layout"]["favoriteIds"][1] = json!("f".repeat(32));
    // A valid document one byte over the limit, including the BOM.
    let mut large = vec![b' '; 64 * 1024 * 1024 + 1];
    large[..3].copy_from_slice(b"\xef\xbb\xbf");
    large[3..3 + data.len()].copy_from_slice(&data);
    let bad_inputs = [
        data[..data.len() - 1].to_vec(),
        ALL[1..].to_vec(), // Missing opening brace must not prompt CSV mapping.
        serde_json::to_vec(&duplicate).unwrap(),
        serde_json::to_vec(&no_layout).unwrap(),
        serde_json::to_vec(&bad_ref).unwrap(),
        serde_json::to_vec(&dangling).unwrap(),
        serde_json::to_vec(&invalid_favorite).unwrap(),
        serde_json::to_vec_pretty(&doc["entries"]).unwrap(),
        b"PVLTFILE\nusername,password\ninvalid,invalid".to_vec(),
        b"PVLTBROKEN,username,password\ninvalid,invalid,invalid".to_vec(),
        b"PVLTSNP1".to_vec(),
        large,
    ];
    for existing in [false, true] {
        let path = dir.path().join(format!("target-{existing}"));
        let mut v = Vault::open(&path)?;
        v.create(TARGET)?;
        if existing {
            v.import(b"username,password\nuntouched,fixture", None)?;
        }
        let version = v.list()?.version;
        let expected = document(&mut v, TARGET)?;
        for input in &bad_inputs {
            assert!(v.preview_import(&version, input, None, || Ok(())).is_err());
            v.require_version(&version)?;
        }
        let refused = v.preview_import(&version, &data, None, || {
            if dir
                .path()
                .join(format!("target-{existing}-journal"))
                .exists()
            {
                Err(Error::Locked)
            } else {
                Ok(())
            }
        });
        assert_eq!(refused.err(), Some(Error::Locked));
        v.require_version(&version)?;
        drop(v);
        let mut reopened = Vault::open(&path)?;
        reopened.unlock(TARGET)?;
        assert!(document(&mut reopened, TARGET)? == expected);
        assert_eq!(reopened.import(&data, None)?.added, 3);
        assert_eq!(reopened.import(&data, None)?.added, 0);
    }
    Ok(())
}

#[test]
fn conflict_review_cannot_outlive_lock_or_another_writer() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("review.sqlite");
    let mut v = Vault::open(&path)?;
    v.create(TARGET)?;
    let bytes = linked();
    let initial = v.import(&bytes, None)?.state;
    let Review(first) = v.preview_import(&initial.version, &bytes, None, || Ok(()))? else {
        panic!()
    };
    v.lock();
    let fresh = v.unlock(TARGET)?;
    assert_eq!(
        v.confirm_import(&first.token, None, &[1, 3], || Ok(()))
            .err(),
        Some(Error::Conflict)
    );
    let Review(second) = v.preview_import(&fresh.version, &bytes, None, || Ok(()))? else {
        panic!()
    };
    let mut other = Vault::open(&path)?;
    other.unlock(TARGET)?;
    other.favorite(&fresh.layout.all_ids[1], true)?;
    let expected = document(&mut other, TARGET)?;
    assert_eq!(
        v.confirm_import(&second.token, None, &[1, 3], || Ok(()))
            .err(),
        Some(Error::Conflict)
    );
    drop((v, other));
    let mut reopened = Vault::open(&path)?;
    reopened.unlock(TARGET)?;
    assert!(document(&mut reopened, TARGET)? == expected);
    Ok(())
}

#[test]
fn replacing_a_vault_requires_a_current_backup_and_uncancelled_review() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join("target");
    let mut source = Vault::open(std::path::Path::new(":memory:"))?;
    source.create(SOURCE)?;
    let src = source.import(&linked(), None)?.state;
    let snapshot = source.snapshot(&src.version)?;
    let mut target = Vault::open(&path)?;
    target.create(TARGET)?;
    let version = target.import(ALL, None)?.state.version;
    let original = document(&mut target, TARGET)?;

    // Cancelling the backup or source review must never authorize replacement.
    let cancelled = target.rollback_copy(&version, TARGET, || Err(Error::Cancelled));
    assert_eq!(cancelled.err(), Some(Error::Cancelled));
    let backup = target.rollback_copy(&version, TARGET, || Ok(()))?;
    let permit = target.authorize_restore(backup)?;
    target.cancel_restore(&permit);
    assert_eq!(
        target
            .review_restore(Some(&version), Some(&permit), &snapshot, SOURCE, || Ok(()))
            .err(),
        Some(Error::Auth)
    );
    let backup = target.rollback_copy(&version, TARGET, || Ok(()))?;
    let permit = target.authorize_restore(backup)?;
    assert_eq!(
        target
            .review_restore(Some(&version), Some(&permit), &snapshot, TARGET, || Ok(()))
            .err(),
        Some(Error::BadSnapshot)
    );
    let plan =
        target.review_restore(Some(&version), Some(&permit), &snapshot, SOURCE, || Ok(()))?;
    target.cancel_restore(&plan.token);
    assert_eq!(
        target.confirm_restore(&plan.token, true, || Ok(())),
        Err(Error::Conflict)
    );
    target.require_version(&version)?;
    assert!(document(&mut target, TARGET)? == original);

    // Another writer changes only a list mode after the replacement preview.
    // The previously saved backup no longer represents the latest target.
    let backup = target.rollback_copy(&version, TARGET, || Ok(()))?;
    let permit = target.authorize_restore(backup)?;
    let plan =
        target.review_restore(Some(&version), Some(&permit), &snapshot, SOURCE, || Ok(()))?;
    let mut other = Vault::open(&path)?;
    other.unlock(TARGET)?;
    other.sort("favorites", "updatedDesc")?;
    let latest = document(&mut other, TARGET)?;
    assert_eq!(
        target.confirm_restore(&plan.token, true, || Ok(())),
        Err(Error::Conflict)
    );
    drop((target, other));
    let mut reopened = Vault::open(&path)?;
    assert_eq!(reopened.unlock(SOURCE).err(), Some(Error::Auth));
    reopened.unlock(TARGET)?;
    assert!(document(&mut reopened, TARGET)? == latest);
    Ok(())
}
