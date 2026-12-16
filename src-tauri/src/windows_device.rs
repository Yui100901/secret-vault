//! Windows Hello protects a dedicated, non-exported signing key per binding.
//! A successful OS gesture signs only our local challenge. The signature stays
//! in this process and unwraps the random daily credential, never a password.
use ::windows::{
    core::{Array, RuntimeType, HSTRING},
    Security::{
        Credentials::{
            KeyCredential, KeyCredentialCreationOption, KeyCredentialManager as Hello,
            KeyCredentialStatus as Status,
            UI::{UserConsentVerifier, UserConsentVerifierAvailability as Availability},
        },
        Cryptography::CryptographicBuffer,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use chacha20poly1305::{AeadInPlace, KeyInit, XChaCha20Poly1305};
use data_encoding::BASE64_NOPAD;
use sha2::{Digest, Sha256};
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use vault_core::{Error, Result};
use windows_future::{AsyncStatus, IAsyncOperation};
use zeroize::{Zeroize, Zeroizing};

const MARKER: &str = "win-hello-v1.";
const NONCE: usize = 24;
const SECRET: usize = 64;
const FRAME: usize = NONCE + SECRET + 16;
static CANCELLED: AtomicU64 = AtomicU64::new(0);
static UNSUPPORTED: AtomicBool = AtomicBool::new(false);

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self> {
        // SAFETY: called on the blocking command worker. Every successful call
        // (including S_FALSE) is balanced on the same thread after COM drops.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(os_error)?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: paired with the successful RoInitialize in enter().
        unsafe { RoUninitialize() }
    }
}

fn os_error(e: ::windows::core::Error) -> Error {
    match e.code().0 as u32 {
        // Win32 ERROR_CANCELLED, NTE_USER_CANCELLED and E_ABORT.
        0x800704c7 | 0x80090036 | 0x80004004 => Error::Cancelled,
        // NTE_NO_KEY, NTE_BAD_KEYSET, ERROR_ACCOUNT_LOCKED_OUT.
        0x8009000d | 0x80090016 | 0x80070775 => Error::DeviceBlocked,
        // NTE_INCORRECT_PASSWORD, ERROR_LOGON_FAILURE, ERROR_INVALID_PASSWORD.
        0x80090033 | 0x8007052e | 0x80070056 => Error::Auth,
        // Some Windows configurations disallow provisioning for desktop apps.
        // Never substitute a software-only unlock if this API is unavailable.
        0x80073d54 | 0x80040154 | 0x80004002 => {
            UNSUPPORTED.store(true, Ordering::Release);
            Error::Unsupported
        }
        // A service or COM error is not evidence of an incorrect credential.
        _ => Error::Io,
    }
}

fn accepted(status: Status) -> Result<()> {
    match status {
        Status::Success => Ok(()),
        Status::UserCanceled | Status::UserPrefersPassword => Err(Error::Cancelled),
        Status::NotFound | Status::SecurityDeviceLocked => Err(Error::DeviceBlocked),
        Status::CredentialAlreadyExists => Err(Error::Conflict),
        _ => Err(Error::Auth),
    }
}

// The window callback must never wait for a system prompt. Keep the WinRT
// operation on the worker so the owning apartment also handles cancellation.
struct Request {
    epoch: u64,
    deadline: Instant,
}
impl Request {
    fn new(seconds: u64) -> Self {
        Self {
            epoch: CANCELLED.load(Ordering::Acquire),
            deadline: Instant::now() + Duration::from_secs(seconds),
        }
    }

    fn check(&self) -> Result<()> {
        if CANCELLED.load(Ordering::Acquire) != self.epoch || Instant::now() >= self.deadline {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn wait<T: RuntimeType + 'static>(
        &self,
        op: ::windows::core::Result<IAsyncOperation<T>>,
    ) -> Result<T> {
        let op = op.map_err(os_error)?;
        loop {
            if self.check().is_err() {
                let _ = op.Cancel();
                return Err(Error::Cancelled);
            }
            match op.Status().map_err(os_error)? {
                AsyncStatus::Started => thread::sleep(Duration::from_millis(40)),
                AsyncStatus::Canceled => return Err(Error::Cancelled),
                _ => return op.GetResults().map_err(os_error),
            }
        }
    }
}

pub(super) fn cancel_activities(_: &AppHandle) {
    CANCELLED.fetch_add(1, Ordering::AcqRel);
}

pub(super) fn device_status(_: &AppHandle) -> &'static str {
    if UNSUPPORTED.load(Ordering::Acquire) {
        return "unsupported";
    }
    let Ok(_apartment) = Apartment::enter() else {
        return "unavailable";
    };
    let request = Request::new(5);
    match request.wait(Hello::IsSupportedAsync()) {
        Ok(true) => "available",
        Ok(false) => match request.wait(UserConsentVerifier::CheckAvailabilityAsync()) {
            Ok(Availability::NotConfiguredForUser) => "notEnrolled",
            Ok(Availability::DeviceBusy) => "unavailable",
            Err(Error::DeviceBlocked) => "blocked",
            _ => "unsupported",
        },
        Err(Error::Unsupported) => "unsupported",
        Err(Error::DeviceBlocked) => "blocked",
        Err(_) => "unavailable",
    }
}

fn name(id: &str) -> Result<HSTRING> {
    if id.len() != 32 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(Error::Invalid);
    }
    Ok(HSTRING::from(format!(
        "com.yui100901.secretvault.hello.v1.{id}"
    )))
}

fn sign(request: &Request, key: KeyCredential, challenge: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    request.check()?;
    let message = CryptographicBuffer::CreateFromByteArray(challenge).map_err(os_error)?;
    let signed = request.wait(key.RequestSignAsync(&message))?;
    accepted(signed.Status().map_err(os_error)?)?;
    let mut signature = Array::new();
    CryptographicBuffer::CopyToByteArray(&signed.Result().map_err(os_error)?, &mut signature)
        .map_err(os_error)?;
    // Hello RSA signatures must be reproducible. The bridge reopens the
    // credential and verifies the envelope before committing a new binding.
    let result = derive_key(&signature);
    signature[..].zeroize();
    request.check()?;
    result
}

fn derive_key(signature: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    if signature.len() < 256 {
        return Err(Error::Unsupported);
    }
    let mut key = Zeroizing::new([0u8; 32]);
    Sha256::new()
        .chain_update(b"Secret Vault/Windows Hello/wrap/v1")
        .chain_update(signature)
        .finalize_into((&mut *key).into());
    Ok(key)
}

fn challenge(id: &str, nonce: &[u8]) -> Vec<u8> {
    [
        b"Secret Vault/Windows Hello/unlock/v1/".as_slice(),
        id.as_bytes(),
        nonce,
    ]
    .concat()
}

fn seal(
    id: &str,
    secret: &str,
    nonce: &[u8; NONCE],
    sign: impl FnOnce(&[u8]) -> Result<Zeroizing<[u8; 32]>>,
) -> Result<String> {
    let aad = challenge(id, nonce);
    let key = sign(&aad)?;
    let mut blob = Zeroizing::new(Vec::with_capacity(FRAME));
    blob.extend(nonce);
    blob.extend_from_slice(secret.as_bytes());
    let tag = XChaCha20Poly1305::new((&*key).into())
        .encrypt_in_place_detached(nonce.into(), &aad, &mut blob[NONCE..])
        .map_err(|_| Error::Crypto)?;
    blob.extend_from_slice(&tag);
    Ok(format!("{MARKER}{}", BASE64_NOPAD.encode(&blob)))
}

fn open(
    id: &str,
    sealed: &str,
    sign: impl FnOnce(&[u8]) -> Result<Zeroizing<[u8; 32]>>,
) -> Result<Zeroizing<String>> {
    let encoded = sealed.strip_prefix(MARKER).ok_or(Error::Unsupported)?;
    if encoded.len() != BASE64_NOPAD.encode_len(FRAME) {
        return Err(Error::Invalid);
    }
    let mut blob = Zeroizing::new(
        BASE64_NOPAD
            .decode(encoded.as_bytes())
            .map_err(|_| Error::Invalid)?,
    );
    if blob.len() != FRAME {
        return Err(Error::Invalid);
    }
    let (nonce, payload) = blob
        .split_first_chunk_mut::<NONCE>()
        .ok_or(Error::Invalid)?;
    let aad = challenge(id, nonce);
    let key = sign(&aad)?;
    let (data, tag) = payload.split_at_mut(SECRET);
    XChaCha20Poly1305::new((&*key).into())
        .decrypt_in_place_detached((&*nonce).into(), &aad, data, (&*tag).into())
        .map_err(|_| Error::Auth)?;
    let secret = std::str::from_utf8(data).map_err(|_| Error::Auth)?;
    Ok(Zeroizing::new(secret.to_owned()))
}

pub(super) fn seal_device(_: &AppHandle, id: &str, secret: &str) -> Result<String> {
    let _apartment = Apartment::enter()?;
    let name = name(id)?;
    if secret.len() != SECRET {
        return Err(Error::Invalid);
    }
    let request = Request::new(90);
    let mut nonce = Array::new();
    CryptographicBuffer::CopyToByteArray(
        &CryptographicBuffer::GenerateRandom(NONCE as u32).map_err(os_error)?,
        &mut nonce,
    )
    .map_err(os_error)?;
    let nonce = nonce.as_slice().try_into().map_err(|_| Error::Crypto)?;
    request.check()?;
    let created = request.wait(Hello::RequestCreateAsync(
        &name,
        KeyCredentialCreationOption::FailIfExists,
    ))?;
    accepted(created.Status().map_err(os_error)?)?;
    let result = seal(id, secret, nonce, |message| {
        sign(&request, created.Credential().map_err(os_error)?, message)
    });
    if result.is_err() {
        delete(&name);
    }
    result
}

pub(super) fn open_device(_: &AppHandle, id: &str, sealed: &str) -> Result<Zeroizing<String>> {
    let _apartment = Apartment::enter()?;
    let name = name(id)?;
    let request = Request::new(90);
    open(id, sealed, |message| {
        let retrieved = request.wait(Hello::OpenAsync(&name))?;
        accepted(retrieved.Status().map_err(os_error)?)?;
        sign(&request, retrieved.Credential().map_err(os_error)?, message)
    })
}

// Deleting a missing OS key cannot make the already revoked local binding usable.
fn delete(name: &HSTRING) {
    if let Ok(action) = Hello::DeleteAsync(name) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(action.Status(), Ok(AsyncStatus::Started)) {
            if Instant::now() >= deadline {
                let _ = action.Cancel();
                return;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = action.GetResults();
    }
}

pub(super) fn remove_device(_: &AppHandle, id: &str) {
    if let (Ok(_apartment), Ok(name)) = (Apartment::enter(), name(id)) {
        delete(&name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_statuses_never_downgrade_to_automatic_consent() {
        use ::windows::core::{Error as WinError, HRESULT};
        let failure = |h: u32| os_error(WinError::from_hresult(HRESULT(h as i32)));
        assert_eq!(failure(0x80090036), Error::Cancelled);
        assert_eq!(failure(0x80090016), Error::DeviceBlocked);
        assert_eq!(failure(0x80090033), Error::Auth);
        assert_eq!(failure(0x80090030), Error::Io); // NTE_DEVICE_NOT_READY
        assert_eq!(accepted(Status::Success), Ok(()));
        for status in [Status::UserCanceled, Status::UserPrefersPassword] {
            assert_eq!(accepted(status), Err(Error::Cancelled));
        }
        for status in [Status::SecurityDeviceLocked, Status::NotFound] {
            assert_eq!(accepted(status), Err(Error::DeviceBlocked));
        }
        assert_eq!(accepted(Status::UnknownError), Err(Error::Auth));
        assert_eq!(
            accepted(Status::CredentialAlreadyExists),
            Err(Error::Conflict)
        );
        assert_eq!(Request::new(0).check(), Err(Error::Cancelled));
        let expired = Request::new(90);
        CANCELLED.fetch_add(1, Ordering::AcqRel);
        assert_eq!(expired.check(), Err(Error::Cancelled));
        assert!(Request::new(90).check().is_ok());
    }

    #[test]
    fn hello_rejects_untrusted_key_names_before_using_the_provider() {
        for id in [
            "",
            &"0".repeat(31),
            &"a".repeat(33),
            &"X".repeat(32),
            &"\0".repeat(32),
        ] {
            assert!(name(id).is_err());
        }
        assert!(name(&"a".repeat(32)).is_ok());
    }

    #[test]
    fn hello_envelope_requires_the_same_key_and_authenticated_binding() -> Result<()> {
        let id = "1".repeat(32);
        let secret = "56".repeat(SECRET / 2);
        let nonce = [0x24; NONCE];
        let sign = |data: &[u8]| {
            assert_eq!(data, challenge(&id, &nonce));
            derive_key(&[0x42; 256])
        };
        let sealed = seal(&id, &secret, &nonce, sign)?;
        assert!(!sealed.contains(&secret));
        assert!(*open(&id, &sealed, sign)? == secret);
        assert!(matches!(
            open(&id, &sealed, |_| Err(Error::Cancelled)),
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            open(&id, &sealed, |_| derive_key(&[0x11; 256])),
            Err(Error::Auth)
        ));
        assert!(matches!(
            open(&"b".repeat(32), &sealed, |_| derive_key(&[0x42; 256])),
            Err(Error::Auth)
        ));
        assert!(derive_key(&[]).is_err());

        for malformed in [
            "",
            "device",
            &sealed[..sealed.len() - 1],
            &format!("{sealed}="),
        ] {
            assert!(open(&id, malformed, |_| panic!(
                "unexpected Windows Hello prompt"
            ))
            .is_err());
        }
        for pos in [0, NONCE, FRAME - 1] {
            let mut bytes = BASE64_NOPAD
                .decode(&sealed.as_bytes()[MARKER.len()..])
                .unwrap();
            bytes[pos] ^= 1;
            let altered = format!("{MARKER}{}", BASE64_NOPAD.encode(&bytes));
            assert!(matches!(
                open(&id, &altered, |_| derive_key(&[0x42; 256])),
                Err(Error::Auth)
            ));
        }
        Ok(())
    }
}
