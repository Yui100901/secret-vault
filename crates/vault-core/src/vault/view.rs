//! A display grant is scoped to one revision. Only the visible values are
//! re-encrypted for repeat copying. No password or reveal private key survives.
use super::*;
use serde::Serialize;
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct ViewGrant {
    pub token: String,
    pub expires_at: u64,
    pub values: Vec<(String, String)>,
    /// Indices only for the backup codes revealed by this grant.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_backups: Vec<usize>,
}

pub(super) struct Access {
    token: String,
    id: String,
    revision: u64,
    deadline: Instant,
    expires_at: u64,
    fields: Vec<(String, Vec<u8>)>,
}

fn now_ms() -> u64 {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as u64
}

impl Access {
    pub(super) fn valid(&self, snapshot: &Snapshot) -> bool {
        self.valid_at(snapshot, Instant::now(), now_ms())
    }

    fn valid_at(&self, snapshot: &Snapshot, monotonic: Instant, wall_ms: u64) -> bool {
        monotonic < self.deadline
            && wall_ms < self.expires_at
            && key(&self.id)
                .ok()
                .and_then(|k| snapshot.entries.get(&k))
                .is_some_and(|row| row.revision == self.revision)
    }
    fn aad(&self, field: &str) -> Vec<u8> {
        format!(
            "PVLT/view/{}/{}/{}/{}",
            self.token, self.id, self.revision, field
        )
        .into_bytes()
    }
}

impl Vault {
    pub fn conceal(&mut self) {
        if let Some(s) = &mut self.active {
            s.view = None;
        }
    }

    pub fn show(&mut self, id: &str, field: &str, master: &str) -> Result<ViewGrant> {
        self.conceal();
        let s = self.session()?;
        let e = s.entry(id)?;
        let all = field == "all";
        let secret = crypto::verify(&s.snapshot.header, master)?;
        let codec = s.codec();
        let mut result = ViewGrant {
            token: random_id()?,
            expires_at: 0,
            values: Vec::new(),
            used_backups: Vec::new(),
        };
        let mut add = |name: &str| -> Result<bool> {
            let included =
                all || field == name || (field == "backupCodes" && name.starts_with("backup:"));
            if included {
                result
                    .values
                    .push((name.into(), codec.reveal(&e, name, &secret)?));
            }
            Ok(included)
        };
        if e.password.is_some() {
            add("password")?;
        }
        if e.totp.is_some() {
            add("totp")?;
        }
        if e.sensitive_note.is_some() {
            add("sensitiveNote")?;
        }
        for i in 0..e.keys.len() {
            add(&format!("key:{i}"))?;
        }
        for (i, f) in e.fields.iter().enumerate() {
            if f.sensitive {
                add(&format!("field:{i}"))?;
            }
        }
        for (i, code) in e.backup_codes.iter().enumerate() {
            if add(&format!("backup:{i}"))? && code.used_at.is_some() {
                result.used_backups.push(i);
            }
        }
        drop(secret);
        if result.values.is_empty() {
            return Err(Error::Invalid);
        }
        let duration = if all { 120_000 } else { 15_000 };
        result.expires_at = now_ms() + duration;
        let mut access = Access {
            token: result.token.clone(),
            id: id.to_owned(),
            revision: s
                .snapshot
                .entries
                .get(&key(id)?)
                .ok_or(Error::Invalid)?
                .revision,
            deadline: Instant::now() + Duration::from_millis(duration),
            expires_at: result.expires_at,
            fields: vec![],
        };
        for (name, value) in &result.values {
            let cipher = crypto::seal(&s.daily, &access.aad(name), value.as_bytes())?;
            access.fields.push((name.clone(), cipher));
        }
        s.view = Some(access);
        Ok(result)
    }

    pub fn visible_value(&mut self, id: &str, field: &str, token: &str) -> Result<String> {
        let s = self.session()?;
        let grant = s
            .view
            .as_ref()
            .filter(|g| g.id == id && g.token == token)
            .ok_or(Error::Expired)?;
        let group = field == "backupCodes";
        let mut out = Zeroizing::new(String::new());
        let mut found = 0;
        for (name, cipher) in &grant.fields {
            if name == field || (group && name.starts_with("backup:")) {
                let bytes = crypto::open(&s.daily, &grant.aad(name), cipher)?;
                if found > 0 {
                    out.push('\n');
                }
                out.push_str(std::str::from_utf8(&bytes).map_err(|_| Error::Corrupt)?);
                found += 1;
            }
        }
        if found == 0
            || (group && found != s.entry(id)?.backup_codes.len())
            || !grant.valid(&s.snapshot)
        {
            return Err(Error::Expired);
        }
        Ok(take(&mut *out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_on_either_clock_denies_copy() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open(&dir.path().join("test.db"))?;
        let master = "synthetic-123";
        v.create(master)?;
        let mut draft = Draft::default();
        draft.password = "sample".into();
        let id = v.save(draft, None, None)?.layout.all_ids[0].clone();
        for (name, ttl) in [("password", 15), ("all", 120)] {
            let grant = v.show(&id, name, master)?;
            let original = v.session()?.view.as_ref().unwrap().deadline;
            // Check both clocks at exact elapsed seconds, including 14 and 119.
            for elapsed in [0, 1, ttl - 1, ttl] {
                let remaining = ttl - elapsed;
                let session = v.session()?;
                let view = session.view.as_ref().unwrap();
                let at = original - Duration::from_secs(remaining);
                let wall = grant.expires_at - 1000 * remaining;
                assert_eq!(view.valid_at(&session.snapshot, at, wall), elapsed < ttl);
                if elapsed < ttl {
                    assert_eq!(v.visible_value(&id, "password", &grant.token)?, "sample");
                }
            }
            let view = v.session()?.view.as_mut().unwrap();
            assert_eq!(view.deadline, original);
            assert!(
                view.deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    >= ttl - 1
            );
            view.deadline -= Duration::from_secs(ttl);
            assert_eq!(
                v.visible_value(&id, "password", &grant.token),
                Err(Error::Expired)
            );
        }
        let grant = v.show(&id, "all", master)?;
        v.session()?.view.as_mut().unwrap().expires_at = 0;
        assert_eq!(
            v.visible_value(&id, "password", &grant.token),
            Err(Error::Expired)
        );
        Ok(())
    }
}
