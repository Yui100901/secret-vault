//! Only a worker in the native process can present a system prompt. There is
//! no "authenticated" IPC flag, device secret, or reusable WebView grant.
use super::{AppHandle, Bridge, Error, Reply, Result, Secret, Vault, Zeroizing};
use serde::Serialize;

#[cfg(target_os = "android")]
use super::android as native;
#[cfg(target_os = "macos")]
use super::mac_device as native;
#[cfg(target_os = "windows")]
use super::windows_device as native;

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
mod native {
    use super::*;
    // A fingerprint match alone (e.g. fprintd) cannot unseal a vault key.
    pub(super) fn device_status(_: &AppHandle) -> &'static str {
        "unsupported"
    }
    pub(super) fn seal_device(_: &AppHandle, _: &str, _: &str) -> Result<String> {
        Err(Error::Unsupported)
    }
    pub(super) fn open_device(_: &AppHandle, _: &str, _: &str) -> Result<Zeroizing<String>> {
        Err(Error::Unsupported)
    }
    pub(super) fn remove_device(_: &AppHandle, _: &str) {}
    pub(super) fn cancel_activities(_: &AppHandle) {}
}

#[derive(Serialize)]
pub(super) struct Status {
    platform: &'static str,
    availability: &'static str,
    enabled: bool,
    blocked: bool,
    failures: u8,
}

pub(super) fn status(app: &AppHandle, bridge: &Bridge, epoch: u64) -> Result<Reply> {
    bridge.check(epoch)?;
    apply_status(bridge, epoch, native::device_status(app))
}

// A system lockout may first be reported by a passive probe at startup.
// Persist it even if no prompt is presented, so an OS reset cannot bypass
// the application's requirement for a successful master unlock.
pub(super) fn apply_status(
    bridge: &Bridge,
    epoch: u64,
    availability: &'static str,
) -> Result<Reply> {
    bridge.run(epoch, false, |v| {
        let mut binding = v.device_binding()?;
        let availability = if availability == "blocked" {
            if v.status() == "locked" {
                if let Some(key) = binding.as_ref().filter(|key| !key.blocked()) {
                    v.block_device(&key.id)?;
                    binding = v.device_binding()?;
                }
            }
            "unavailable"
        } else {
            availability
        };
        Ok(Reply::Device(Status {
            platform: std::env::consts::OS,
            availability,
            enabled: binding.is_some(),
            blocked: binding.as_ref().is_some_and(|key| key.blocked()),
            failures: binding.map_or(0, |key| key.failures),
        }))
    })
}

pub(super) fn cancel(app: &AppHandle) {
    native::cancel_activities(app)
}

// The prompt must never own the session mutex. A lock/sleep can invalidate the
// operation at any point, including after the user approves the system dialog.
pub(super) trait Provider {
    fn seal(&self, id: &str, secret: &str) -> Result<String>;
    fn open(&self, id: &str, sealed: &str) -> Result<Zeroizing<String>>;
    fn remove(&self, id: &str);
}
impl Provider for AppHandle {
    fn seal(&self, id: &str, secret: &str) -> Result<String> {
        native::seal_device(self, id, secret)
    }
    fn open(&self, id: &str, sealed: &str) -> Result<Zeroizing<String>> {
        native::open_device(self, id, sealed)
    }
    fn remove(&self, id: &str) {
        native::remove_device(self, id)
    }
}

pub(super) fn enable(
    provider: &impl Provider,
    bridge: &Bridge,
    epoch: u64,
    version: &str,
    master: &Secret,
) -> Result<Reply> {
    bridge.run(epoch, false, |v| {
        v.verify_master(version, master)?;
        if v.device_binding()?.is_some() {
            return Err(Error::Conflict);
        }
        Ok(())
    })?;
    let (id, secret) = Vault::device_material()?;
    bridge.check(epoch)?;
    let sealed = provider.seal(&id, &secret)?;
    let mut committed = false;
    let reply = (|| {
        // Require a real round trip before making this device an unlock method.
        bridge.require_version(epoch, version)?;
        let opened = provider.open(&id, &sealed)?;
        if *opened != *secret {
            return Err(Error::Auth);
        }
        drop(opened);
        bridge.run(epoch, true, |v| {
            v.enable_device(version, master, &id, &sealed, &secret, || {
                bridge.check(epoch)
            })?;
            committed = true;
            Ok(Reply::Done)
        })
    })();
    if !committed {
        provider.remove(&id);
    }
    reply
}

// Remove a superseded OS key only after SQLite has committed. A rollback must
// leave the last working key intact. Restores never inherit device enrollment.
pub(super) fn revoke_after(
    provider: &impl Provider,
    bridge: &Bridge,
    epoch: u64,
    replace: impl FnOnce(&mut Vault) -> Result<()>,
) -> Result<Reply> {
    let mut previous = None;
    let reply = bridge.run(epoch, true, |v| {
        let old = v.device_binding()?;
        replace(v)?;
        previous = old;
        Ok(Reply::Done)
    });
    if let Some(key) = previous.filter(|k| !k.id.is_empty()) {
        provider.remove(&key.id);
    }
    reply
}

pub(super) fn unlock(provider: &impl Provider, bridge: &Bridge, epoch: u64) -> Result<Reply> {
    let binding = bridge.run(epoch, false, |v| {
        if v.status() != "locked" {
            return Err(Error::Conflict);
        }
        let key = v.device_binding()?.ok_or(Error::Unsupported)?;
        if key.blocked() {
            return Err(Error::DeviceBlocked);
        }
        Ok(key)
    })?;
    let result = provider.open(&binding.id, &binding.sealed);
    bridge.run(epoch, true, |v| {
        match result {
            Ok(secret) => v.unlock_device(&binding.id, &secret).map(Reply::State),
            Err(Error::DeviceBlocked) => {
                v.block_device(&binding.id)?;
                Err(Error::DeviceBlocked)
            }
            Err(e @ (Error::DeviceCooldown | Error::DeviceCredentialRequired)) => {
                // An Android lockout always rejects this request. Repeated OS
                // errors after a successful master unlock are not new failures.
                v.report_biometric_lockout(&binding.id)?;
                Err(e)
            }
            Err(Error::Auth) => {
                if v.record_device_failure(&binding.id)? {
                    Err(Error::DeviceBlocked)
                } else {
                    Err(Error::Auth)
                }
            }
            // User cancellation and transient OS/service failures do not count
            // as incorrect credentials. Neither grants access.
            Err(e) => Err(e),
        }
    })
}
