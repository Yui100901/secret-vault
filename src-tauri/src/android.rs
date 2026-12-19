//! The Android document picker transfers ownership of one descriptor, never paths,
//! vault contents or secrets. Only the Rust command worker calls this plugin.
mod device;
use super::{Bridge, Error, Result, Zeroizing, MAX_FILE};
pub(super) use device::{
    cancel_activities, device_status, open_device, remove_device, scan_camera, seal_device,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    fs::File,
    io::{ErrorKind, Read, Write},
    os::fd::FromRawFd,
    sync::OnceLock,
    time::{Duration, Instant},
};
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    AppHandle, Manager, Wry,
};

static APP: OnceLock<AppHandle> = OnceLock::new();

struct Documents(PluginHandle<Wry>);

pub(super) fn init() -> TauriPlugin<Wry> {
    Builder::new("vault-documents")
        .setup(|app, api| {
            let plugin =
                api.register_android_plugin("com.yui100901.secretvault", "VaultDocumentsPlugin")?;
            app.manage(Documents(plugin));
            let _ = APP.set(app.clone());
            Ok(())
        })
        .build()
}

pub(super) fn open_browser(app: &AppHandle, url: &str) -> Result<()> {
    #[derive(Serialize)]
    struct Website<'a> {
        url: &'a str,
    }
    #[derive(Deserialize)]
    struct Opened {
        opened: bool,
    }
    let window = app.get_webview_window("main").ok_or(Error::Locked)?;
    let result = app
        .state::<Documents>()
        .0
        .run_mobile_plugin_with_webview::<Opened>(window.as_ref(), "openBrowser", Website { url })
        .map_err(|_| Error::Browser)?;
    if result.opened {
        Ok(())
    } else {
        Err(Error::Browser)
    }
}

// JNI exports match MainActivity's instance methods. The Android
// main thread must not wait for file I/O, password verification or the clipboard.
#[no_mangle]
pub extern "system" fn Java_com_yui100901_secretvault_MainActivity_nativeLock(
    _: *mut c_void,
    _: *mut c_void,
) {
    if let Some(app) = APP.get() {
        if let Some(bridge) = app.try_state::<Bridge>() {
            bridge.lock_now(app);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_yui100901_secretvault_MainActivity_nativeBackground(
    _: *mut c_void,
    _: *mut c_void,
    paused: jni::sys::jboolean,
) {
    use super::background::Event;
    if let Some(app) = APP.get() {
        if let Some(bridge) = app.try_state::<Bridge>() {
            bridge.lifecycle(
                app,
                if paused != 0 {
                    Event::Leave
                } else {
                    Event::Return
                },
            );
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_yui100901_secretvault_MainActivity_nativeFocused(
    _: *mut c_void,
    _: *mut c_void,
) {
    if let Some(app) = APP.get() {
        if let Some(bridge) = app.try_state::<Bridge>() {
            bridge.retry_clipboard(app);
        }
    }
}

#[derive(Serialize)]
struct Selection<'a> {
    extension: &'a str,
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Selected {
    Open { fd: i32 },
    Cancelled,
    Locked,
    Invalid,
    Failed,
}

fn choose(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
    extension: &str,
    restoring: bool,
) -> Result<File> {
    bridge.require_input(epoch, restoring)?;
    let window = app.get_webview_window("main").ok_or(Error::Locked)?;
    let docs = app.try_state::<Documents>().ok_or(Error::Io)?;
    let response = docs
        .0
        .run_mobile_plugin_with_webview::<Selected>(
            window.as_ref(),
            "choose",
            Selection { extension },
        )
        .map_err(|_| Error::Io)?;
    let file = match response {
        // SAFETY: the in-process Kotlin plugin returns the result of detachFd()
        // exactly once. This value is never decoded from a WebView request.
        Selected::Open { fd } if fd >= 0 => unsafe { File::from_raw_fd(fd) },
        Selected::Cancelled => return Err(Error::Cancelled),
        Selected::Locked => return Err(Error::Locked),
        Selected::Invalid => return Err(Error::Invalid),
        _ => return Err(Error::Io),
    };
    // Adopt the descriptor before checking the epoch so stale results close it too.
    bridge.require_input(epoch, restoring)?;
    Ok(file)
}

pub(super) fn import_file(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
    restoring: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    let file = choose(app, bridge, epoch, "", restoring)?;
    read_document(file, bridge, epoch, restoring, MAX_FILE)
}

pub(super) fn import_image(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
) -> Result<Zeroizing<Vec<u8>>> {
    let file = choose(app, bridge, epoch, "qr", false)?;
    read_document(file, bridge, epoch, false, super::qr::MAX_IMAGE)
}

fn read_document(
    mut file: File,
    bridge: &Bridge,
    epoch: u64,
    restoring: bool,
    max: u64,
) -> Result<Zeroizing<Vec<u8>>> {
    // Content providers may return a pipe without a meaningful file length.
    let mut bytes = Zeroizing::new(Vec::new());
    let mut chunk = Zeroizing::new([0u8; 64 * 1024]);
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        bridge.require_input(epoch, restoring)?;
        if Instant::now() >= deadline {
            return Err(Error::Io);
        }
        let n = match file.read(&mut chunk[..]) {
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(Error::Io),
        };
        if n == 0 {
            break;
        }
        if bytes.len() + n > max as usize {
            return Err(Error::Invalid);
        }
        bytes.try_reserve(n).map_err(|_| Error::Io)?;
        bytes.extend_from_slice(&chunk[..n]);
    }
    if bytes.is_empty() {
        return Err(Error::Invalid);
    }
    bridge.require_input(epoch, restoring)?;
    Ok(bytes)
}

pub(super) fn export_file(
    app: &AppHandle,
    bridge: &Bridge,
    epoch: u64,
    format: &str,
    bytes: &[u8],
    version: &str,
) -> Result<()> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE {
        return Err(Error::Invalid);
    }
    let extension = match format {
        "encrypted" => "pvault",
        "snapshot" => "svault",
        "json" => "json",
        "csv" => "csv",
        _ => return Err(Error::Unsupported),
    };
    let mut file = choose(app, bridge, epoch, extension, false)?;
    // Never open in truncate mode. Only write a newly created, empty local document.
    let meta = file.metadata().map_err(|_| Error::Io)?;
    if !meta.is_file() || meta.len() != 0 {
        return Err(Error::Invalid);
    }
    let result = (|| {
        for chunk in bytes.chunks(64 * 1024) {
            bridge.require_version(epoch, version)?;
            file.write_all(chunk).map_err(|_| Error::Io)?;
        }
        file.sync_all().map_err(|_| Error::Io)?;
        if format == "snapshot" {
            super::verify_copy(&mut file, bytes)?;
        }
        bridge.require_version(epoch, version)
    })();
    if result.is_err() {
        let _ = file.set_len(0);
        let _ = file.sync_all();
    }
    result
}
