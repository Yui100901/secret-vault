//! Route session transitions and suspend/resume to the same revocation path as
//! the other native platforms. Ordinary focus changes stay with Tauri.
use super::Bridge;
use std::{cell::RefCell, io, rc::Rc};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::RemoteDesktop::{
        WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

// The app has one top-level window. Subclass callbacks always run on the
// installing UI thread, so no Rust pointer needs to cross the Win32 boundary.
thread_local! {
    static ON_LOCK: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

fn revokes(message: u32, event: WPARAM) -> bool {
    // Also revoke on return in case a departure notification was missed.
    match message {
        WM_WTSSESSION_CHANGE => matches!(
            event as u32,
            WTS_SESSION_LOCK
                | WTS_SESSION_UNLOCK
                | WTS_SESSION_LOGOFF
                | WTS_CONSOLE_DISCONNECT
                | WTS_CONSOLE_CONNECT
                | WTS_REMOTE_DISCONNECT
                | WTS_REMOTE_CONNECT
        ),
        WM_POWERBROADCAST => matches!(
            event as u32,
            PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL
        ),
        _ => false,
    }
}

unsafe extern "system" fn session_proc(
    hwnd: HWND,
    message: u32,
    event: WPARAM,
    data: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if revokes(message, event) {
        // Release the borrow before emitting events that can reenter Win32.
        if let Some(lock) = ON_LOCK.with(|slot| slot.borrow().clone()) {
            lock();
        }
    } else if message == WM_NCDESTROY {
        // SAFETY: the subclass and WTS registration refer to this live HWND.
        unsafe {
            RemoveWindowSubclass(hwnd, Some(session_proc), id);
            WTSUnRegisterSessionNotification(hwnd);
        }
        ON_LOCK.with(|slot| slot.take());
    }
    // SAFETY: forward every message unchanged to Tauri's original handler.
    unsafe { DefSubclassProc(hwnd, message, event, data) }
}

fn register(hwnd: HWND, lock: impl Fn() + 'static) -> io::Result<()> {
    // SAFETY: called once on the window's owning thread during setup. Windows
    // broadcasts power changes to top-level windows without extra registration.
    unsafe {
        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
            return Err(io::Error::last_os_error());
        }
        if SetWindowSubclass(hwnd, Some(session_proc), 1, 0) == 0 {
            WTSUnRegisterSessionNotification(hwnd);
            return Err(io::Error::other("Cannot observe Windows session changes"));
        }
    }
    ON_LOCK.with(|slot| slot.replace(Some(Rc::new(lock))));
    Ok(())
}

pub(super) fn observe(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = app
        .get_webview_window("main")
        .ok_or_else(|| io::Error::other("Missing main window"))?
        .hwnd()?;
    let app = app.clone();
    register(hwnd.0, move || {
        if let Some(bridge) = app.try_state::<Bridge>() {
            bridge.lock_now(&app);
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, ptr::null_mut};
    use windows_sys::core::w;

    #[test]
    fn native_window_revokes_on_departure_and_return_but_not_focus_loss() {
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        // SAFETY: an invisible test window owned and destroyed on this thread.
        // Messages go only to this HWND and do not lock or suspend the host.
        unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                w!(""),
                0,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!window.is_null());
            register(window, move || counter.set(counter.get() + 1)).unwrap();
            SendMessageW(window, WM_KILLFOCUS, 0, 0);
            SendMessageW(window, WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE as _, 0);
            assert_eq!(calls.get(), 0);
            for (message, event) in [
                (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
                (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
                (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK),
                (WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT),
                (WM_WTSSESSION_CHANGE, WTS_REMOTE_DISCONNECT),
                (WM_POWERBROADCAST, PBT_APMSUSPEND),
                (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC),
                (WM_POWERBROADCAST, PBT_APMRESUMESUSPEND),
            ] {
                let before = calls.get();
                SendMessageW(window, message, event as _, 0);
                assert_eq!(calls.get(), before + 1);
            }
            assert_ne!(DestroyWindow(window), 0);
        }
        assert!(ON_LOCK.with(|slot| slot.borrow().is_none()));
    }
}
