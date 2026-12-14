//! Observe native session boundaries even while the WebView is suspended.
use super::Bridge;
use block2::RcBlock;
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSString,
};
use std::ptr::NonNull;
use tauri::{AppHandle, Manager};

fn register(
    center: &NSNotificationCenter,
    name: &NSString,
    lock: impl Fn() + Send + Sync + 'static,
) {
    let callback = RcBlock::new(move |_: NonNull<NSNotification>| lock());
    // SAFETY: no sender filter or explicit queue. The block is thread-safe and
    // captures only owned state. The center retains it for the app's lifetime.
    unsafe {
        let _observer =
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &callback);
    }
}

pub(super) fn observe(app: &AppHandle) {
    let listen = |center: &NSNotificationCenter, name: &NSString| {
        let app = app.clone();
        register(center, name, move || {
            if let Some(bridge) = app.try_state::<Bridge>() {
                bridge.lock_now(&app);
            }
        });
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: these immutable AppKit constants are available on the deployment target.
    let events = unsafe {
        [
            NSWorkspaceWillSleepNotification,
            NSWorkspaceDidWakeNotification,
            NSWorkspaceScreensDidSleepNotification,
            NSWorkspaceSessionDidResignActiveNotification,
        ]
    };
    for name in events {
        listen(&workspace, name);
    }

    // Locking the console need not sleep the display. A distributed notification
    // can only revoke a session. Never rely on its contents or restore a session.
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    for name in ["com.apple.screenIsLocked", "com.apple.screenIsUnlocked"] {
        listen(&distributed, &NSString::from_str(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn notification_revokes_the_session_after_registration_returns() {
        let center = NSNotificationCenter::new();
        let name = NSString::from_str("com.yui100901.secretvault.test");
        let count = Arc::new(Mutex::new(0));
        let observed = count.clone();
        register(&center, &name, move || *observed.lock().unwrap() += 1);
        // SAFETY: the private center has no other listeners or sender filter.
        unsafe { center.postNotificationName_object(&name, None) };
        assert_eq!(*count.lock().unwrap(), 1);
    }
}
