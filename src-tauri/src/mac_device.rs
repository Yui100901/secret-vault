//! Device-only Touch ID credentials live in the data protection Keychain.
//! Neither the Keychain item nor its access control travels in a backup.
use std::ffi::{c_char, c_int, CString};
use tauri::AppHandle;
use vault_core::{Error, Result};
use zeroize::Zeroizing;

const MARKER: &str = "macos-dp-v1";
const SECRET_SIZE: usize = 64;
const OK: c_int = 0;
const UNSUPPORTED: c_int = 1;
const NOT_ENROLLED: c_int = 2;
const UNAVAILABLE: c_int = 3;
const CANCELLED: c_int = 4;
const DENIED: c_int = 5;
const BLOCKED: c_int = 6;

extern "C" {
    fn sv_mac_device_status() -> c_int;
    fn sv_mac_device_add(identifier: *const c_char, bytes: *const u8) -> c_int;
    fn sv_mac_device_read(identifier: *const c_char, output: *mut u8) -> c_int;
    fn sv_mac_device_delete(identifier: *const c_char);
    fn sv_mac_device_cancel();
}

fn credential(bytes: &[u8], size: usize) -> bool {
    bytes.len() == size
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn identifier(id: &str) -> Result<CString> {
    if !credential(id.as_bytes(), 32) {
        return Err(Error::Invalid);
    }
    CString::new(id).map_err(|_| Error::Invalid)
}

fn check(status: c_int) -> Result<()> {
    match status {
        OK => Ok(()),
        DENIED => Err(Error::Auth),
        CANCELLED => Err(Error::Cancelled),
        BLOCKED => Err(Error::DeviceBlocked),
        UNSUPPORTED | NOT_ENROLLED | UNAVAILABLE => Err(Error::Unsupported),
        _ => Err(Error::Io),
    }
}

pub(super) fn device_status(_: &AppHandle) -> &'static str {
    // SAFETY: The native capability probe takes no arguments and never prompts.
    match unsafe { sv_mac_device_status() } {
        OK => "available",
        UNSUPPORTED => "unsupported",
        NOT_ENROLLED => "notEnrolled",
        BLOCKED => "blocked",
        _ => "unavailable",
    }
}

pub(super) fn seal_device(_: &AppHandle, id: &str, secret: &str) -> Result<String> {
    let id = identifier(id)?;
    if !credential(secret.as_bytes(), SECRET_SIZE) {
        return Err(Error::Invalid);
    }
    // SAFETY: id is NUL terminated. The borrowed 64-byte input is alive through
    // the synchronous call, which never writes it or takes ownership of it.
    check(unsafe { sv_mac_device_add(id.as_ptr(), secret.as_ptr()) })?;
    Ok(MARKER.to_owned())
}

pub(super) fn open_device(_: &AppHandle, id: &str, sealed: &str) -> Result<Zeroizing<String>> {
    if sealed != MARKER {
        return Err(Error::Unsupported);
    }
    let id = identifier(id)?;
    let mut bytes = Zeroizing::new([0; SECRET_SIZE]);
    // SAFETY: id is NUL terminated and output holds exactly 64 writable bytes.
    // The native helper retains neither pointer after it returns.
    check(unsafe { sv_mac_device_read(id.as_ptr(), bytes.as_mut_ptr()) })?;
    if !credential(bytes.as_slice(), SECRET_SIZE) {
        return Err(Error::Invalid);
    }
    let text = std::str::from_utf8(bytes.as_slice()).map_err(|_| Error::Invalid)?;
    Ok(Zeroizing::new(text.to_owned()))
}

pub(super) fn remove_device(_: &AppHandle, id: &str) {
    if let Ok(id) = identifier(id) {
        // SAFETY: id is a validated NUL-terminated account name.
        unsafe { sv_mac_device_delete(id.as_ptr()) }
    }
}

pub(super) fn cancel_activities(_: &AppHandle) {
    // SAFETY: The helper only revokes the current prompt under a native lock.
    unsafe { sv_mac_device_cancel() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_binding_sizes_match_the_core() -> Result<()> {
        let (id, secret) = vault_core::Vault::device_material()?;
        assert!(identifier(&id).is_ok());
        assert!(credential(secret.as_bytes(), SECRET_SIZE));
        for invalid in ["", "availability-probe", &"0".repeat(31), &"Z".repeat(32)] {
            assert!(identifier(invalid).is_err());
        }
        assert!(!credential(&[0; SECRET_SIZE], SECRET_SIZE));
        Ok(())
    }

    #[test]
    fn errors_distinguish_cancellation_denial_and_system_lockout() {
        assert_eq!(check(4), Err(Error::Cancelled));
        assert_eq!(check(5), Err(Error::Auth));
        assert_eq!(check(6), Err(Error::DeviceBlocked));
        assert!(check(-1).is_err());
        // SAFETY: repeated cancellation without a prompt must have no effect.
        unsafe {
            sv_mac_device_cancel();
            sv_mac_device_cancel();
        }
    }

    #[test]
    fn capability_check_is_noninteractive() {
        // SAFETY: no user profile or key identifier is supplied. The native
        // query only checks policy and a reserved, non-credential account.
        let status = unsafe { sv_mac_device_status() };
        assert!(matches!(
            status,
            OK | UNSUPPORTED | NOT_ENROLLED | UNAVAILABLE | BLOCKED
        ));
    }
}
