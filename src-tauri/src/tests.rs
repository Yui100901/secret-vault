//! Exercise the native command and file boundaries without a graphical session.
use super::*;
use serde_json::json;

#[test]
fn request_and_response_contract() {
    let request = json!({
        "op":"save","version":"reviewed","draft":{
            "name":"demo","aliases":[],"urls":[],"username":"example",
            "email":"","phone":"","note":"","password":"fixturePassword",
            "keys":[],"totp":"","backupCodes":[],"sensitiveNote":""
        }
    });
    let Request::Save {
        draft, id, master, ..
    } = serde_json::from_value::<Request>(request).unwrap()
    else {
        panic!()
    };
    assert!(id.is_none() && master.is_none());
    let dir = tempfile::tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("local.db")).unwrap();
    v.create("fixture master").unwrap();
    let state = v.save(*draft, None, None).unwrap();
    let reply = serde_json::to_value(Reply::State(state)).unwrap();
    assert!(reply["entries"][0]["hasPassword"].as_bool().unwrap());
    assert!(reply["entries"][0].get("password").is_none());
    assert_eq!(serde_json::to_value(Error::Auth).unwrap(), "AUTH");
    assert!(serde_json::from_value::<Request>(json!({"op":"totp","id":"test","time":1})).is_err());
    assert!(serde_json::from_value::<Request>(json!({"op":"importFile","path":"denied"})).is_err());
    assert!(serde_json::from_value::<Request>(
        json!({"op":"exportFile","format":"json","master":"demo","version":"reviewed","ids":["selected"]})
    )
    .is_ok());
    assert!(serde_json::from_value::<Request>(
        json!({"op":"changeMaster","master":"demo","password":"demo2","version":"reviewed"})
    )
    .is_ok());
    assert!(serde_json::from_value::<Request>(json!({"op":"copyTotp","id":"test"})).is_ok());
    assert!(matches!(
        serde_json::from_value::<Request>(json!({"op":"openWebsite","id":"test","position":1})),
        Ok(Request::OpenWebsite { position: 1, .. })
    ));
    for request in [
        json!({"op":"exportFile","format":"json","master":"demo","version":"v"}),
        json!({"op":"remove","id":"target","master":"demo"}),
        json!({"op":"changeMaster","master":"demo","password":"demo2"}),
        json!({"op":"openWebsite","id":"test","position":0,"url":"https://example.test"}),
        json!({"op":"openWebsite","id":"test","position":-1}),
        json!({"op":"copyVisible","id":"test","field":"password","visible":true}),
        json!({"op":"copyVisible","id":"test","field":"password","token":"bad","expiresAt":100}),
    ] {
        assert!(serde_json::from_value::<Request>(request).is_err());
    }
}

#[test]
fn system_file_limits_and_no_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("file.pvault");
    write_new(&dest, b"demo only", || Ok(())).unwrap();
    assert_eq!(write_new(&dest, b"changed", || Ok(())), Err(Error::Io));
    assert_eq!(&*read_input(&dest).unwrap(), b"demo only");
    assert!(read_input(dir.path()).is_err());
    let interrupted = dir.path().join("interrupted.json");
    let n = std::cell::Cell::new(0);
    assert!(write_new(&interrupted, &vec![1; 70000], || {
        n.set(n.get() + 1);
        if n.get() >= 3 {
            Err(Error::Locked)
        } else {
            Ok(())
        }
    })
    .is_err());
    assert_eq!(std::fs::metadata(interrupted).unwrap().len(), 0);
}

#[test]
fn queued_work_does_not_survive_lock() {
    let dir = tempfile::tempdir().unwrap();
    let bridge = Bridge {
        session: Mutex::new(Session {
            vault: Vault::open(&dir.path().join("test.sqlite")),
            generation: 0,
        }),
        epoch: AtomicU64::new(0),
        view_epoch: AtomicU64::new(1),
        issued: AtomicU64::new(0),
        clipboard: Mutex::new(None),
        closing: AtomicBool::new(false),
    };
    bridge.run(0, true, |v| v.create("fixture-only")).unwrap();
    assert_eq!(bridge.require_open(0), Err(Error::Locked));
    assert!(bridge.require_open(1).is_ok());
    let prior = bridge.current();
    bridge.revoke();
    assert_eq!(bridge.require_open(prior), Err(Error::Locked));
    assert_eq!(bridge.require_open(bridge.current()), Err(Error::Locked));
    // Repeated suspend / resume notifications are harmless. Reopening with a
    // new master-password check never revalidates the old queued request.
    bridge.revoke();
    bridge
        .run(bridge.current(), true, |v| v.unlock("fixture-only"))
        .unwrap();
    assert!(bridge.require_open(bridge.current()).is_ok());
    assert_eq!(
        bridge.run(prior, false, |_| -> Result<()> {
            panic!("stale command was executed");
        }),
        Err(Error::Locked)
    );
    let current = bridge.current();
    let delayed = bridge.run(current, false, |v| {
        let reply = v.list()?;
        bridge.revoke();
        Ok(reply)
    });
    assert_eq!(delayed.err(), Some(Error::Locked));
    assert_eq!(bridge.require_open(bridge.current()), Err(Error::Locked));
}

#[cfg(unix)]
#[test]
fn private_app_directory_and_exports() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("vault");
    fs::create_dir(&data).unwrap();
    fs::set_permissions(&data, fs::Permissions::from_mode(0o755)).unwrap();
    prepare_data_dir(&data).unwrap();
    assert_eq!(data.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    let link = temp.path().join("alias");
    symlink(&data, &link).unwrap();
    assert_eq!(prepare_data_dir(&link), Err(Error::Storage));
    for ext in ["json", "csv", "pvault"] {
        let path = temp.path().join(format!("test.{ext}"));
        write_new(&path, b"fixture-only", || Ok(())).unwrap();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn clipboard_expiry_only_applies_to_the_original_value() {
    let before = Instant::now();
    let clear = PendingClear::new("001234");
    assert!(clear.deadline >= before + CLIP_LIFETIME);
    assert!(clear.owns("001234"));
    assert!(!clear.owns("1234"));
    assert!(!clear.owns("new clipboard contents"));
}

#[cfg(not(target_os = "android"))]
#[test]
fn snapshot_write_is_verified_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("example.db")).unwrap();
    let version = v.create("test-only-master").unwrap().version;
    let bytes = v.snapshot(&version).unwrap();
    let path = dir.path().join("example.svault");
    v.require_version(&version).unwrap();
    write_new(&path, &bytes, || Ok(())).unwrap();
    assert_eq!(write_new(&path, &bytes, || Ok(())), Err(Error::Io));
    assert_eq!(read_input(&path).unwrap().as_slice(), bytes);
    let mut file = File::open(path).unwrap();
    assert_eq!(verify_copy(&mut file, b"wrong length"), Err(Error::Io));
}
