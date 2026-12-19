//! Local IPC boundary. Native file paths and clipboard reads never enter the WebView.
#[cfg(target_os = "android")]
mod android;
mod background;
mod browser;
mod device;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac_device;
#[cfg(target_os = "macos")]
mod macos;
mod qr;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_device;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    ops::Deref,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(not(target_os = "android"))]
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
#[cfg(not(target_os = "android"))]
use tauri_plugin_dialog::DialogExt;
use vault_core::{Code, Draft, Error, ImportOutcome, Result, State, Vault};
use zeroize::{Zeroize, Zeroizing};

const MAX_FILE: u64 = 64 * 1024 * 1024 + 77;
const CLIP_LIFETIME: Duration = Duration::from_secs(30);

#[derive(Deserialize, Serialize)]
#[serde(transparent)]
struct Secret(String);

impl Deref for Secret {
    type Target = str;
    fn deref(&self) -> &str {
        self.0.as_str()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Request {
    Status,
    DeviceStatus,
    UnlockDevice {},
    EnableDevice {
        version: String,
        master: Secret,
    },
    DisableDevice {
        version: String,
        master: Secret,
    },
    Create {
        master: Secret,
    },
    Unlock {
        master: Secret,
    },
    SetBackground {
        version: String,
        master: Secret,
        settings: vault_core::BackgroundSettings,
    },
    ChangeMaster {
        version: String,
        master: Secret,
        password: Secret,
    },
    List,
    Touch,
    Lock,
    ReviewTotp {
        id: Option<String>,
        input: Secret,
    },
    ScanTotp {
        version: String,
        id: Option<String>,
    },
    PrepareCamera {
        version: String,
    },
    ScanCamera {
        version: String,
    },
    ScanFrame {
        version: String,
        width: u32,
        height: u32,
        luma: Secret,
    },
    DismissTotp {
        token: String,
    },
    Save {
        #[serde(rename = "totpToken")]
        totp_token: Option<String>,
        version: String,
        draft: Box<Draft>,
        id: Option<String>,
        master: Option<Secret>,
    },
    Remove {
        version: String,
        id: String,
        master: Secret,
    },
    Favorite {
        id: String,
        enabled: bool,
    },
    Order {
        view: String,
        ids: Vec<String>,
    },
    Sort {
        view: String,
        mode: String,
    },
    OpenWebsite {
        id: String,
        position: usize,
    },
    Conceal,
    CopyVisible {
        id: String,
        field: String,
        token: String,
    },
    Reveal {
        id: String,
        field: String,
        master: Secret,
    },
    Copy {
        id: String,
        field: String,
        master: Secret,
    },
    Totp {
        id: String,
    },
    CopyTotp {
        id: String,
    },
    Snapshot {
        version: String,
    },
    PrepareRestore {
        version: String,
        master: Secret,
    },
    ReviewRestore {
        version: Option<String>,
        permit: Option<String>,
        master: Secret,
    },
    CancelRestore {
        token: String,
    },
    ConfirmRestore {
        token: String,
        confirmed: bool,
    },
    ConfirmImport {
        token: String,
        mapping: Option<Vec<String>>,
        keep: Vec<usize>,
    },
    DismissImport {
        token: String,
    },
    ImportFile {
        version: String,
        password: Option<Secret>,
    },
    ExportFile {
        version: String,
        format: String,
        master: Secret,
        password: Option<Secret>,
        ids: Vec<String>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum Reply {
    Status(&'static str),
    State(State),
    Device(device::Status),
    Revealed(vault_core::ViewGrant),
    Code(Code),
    TotpReview(vault_core::TotpReview),
    Permit(String),
    Restore(vault_core::RestoreReview),
    Imported(ImportOutcome),
    Done,
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Self::Code(code) = self {
            code.code.zeroize();
        }
    }
}

struct Session {
    generation: u64,
    vault: Result<Vault>,
}

struct PendingClear {
    deadline: Instant,
    digest: Zeroizing<[u8; 32]>,
    #[cfg(target_os = "android")]
    retry_on_focus: bool,
}

impl PendingClear {
    fn new(text: &str) -> Self {
        Self {
            deadline: Instant::now() + CLIP_LIFETIME,
            digest: Zeroizing::new(Sha256::digest(text.as_bytes()).into()),
            #[cfg(target_os = "android")]
            retry_on_focus: false,
        }
    }

    fn due(&self, now: Instant) -> bool {
        now >= self.deadline
    }

    fn owns(&self, text: &str) -> bool {
        let current = Zeroizing::<[u8; 32]>::new(Sha256::digest(text.as_bytes()).into());
        *current == *self.digest
    }
}

struct Bridge {
    session: Mutex<Session>,
    // A lock request revokes queued work before it waits for any blocking task.
    epoch: AtomicU64,
    // Revoke queued view/copy requests without waiting for password verification.
    view_epoch: AtomicU64,
    // Only an already issued single-password grant may survive focus loss.
    issued: Mutex<Option<(u64, bool)>>,
    background: Mutex<background::Background>,
    clipboard: Mutex<Option<PendingClear>>,
    file_operation: Mutex<()>,
    system_dialog: Mutex<()>,
    camera_permit: Mutex<Option<(u64, Instant)>>,
    closing: AtomicBool,
}

fn prepare_data_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|_| Error::Storage)?;
        // WebKit may create the directory first. Never follow a substituted symlink.
        let meta = dir.symlink_metadata().map_err(|_| Error::Storage)?;
        if !meta.is_dir() {
            return Err(Error::Storage);
        }
        if meta.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
                .map_err(|_| Error::Storage)?;
        }
    }
    #[cfg(not(unix))]
    fs::create_dir_all(dir).map_err(|_| Error::Storage)?;
    Ok(())
}

impl Bridge {
    fn new(app: &AppHandle) -> Self {
        let vault = (|| {
            let dir = app
                .path()
                .app_local_data_dir()
                .map_err(|_| Error::Storage)?;
            #[cfg(target_os = "android")]
            let dir = dir.join("no_backup");
            prepare_data_dir(&dir)?;
            Vault::open(&dir.join("vault.sqlite3"))
        })();
        Self {
            session: Mutex::new(Session {
                generation: 0,
                vault,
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

    fn current(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    // A permission callback may run on the UI thread. Never block it on
    // the vault. Only a recent scan request in the same session may proceed.
    fn take_camera_permission(&self) -> bool {
        self.camera_permit
            .try_lock()
            .ok()
            .and_then(|mut p| p.take())
            .is_some_and(|(epoch, started)| {
                self.check(epoch).is_ok() && started.elapsed() < Duration::from_secs(5)
            })
    }

    fn revoke_locked(&self, policy: &mut background::Background) -> u64 {
        policy.reset(None);
        self.epoch.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
    }

    fn revoke(&self) -> u64 {
        self.revoke_locked(&mut self.background.lock().unwrap())
    }

    // Never wait for a KDF, a file picker or a clipboard callback on the UI thread.
    fn lock_now(&self, app: &AppHandle) {
        self.finish_lock(app, self.revoke());
    }

    fn finish_lock(&self, app: &AppHandle, epoch: u64) {
        use tauri::Emitter;
        if epoch != self.current() {
            return;
        }
        device::cancel(app);
        if let Ok(mut session) = self.session.try_lock() {
            if epoch != self.current() {
                return;
            }
            if let Ok(vault) = &mut session.vault {
                vault.lock();
            }
        }
        let _ = app.emit_to("main", "vault-locked", ());
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(bridge) = app.try_state::<Bridge>() {
                // If the expiry thread owned the session during try_lock, finish
                // dropping the keys here. Never revoke a newer unlock.
                if let Ok(mut session) = bridge.session.lock() {
                    if epoch == bridge.current() && session.generation != epoch {
                        if let Ok(vault) = &mut session.vault {
                            vault.lock();
                        }
                        session.generation = epoch;
                    }
                }
                if epoch == bridge.current() {
                    bridge.clear_clipboard(&app, true);
                }
            }
        });
    }

    fn conceal(&self) {
        self.invalidate_view(false);
    }

    fn invalidate_view(&self, keep_password: bool) {
        let mut issued = self.issued.lock().unwrap();
        let old = self.view_epoch.fetch_add(1, Ordering::SeqCst);
        // Cancel pending copies and authorizations even in the opt-out case.
        // Only move forward the ticket of an existing single-password grant.
        if keep_password && *issued == Some((old, true)) {
            *issued = Some((old.wrapping_add(1), true));
            return;
        }
        *issued = None;
        drop(issued);
        if let Ok(mut session) = self.session.try_lock() {
            if let Ok(vault) = &mut session.vault {
                vault.conceal();
            }
        }
    }
    fn check_view(&self, ticket: u64) -> Result<()> {
        if self.view_epoch.load(Ordering::SeqCst) != ticket
            || self.background.lock().unwrap().away()
        {
            return Err(Error::Expired);
        }
        Ok(())
    }

    fn check(&self, generation: u64) -> Result<()> {
        if self.closing.load(Ordering::SeqCst)
            || self.background.lock().unwrap().expired()
            || generation != self.current()
        {
            return Err(Error::Locked);
        }
        Ok(())
    }

    fn run<T>(
        &self,
        generation: u64,
        transition: bool,
        op: impl FnOnce(&mut Vault) -> Result<T>,
    ) -> Result<T> {
        let mut session = self.session.lock().map_err(|_| Error::Storage)?;
        let now = self.current();
        if session.generation != now {
            session.vault.as_mut().map_err(|e| *e)?.lock();
            session.generation = now;
        }
        self.check(generation)?;
        let vault = session.vault.as_mut().map_err(|e| *e)?;
        let reply = op(vault);
        if self.check(generation).is_err() {
            vault.lock();
            return Err(Error::Locked);
        }
        if transition && reply.is_ok() {
            let mut policy = self.background.lock().unwrap();
            if policy.expired() {
                vault.lock();
                return Err(Error::Locked);
            }
            let next = generation.wrapping_add(1);
            if self
                .epoch
                .compare_exchange(generation, next, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                vault.lock();
                return Err(Error::Locked);
            }
            policy.reset(vault.background_settings());
            session.generation = next;
        }
        reply
    }

    // Exempt only the actual native dialog from desktop focus-based locking.
    // Scanning frames and processing files must not suppress the deadline.
    fn dialog<T>(&self, show: impl FnOnce() -> Result<T>) -> Result<T> {
        let _guard = self.system_dialog.try_lock().map_err(|_| Error::FileBusy)?;
        show()
    }

    // Only one picker and its buffers may be live at a time. This mutex
    // never blocks a lock, conceal, or session expiry while the picker is open.
    fn file_guard(&self, request: &Request) -> Result<Option<std::sync::MutexGuard<'_, ()>>> {
        match request {
            Request::ScanTotp { .. }
            | Request::ScanCamera { .. }
            | Request::ScanFrame { .. }
            | Request::UnlockDevice {}
            | Request::EnableDevice { .. }
            | Request::DisableDevice { .. }
            | Request::ImportFile { .. }
            | Request::ExportFile { .. }
            | Request::Snapshot { .. }
            | Request::PrepareRestore { .. }
            | Request::ReviewRestore { .. } => {
                self.file_operation
                    .try_lock()
                    .map(Some)
                    .map_err(|e| match e {
                        std::sync::TryLockError::WouldBlock => Error::FileBusy,
                        std::sync::TryLockError::Poisoned(_) => Error::Io,
                    })
            }
            _ => Ok(None),
        }
    }

    fn require_version(&self, epoch: u64, version: &str) -> Result<()> {
        self.run(epoch, false, |v| v.require_version(version))
    }

    fn require_open(&self, generation: u64) -> Result<()> {
        self.require_input(generation, false)
    }

    fn require_input(&self, generation: u64, restoring: bool) -> Result<()> {
        self.run(generation, false, |vault| {
            let status = vault.status();
            if status == "open" || (restoring && status == "empty") {
                Ok(())
            } else {
                Err(Error::Locked)
            }
        })
    }

    fn copy(
        &self,
        generation: u64,
        vault: &mut Vault,
        ticket: u64,
        value: impl FnOnce(&mut Vault) -> Result<String>,
        write: impl FnOnce(&str) -> Result<()>,
    ) -> Result<Reply> {
        let mut pending = self.clipboard.lock().map_err(|_| Error::Io)?;
        self.check(generation)?;
        if vault.status() != "open" {
            return Err(Error::Locked);
        }
        self.check_view(ticket)?;
        let secret = Secret(value(vault)?);
        self.check_view(ticket)?;
        self.check(generation)?;
        write(&secret)?;
        *pending = Some(PendingClear::new(&secret));
        Ok(Reply::Done)
    }

    fn tick(&self, app: &AppHandle) {
        self.lifecycle(app, background::Event::Tick);
        if let Ok(mut session) = self.session.try_lock() {
            if let Ok(vault) = &mut session.vault {
                vault.status();
            }
        }
        self.clear_clipboard(app, false);
    }

    // Never read the clipboard on the event loop. A newer write from this app
    // resets the timer. Another app's changed contents must be left untouched.
    fn clear_clipboard(&self, app: &AppHandle, force: bool) {
        let Ok(mut pending) = self.clipboard.lock() else {
            return;
        };
        if !force
            && !pending
                .as_ref()
                .is_some_and(|clip| clip.due(Instant::now()))
        {
            return;
        }
        #[cfg(target_os = "android")]
        if pending.as_ref().is_some_and(|clip| clip.retry_on_focus) {
            return;
        }
        if let Some(clip) = pending.take() {
            let cleared = Self::clear_if_matches(app, &clip);
            #[cfg(target_os = "android")]
            if cleared.is_err() {
                // Android can deny reads after switching apps. Keep only the digest.
                *pending = Some(PendingClear {
                    retry_on_focus: true,
                    ..clip
                });
            }
            let _ = cleared;
        }
    }

    fn clear_if_matches(app: &AppHandle, clip: &PendingClear) -> Result<()> {
        let text = Zeroizing::new(app.clipboard().read_text().map_err(|_| Error::Io)?);
        if clip.owns(&text) {
            app.clipboard().clear().map_err(|_| Error::Io)?;
        }
        Ok(())
    }

    #[cfg(target_os = "android")]
    fn retry_clipboard(&self, app: &AppHandle) {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let Some(bridge) = app.try_state::<Bridge>() else {
                return;
            };
            let Ok(mut pending) = bridge.clipboard.lock() else {
                return;
            };
            if let Some(clip) = pending.take_if(|clip| clip.retry_on_focus) {
                let _ = Self::clear_if_matches(&app, &clip);
            }
        });
    }
}

#[cfg(not(target_os = "android"))]
fn pick_input(app: &AppHandle, snapshot: bool) -> Result<PathBuf> {
    let formats: &[&str] = if snapshot {
        &["svault"]
    } else {
        &["pvault", "json", "csv"]
    };
    app.dialog()
        .file()
        .add_filter("Secret Vault", formats)
        .blocking_pick_file()
        .ok_or(Error::Cancelled)?
        .into_path()
        .map_err(|_| Error::Unsupported)
}

#[cfg(not(target_os = "android"))]
fn pick_output(app: &AppHandle, format: &str) -> Result<PathBuf> {
    let extension = match format {
        "encrypted" => "pvault",
        "snapshot" => "svault",
        "json" => "json",
        "csv" => "csv",
        _ => return Err(Error::Unsupported),
    };
    let mut path = app
        .dialog()
        .file()
        .add_filter("Secret Vault", &[extension])
        .set_file_name(format!("secret-vault.{extension}"))
        .blocking_save_file()
        .ok_or(Error::Cancelled)?
        .into_path()
        .map_err(|_| Error::Unsupported)?;
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return Err(Error::Invalid);
    }
    Ok(path)
}

#[cfg(not(target_os = "android"))]
fn read_input(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    read_limited(path, MAX_FILE)
}

#[cfg(not(target_os = "android"))]
fn read_limited(path: &Path, max: u64) -> Result<Zeroizing<Vec<u8>>> {
    if !fs::metadata(path).map_err(|_| Error::Io)?.is_file() {
        return Err(Error::Invalid);
    }
    let mut file = File::open(path).map_err(|_| Error::Io)?;
    let meta = file.metadata().map_err(|_| Error::Io)?;
    if !meta.is_file() || !(1..=max).contains(&meta.len()) {
        return Err(Error::Invalid);
    }
    let len = meta.len() as usize;
    let mut bytes = Zeroizing::new(Vec::new());
    bytes.try_reserve_exact(len).map_err(|_| Error::Io)?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes).map_err(|_| Error::Io)?;
    // Reject a file that grew after the metadata check.
    let mut end = Zeroizing::new([0u8]);
    if file.read(&mut end[..]).map_err(|_| Error::Io)? != 0 {
        return Err(Error::Invalid);
    }
    Ok(bytes)
}

#[cfg(not(target_os = "android"))]
fn write_new(path: &Path, bytes: &[u8], check: impl Fn() -> Result<()>) -> Result<()> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE {
        return Err(Error::Invalid);
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut opts, 0);
    check()?;
    let mut file = opts.open(path).map_err(|_| Error::Io)?;
    let result = (|| {
        for chunk in bytes.chunks(64 * 1024) {
            check()?;
            file.write_all(chunk).map_err(|_| Error::Io)?;
        }
        file.sync_all().map_err(|_| Error::Io)?;
        if bytes.starts_with(b"PVLTSNP1") {
            verify_copy(&mut file, bytes)?;
        }
        check()
    })();
    if result.is_err() {
        // Truncate the handle we created, never unlink a potentially substituted path.
        let _ = file.set_len(0);
        let _ = file.sync_all();
    }
    result
}

fn verify_copy(file: &mut std::fs::File, bytes: &[u8]) -> Result<()> {
    use std::io::{Read, Seek};
    file.rewind().map_err(|_| Error::Io)?;
    if file.metadata().map_err(|_| Error::Io)?.len() != bytes.len() as u64 {
        return Err(Error::Io);
    }
    let mut buf = [0; 16384];
    for chunk in bytes.chunks(buf.len()) {
        file.read_exact(&mut buf[..chunk.len()])
            .map_err(|_| Error::Io)?;
        if &buf[..chunk.len()] != chunk {
            return Err(Error::Io);
        }
    }
    Ok(())
}

fn save_snapshot(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
    version: &str,
    bytes: &[u8],
) -> Result<()> {
    #[cfg(target_os = "android")]
    {
        android::export_file(app, bridge, epoch, "snapshot", bytes, version)
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = bridge.dialog(|| pick_output(app, "snapshot"))?;
        write_new(&path, bytes, || bridge.require_version(epoch, version))
    }
}

fn review_camera(bridge: &Bridge, epoch: u64, version: &str, input: &str) -> Result<Reply> {
    bridge.run(epoch, false, |v| {
        v.require_version(version)?;
        v.review_totp(None, input, true).map(Reply::TotpReview)
    })
}

fn dispatch(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
    ticket: u64,
    request: Request,
) -> Result<Reply> {
    let _file_guard = bridge.file_guard(&request)?;
    let request = match request {
        Request::DeviceStatus => return device::status(app, bridge, epoch),
        Request::UnlockDevice {} => return device::unlock(app, bridge, epoch),
        Request::EnableDevice { version, master } => {
            let reply = device::enable(app, bridge, epoch, &version, &master)?;
            bridge.clear_clipboard(app, true);
            return Ok(reply);
        }
        Request::DisableDevice { version, master } => {
            let reply = device::revoke_after(app, bridge, epoch, |v| {
                v.disable_device(&version, &master, || bridge.check(epoch))
            })?;
            bridge.clear_clipboard(app, true);
            return Ok(reply);
        }
        Request::SetBackground {
            version,
            master,
            settings,
        } => {
            bridge.run(epoch, true, |v| {
                v.set_background(&version, &master, settings, || bridge.check(epoch))
            })?;
            bridge.clear_clipboard(app, true);
            return Ok(Reply::Done);
        }
        Request::ChangeMaster {
            version,
            master,
            password,
        } => {
            let reply = device::revoke_after(app, bridge, epoch, |v| {
                v.require_version(&version)?;
                v.change_master_checked(&master, &password, || bridge.check(epoch))
            })?;
            bridge.clear_clipboard(app, true);
            return Ok(reply);
        }
        Request::ConfirmRestore { token, confirmed } => {
            let reply = device::revoke_after(app, bridge, epoch, |v| {
                v.confirm_restore(&token, confirmed, || bridge.check(epoch))
            })?;
            bridge.clear_clipboard(app, true);
            return Ok(reply);
        }
        Request::ScanCamera { version } => {
            bridge.require_version(epoch, &version)?;
            #[cfg(target_os = "android")]
            {
                let payload = android::scan_camera(app)?;
                return review_camera(bridge, epoch, &version, &payload);
            }
            #[cfg(not(target_os = "android"))]
            return Err(Error::Unsupported);
        }
        Request::ScanFrame {
            version,
            width,
            height,
            luma,
        } => {
            bridge.require_open(epoch)?;
            let Some(bytes) = qr::frame(width, height, &luma)? else {
                bridge.check(epoch)?;
                return Ok(Reply::Done);
            };
            let input = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid)?;
            return review_camera(bridge, epoch, &version, input);
        }
        Request::ScanTotp { version, id } => {
            bridge.require_version(epoch, &version)?;
            #[cfg(target_os = "android")]
            let bytes = android::import_image(app, bridge, epoch)?;
            #[cfg(not(target_os = "android"))]
            let bytes = {
                let path = bridge.dialog(|| {
                    app.dialog()
                        .file()
                        .add_filter("QR", &["png", "jpg", "jpeg"])
                        .blocking_pick_file()
                        .ok_or(Error::Cancelled)?
                        .into_path()
                        .map_err(|_| Error::Unsupported)
                })?;
                bridge.require_open(epoch)?;
                read_limited(&path, qr::MAX_IMAGE)?
            };
            bridge.require_open(epoch)?;
            let decoded = qr::decode(&bytes)?;
            drop(bytes);
            let input = std::str::from_utf8(&decoded).map_err(|_| Error::Invalid)?;
            return bridge.run(epoch, false, |v| {
                v.require_version(&version)?;
                v.review_totp(id.as_deref(), input, true)
                    .map(Reply::TotpReview)
            });
        }
        Request::OpenWebsite { id, position } => {
            let url = bridge.run(epoch, false, |v| v.website(&id, position))?;
            bridge.require_open(epoch)?;
            browser::open(app, &url)?;
            return Ok(Reply::Done);
        }
        Request::Snapshot { version } => {
            let bytes = bridge.run(epoch, false, |v| v.snapshot(&version))?;
            save_snapshot(app, bridge, epoch, &version, &bytes)?;
            return Ok(Reply::Done);
        }
        Request::PrepareRestore { version, master } => {
            let copy = bridge.run(epoch, false, |v| {
                v.rollback_copy(&version, &master, || bridge.check(epoch))
            })?;
            drop(master);
            save_snapshot(app, bridge, epoch, &version, copy.bytes())?;
            return bridge.run(epoch, false, |v| {
                v.authorize_restore(copy).map(Reply::Permit)
            });
        }
        Request::ReviewRestore {
            version,
            permit,
            master,
        } => {
            bridge.require_input(epoch, true)?;
            #[cfg(target_os = "android")]
            let bytes = android::import_file(app, bridge, epoch, true)?;
            #[cfg(not(target_os = "android"))]
            let bytes = {
                let path = bridge.dialog(|| pick_input(app, true))?;
                bridge.require_input(epoch, true)?;
                read_input(&path)?
            };
            return bridge.run(epoch, false, |v| {
                v.review_restore(
                    version.as_deref(),
                    permit.as_deref(),
                    &bytes,
                    &master,
                    || bridge.check(epoch),
                )
                .map(Reply::Restore)
            });
        }
        Request::ImportFile { version, password } => {
            bridge.require_version(epoch, &version)?;
            #[cfg(target_os = "android")]
            let bytes = android::import_file(app, bridge, epoch, false)?;
            #[cfg(not(target_os = "android"))]
            let bytes = {
                let path = bridge.dialog(|| pick_input(app, false))?;
                bridge.require_open(epoch)?;
                read_input(&path)?
            };
            return bridge.run(epoch, false, |v| {
                v.preview_import(&version, &bytes, password.as_deref(), || {
                    bridge.check(epoch)
                })
                .map(Reply::Imported)
            });
        }
        Request::ExportFile {
            version,
            format,
            master,
            password,
            ids,
        } => {
            bridge.require_version(epoch, &version)?;
            #[cfg(not(target_os = "android"))]
            let path = bridge.dialog(|| pick_output(app, &format))?;
            let bytes = bridge.run(epoch, false, |v| {
                v.require_version(&version)?;
                let bytes = v.export(&format, &master, password.as_deref(), Some(&ids))?;
                v.require_version(&version)?;
                Ok(bytes)
            })?;
            drop((master, password));
            #[cfg(target_os = "android")]
            android::export_file(app, bridge, epoch, &format, &bytes, &version)?;
            #[cfg(not(target_os = "android"))]
            write_new(&path, &bytes, || bridge.require_version(epoch, &version))?;
            return Ok(Reply::Done);
        }
        other => other,
    };
    let transition = matches!(request, Request::Unlock { .. } | Request::Create { .. });
    let write = |text: &str| app.clipboard().write_secret(text).map_err(|_| Error::Io);
    bridge.run(epoch, transition, |v| match request {
        Request::Status => Ok(Reply::Status(v.status())),
        Request::PrepareCamera { version } => {
            if cfg!(target_os = "android") {
                return Err(Error::Unsupported);
            }
            v.require_version(&version)?;
            *bridge.camera_permit.lock().map_err(|_| Error::Io)? = Some((epoch, Instant::now()));
            Ok(Reply::Done)
        }
        Request::Create { master } => v
            .create_checked(&master, || bridge.check(epoch))
            .map(Reply::State),
        Request::Unlock { master } => v.unlock(&master).map(Reply::State),
        Request::CancelRestore { token } => {
            v.cancel_restore(&token);
            Ok(Reply::Done)
        }
        Request::ConfirmImport {
            token,
            mapping,
            keep,
        } => v
            .confirm_import(&token, mapping.as_deref(), &keep, || bridge.check(epoch))
            .map(Reply::Imported),
        Request::DismissImport { token } => {
            v.dismiss_import(&token)?;
            Ok(Reply::Done)
        }
        Request::List => v.list().map(Reply::State),
        Request::Lock => {
            v.lock();
            bridge.clear_clipboard(app, true);
            Ok(Reply::Done)
        }
        Request::Touch => {
            v.touch()?;
            Ok(Reply::Done)
        }
        Request::ReviewTotp { id, input } => v
            .review_totp(id.as_deref(), &input, false)
            .map(Reply::TotpReview),
        Request::DismissTotp { token } => {
            v.dismiss_totp(&token);
            Ok(Reply::Done)
        }
        Request::Save {
            version,
            draft,
            id,
            master,
            totp_token,
        } => {
            v.require_version(&version)?;
            let check = || bridge.check(epoch);
            match totp_token {
                Some(token) => {
                    v.save_with_qr(&token, *draft, id.as_deref(), master.as_deref(), check)
                }
                None => v.save_checked(*draft, id.as_deref(), master.as_deref(), check),
            }
            .map(Reply::State)
        }
        Request::Remove {
            version,
            id,
            master,
        } => {
            v.require_version(&version)?;
            v.remove_checked(&id, &master, || bridge.check(epoch))
                .map(Reply::State)
        }
        Request::Favorite { id, enabled } => v
            .favorite_checked(&id, enabled, || bridge.check(epoch))
            .map(Reply::State),
        Request::Order { view, ids } => v
            .order_checked(&view, ids, || bridge.check(epoch))
            .map(Reply::State),
        Request::Sort { view, mode } => v
            .sort_checked(&view, &mode, || bridge.check(epoch))
            .map(Reply::State),
        Request::Reveal { id, field, master } => {
            bridge.check_view(ticket)?;
            let value = v.show(&id, &field, &master)?;
            let mut issued = bridge.issued.lock().unwrap();
            if bridge.check_view(ticket).is_err() {
                v.conceal();
                return Err(Error::Expired);
            }
            *issued = Some((ticket, field == "password"));
            if v.status() != "open" {
                return Err(Error::Locked);
            }
            Ok(Reply::Revealed(value))
        }
        Request::CopyVisible { id, field, token } => {
            if !bridge
                .issued
                .lock()
                .unwrap()
                .is_some_and(|(issued, _)| issued == ticket)
            {
                return Err(Error::Expired);
            }
            bridge.copy(
                epoch,
                v,
                ticket,
                |v| v.visible_value(&id, &field, &token),
                write,
            )
        }
        Request::Copy { id, field, master } => {
            bridge.check_view(ticket)?;
            let mut text = Secret(v.reveal(&id, &field, &master)?);
            drop(master);
            bridge.copy(
                epoch,
                v,
                ticket,
                move |_| Ok(std::mem::take(&mut text.0)),
                write,
            )
        }
        Request::Totp { id } => v.totp(&id).map(Reply::Code),
        Request::CopyTotp { id } => {
            // Sample the current period after waiting for any clipboard cleanup.
            bridge.copy(epoch, v, ticket, |v| v.totp(&id).map(|c| c.code), write)
        }
        Request::OpenWebsite { .. }
        | Request::DeviceStatus
        | Request::UnlockDevice {}
        | Request::EnableDevice { .. }
        | Request::DisableDevice { .. }
        | Request::SetBackground { .. }
        | Request::ChangeMaster { .. }
        | Request::ConfirmRestore { .. }
        | Request::ScanFrame { .. }
        | Request::ScanCamera { .. }
        | Request::PrepareRestore { .. }
        | Request::ReviewRestore { .. }
        | Request::Snapshot { .. }
        | Request::Conceal
        | Request::ScanTotp { .. }
        | Request::ImportFile { .. }
        | Request::ExportFile { .. } => Err(Error::Invalid),
    })
}

#[tauri::command]
async fn vault(app: AppHandle, webview: tauri::Webview, request: Request) -> Result<Reply> {
    if webview.label() != "main" || webview.window().label() != "main" {
        return Err(Error::Locked);
    }
    let bridge = app.state::<Bridge>();
    if matches!(request, Request::Conceal) {
        bridge.conceal();
        return Ok(Reply::Done);
    }
    let ticket = if matches!(request, Request::Reveal { .. }) {
        bridge
            .view_epoch
            .fetch_add(1, Ordering::SeqCst)
            .wrapping_add(1)
    } else {
        bridge.view_epoch.load(Ordering::SeqCst)
    };
    let epoch = if matches!(request, Request::Lock) {
        let epoch = bridge.revoke();
        device::cancel(&app);
        epoch
    } else {
        bridge.current()
    };
    tauri::async_runtime::spawn_blocking(move || {
        dispatch(&app, &app.state::<Bridge>(), epoch, ticket, request)
    })
    .await
    .map_err(|_| Error::Storage)?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().on_permission_request(|webview, kind| {
        use tauri::webview::{PermissionKind, PermissionResponse};
        if cfg!(target_os = "android")
            || webview.label() != "main"
            || !matches!(kind, PermissionKind::Camera)
            || !webview
                .try_state::<Bridge>()
                .is_some_and(|b| b.take_camera_permission())
        {
            return PermissionResponse::Deny;
        }
        if cfg!(target_os = "linux") {
            // WebKitGTK delegates the permission decision to the embedding app.
            PermissionResponse::Allow
        } else {
            PermissionResponse::Default
        }
    });
    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    let result = builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let handle = app.handle().clone();
            app.manage(Bridge::new(&handle));
            #[cfg(target_os = "android")]
            handle.plugin(android::init())?;
            #[cfg(target_os = "macos")]
            macos::observe(&handle);
            #[cfg(target_os = "windows")]
            windows::observe(&handle)?;
            #[cfg(target_os = "linux")]
            linux::observe(&handle);
            thread::Builder::new()
                .name("vault-expiry".into())
                .spawn(move || loop {
                    thread::sleep(Duration::from_secs(1));
                    let bridge = handle.state::<Bridge>();
                    if bridge.closing.load(Ordering::SeqCst) {
                        break;
                    }
                    bridge.tick(&handle);
                })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let Some(bridge) = window.try_state::<Bridge>() else {
                return;
            };
            #[cfg(target_os = "android")]
            if matches!(event, WindowEvent::Focused(false)) {
                // A permission sheet can blur without leaving the activity.
                bridge.blur();
            }
            #[cfg(not(target_os = "android"))]
            match event {
                WindowEvent::Focused(false) => {
                    // File pickers and native authentication have their own
                    // authorization checks and remain subject to idle expiry.
                    if bridge.system_dialog.try_lock().is_err() {
                        bridge.blur();
                    } else {
                        bridge.lifecycle(window.app_handle(), background::Event::Leave);
                    }
                }
                WindowEvent::Focused(true) => {
                    bridge.lifecycle(window.app_handle(), background::Event::Return);
                }
                _ => {}
            }
            let destroyed = matches!(event, WindowEvent::Destroyed);
            if destroyed {
                bridge.closing.store(true, Ordering::SeqCst);
            }
            let lock = destroyed || matches!(event, WindowEvent::CloseRequested { .. });
            #[cfg(target_os = "ios")]
            let lock = lock || matches!(event, WindowEvent::Suspended);
            if lock {
                bridge.revoke();
                device::cancel(window.app_handle());
                if let Ok(mut session) = bridge.session.try_lock() {
                    if let Ok(vault) = &mut session.vault {
                        vault.lock();
                    }
                }
            }
            #[cfg(target_os = "macos")]
            if destroyed {
                // This is a single-window vault. Reopening must create a locked session.
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![vault])
        .run(tauri::generate_context!());
    if result.is_err() {
        eprintln!("Secret Vault could not start.");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
