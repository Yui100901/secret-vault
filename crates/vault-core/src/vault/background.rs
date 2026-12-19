//! Local background policy. Only an unlocked vault can read it or approve a
//! change, and it is never part of a transfer document or portable snapshot.
use super::*;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackgroundSettings {
    pub hide_password: bool,
    #[serde(deserialize_with = "lock_seconds")]
    pub lock_seconds: u16,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            hide_password: true,
            lock_seconds: 30,
        }
    }
}

fn valid_seconds(seconds: u16) -> bool {
    matches!(seconds, 0 | 15 | 30 | 60 | 120 | 300)
}

fn lock_seconds<'de, D: Deserializer<'de>>(de: D) -> std::result::Result<u16, D::Error> {
    let seconds = u16::deserialize(de)?;
    if !valid_seconds(seconds) {
        return Err(serde::de::Error::custom("invalid lock delay"));
    }
    Ok(seconds)
}

fn aad(snapshot: &Snapshot) -> Vec<u8> {
    [b"PVLT/background/v1".as_slice(), &snapshot.header.vault_id].concat()
}

impl BackgroundSettings {
    pub(super) fn load(daily: &Daily, snapshot: &Snapshot, sealed: Option<&[u8]>) -> Self {
        let Some(sealed) = sealed else {
            return Self::default();
        };
        // Keep recovery possible without allowing a damaged setting to grant time.
        crypto::open(daily, &aad(snapshot), sealed)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Self {
                hide_password: true,
                lock_seconds: 0,
            })
    }
}

impl Vault {
    /// Cached policy for lifecycle callbacks. This does not touch the idle timer.
    pub fn background_settings(&self) -> Option<BackgroundSettings> {
        self.active.as_ref().map(|s| s.background)
    }

    pub fn set_background(
        &mut self,
        version: &str,
        master: &str,
        settings: BackgroundSettings,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        if !valid_seconds(settings.lock_seconds) {
            return Err(Error::Invalid);
        }
        check()?;
        self.verify_master(version, master)?;
        let s = self.active.as_ref().ok_or(Error::Locked)?;
        let bytes = serde_json::to_vec(&settings).map_err(|_| Error::Invalid)?;
        let sealed = crypto::seal(&s.daily, &aad(&s.snapshot), &bytes)?;
        self.store
            .set_background(&s.snapshot, s.background_box.as_deref(), &sealed, || {
                check()?;
                if s.last.elapsed() >= IDLE {
                    return Err(Error::Locked);
                }
                Ok(())
            })?;
        self.lock();
        Ok(())
    }
}
