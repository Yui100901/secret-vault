//! Only provisioning metadata goes back to the editor. A QR payload never
//! leaves the native process and is retained encrypted only while editing.
use super::*;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotpReview {
    pub issuer: String,
    pub account: String,
    pub algorithm: String,
    pub digits: u32,
    pub period: u64,
    pub token: Option<String>,
}

pub(super) struct Pending {
    token: String,
    id: Option<String>,
    payload: Vec<u8>,
    pub(super) deadline: Instant,
}

fn aad(token: &str, version: &str, id: Option<&str>) -> String {
    format!("PVLT/provision/{token}/{version}/{}", id.unwrap_or("new"))
}

impl Vault {
    pub fn review_totp(
        &mut self,
        id: Option<&str>,
        input: &str,
        from_qr: bool,
    ) -> Result<TotpReview> {
        let s = self.session()?;
        if let Some(id) = id {
            if !s.snapshot.entries.contains_key(&key(id)?) {
                return Err(Error::Invalid);
            }
        }
        if input.len() > 8192
            || (from_qr
                && !input
                    .trim()
                    .get(..10)
                    .is_some_and(|p| p.eq_ignore_ascii_case("otpauth://")))
        {
            return Err(Error::Invalid);
        }
        let mut config = otp::parse(input)?;
        // A QR label is untrusted. Do not display a label that repeats the
        // seed or a binding link as ordinary account metadata.
        for value in [&config.account, &config.issuer] {
            let clean = Zeroizing::new(value.to_ascii_uppercase().replace([' ', '-'], ""));
            if clean.contains("OTPAUTH://")
                || clean.contains(&config.secret)
                || value.chars().any(char::is_control)
            {
                return Err(Error::Invalid);
            }
        }
        let mut review = TotpReview {
            issuer: take(&mut config.issuer),
            account: take(&mut config.account),
            algorithm: take(&mut config.algorithm),
            digits: config.digits,
            period: config.period,
            token: None,
        };
        if from_qr {
            let token = random_id()?;
            let binding = aad(&token, &s.version, id);
            let payload = crypto::seal_otp(&s.daily, binding.as_bytes(), input.as_bytes())?;
            review.token = Some(token.clone());
            s.provision = Some(Pending {
                id: id.map(str::to_owned),
                token,
                payload,
                deadline: Instant::now() + IDLE,
            });
        }
        Ok(review)
    }

    pub fn dismiss_totp(&mut self, token: &str) {
        if let Some(s) = &mut self.active {
            if s.provision.as_ref().is_some_and(|p| p.token == token) {
                s.provision = None;
            }
        }
    }

    pub fn save_with_qr(
        &mut self,
        token: &str,
        mut draft: Draft,
        id: Option<&str>,
        master: Option<&str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<State> {
        let s = self.session()?;
        let pending = s
            .provision
            .as_ref()
            .filter(|p| p.token == token && p.id.as_deref() == id)
            .ok_or(Error::Expired)?;
        if !draft.totp.is_empty() {
            return Err(Error::Invalid);
        }
        let binding = aad(token, &s.version, id);
        let text = crypto::open_otp(&s.daily, binding.as_bytes(), &pending.payload)?;
        draft.totp = std::str::from_utf8(&text)
            .map_err(|_| Error::Invalid)?
            .to_owned();
        drop(text);
        // The regular save path still checks the master password on replacement,
        // rejects conflicting remove instructions and invalidates pending scans.
        self.save_checked(draft, id, master, check)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "fixture master";
    const KEY: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    const URI: &str = "otpauth://totp/Example%3Aalice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn all_three_paths_produce_the_same_rfc_code_without_exposing_the_seed() {
        let temp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(&temp.path().join("vault.db")).unwrap();
        v.create(MASTER).unwrap();
        for (i, (source, qr)) in [(KEY, false), (URI, false), (URI, true)]
            .into_iter()
            .enumerate()
        {
            let r = v.review_totp(None, source, qr).unwrap();
            assert_eq!((r.algorithm.as_str(), r.digits, r.period), ("SHA1", 6, 30));
            if i > 0 {
                assert_eq!(
                    (r.issuer.as_str(), r.account.as_str()),
                    ("Example", "alice")
                );
            }
            let json = serde_json::to_string(&r).unwrap();
            assert!(!json.contains(KEY) && !json.contains("otpauth"));
            assert_eq!(v.list().unwrap().entries.len(), i);
            let mut draft = Draft::default();
            draft.name.push_str(&format!("fixture {i}"));
            let state = if qr {
                v.save_with_qr(&r.token.unwrap(), draft, None, None, || Ok(()))
                    .unwrap()
            } else {
                assert!(r.token.is_none());
                draft.totp = source.to_owned();
                v.save(draft, None, None).unwrap()
            };
            let s = v.session().unwrap();
            let entry = s.entry(&state.layout.all_ids[i]).unwrap();
            let mut config = entry.totp.clone().unwrap();
            config.secret = s.codec().otp_secret(&entry).unwrap();
            assert_eq!(otp::generate(&config, 59).unwrap(), "287082");
        }
        let custom = format!("{URI}&algorithm=SHA-256&digits=8&period=60");
        let r = v.review_totp(None, &custom, true).unwrap();
        assert_eq!(
            (r.algorithm.as_str(), r.digits, r.period),
            ("SHA256", 8, 60)
        );
        for bad in [
            KEY,
            "https://invalid.test",
            &format!("{URI}&secret={KEY}"),
            &format!("{URI}&digits=7"),
            &format!("{URI}&issuer={KEY}"),
        ] {
            assert!(matches!(
                v.review_totp(None, bad, true),
                Err(Error::Invalid)
            ));
        }
    }

    #[test]
    fn unnamed_qr_can_be_named_once_and_restored_as_a_totp_only_account() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("quick.db");
        let mut vault = Vault::open(&path)?;
        vault.create(MASTER)?;
        let uri = format!("otpauth://totp/?secret={KEY}&period=60&digits=8");
        let review = vault.review_totp(None, &uri, true)?;
        assert!(review.issuer.is_empty() && review.account.is_empty());
        let token = review.token.unwrap();
        assert!(vault.list()?.entries.is_empty());
        let mut named = Draft::default();
        named.name = "我的动态码".into();
        let state = vault.save_with_qr(&token, named.clone(), None, None, || Ok(()))?;
        let id = &state.layout.all_ids[0];
        assert_eq!(
            vault
                .save_with_qr(&token, named, None, None, || Ok(()))
                .err(),
            Some(Error::Expired)
        );
        let state = vault.favorite(id, true)?;
        let image = vault.snapshot(&state.version)?;
        drop(vault);
        let check = |v: &mut Vault| -> Result<()> {
            let state = v.unlock(MASTER)?;
            assert_eq!(state.entries.len(), 1);
            let a = &state.entries[0];
            assert!(a.has_totp && !a.has_password && a.name == "我的动态码");
            assert!(a.urls.is_empty() && a.username.is_empty() && a.email.is_empty());
            assert_eq!(&state.layout.favorite_ids, &state.layout.all_ids);
            // The same counter as RFC 6238 at 1,111,111,109 s for a 60 s period.
            let code = v.totp_with_clock(id, || Ok(2_222_222_218))?;
            assert_eq!(code.code, "07081804");
            assert_eq!(code.expires_at, 2_222_222_220);
            Ok(())
        };
        check(&mut Vault::open(&path)?)?;
        let mut other = Vault::open(&temp.path().join("other.db"))?;
        let plan = other.review_restore(None, None, &image, MASTER, || Ok(()))?;
        other.confirm_restore(&plan.token, true, || Ok(()))?;
        check(&mut other)
    }

    #[test]
    fn staged_qr_is_bound_to_the_editor_and_never_bypasses_reauthentication() {
        let temp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(&temp.path().join("vault.db")).unwrap();
        v.create(MASTER).unwrap();
        let draft = || {
            let mut d = Draft::default();
            d.name.push_str("test");
            d
        };
        let mut original = draft();
        original.totp = "JBSWY3DPEHPK3PXP".into();
        let state = v.save(original, None, None).unwrap();
        let account = state.layout.all_ids[0].as_str();
        let id = Some(account);
        let scan = |v: &mut Vault| v.review_totp(id, URI, true).unwrap().token.unwrap();
        let rejected = |v: &mut Vault, token: &str| {
            assert!(matches!(
                v.save_with_qr(token, draft(), id, Some(MASTER), || Ok(())),
                Err(Error::Expired)
            ))
        };
        let token = scan(&mut v);
        v.dismiss_totp(&token);
        rejected(&mut v, &token);
        let token = scan(&mut v);
        v.session().unwrap().provision.as_mut().unwrap().deadline = Instant::now();
        rejected(&mut v, &token);
        let token = scan(&mut v);
        v.lock();
        v.unlock(MASTER).unwrap();
        rejected(&mut v, &token);
        let older = scan(&mut v);
        let token = scan(&mut v);
        v.dismiss_totp(&older);
        rejected(&mut v, &older);
        assert!(matches!(
            v.save_with_qr(&token, draft(), None, None, || Ok(())),
            Err(Error::Expired)
        ));
        assert!(matches!(
            v.save_with_qr(&token, draft(), id, None, || Ok(())),
            Err(Error::Auth)
        ));
        assert!(matches!(
            v.save_with_qr(&token, draft(), id, Some(MASTER), || Err(Error::Locked)),
            Err(Error::Locked)
        ));
        assert_eq!(
            v.reveal(account, "totp", MASTER).unwrap(),
            "JBSWY3DPEHPK3PXP"
        );
        v.save_with_qr(&token, draft(), id, Some(MASTER), || Ok(()))
            .unwrap();
        rejected(&mut v, &token);
        assert_eq!(v.reveal(account, "totp", MASTER).unwrap(), KEY);
    }
}
