//! A complete, authenticated image of the encrypted domain, independent of SQLite files.
//! No plaintext transfer document or temporary database is produced.
use super::*;
use crate::{crypto::Header, store::Row};
use serde::Serialize;
use std::collections::BTreeMap;

const MAGIC: &[u8; 8] = b"PVLTSNP1";
const PROOF: usize = 24 + 16;

fn encode(s: &Session) -> Result<Vec<u8>> {
    let h = &s.snapshot.header;
    let mut out = [
        MAGIC.as_slice(),
        &h.vault_id,
        &h.salt,
        &h.daily_box,
        &h.reveal_box,
    ]
    .concat();
    let row = |out: &mut Vec<u8>, r: &Row| -> Result<()> {
        if out.len() + 12 + r.data.len() + PROOF > MAX_BYTES {
            return Err(Error::Invalid);
        }
        out.extend(r.revision.to_be_bytes());
        out.extend((r.data.len() as u32).to_be_bytes());
        out.extend(&r.data);
        Ok(())
    };
    row(&mut out, &s.snapshot.layout)?;
    out.extend((s.snapshot.entries.len() as u32).to_be_bytes());
    for (id, data) in &s.snapshot.entries {
        out.extend(id);
        row(&mut out, data)?;
    }
    // Domain separation via MAGIC. Authenticate all bytes, including membership and order.
    let proof = crypto::seal(&s.daily, &out, b"")?;
    out.extend(proof);
    Ok(out)
}

fn read<const N: usize>(input: &mut &[u8]) -> Result<[u8; N]> {
    let (value, rest) = input.split_first_chunk::<N>().ok_or(Error::Corrupt)?;
    *input = rest;
    Ok(*value)
}
fn read_row(input: &mut &[u8]) -> Result<Row> {
    let revision = u64::from_be_bytes(read(input)?);
    let len = u32::from_be_bytes(read(input)?) as usize;
    if !(1..=9_007_199_254_740_991).contains(&revision) || !(41..=1_048_576).contains(&len) {
        return Err(Error::Corrupt);
    }
    let (data, rest) = input.split_at_checked(len).ok_or(Error::Corrupt)?;
    *input = rest;
    Ok(Row {
        revision,
        data: data.to_vec(),
    })
}

fn validate(bytes: &[u8], password: &str, check: &impl Fn() -> Result<()>) -> Result<Snapshot> {
    if !bytes.starts_with(b"PVLTSNP") {
        return Err(Error::UseImport);
    }
    if !bytes.starts_with(MAGIC) {
        return Err(Error::Unsupported);
    }
    if !(MAGIC.len() + 272 + PROOF..=MAX_BYTES).contains(&bytes.len()) {
        return Err(Error::Corrupt);
    }
    let (body, proof) = bytes.split_at(bytes.len() - PROOF);
    let mut input = &body[MAGIC.len()..];
    let header = Header {
        vault_id: read(&mut input)?,
        salt: read(&mut input)?,
        daily_box: read::<168>(&mut input)?.to_vec(),
        reveal_box: read::<72>(&mut input)?.to_vec(),
    };
    let (daily, secret) = crypto::authenticate(&header, password)?;
    check()?;
    crypto::open(&daily, body, proof)?;
    let layout = read_row(&mut input)?;
    let count = u32::from_be_bytes(read(&mut input)?) as usize;
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        let id = read::<16>(&mut input)?;
        if entries
            .last_key_value()
            .is_some_and(|(last, _)| last >= &id)
        {
            return Err(Error::Corrupt);
        }
        entries.insert(id, read_row(&mut input)?);
    }
    if !input.is_empty() {
        return Err(Error::Corrupt);
    }
    let snapshot = Snapshot {
        header,
        device: None,
        layout,
        entries,
    };
    let codec = Codec {
        vault_id: snapshot.header.vault_id,
        daily: &daily,
    };
    let layout = codec.layout(&snapshot)?;
    let mut records = Vec::new();
    for id in &layout.all_ids {
        check()?;
        let mut e = codec.entry(&snapshot, id)?;
        codec.open_fields(&mut e, &secret)?;
        transfer::validate_entry(&e)?;
        transfer::parse_time(&e.created_at)?;
        transfer::parse_time(&e.updated_at)?;
        records.push(e);
    }
    if records.len() != count {
        return Err(Error::Corrupt);
    }
    transfer::validate_layout(&layout, &records)?;
    Ok(snapshot)
}

/// Native code must save and sync this verified copy before authorizing replacement.
pub struct RollbackCopy {
    version: String,
    bytes: Vec<u8>,
}
impl RollbackCopy {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub(super) struct Staged {
    token: String,
    version: Option<String>,
    snapshot: Snapshot,
    created: Instant,
}

#[derive(Serialize)]
pub struct RestoreReview {
    pub token: String,
    pub accounts: usize,
}

impl Vault {
    pub fn snapshot(&mut self, version: &str) -> Result<Vec<u8>> {
        self.require_version(version)?;
        encode(self.session()?)
    }

    pub fn rollback_copy(
        &mut self,
        version: &str,
        master: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<RollbackCopy> {
        let bytes = self.snapshot(version)?;
        self.session()?.restore_permit = None;
        self.staged = None;
        // Enrollment is local to this installation, never part of the image.
        let mut verified = validate(&bytes, master, &check)?;
        let current = &self.session()?.snapshot;
        verified.device = current.device.clone();
        if &verified != current {
            return Err(Error::Corrupt);
        }
        self.require_version(version)?;
        Ok(RollbackCopy {
            version: version.into(),
            bytes,
        })
    }

    pub fn authorize_restore(&mut self, saved: RollbackCopy) -> Result<String> {
        self.require_version(&saved.version)?;
        let token = random_id()?;
        self.session()?.restore_permit = Some(token.clone());
        Ok(token)
    }

    fn restore_target(&mut self, version: Option<&str>) -> Result<()> {
        if let Some(v) = version {
            self.require_version(v)
        } else if self.initialized || self.store.load()?.is_some() {
            Err(Error::Conflict)
        } else {
            Ok(())
        }
    }

    pub fn review_restore(
        &mut self,
        version: Option<&str>,
        permit: Option<&str>,
        bytes: &[u8],
        master: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<RestoreReview> {
        self.restore_target(version)?;
        if version.is_some()
            && (permit.is_none() || self.session()?.restore_permit.as_deref() != permit)
        {
            return Err(Error::Auth);
        }
        self.staged = None;
        check()?;
        let snapshot = validate(bytes, master, &check).map_err(|e| match e {
            Error::Locked | Error::Cancelled | Error::UseImport | Error::Unsupported => e,
            _ => Error::BadSnapshot,
        })?;
        self.restore_target(version)?;
        let accounts = snapshot.entries.len();
        let token = random_id()?;
        if version.is_some() {
            self.session()?.restore_permit = None;
        }
        self.staged = Some(Staged {
            version: version.map(str::to_owned),
            token: token.clone(),
            snapshot,
            created: Instant::now(),
        });
        Ok(RestoreReview { token, accounts })
    }

    pub fn cancel_restore(&mut self, token: &str) {
        if self.staged.as_ref().is_some_and(|p| p.token == token) {
            self.staged = None;
        }
        if let Some(s) = &mut self.active {
            if s.restore_permit.as_deref() == Some(token) {
                s.restore_permit = None;
            }
        }
    }

    pub fn confirm_restore(
        &mut self,
        token: &str,
        confirmed: bool,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let plan = self
            .staged
            .as_ref()
            .filter(|p| p.token == token)
            .ok_or(Error::Conflict)?;
        if !confirmed {
            return Err(Error::Cancelled);
        }
        let version = plan.version.clone();
        self.restore_target(version.as_deref())?;
        let plan = self.staged.as_ref().ok_or(Error::Conflict)?;
        let session = self.active.as_ref();
        self.store
            .replace(session.map(|s| &s.snapshot), &plan.snapshot, || {
                check()?;
                if plan.created.elapsed() >= IDLE
                    || session.is_some_and(|s| s.last.elapsed() >= IDLE)
                {
                    return Err(Error::Expired);
                }
                Ok(())
            })?;
        self.initialized = true;
        self.lock();
        Ok(())
    }
}
