//! Optional biometric unlock. Native code seals a freshly generated random
//! secret using the local, user-presence protected device key. This secret
//! opens only the daily capabilities. Master authentication remains independent.
use super::*;
use crate::{
    store::{DeviceFailure, DeviceSlot},
    DeviceBinding,
};

impl Vault {
    /// Generate a unique platform key alias and a 256-bit wrapping secret.
    /// Only native code should see these values, never an IPC client.
    pub fn device_material() -> Result<(String, Zeroizing<String>)> {
        Ok((random_id()?, crypto::device_secret()?))
    }

    pub fn device_binding(&self) -> Result<Option<DeviceBinding>> {
        self.store.binding()
    }

    /// Preflight before prompting for enrollment. The actual mutation always
    /// rechecks the password, session version and disk state after the prompt.
    pub fn verify_master(&mut self, version: &str, master: &str) -> Result<()> {
        self.require_version(version)?;
        crypto::verify(&self.session()?.snapshot.header, master)?;
        self.require_version(version)
    }

    pub fn enable_device(
        &mut self,
        version: &str,
        master: &str,
        id: &str,
        sealed: &str,
        secret: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        check()?;
        self.verify_master(version, master)?;
        check()?;
        let s = self.session()?;
        let mut next = s.snapshot.clone();
        if next.device.is_some() {
            return Err(Error::Conflict);
        }
        let daily_box = next.header.seal_device(id, sealed, secret, &s.daily)?;
        next.device = Some(DeviceSlot {
            binding: DeviceBinding {
                id: id.into(),
                sealed: sealed.into(),
                failures: 0,
            },
            daily_box,
            master_reset: false,
        });
        self.commit(next, None, check)?;
        self.lock();
        Ok(())
    }

    pub fn disable_device(
        &mut self,
        version: &str,
        master: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        check()?;
        self.verify_master(version, master)?;
        let mut next = self.session()?.snapshot.clone();
        next.device.take().ok_or(Error::Conflict)?;
        self.commit(next, None, check)?;
        self.lock();
        Ok(())
    }

    /// Only count a genuine authentication failure, never user cancellation.
    /// The ID prevents a delayed result from blocking a different enrollment.
    pub fn record_device_failure(&mut self, id: &str) -> Result<bool> {
        if self.status() != "locked" {
            return Err(Error::Conflict);
        }
        self.store.device_failure(id, DeviceFailure::Mismatch)
    }

    /// Platform lockout forces the same persistent master-only gate.
    pub fn block_device(&mut self, id: &str) -> Result<()> {
        if self.status() != "locked" {
            return Err(Error::Conflict);
        }
        self.store
            .device_failure(id, DeviceFailure::Block)
            .map(|_| ())
    }

    /// Require the master password on the first system lockout. A repeated
    /// lockout after password recovery must still reject the current prompt.
    pub fn report_biometric_lockout(&mut self, id: &str) -> Result<()> {
        if self.status() != "locked" {
            return Err(Error::Conflict);
        }
        self.store
            .device_failure(id, DeviceFailure::BiometricLockout)
            .map(|_| ())
    }

    pub fn unlock_device(&mut self, id: &str, secret: &str) -> Result<State> {
        if self.status() != "locked" {
            return Err(Error::Conflict);
        }
        let snapshot = self.store.load()?.ok_or(Error::Conflict)?;
        let device = snapshot
            .device
            .as_ref()
            .filter(|slot| slot.binding.id == id)
            .ok_or(Error::Conflict)?;
        if device.binding.blocked() {
            return Err(Error::DeviceBlocked);
        }
        let daily =
            match snapshot
                .header
                .open_device(id, &device.binding.sealed, secret, &device.daily_box)
            {
                Ok(daily) => daily,
                Err(Error::Auth) if self.record_device_failure(id)? => {
                    return Err(Error::DeviceBlocked)
                }
                Err(err) => return Err(err),
            };
        self.start_session(snapshot, daily, UnlockMethod::Device)
    }
}
