use crate::{
    crypto::{self, Daily},
    otp,
    records::{index, key, random_id, Codec},
    store::{Snapshot, Store},
    transfer, Account, BackupCode, Code, Draft, Entry, Error, ImportResult, Layout, Result, State,
    Transfer,
};
use std::{
    collections::HashSet,
    mem::take,
    path::Path,
    time::{Duration, Instant},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use zeroize::Zeroizing;

mod background;
pub use background::BackgroundSettings;
mod device;
mod edit;
mod provision;
pub use provision::TotpReview;
mod snapshot;
pub use snapshot::{RestoreReview, RollbackCopy};
mod import;
pub use import::{ImportOutcome, ImportPreview};
mod view;
pub use view::ViewGrant;

// Import/export must never bind an ID to an unrelated record already in the target vault.
fn detach_links(entry: &mut Entry, keep: impl Fn(&str) -> bool) -> bool {
    let mut changed = false;
    let mut pending = HashSet::new();
    entry.login_links.retain_mut(|link| {
        if link.account_id.as_deref().is_some_and(|id| !keep(id)) {
            link.account_id = None;
            changed = true;
        }
        link.account_id.is_some() || pending.insert(link.provider.to_lowercase())
    });
    changed
}

const IDLE: Duration = Duration::from_secs(300);
const MAX_BYTES: usize = 64 * 1024 * 1024;

pub struct Vault {
    store: Store,
    initialized: bool,
    active: Option<Session>,
    staged: Option<snapshot::Staged>,
}

struct Session {
    version: String,
    background: BackgroundSettings,
    background_box: Option<Vec<u8>>,
    pending: Option<import::Pending>,
    provision: Option<provision::Pending>,
    restore_permit: Option<String>,
    snapshot: Snapshot,
    daily: Daily,
    last: Instant,
    view: Option<view::Access>,
}

fn timestamp() -> Result<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| Error::Invalid)
}

// A source device's clock can be ahead of ours. Preserve the ordering required
// by the transfer format when a record changes, even after a clock correction.
fn edit_timestamp(entry: &Entry) -> Result<String> {
    OffsetDateTime::now_utc()
        .max(transfer::parse_time(&entry.created_at)?)
        .max(transfer::parse_time(&entry.updated_at)?)
        .format(&Rfc3339)
        .map_err(|_| Error::Invalid)
}
fn manual() -> Layout {
    Layout {
        all_mode: "manual".into(),
        favorites_mode: "manual".into(),
        ..Default::default()
    }
}
fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < 8 {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn same_members(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().collect::<HashSet<_>>() == b.iter().collect::<HashSet<_>>()
}
impl Session {
    fn codec(&self) -> Codec<'_> {
        Codec {
            vault_id: self.snapshot.header.vault_id,
            daily: &self.daily,
        }
    }
    fn entry(&self, id: &str) -> Result<Entry> {
        self.codec().entry(&self.snapshot, id)
    }
    fn state(&self, snapshot: &Snapshot) -> Result<State> {
        let codec = self.codec();
        let layout = codec.layout(snapshot)?;
        let all = layout.all_ids.iter().collect::<HashSet<_>>();
        let fav = layout.favorite_ids.iter().collect::<HashSet<_>>();
        if all.len() != snapshot.entries.len()
            || all.len() != layout.all_ids.len()
            || fav.len() != layout.favorite_ids.len()
            || !fav.is_subset(&all)
        {
            return Err(Error::Corrupt);
        }
        let entries = layout
            .all_ids
            .iter()
            .map(|id| {
                let e = codec.entry(snapshot, id).map_err(|_| Error::Corrupt)?;
                Ok(Account::from(&e))
            })
            .collect::<Result<_>>()?;
        Ok(State {
            entries,
            layout,
            background: self.background,
            version: self.version.clone(),
        })
    }
}

impl Vault {
    pub fn open(path: &Path) -> Result<Self> {
        let store = Store::open(path)?;
        let initialized = store.load()?.is_some();
        Ok(Self {
            store,
            initialized,
            active: None,
            staged: None,
        })
    }
    pub fn status(&mut self) -> &'static str {
        self.expire();
        if self.active.is_some() {
            "open"
        } else if self.initialized {
            "locked"
        } else {
            "empty"
        }
    }
    fn expire(&mut self) {
        if let Some(s) = &mut self.active {
            if s.provision
                .as_ref()
                .is_some_and(|p| Instant::now() >= p.deadline)
            {
                s.provision = None;
            }
            if s.view
                .as_ref()
                .is_some_and(|grant| !grant.valid(&s.snapshot))
            {
                s.view = None;
            }
        }
        if self
            .active
            .as_ref()
            .is_some_and(|s| s.last.elapsed() >= IDLE)
        {
            self.lock()
        }
    }
    fn session(&mut self) -> Result<&mut Session> {
        self.expire();
        // Another process can change credentials while this session is open.
        // Revoke pending grants and the session before serving any data.
        if let Some(active) = &self.active {
            if !self
                .store
                .credentials_current(&active.snapshot, active.background_box.as_deref())?
            {
                self.lock();
                return Err(Error::Locked);
            }
        }
        self.active.as_mut().ok_or(Error::Locked)
    }
    /// Activity is explicit. Timer-driven TOTP refreshes must not extend a session.
    pub fn touch(&mut self) -> Result<()> {
        self.session()?.last = Instant::now();
        Ok(())
    }
    pub fn lock(&mut self) {
        self.staged = None;
        self.active = None;
    }
    pub fn create(&mut self, master: &str) -> Result<State> {
        self.create_checked(master, || Ok(()))
    }
    pub fn create_checked(
        &mut self,
        master: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        if self.initialized {
            return Err(Error::Conflict);
        }
        check_password(master)?;
        check()?;
        let (header, daily) = crypto::create(master)?;
        let layout = Codec {
            vault_id: header.vault_id,
            daily: &daily,
        }
        .seal_layout(1, &manual())?;
        let snapshot = Snapshot {
            header,
            device: None,
            layout,
            entries: Default::default(),
        };
        let version = random_id()?;
        self.store.commit_checked(None, &snapshot, check)?;
        self.staged = None;
        self.initialized = true;
        self.active = Some(Session {
            background: BackgroundSettings::default(),
            background_box: None,
            pending: None,
            provision: None,
            restore_permit: None,
            version,
            daily,
            snapshot,
            last: Instant::now(),
            view: None,
        });
        self.list()
    }
    pub fn unlock(&mut self, master: &str) -> Result<State> {
        self.lock();
        let snapshot = self.store.load()?.ok_or(Error::Invalid)?;
        let daily = crypto::unlock(&snapshot.header, master)?;
        self.start_session(snapshot, daily)
    }

    fn start_session(&mut self, snapshot: Snapshot, daily: Daily) -> Result<State> {
        let background_box = self.store.background_box()?;
        let mut session = Session {
            background: BackgroundSettings::load(&daily, &snapshot, background_box.as_deref()),
            background_box,
            pending: None,
            provision: None,
            restore_permit: None,
            version: random_id()?,
            daily,
            snapshot,
            last: Instant::now(),
            view: None,
        };
        let state = session.state(&session.snapshot)?;
        // Reset only after every encrypted record has been authenticated.
        // A concurrent lockout, revocation or vault replacement invalidates this attempt.
        if session
            .snapshot
            .device
            .as_ref()
            .is_some_and(|d| !d.binding.id.is_empty() && d.binding.failures > 0)
        {
            let mut reset = session.snapshot.clone();
            let slot = reset.device.as_mut().ok_or(Error::Corrupt)?;
            slot.binding.failures = 0;
            self.store
                .commit_checked(Some(&session.snapshot), &reset, || Ok(()))?;
            session.snapshot = reset;
        } else if self.store.load()?.as_ref() != Some(&session.snapshot) {
            return Err(Error::Conflict);
        }
        // Policy is local and excluded from snapshots. Check it separately
        // before publishing an unlock that may have taken time to authenticate.
        if self.store.background_box()? != session.background_box {
            return Err(Error::Conflict);
        }
        self.active = Some(session);
        self.initialized = true;
        Ok(state)
    }
    pub fn list(&mut self) -> Result<State> {
        let s = self.session()?;
        s.state(&s.snapshot)
    }
    /// An input form is valid for exactly the session and committed state it showed.
    /// Check disk too: a second process may have changed rows or rotated the header.
    pub fn require_version(&mut self, expected: &str) -> Result<()> {
        if self.session()?.version != expected {
            return Err(Error::Conflict);
        }
        let current = self.active.as_ref().ok_or(Error::Locked)?;
        if self.store.load()?.as_ref() != Some(&current.snapshot) {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    fn commit(
        &mut self,
        mut next: Snapshot,
        layout: Option<Layout>,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        let session = self.session()?;
        if let Some(layout) = layout {
            next.layout = session
                .codec()
                .seal_layout(next.layout.revision + 1, &layout)?;
        }
        let mut state = session.state(&next)?;
        state.version = random_id()?;
        let session = self.active.as_mut().ok_or(Error::Locked)?;
        self.store
            .commit_checked(Some(&session.snapshot), &next, || {
                check()?;
                if session.last.elapsed() >= IDLE {
                    return Err(Error::Locked);
                }
                Ok(())
            })?;
        self.staged = None;
        session.pending = None;
        session.provision = None;
        session.restore_permit = None;
        session.version = state.version.clone();
        session.snapshot = next;
        Ok(state)
    }
    pub fn change_master(&mut self, old: &str, new: &str) -> Result<()> {
        self.change_master_checked(old, new, || Ok(()))
    }
    pub fn change_master_checked(
        &mut self,
        old: &str,
        new: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<()> {
        check_password(new)?;
        let mut next = self.session()?.snapshot.clone();
        next.header = crypto::rewrap(&next.header, old, new)?;
        // The old enrollment is bound to the old encrypted header.
        next.device = None;
        check()?;
        self.commit(next, None, check)?;
        self.lock();
        Ok(())
    }
    pub fn save(&mut self, draft: Draft, id: Option<&str>, master: Option<&str>) -> Result<State> {
        self.save_checked(draft, id, master, || Ok(()))
    }
    pub fn save_checked(
        &mut self,
        mut draft: Draft,
        id: Option<&str>,
        master: Option<&str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        let session = self.session()?;
        for link in &draft.login_links {
            if let Some(target) = &link.account_id {
                if !session.snapshot.entries.contains_key(&key(target)?) {
                    return Err(Error::Invalid);
                }
            }
        }
        let old = id.map(|id| session.entry(id)).transpose()?;
        let edits = edit::prepare(session, old.as_ref(), &mut draft, master)?;
        let now = old.as_ref().map_or_else(timestamp, edit_timestamp)?;
        let mut e = Entry {
            id: match id {
                Some(id) => id.into(),
                None => random_id()?,
            },
            created_at: old
                .as_ref()
                .map_or_else(|| now.clone(), |e| e.created_at.clone()),
            updated_at: now,
            name: take(&mut draft.name),
            aliases: take(&mut draft.aliases),
            urls: take(&mut draft.urls),
            username: take(&mut draft.username),
            email: take(&mut draft.email),
            phone: take(&mut draft.phone),
            note: take(&mut draft.note),
            keys: take(&mut draft.keys),
            password: (!draft.password.is_empty()).then(|| take(&mut draft.password)),
            totp: (!draft.totp.is_empty())
                .then(|| otp::parse(&draft.totp))
                .transpose()?,
            sensitive_note: (!draft.sensitive_note.is_empty())
                .then(|| take(&mut draft.sensitive_note)),
            login_links: take(&mut draft.login_links),
            backup_codes: if !draft.remove_backups.is_empty() {
                edits.codes
            } else {
                take(&mut draft.backup_codes)
                    .into_iter()
                    .map(|value| BackupCode {
                        value,
                        used_at: None,
                    })
                    .collect()
            },
            fields: edits.fields,
        };
        let retained = old.as_ref().is_some_and(|o| {
            (!edits.clear_password && o.password.is_some())
                || (!edits.clear_totp && o.totp.is_some())
                || (!edits.clear_note && o.sensitive_note.is_some())
                || (draft.remove_backups.is_empty() && !o.backup_codes.is_empty())
                || (draft.remove_keys.is_empty() && !o.keys.is_empty())
        });
        transfer::validate_edit(&e, retained)?;
        let codec = session.codec();
        codec.seal_changes(&mut e, &edits.retained)?;
        let mut next = session.snapshot.clone();
        let mut layout = None;
        if let Some(mut old) = old {
            if !edits.clear_password && e.password.is_none() {
                e.password = old.password.take();
            }
            if !edits.clear_totp && e.totp.is_none() {
                e.totp = old.totp.take();
            }
            if !edits.clear_note && e.sensitive_note.is_none() {
                e.sensitive_note = old.sensitive_note.take();
            }
            if draft.remove_keys.is_empty() && e.keys.is_empty() {
                e.keys = take(&mut old.keys);
            }
            if draft.remove_backups.is_empty() && e.backup_codes.is_empty() {
                e.backup_codes = take(&mut old.backup_codes);
            }
        } else {
            let mut updated = codec.layout(&next)?;
            updated.all_ids.push(e.id.clone());
            layout = Some(updated);
        }
        codec.write(&mut next, &e)?;
        check()?;
        self.commit(next, layout, check)
    }
    pub fn remove(&mut self, id: &str, master: &str) -> Result<State> {
        self.remove_checked(id, master, || Ok(()))
    }
    pub fn remove_checked(
        &mut self,
        id: &str,
        master: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        let s = self.session()?;
        crypto::verify(&s.snapshot.header, master)?;
        let mut next = s.snapshot.clone();
        next.entries.remove(&key(id)?).ok_or(Error::Invalid)?;
        let mut layout = s.codec().layout(&next)?;
        layout.favorite_ids.retain(|x| x != id);
        layout.all_ids.retain(|x| x != id);
        for other in &layout.all_ids {
            let mut e = s.entry(other)?;
            if detach_links(&mut e, |target| target != id) {
                e.updated_at = edit_timestamp(&e)?;
                s.codec().write(&mut next, &e)?;
            }
        }
        check()?;
        self.commit(next, Some(layout), check)
    }
    fn update_layout(
        &mut self,
        check: impl Fn() -> Result<()>,
        change: impl FnOnce(&mut Layout) -> Result<()>,
    ) -> Result<State> {
        let s = self.session()?;
        let mut layout = s.codec().layout(&s.snapshot)?;
        change(&mut layout)?;
        let next = s.snapshot.clone();
        self.commit(next, Some(layout), check)
    }
    pub fn favorite(&mut self, id: &str, enabled: bool) -> Result<State> {
        self.favorite_checked(id, enabled, || Ok(()))
    }
    pub fn favorite_checked(
        &mut self,
        id: &str,
        enabled: bool,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        self.update_layout(check, |l| {
            if !l.all_ids.iter().any(|x| x == id) {
                return Err(Error::Invalid);
            }
            if !enabled {
                l.favorite_ids.retain(|x| x != id)
            } else if !l.favorite_ids.iter().any(|x| x == id) {
                l.favorite_ids.push(id.to_owned())
            }
            Ok(())
        })
    }
    pub fn sort(&mut self, view: &str, mode: &str) -> Result<State> {
        self.sort_checked(view, mode, || Ok(()))
    }
    pub fn sort_checked(
        &mut self,
        view: &str,
        mode: &str,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        if !matches!(mode, "manual" | "nameAsc" | "updatedDesc") {
            return Err(Error::Invalid);
        }
        self.update_layout(check, |l| {
            *list_parts(l, view)?.1 = mode.into();
            Ok(())
        })
    }
    pub fn order(&mut self, view: &str, ids: Vec<String>) -> Result<State> {
        self.order_checked(view, ids, || Ok(()))
    }
    pub fn order_checked(
        &mut self,
        view: &str,
        ids: Vec<String>,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        self.update_layout(check, |l| {
            let (current, mode) = list_parts(l, view)?;
            if mode != "manual" || !same_members(current, &ids) {
                return Err(Error::Invalid);
            }
            *current = ids;
            *mode = "manual".into();
            Ok(())
        })
    }
    pub fn website(&mut self, id: &str, position: usize) -> Result<String> {
        let entry = self.session()?.entry(id)?;
        transfer::browser_url(entry.urls.get(position).ok_or(Error::Invalid)?)
    }
    pub fn reveal(&mut self, id: &str, field: &str, master: &str) -> Result<String> {
        let s = self.session()?;
        let e = s.entry(id)?;
        match field {
            "username" => Ok(e.username.clone()),
            "email" => Ok(e.email.clone()),
            "phone" => Ok(e.phone.clone()),
            _ if field.starts_with("plain:") => e
                .fields
                .get(index(field, "plain:")?)
                .filter(|f| !f.sensitive)
                .map(|f| f.value.clone())
                .ok_or(Error::Invalid),
            _ if field.starts_with("url:") => e
                .urls
                .get(index(field, "url:")?)
                .cloned()
                .ok_or(Error::Invalid),
            _ => {
                let secret = crypto::verify(&s.snapshot.header, master)?;
                s.codec().reveal(&e, field, &secret)
            }
        }
    }
    pub fn totp(&mut self, id: &str) -> Result<Code> {
        self.totp_with_clock(id, || {
            OffsetDateTime::now_utc()
                .unix_timestamp()
                .try_into()
                .map_err(|_| Error::Invalid)
        })
    }

    // The clock stays native. Sample after decrypting so a queued copy always
    // uses its own period, independent of the code last sent to the WebView.
    fn totp_with_clock(&mut self, id: &str, clock: impl FnOnce() -> Result<u64>) -> Result<Code> {
        let s = self.session()?;
        let mut entry = s.entry(id)?;
        let secret = s.codec().otp_secret(&entry)?;
        let otp = entry.totp.as_mut().ok_or(Error::Invalid)?;
        otp.secret = secret;
        let now = clock()?;
        let code = otp::generate(otp, now)?;
        Ok(Code {
            code,
            expires_at: now - now % otp.period + otp.period,
        })
    }
    /// CSV is intentionally lossy. Only unwrap passwords for that path.
    pub fn export(
        &mut self,
        format: &str,
        master: &str,
        password: Option<&str>,
        ids: Option<&[String]>,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let s = self.session()?;
        match format {
            "encrypted" => check_password(password.ok_or(Error::Invalid)?)?,
            "json" | "csv" => (),
            _ => return Err(Error::Unsupported),
        }
        let secret = crypto::verify(&s.snapshot.header, master)?;
        let codec = s.codec();
        let mut layout = codec.layout(&s.snapshot)?;
        if let Some(ids) = ids {
            let selected = ids.iter().collect::<HashSet<_>>();
            layout.all_ids.retain(|id| selected.contains(id));
            layout.favorite_ids.retain(|id| selected.contains(id));
            if ids.is_empty() || ids.len() != layout.all_ids.len() {
                return Err(Error::Invalid);
            }
        }
        let mut entries = Vec::new();
        for id in &layout.all_ids {
            let mut e = s.entry(id)?;
            if format == "csv" {
                if e.password.is_none() || e.urls.is_empty() {
                    continue;
                }
                e.password = Some(codec.reveal(&e, "password", &secret)?);
            } else {
                if ids.is_some() {
                    detach_links(&mut e, |target| {
                        layout.all_ids.iter().any(|item| item == target)
                    });
                }
                codec.open_fields(&mut e, &secret)?;
                // An older client could already have written a time before
                // creation. Repair only the outgoing copy, never the source.
                if transfer::parse_time(&e.updated_at)? < transfer::parse_time(&e.created_at)? {
                    e.updated_at.clone_from(&e.created_at);
                }
            }
            entries.push(e);
        }
        drop(secret);
        let bytes = if format == "csv" {
            transfer::export_csv(&entries)?
        } else {
            let doc = Transfer {
                format: "personal-vault".into(),
                version: if entries.iter().any(|e| !e.login_links.is_empty()) {
                    2
                } else {
                    1
                },
                exported_at: timestamp()?,
                layout,
                entries,
            };
            serde_json::to_vec_pretty(&doc).map_err(|_| Error::Invalid)?
        };
        let plain = Zeroizing::new(bytes);
        if plain.len() > MAX_BYTES {
            return Err(Error::Invalid);
        }
        if format == "encrypted" {
            return crypto::encrypt_transfer(password.ok_or(Error::Invalid)?, &plain)
                .map(Zeroizing::new);
        }
        Ok(plain)
    }

    /// Validate and seal all accepted records before a single transactional commit.
    pub fn import(&mut self, bytes: &[u8], password: Option<&str>) -> Result<ImportResult> {
        self.import_checked(bytes, password, || Ok(()))
    }
    pub fn import_checked(
        &mut self,
        bytes: &[u8],
        password: Option<&str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportResult> {
        self.direct_import(bytes, password, check)
    }
}

fn list_parts<'a>(
    layout: &'a mut Layout,
    view: &str,
) -> Result<(&'a mut Vec<String>, &'a mut String)> {
    match view {
        "all" => Ok((&mut layout.all_ids, &mut layout.all_mode)),
        "favorites" => Ok((&mut layout.favorite_ids, &mut layout.favorites_mode)),
        _ => Err(Error::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_clock_skew_is_corrected_only_in_export() -> Result<()> {
        let master = "clock fixture";
        let mut vault = Vault::open(Path::new(":memory:"))?;
        vault.create(master)?;
        let mut draft = Draft::default();
        draft.username = "synthetic".into();
        let id = vault.save(draft, None, None)?.layout.all_ids[0].clone();
        let session = vault.session()?;
        let mut entry = session.entry(&id)?;
        entry.created_at = "2099-01-01T00:00:00.125Z".into();
        entry.updated_at = "2099-01-01T00:00:00Z".into();
        let mut next = session.snapshot.clone();
        session.codec().write(&mut next, &entry)?;
        let state = vault.commit(next, None, || Ok(()))?;

        let bytes = vault.export("json", master, None, None)?;
        let transfer = transfer::parse_json(&bytes)?;
        assert_eq!(transfer.entries[0].created_at, entry.created_at);
        assert_eq!(transfer.entries[0].updated_at, entry.created_at);
        vault.require_version(&state.version)?;
        assert_eq!(vault.session()?.entry(&id)?.updated_at, entry.updated_at);
        Ok(())
    }

    #[test]
    fn totp_rechecks_the_current_period_without_refreshing_activity() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Vault::open(&dir.path().join("clock.db"))?;
        let master = "example test";
        vault.create(master)?;
        let seed = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let mut draft = Draft::default();
        draft.name = "clock".into();
        draft.totp = seed.into();
        let id = vault.save(draft, None, None)?.layout.all_ids[0].clone();
        let last = vault.session()?.last;
        // RFC 4226 Appendix D, counters 1 and 2, then a backwards time change.
        for (instant, expected, expiry) in
            [(59, "287082", 60), (60, "359152", 90), (59, "287082", 60)]
        {
            let code = vault.totp_with_clock(&id, || Ok(instant))?;
            assert_eq!(code.code, expected);
            assert_eq!(code.expires_at, expiry);
            assert_eq!(vault.session()?.last, last);
            assert!(vault.session()?.view.is_none());
        }
        let mut draft = Draft::default();
        draft.name = "custom".into();
        draft.totp = format!("otpauth://totp/Test?secret={seed}&digits=8&period=60");
        vault.save(draft, Some(&id), Some(master))?;
        let code = vault.totp_with_clock(&id, || Ok(60))?;
        assert_eq!(code.code, "94287082");
        assert_eq!(code.expires_at, 120);
        vault.session()?.last -= IDLE;
        assert_eq!(vault.totp(&id).err(), Some(Error::Locked));
        Ok(())
    }

    #[test]
    fn inactivity_revokes_access_even_without_ui() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Vault::open(&dir.path().join("test.db"))?;
        assert_eq!(vault.create("short").err(), Some(Error::Invalid));
        vault.create("example test")?;
        vault.session()?.last -= IDLE;
        assert_eq!(vault.touch(), Err(Error::Locked));
        assert_eq!(vault.list().err(), Some(Error::Locked));
        assert_eq!(vault.status(), "locked");
        Ok(())
    }
}
