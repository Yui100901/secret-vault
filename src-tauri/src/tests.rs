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
    assert!(matches!(
        serde_json::from_value::<Request>(json!({
            "op":"setBackground","master":"demo","version":"v",
            "settings":{"hidePassword":false,"lockSeconds":15}
        })),
        Ok(Request::SetBackground { .. })
    ));
    for request in [
        json!({"op":"setBackground","version":"v","settings":{"hidePassword":false,"lockSeconds":30}}),
        json!({"op":"setBackground","master":"demo","settings":{"hidePassword":true,"lockSeconds":0}}),
        json!({"op":"setBackground","master":"demo","version":"v","settings":{"hidePassword":false,"lockSeconds":301}}),
        json!({"op":"exportFile","format":"json","master":"demo","version":"v"}),
        json!({"op":"remove","id":"target","master":"demo"}),
        json!({"op":"enableDevice","version":"v"}),
        json!({"op":"disableDevice","version":"v","authenticated":true}),
        json!({"op":"unlockDevice","secret":"forged"}),
        json!({"op":"unlockDevice","authenticated":true}),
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

#[cfg(not(target_os = "android"))]
#[test]
fn selected_plaintext_only_reaches_the_confirmed_destination() -> Result<()> {
    const MASTER: &str = "fictional export master";
    let dir = tempfile::tempdir().unwrap();
    let mut v = Vault::open(Path::new(":memory:"))?;
    v.create(MASTER)?;
    let data = include_bytes!("../../crates/vault-core/tests/fixtures/transfer/all.json");
    let state = v.import(data, None)?.state;
    let ids = &state.layout.all_ids[..1];
    for format in ["csv", "json"] {
        let bytes = v.export(format, MASTER, None, Some(ids))?;
        let contains = |s: &str| bytes.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(contains("DEMO,") && !contains("SAMPLE-TWO"));
        assert_eq!(contains("DEMO_KEY_NOT_REAL"), format == "json");
        let path = dir.path().join(format!("selected.{format}"));
        assert_eq!(
            write_new(&path, &bytes, || Err(Error::Cancelled)),
            Err(Error::Cancelled)
        );
        assert!(!path.exists());
        let failed = dir.path().join(format!("failed.{format}"));
        let writes = std::cell::Cell::new(0);
        let result = write_new(&failed, &bytes, || {
            writes.set(writes.get() + 1);
            // Fail at the final check, after syncing the entire plaintext.
            if writes.get() == 3 {
                Err(Error::Locked)
            } else {
                Ok(())
            }
        });
        assert_eq!(result, Err(Error::Locked));
        assert_eq!(failed.metadata().unwrap().len(), 0);
        write_new(&path, &bytes, || Ok(()))?;
        assert!(fs::read(path).unwrap() == *bytes);
    }
    // Two explicitly selected files and two empty interrupted destinations.
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4);
    Ok(())
}

fn test_bridge(path: &Path) -> Bridge {
    Bridge {
        session: Mutex::new(Session {
            vault: Vault::open(path),
            generation: 0,
        }),
        epoch: AtomicU64::new(0),
        view_epoch: AtomicU64::new(1),
        issued: Mutex::new(None),
        background: Mutex::default(),
        clipboard: Mutex::new(None),
        file_operation: Mutex::new(()),
        system_dialog: Mutex::new(()),
        camera_permit: Mutex::new(None),
        closing: AtomicBool::new(false),
    }
}

#[test]
fn overlapping_file_operations_are_refused_without_blocking_revocation() -> Result<()> {
    let bridge = test_bridge(Path::new(":memory:"));
    bridge.run(0, true, |v| v.create("example master"))?;
    let epoch = bridge.current();
    let picker = Request::ImportFile {
        version: "v".into(),
        password: None,
    };
    let guard = bridge.file_guard(&picker)?.unwrap();
    for request in [
        json!({"op":"importFile","version":"v"}),
        json!({"op":"exportFile","version":"v","format":"csv","master":"test","ids":["selected"]}),
        json!({"op":"scanTotp","version":"v"}),
        json!({"op":"scanCamera","version":"v"}),
        json!({"op":"scanFrame","version":"v","width":25,"height":25,"luma":""}),
        json!({"op":"unlockDevice"}),
        json!({"op":"enableDevice","version":"v","master":"fixture"}),
        json!({"op":"snapshot","version":"v"}),
        json!({"op":"prepareRestore","version":"v","master":"test"}),
        json!({"op":"reviewRestore","master":"test"}),
    ] {
        let r = serde_json::from_value::<Request>(request).unwrap();
        assert_eq!(bridge.file_guard(&r).err(), Some(Error::FileBusy));
    }
    assert_eq!(serde_json::to_value(Error::FileBusy).unwrap(), "FILE_BUSY");
    assert!(bridge.file_guard(&Request::Lock)?.is_none());
    bridge.revoke();
    assert_eq!(bridge.require_open(epoch), Err(Error::Locked));
    drop(guard);
    assert!(bridge.file_guard(&picker)?.is_some());
    Ok(())
}

#[cfg(not(target_os = "android"))]
#[test]
fn document_limits_reject_empty_and_oversized_files_before_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("selection");
    fs::write(&path, []).unwrap();
    assert_eq!(read_input(&path).err(), Some(Error::Invalid));
    fs::write(&path, b"sample").unwrap();
    assert_eq!(read_limited(&path, 5).err(), Some(Error::Invalid));
    assert_eq!(&*read_limited(&path, 6).unwrap(), b"sample");
    File::create(&path).unwrap().set_len(MAX_FILE + 1).unwrap();
    assert_eq!(read_input(&path).err(), Some(Error::Invalid));
}

#[test]
fn queued_work_does_not_survive_lock() {
    let dir = tempfile::tempdir().unwrap();
    let bridge = test_bridge(&dir.path().join("test.sqlite"));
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

#[test]
fn pending_copies_recheck_view_and_session_before_writing() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let bridge = test_bridge(&dir.path().join("clipboard.sqlite"));
    bridge.run(0, true, |v| v.create("example master"))?;
    let epoch = bridge.current();
    let mut clipboard = "unrelated".to_owned();
    let mut write = |text: &str| {
        clipboard = text.to_owned();
        Ok(())
    };
    bridge.run(epoch, false, |v| {
        let ticket = bridge.view_epoch.load(Ordering::SeqCst);
        let delayed = bridge.copy(
            epoch,
            v,
            ticket,
            |_| {
                // Blur or cancellation while verification is still running.
                bridge.conceal();
                Ok("obsolete".into())
            },
            &mut write,
        );
        assert_eq!(delayed.err(), Some(Error::Expired));
        let stale = bridge.copy(epoch, v, ticket, |_| panic!("stale operation"), &mut write);
        assert_eq!(stale.err(), Some(Error::Expired));
        Ok(())
    })?;
    assert_eq!(clipboard, "unrelated");
    assert!(bridge.clipboard.lock().unwrap().is_none());

    let ticket = bridge.view_epoch.load(Ordering::SeqCst);
    let locked = bridge.run(epoch, false, |v| {
        bridge.copy(
            epoch,
            v,
            ticket,
            |_| {
                bridge.revoke();
                Ok("obsolete".into())
            },
            |_| panic!("copy survived a lock"),
        )
    });
    assert_eq!(locked.err(), Some(Error::Locked));
    assert!(bridge.clipboard.lock().unwrap().is_none());
    Ok(())
}

#[test]
fn repeated_copy_replaces_the_cleanup_deadline() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let bridge = test_bridge(&dir.path().join("repeat.sqlite"));
    bridge.run(0, true, |v| v.create("example master"))?;
    let epoch = bridge.current();
    let ticket = bridge.view_epoch.load(Ordering::SeqCst);
    let copy = |value: &str| {
        bridge.run(epoch, false, |v| {
            bridge.copy(epoch, v, ticket, |_| Ok(value.to_owned()), |_| Ok(()))
        })
    };
    assert_eq!(CLIP_LIFETIME, Duration::from_secs(30));
    copy("old")?;
    let first_deadline = {
        let mut pending = bridge.clipboard.lock().unwrap();
        let first = pending.as_mut().unwrap();
        first.deadline -= Duration::from_secs(5);
        first.deadline
    };
    copy("new")?;
    let pending = bridge.clipboard.lock().unwrap();
    let next = pending.as_ref().unwrap();
    assert!(!next.due(first_deadline));
    assert!(next.due(next.deadline));
    assert!(next.owns("new"));
    assert!(!next.owns("old"));
    Ok(())
}

// The test adapter owns synthetic secrets in native memory. Production IPC can
// request an OS prompt, but cannot supply an already authenticated result.
#[derive(Default)]
struct TestProvider<'a> {
    material: std::cell::RefCell<Option<(String, Zeroizing<String>)>>,
    next_error: std::cell::Cell<Option<Error>>,
    lock_during_prompt: std::cell::Cell<Option<&'a Bridge>>,
    prompts: std::cell::Cell<u32>,
}

impl device::Provider for TestProvider<'_> {
    fn seal(&self, id: &str, secret: &str) -> Result<String> {
        assert!(self.material.borrow().is_none());
        self.material
            .replace(Some((id.into(), Zeroizing::new(secret.into()))));
        Ok("fixture-envelope".into())
    }
    fn open(&self, id: &str, sealed: &str) -> Result<Zeroizing<String>> {
        self.prompts.set(self.prompts.get() + 1);
        if let Some(bridge) = self.lock_during_prompt.take() {
            // The OS prompt must not own this mutex.
            assert!(bridge.session.try_lock().is_ok());
            bridge.revoke();
        }
        if let Some(err) = self.next_error.take() {
            return Err(err);
        }
        let value = self.material.borrow();
        let (alias, key) = value.as_ref().ok_or(Error::Unsupported)?;
        assert!(alias == id && sealed == "fixture-envelope");
        Ok(key.clone())
    }
    fn remove(&self, id: &str) {
        assert!(self.material.take().is_some_and(|(alias, _)| alias == id));
    }
}

#[test]
fn android_lockouts_deny_the_request_without_creating_a_local_block() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("android-retry.sqlite");
    let bridge = &test_bridge(&path);
    let provider = TestProvider::default();
    let master = Secret("synthetic test master".into());
    let version = bridge.run(0, true, |v| v.create(&master))?.version;
    device::enable(&provider, bridge, bridge.current(), &version, &master)?;
    let epoch = bridge.current();
    for error in [
        Error::DeviceCooldown,
        Error::DeviceCredentialRequired,
        Error::DeviceKeyInvalid,
        Error::Cancelled,
        Error::DeviceCooldown,
    ] {
        provider.next_error.set(Some(error));
        assert_eq!(device::unlock(&provider, bridge, epoch).err(), Some(error));
        assert_eq!(bridge.run(epoch, false, |v| Ok(v.status()))?, "locked");
        assert_eq!(
            bridge
                .run(epoch, false, |v| v.device_binding())?
                .unwrap()
                .failures,
            0
        );
    }
    // Once the OS accepts a new prompt, no extra master-password gate remains.
    let reopened = test_bridge(&path);
    assert!(matches!(
        device::unlock(&provider, &reopened, 0)?,
        Reply::State(_)
    ));
    let epoch = reopened.revoke();
    provider.next_error.set(Some(Error::DeviceCooldown));
    assert_eq!(
        device::unlock(&provider, &reopened, epoch).err(),
        Some(Error::DeviceCooldown)
    );
    reopened.run(epoch, true, |v| v.unlock(&master))?;
    let epoch = reopened.revoke();
    provider
        .next_error
        .set(Some(Error::DeviceCredentialRequired));
    assert_eq!(
        device::unlock(&provider, &reopened, epoch).err(),
        Some(Error::DeviceCredentialRequired)
    );
    assert_eq!(reopened.run(epoch, false, |v| Ok(v.status()))?, "locked");
    assert!(matches!(
        device::unlock(&provider, &reopened, epoch)?,
        Reply::State(_)
    ));
    Ok(())
}

#[test]
fn device_challenge_fallback_persists_and_late_results_never_unlock() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.sqlite");
    let bridge = &test_bridge(&path);
    let provider = TestProvider::default();
    let master = Secret("offline synthetic master".into());
    let version = bridge.run(0, true, |v| v.create(&master))?.version;
    let initial = bridge.current();
    assert_eq!(
        device::enable(
            &provider,
            bridge,
            initial,
            &version,
            &Secret("invalid".into())
        )
        .err(),
        Some(Error::Auth)
    );
    assert_eq!(provider.prompts.get(), 0);
    provider.next_error.set(Some(Error::Cancelled));
    assert_eq!(
        device::enable(&provider, bridge, initial, &version, &master).err(),
        Some(Error::Cancelled)
    );
    assert!(provider.material.borrow().is_none());
    device::enable(&provider, bridge, initial, &version, &master)?;
    let locked = bridge.current();
    provider.lock_during_prompt.set(Some(bridge));
    assert_eq!(
        device::unlock(&provider, bridge, locked).err(),
        Some(Error::Locked)
    );
    let epoch = bridge.current();
    assert_eq!(bridge.run(epoch, false, |v| Ok(v.status()))?, "locked");
    for (expected, reason) in [
        (0, Error::Cancelled),
        (1, Error::Auth),
        (2, Error::Auth),
        (3, Error::Auth),
    ] {
        provider.next_error.set(Some(reason));
        let err = device::unlock(&provider, bridge, epoch).err();
        assert_eq!(
            err,
            Some(if expected == 3 {
                Error::DeviceBlocked
            } else {
                reason
            })
        );
        assert_eq!(
            bridge
                .run(epoch, false, |v| v.device_binding())?
                .unwrap()
                .failures,
            expected
        );
    }
    let reopened = test_bridge(&path);
    let before = provider.prompts.get();
    assert_eq!(
        device::unlock(&provider, &reopened, 0).err(),
        Some(Error::DeviceBlocked)
    );
    assert_eq!(provider.prompts.get(), before);
    assert_eq!(
        reopened.run(0, true, |v| v.unlock("incorrect")).err(),
        Some(Error::Auth)
    );
    assert_eq!(
        device::unlock(&provider, &reopened, 0).err(),
        Some(Error::DeviceBlocked)
    );
    reopened.run(0, true, |v| v.unlock(&master))?;
    let epoch = reopened.revoke();
    provider.next_error.set(Some(Error::DeviceBlocked));
    assert_eq!(
        device::unlock(&provider, &reopened, epoch).err(),
        Some(Error::DeviceBlocked)
    );
    assert!(reopened
        .run(epoch, false, |v| v.device_binding())?
        .unwrap()
        .blocked());
    reopened.run(epoch, true, |v| v.unlock(&master))?;
    let epoch = reopened.revoke();
    let before = provider.prompts.get();
    device::apply_status(&reopened, epoch, "blocked")?;
    device::apply_status(&reopened, epoch, "available")?;
    assert_eq!(
        device::unlock(&provider, &reopened, epoch).err(),
        Some(Error::DeviceBlocked)
    );
    assert_eq!(provider.prompts.get(), before);
    reopened.run(epoch, true, |v| v.unlock(&master))?;
    let epoch = reopened.revoke();
    let Reply::State(state) = &device::unlock(&provider, &reopened, epoch)? else {
        panic!()
    };
    let epoch = reopened.current();
    assert_eq!(
        device::revoke_after(&provider, &reopened, epoch, |v| v.disable_device(
            &state.version,
            "wrong",
            || Ok(())
        ))
        .err(),
        Some(Error::Auth)
    );
    assert!(provider.material.borrow().is_some());
    device::revoke_after(&provider, &reopened, epoch, |v| {
        v.disable_device(&state.version, &master, || Ok(()))
    })?;
    assert!(provider.material.borrow().is_none());
    assert_eq!(
        device::unlock(&provider, &reopened, reopened.current()).err(),
        Some(Error::Unsupported)
    );
    Ok(())
}

#[test]
fn camera_review_is_bound_to_the_open_session_and_saved_once() -> Result<()> {
    let bridge = test_bridge(Path::new(":memory:"));
    let master = "sample camera master";
    let version = bridge.run(0, true, |v| v.create(master))?.version;
    let epoch = bridge.current();
    let rows = include_str!("qr-test.txt").lines().collect::<Vec<_>>();
    let side = rows.len() as u32 * 5;
    let pixels: Vec<u8> = (0..side * side)
        .map(|i| {
            let cell = rows[(i / side / 5) as usize].as_bytes()[(i % side / 5) as usize];
            if cell == b'1' {
                0
            } else {
                255
            }
        })
        .collect();
    let bytes = qr::frame(side, side, &data_encoding::BASE64.encode(&pixels))?.unwrap();
    let content = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(
        review_camera(&bridge, epoch, &version, "https://example.test").err(),
        Some(Error::Invalid)
    );
    let review = review_camera(&bridge, epoch, &version, content)?;
    let public = serde_json::to_string(&review).unwrap();
    assert!(!public.contains("GEZDGNBV") && !public.contains("otpauth:"));
    let Reply::TotpReview(rev) = &review else {
        panic!()
    };
    let token = rev.token.as_deref().unwrap();
    let draft = || {
        let mut item = Draft::default();
        item.name = "Work".into();
        item
    };
    bridge.run(epoch, false, |v| {
        assert!(v.list()?.entries.is_empty());
        let state = v.save_with_qr(token, draft(), None, None, || Ok(()))?;
        assert_eq!(state.entries.len(), 1);
        assert!(state.entries[0].has_totp && !state.entries[0].has_password);
        assert_eq!(v.totp(&state.entries[0].id)?.code.len(), 6);
        assert_eq!(
            v.save_with_qr(token, draft(), None, None, || Ok(())).err(),
            Some(Error::Expired)
        );
        Ok(())
    })?;
    assert_eq!(
        review_camera(&bridge, epoch, &version, content).err(),
        Some(Error::Conflict)
    );
    bridge.revoke();
    assert_eq!(
        review_camera(&bridge, epoch, &version, content).err(),
        Some(Error::Locked)
    );
    Ok(())
}

#[test]
fn camera_permit_is_short_lived_single_use_and_revoked_by_lock() {
    let bridge = test_bridge(Path::new(":memory:"));
    let grant = |started| *bridge.camera_permit.lock().unwrap() = Some((bridge.current(), started));
    assert!(!bridge.take_camera_permission());
    grant(Instant::now());
    assert!(bridge.take_camera_permission());
    assert!(!bridge.take_camera_permission());
    grant(Instant::now() - Duration::from_secs(6));
    assert!(!bridge.take_camera_permission());
    grant(Instant::now());
    bridge.revoke();
    assert!(!bridge.take_camera_permission());
}

#[test]
fn background_opt_out_preserves_only_an_issued_single_password() -> Result<()> {
    let bridge = test_bridge(Path::new(":memory:"));
    let master = "test-only-master";
    let state = bridge.run(0, true, |v| v.create(master))?;
    let ticket = bridge.view_epoch.load(Ordering::SeqCst);
    *bridge.issued.lock().unwrap() = Some((ticket, true));
    bridge.blur();
    assert!(bridge.issued.lock().unwrap().is_none());
    let epoch = bridge.current();
    bridge.run(epoch, true, |v| {
        v.set_background(
            &state.version,
            master,
            vault_core::BackgroundSettings {
                hide_password: false,
                lock_seconds: 30,
            },
            || bridge.check(epoch),
        )
    })?;
    bridge.run(bridge.current(), true, |v| v.unlock(master))?;
    let epoch = bridge.current();
    let ticket = bridge.view_epoch.load(Ordering::SeqCst);
    *bridge.issued.lock().unwrap() = Some((ticket, true));
    bridge.blur();
    bridge.blur();
    assert_eq!(bridge.check_view(ticket), Err(Error::Expired));
    let current = bridge.view_epoch.load(Ordering::SeqCst);
    assert_eq!(*bridge.issued.lock().unwrap(), Some((current, true)));
    assert_eq!(bridge.current(), epoch);
    // Show all, even on a record containing only a password, never qualifies.
    *bridge.issued.lock().unwrap() = Some((current, false));
    bridge.blur();
    assert!(bridge.issued.lock().unwrap().is_none());
    bridge.revoke();
    assert_eq!(bridge.check(epoch), Err(Error::Locked));
    Ok(())
}
