//! System events on both X11 and Wayland. Focus changes stay on the separate
//! conceal-only path. No D-Bus notification can grant access to the vault.
use super::Bridge;
use gio::{
    glib::{variant::ObjectPath, Variant},
    prelude::ToVariant,
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, SignalSubscription,
};
use std::{cell::RefCell, collections::HashMap};
use tauri::{AppHandle, Manager};

const LOGIN: &str = "org.freedesktop.login1";
const ROOT: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const GNOME: &str = "org.gnome.ScreenSaver";
const SCREEN_SAVER: &str = "org.freedesktop.ScreenSaver";

thread_local! {
    // GIO unsubscribes on drop. Keep these on the GTK thread where we also
    // register the callbacks, independently of WebView focus and visibility.
    static WATCHES: RefCell<Vec<SignalSubscription>> = const { RefCell::new(Vec::new()) };
}

fn should_lock(interface: &str, member: &str, args: &Variant) -> bool {
    match (interface, member) {
        // Revoke again on resume in case the process was frozen before sleep.
        (MANAGER, "PrepareForSleep" | "PrepareForShutdown") => args.is::<(bool,)>(),
        (SESSION, "Lock" | "Unlock") => args.is::<()>(),
        (GNOME | SCREEN_SAVER, "ActiveChanged") => args.get::<(bool,)>() == Some((true,)),
        (PROPERTIES, "PropertiesChanged") => {
            type Changes = (String, HashMap<String, Variant>, Vec<String>);
            if !args.is::<Changes>() {
                return false;
            }
            let Some((target, values, invalidated)) = args.get::<Changes>() else {
                return false;
            };
            target == SESSION
                && (values.get("LockedHint").and_then(Variant::get) == Some(true)
                    || values.get("Active").and_then(Variant::get) == Some(false)
                    || invalidated
                        .iter()
                        .any(|key| matches!(key.as_str(), "LockedHint" | "Active")))
        }
        _ => false,
    }
}

fn watch(app: &AppHandle, bus: &DBusConnection, sender: &str, interface: &str, path: Option<&str>) {
    let app = app.clone();
    let subscription = bus.subscribe_to_signal(
        Some(sender),
        Some(interface),
        None,
        path,
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            if should_lock(signal.interface_name, signal.signal_name, signal.parameters) {
                if let Some(bridge) = app.try_state::<Bridge>() {
                    bridge.lock_now(&app);
                }
            }
        },
    );
    WATCHES.with(|slots| slots.borrow_mut().push(subscription));
}

pub(super) fn observe(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.with_webview(|webview| {
            use webkit2gtk::{SettingsExt, WebViewExt};
            if let Some(settings) = webview.inner().settings() {
                settings.set_enable_media_stream(true);
            }
        });
    }
    // The session bus and logind are independent. A missing desktop service
    // must not disable the other source or block startup on a headless system.
    let desktop = app.clone();
    gio::bus_get(BusType::Session, Cancellable::NONE, move |result| {
        let Ok(bus) = result else {
            eprintln!("Secret Vault: desktop lock notifications unavailable.");
            return;
        };
        for service in [GNOME, SCREEN_SAVER] {
            watch(&desktop, &bus, service, service, None);
        }
    });
    let app = app.clone();
    gio::bus_get(BusType::System, Cancellable::NONE, move |result| {
        let Ok(bus) = result else {
            eprintln!("Secret Vault: system sleep and session notifications unavailable.");
            return;
        };
        watch(&app, &bus, LOGIN, MANAGER, Some(ROOT));
        // Resolve the actual logind object rather than reacting to another
        // user's session. "auto" also works for apps launched by systemd --user.
        let connection = bus.clone();
        bus.call(
            Some(LOGIN),
            ROOT,
            MANAGER,
            "GetSession",
            Some(&("auto",).to_variant()),
            None,
            DBusCallFlags::NONE,
            3000,
            Cancellable::NONE,
            move |reply| {
                let Some((path,)) = reply.ok().and_then(|v| v.get::<(ObjectPath,)>()) else {
                    eprintln!("Secret Vault: logind session notifications unavailable.");
                    return;
                };
                for interface in [SESSION, PROPERTIES] {
                    watch(&app, &connection, LOGIN, interface, Some(path.as_str()));
                }
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_switch_and_sleep_events_revoke_even_on_short_absences() {
        let args = ().to_variant();
        assert!(should_lock(SESSION, "Lock", &args));
        assert!(should_lock(SESSION, "Unlock", &args));
        for active in [true, false] {
            let state = (active,).to_variant();
            assert!(should_lock(MANAGER, "PrepareForSleep", &state));
            for desktop in [GNOME, SCREEN_SAVER] {
                assert_eq!(should_lock(desktop, "ActiveChanged", &state), active);
            }
        }
        assert!(!should_lock(SESSION, "Focused", &args));
        assert!(!should_lock(GNOME, "ActiveChanged", &args));
    }

    #[test]
    fn only_relevant_logind_properties_revoke_the_session() {
        let changed = |target: &str, key: &str, value: bool| {
            let fields = HashMap::from([(key, value.to_variant())]);
            let args = (target, fields, Vec::<String>::new()).to_variant();
            should_lock(PROPERTIES, "PropertiesChanged", &args)
        };
        assert!(changed(SESSION, "Active", false));
        assert!(changed(SESSION, "LockedHint", true));
        assert!(!changed(SESSION, "Active", true));
        assert!(!changed(SESSION, "LockedHint", false));
        assert!(!changed(SESSION, "IdleHint", true));
        assert!(!changed(MANAGER, "Active", false));
        assert!(!should_lock(
            PROPERTIES,
            "PropertiesChanged",
            &().to_variant()
        ));
    }
}
