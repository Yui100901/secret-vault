//! Interrupt the actual SQLite writer before COMMIT. Only the child process exits.
//! Neither the captured process output nor the isolated test files are published.
use std::{env, fs, path::Path, process};
use tempfile::tempdir;
use vault_core::{Draft, Error, ImportOutcome::Review, KeyValue, Result, Vault};

const MASTER: &str = "test-only-target-marker";
const OTHER: &str = "test-only-source-marker";
const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const PASSWORD: &str = "example-password-marker";
const KEY: &str = "example-api-marker";
const CODE: &str = "0000-test-recovery-marker";
const NOTE: &str = "example-private-note-marker";
const SOURCE: &[u8] = include_bytes!("fixtures/transfer/all.json");
const DB: &str = "target.sqlite";
const JOURNAL: &str = "target.sqlite-journal";
const EXIT_DURING_WRITE: i32 = 86;

fn check_redaction(bytes: &[u8]) {
    for marker in [
        MASTER,
        OTHER,
        SEED,
        PASSWORD,
        KEY,
        CODE,
        NOTE,
        "DEMO_KEY_NOT_REAL",
    ] {
        assert!(
            !bytes.windows(marker.len()).any(|w| w == marker.as_bytes()),
            "unexpected sensitive data in test output or protected files"
        );
    }
}

fn inspect(dir: &Path) {
    for file in fs::read_dir(dir).unwrap() {
        check_redaction(&fs::read(file.unwrap().path()).unwrap());
    }
}

#[test]
fn revoked_creation_and_layout_changes_leave_no_committed_rows() -> Result<()> {
    let dir = tempdir().unwrap();
    let path = dir.path().join(DB);
    let journal = dir.path().join(JOURNAL);
    // Trigger revocation once SQLite has written pages, before COMMIT.
    let revoke_during_write = || {
        if journal.is_file() {
            Err(Error::Locked)
        } else {
            Ok(())
        }
    };
    let mut vault = Vault::open(&path)?;
    assert_eq!(
        vault.create_checked(OTHER, revoke_during_write).err(),
        Some(Error::Locked)
    );
    assert_eq!(vault.status(), "empty");
    drop(vault);

    let mut vault = Vault::open(&path)?;
    assert_eq!(vault.status(), "empty");
    vault.create(MASTER)?;
    let before = vault.import(SOURCE, None)?.state;
    let mut reversed = before.layout.all_ids.clone();
    reversed.reverse();
    assert_eq!(
        vault
            .favorite_checked(&before.layout.favorite_ids[0], false, revoke_during_write)
            .err(),
        Some(Error::Locked)
    );
    assert_eq!(
        vault
            .order_checked("all", reversed, revoke_during_write)
            .err(),
        Some(Error::Locked)
    );
    assert_eq!(
        vault
            .sort_checked("favorites", "nameAsc", revoke_during_write)
            .err(),
        Some(Error::Locked)
    );
    vault.require_version(&before.version)?;
    drop(vault);

    let after = Vault::open(&path)?.unlock(MASTER)?;
    assert_eq!(before.layout.all_ids, after.layout.all_ids);
    assert_eq!(before.layout.favorite_ids, after.layout.favorite_ids);
    assert_eq!(before.layout.all_mode, after.layout.all_mode);
    assert_eq!(before.layout.favorites_mode, after.layout.favorites_mode);
    Ok(())
}

fn run_child(action: &str) -> Result<()> {
    let check = || {
        // In DELETE journal mode this file exists after the first page write.
        if Path::new(JOURNAL).is_file() {
            process::exit(EXIT_DURING_WRITE);
        }
        Ok(())
    };
    assert!(Path::new(DB).is_file() && !Path::new(JOURNAL).exists());
    let mut v = Vault::open(Path::new(DB))?;
    let state = v.unlock(MASTER)?;
    match action {
        "import" => {
            v.preview_import(&state.version, SOURCE, None, check)?;
        }
        "restore" => {
            let old = v.rollback_copy(&state.version, MASTER, || Ok(()))?;
            fs::write("old.svault", old.bytes()).unwrap();
            let permit = v.authorize_restore(old)?;
            let input = fs::read("new.svault").unwrap();
            let review = v.review_restore(
                Some(&state.version),
                Some(&permit),
                &input,
                OTHER,
                || Ok(()),
            )?;
            v.confirm_restore(&review.token, true, check)?;
        }
        "rotate" => v.change_master_checked(MASTER, OTHER, check)?,
        _ => panic!("unknown test operation"),
    }
    panic!("no transactional checkpoint was reached")
}

#[test]
fn sqlite_recovery_after_exit_during_write() -> Result<()> {
    const VARIABLE: &str = "SECRET_VAULT_TEST_CHILD_OPERATION";
    if let Ok(action) = env::var(VARIABLE) {
        return run_child(&action);
    }
    let dir = tempdir().unwrap();
    let path = dir.path().join(DB);
    let mut src = Vault::open(Path::new(":memory:"))?;
    src.create(OTHER)?;
    let state = src.import(SOURCE, None)?.state;
    fs::write(dir.path().join("new.svault"), src.snapshot(&state.version)?).unwrap();

    let mut v = Vault::open(&path)?;
    v.create(MASTER)?;
    let mut draft = Draft::default();
    draft.name = "Example".into();
    draft.username = "synthetic".into();
    draft.password = PASSWORD.into();
    draft.totp = SEED.into();
    draft.keys.push(KeyValue {
        label: "Sample".into(),
        value: KEY.into(),
    });
    draft.backup_codes.push(CODE.into());
    let id = v.save(draft.clone(), None, None)?.layout.all_ids[0].clone();
    draft.sensitive_note = NOTE.into();
    v.save(draft, Some(&id), Some(MASTER))?;
    let current = v.favorite(&id, true)?;
    check_redaction(&serde_json::to_vec(&current).unwrap());
    let grant = v.show(&id, "all", MASTER)?;
    assert!(v.visible_value(&id, "password", &grant.token)? == PASSWORD);
    v.conceal();
    let expected = v.export("json", MASTER, None, None)?;
    let expected: serde_json::Value = serde_json::from_slice(&expected).unwrap();
    let encrypted = v.export("encrypted", MASTER, Some(OTHER), None)?;
    check_redaction(&encrypted);
    let failure = v
        .preview_import(&current.version, &encrypted, Some(MASTER), || Ok(()))
        .err();
    assert_eq!(failure, Some(Error::Auth));
    check_redaction(&serde_json::to_vec(&failure).unwrap());
    let Review(plan) = v.preview_import(&current.version, &encrypted, Some(OTHER), || Ok(()))?
    else {
        panic!()
    };
    check_redaction(&serde_json::to_vec(&plan).unwrap());
    v.dismiss_import(&plan.token)?;
    assert_eq!(
        v.confirm_import(&plan.token, None, &[1], || Ok(())).err(),
        Some(Error::Conflict)
    );
    v.lock();
    drop(v);

    inspect(dir.path());
    for action in ["import", "restore", "rotate"] {
        // Use a clean starting image for every child. A previous interrupted
        // run can legitimately leave an inert journal with a zeroed header.
        let work = tempdir().unwrap();
        for file in [DB, "new.svault"] {
            fs::copy(dir.path().join(file), work.path().join(file)).unwrap();
        }
        let child = process::Command::new(env::current_exe().unwrap())
            .current_dir(work.path())
            .env(VARIABLE, action)
            .args([
                "--exact",
                "sqlite_recovery_after_exit_during_write",
                "--nocapture",
            ])
            .output()
            .unwrap();
        check_redaction(&child.stdout);
        check_redaction(&child.stderr);
        assert_eq!(child.status.code(), Some(EXIT_DURING_WRITE), "{action}");
        assert!(work.path().join(JOURNAL).is_file());
        inspect(work.path());
        let mut reopened = Vault::open(&work.path().join(DB))?;
        reopened.unlock(MASTER)?;
        let actual: serde_json::Value =
            serde_json::from_slice(&reopened.export("json", MASTER, None, None)?).unwrap();
        assert!(actual["entries"] == expected["entries"] && actual["layout"] == expected["layout"]);
        drop(reopened);
        inspect(work.path());
    }
    Ok(())
}
