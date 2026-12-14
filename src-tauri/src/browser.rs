// The IPC caller supplies an account ID and index only. The core returns a
// canonical HTTP(S) URL. Never build a shell command from the stored value.
use tauri::AppHandle;
use vault_core::{Error, Result};

pub(super) fn open(_app: &AppHandle, url: &str) -> Result<()> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(Error::Invalid);
    }
    #[cfg(target_os = "android")]
    {
        super::android::open_browser(_app, url)
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                verb: *const u16,
                file: *const u16,
                args: *const u16,
                cwd: *const u16,
                show: i32,
            ) -> isize;
        }
        use std::ptr::null;
        let target: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: target is NUL-terminated and live for the call. A null verb
        // invokes the registered default handler without a command interpreter.
        let status = unsafe { ShellExecuteW(0, null(), target.as_ptr(), null(), null(), 1) };
        if status > 32 {
            Ok(())
        } else {
            Err(Error::Browser)
        }
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::process::{Command, Stdio};
        let program = if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else {
            "/usr/bin/xdg-open"
        };
        let status = Command::new(program)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| Error::Browser)?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Browser)
        }
    }
    #[cfg(not(any(
        target_os = "android",
        target_os = "windows",
        target_os = "macos",
        target_os = "linux"
    )))]
    {
        Err(Error::Unsupported)
    }
}
