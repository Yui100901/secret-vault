//! The outer box holds account metadata and already sealed confidential fields.
//! Field AAD is stable across edits. Outer AAD binds a specific row revision.
use crate::{
    crypto::{self, Daily, Reveal},
    store::{Row, Snapshot},
    Account, Entry, Error, Layout, Result,
};
use data_encoding::{BASE64, HEXLOWER};
use rand_core::{OsRng, RngCore};
use serde::{de::DeserializeOwned, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub(crate) fn random_id() -> Result<String> {
    let mut id = [0u8; 16];
    OsRng.try_fill_bytes(&mut id).map_err(|_| Error::Crypto)?;
    Ok(HEXLOWER.encode(&id))
}

pub(crate) fn key(id: &str) -> Result<[u8; 16]> {
    HEXLOWER
        .decode(id.as_bytes())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Error::Invalid)
}

impl From<&Entry> for Account {
    fn from(e: &Entry) -> Self {
        Self {
            id: e.id.clone(),
            name: e.name.clone(),
            aliases: e.aliases.clone(),
            urls: e.urls.clone(),
            username: e.username.clone(),
            email: e.email.clone(),
            phone: e.phone.clone(),
            note: e.note.clone(),
            has_password: e.password.is_some(),
            has_totp: e.totp.is_some(),
            has_sensitive_note: e.sensitive_note.is_some(),
            key_labels: e.keys.iter().map(|k| k.label.clone()).collect(),
            backup_count: e.backup_codes.len(),
            login_links: e.login_links.clone(),
            fields: e
                .fields
                .iter()
                .map(|f| crate::Field {
                    label: f.label.clone(),
                    sensitive: f.sensitive,
                    value: if f.sensitive {
                        String::new()
                    } else {
                        f.value.clone()
                    },
                })
                .collect(),
            sensitive_fields: e
                .fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.sensitive)
                .map(|(i, f)| (i, f.label.clone()))
                .collect(),
            updated_at: e.updated_at.clone(),
        }
    }
}

pub(crate) struct Codec<'a> {
    pub vault_id: [u8; 16],
    pub daily: &'a Daily,
}
impl Codec<'_> {
    fn row_aad(&self, id: Option<&[u8; 16]>, revision: u64) -> Vec<u8> {
        let mut aad = b"PVLT/row/v1".to_vec();
        aad.extend(self.vault_id);
        if let Some(id) = id {
            aad.extend(id);
        }
        aad.extend(revision.to_be_bytes());
        aad
    }
    fn field_aad(&self, id: &str, field: &str) -> Vec<u8> {
        [
            b"PVLT/field/v1".as_slice(),
            &self.vault_id,
            id.as_bytes(),
            field.as_bytes(),
        ]
        .concat()
    }
    fn seal<T: Serialize>(&self, id: Option<&[u8; 16]>, revision: u64, value: &T) -> Result<Row> {
        let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|_| Error::Invalid)?);
        let data = crypto::seal(self.daily, &self.row_aad(id, revision), &bytes)?;
        Ok(Row { revision, data })
    }
    fn open<T: DeserializeOwned>(&self, id: Option<&[u8; 16]>, row: &Row) -> Result<T> {
        let bytes = crypto::open(self.daily, &self.row_aad(id, row.revision), &row.data)?;
        serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt)
    }
    pub fn layout(&self, snapshot: &Snapshot) -> Result<Layout> {
        self.open(None, &snapshot.layout)
    }
    pub fn seal_layout(&self, revision: u64, layout: &Layout) -> Result<Row> {
        self.seal(None, revision, layout)
    }
    pub fn entry(&self, snapshot: &Snapshot, id: &str) -> Result<Entry> {
        let k = key(id)?;
        let row = snapshot.entries.get(&k).ok_or(Error::Invalid)?;
        let entry: Entry = self.open(Some(&k), row)?;
        if entry.id != id {
            return Err(Error::Corrupt);
        }
        Ok(entry)
    }
    pub fn write(&self, snapshot: &mut Snapshot, entry: &Entry) -> Result<()> {
        let k = key(&entry.id)?;
        let revision = snapshot.entries.get(&k).map_or(1, |row| row.revision + 1);
        let row = self.seal(Some(&k), revision, entry)?;
        snapshot.entries.insert(k, row);
        Ok(())
    }
    pub fn seal_fields(&self, entry: &mut Entry) -> Result<()> {
        self.seal_changes(entry, &Default::default())
    }
    /// Unchanged confidential fields at the same index are already ciphertext.
    pub fn seal_changes(
        &self,
        entry: &mut Entry,
        retained: &std::collections::HashSet<String>,
    ) -> Result<()> {
        visit(entry, |id, field, value| {
            if retained.contains(field) {
                return Ok(());
            }
            let aad = self.field_aad(id, field);
            let cipher = if field == "totp" {
                crypto::seal_otp(self.daily, &aad, value.as_bytes())?
            } else {
                crypto::protect(self.daily, &aad, value.as_bytes())?
            };
            value.zeroize();
            *value = BASE64.encode(&cipher);
            Ok(())
        })
    }
    pub fn otp_secret(&self, entry: &Entry) -> Result<String> {
        let secret = &entry.totp.as_ref().ok_or(Error::Invalid)?.secret;
        self.decode(&entry.id, "totp", secret, None)
    }
    fn decode(
        &self,
        id: &str,
        field: &str,
        cipher: &str,
        secret: Option<&Reveal>,
    ) -> Result<String> {
        let bytes = BASE64
            .decode(cipher.as_bytes())
            .map_err(|_| Error::Corrupt)?;
        let aad = self.field_aad(id, field);
        let plain = if field == "totp" {
            crypto::open_otp(self.daily, &aad, &bytes)?
        } else {
            crypto::reveal(secret.ok_or(Error::Auth)?, &aad, &bytes)?
        };
        Ok(std::str::from_utf8(&plain)
            .map_err(|_| Error::Corrupt)?
            .to_owned())
    }
    pub fn reveal(&self, e: &Entry, field: &str, secret: &Reveal) -> Result<String> {
        let value = match field {
            "password" => e.password.as_deref(),
            "totp" => e.totp.as_ref().map(|t| t.secret.as_str()),
            "sensitiveNote" => e.sensitive_note.as_deref(),
            _ if field.starts_with("backup:") => e
                .backup_codes
                .get(index(field, "backup:")?)
                .map(|code| code.value.as_str()),
            "backupCodes" if !e.backup_codes.is_empty() => {
                let mut result = Zeroizing::new(String::new());
                for (i, code) in e.backup_codes.iter().enumerate() {
                    let plain = Zeroizing::new(self.decode(
                        &e.id,
                        &format!("backup:{i}"),
                        &code.value,
                        Some(secret),
                    )?);
                    if i > 0 {
                        result.push('\n');
                    }
                    result.push_str(&plain);
                }
                return Ok(std::mem::take(&mut *result));
            }
            _ if field.starts_with("key:") => {
                e.keys.get(index(field, "key:")?).map(|k| k.value.as_str())
            }
            _ if field.starts_with("field:") => e
                .fields
                .get(index(field, "field:")?)
                .filter(|f| f.sensitive)
                .map(|f| f.value.as_str()),
            _ => None,
        }
        .ok_or(Error::Invalid)?;
        self.decode(&e.id, field, value, Some(secret))
    }
    pub fn open_fields(&self, entry: &mut Entry, secret: &Reveal) -> Result<()> {
        visit(entry, |id, field, value| {
            *value = self.decode(id, field, value, Some(secret))?;
            Ok(())
        })
    }
}

pub(crate) fn index(field: &str, prefix: &str) -> Result<usize> {
    let suffix = field.strip_prefix(prefix).ok_or(Error::Invalid)?;
    let n = suffix.parse::<usize>().map_err(|_| Error::Invalid)?;
    if n.to_string() != suffix {
        return Err(Error::Invalid);
    }
    Ok(n)
}

fn visit(
    e: &mut Entry,
    mut apply: impl FnMut(&str, &str, &mut String) -> Result<()>,
) -> Result<()> {
    if let Some(value) = &mut e.password {
        apply(&e.id, "password", value)?;
    }
    if let Some(value) = &mut e.sensitive_note {
        apply(&e.id, "sensitiveNote", value)?;
    }
    if let Some(t) = &mut e.totp {
        apply(&e.id, "totp", &mut t.secret)?;
    }
    for (i, k) in e.keys.iter_mut().enumerate() {
        apply(&e.id, &format!("key:{i}"), &mut k.value)?;
    }
    for (i, c) in e.backup_codes.iter_mut().enumerate() {
        apply(&e.id, &format!("backup:{i}"), &mut c.value)?;
    }
    for (i, f) in e.fields.iter_mut().enumerate() {
        if f.sensitive {
            apply(&e.id, &format!("field:{i}"), &mut f.value)?;
        }
    }
    Ok(())
}
