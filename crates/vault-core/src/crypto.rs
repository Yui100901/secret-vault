//! Vault format v1. Only Daily survives an ordinary unlock. Callers own the
//! lifetime of their input buffers, and must supply the record/field AAD.

use crate::{Error, Result};
use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::{AeadInPlace, KeyInit, XChaCha20Poly1305};
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256, Deserializable, Kem, OpModeR,
    OpModeS, Serializable,
};
use rand_chacha::ChaCha20Rng;
use rand_core::{OsRng, RngCore, SeedableRng};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

type Key = [u8; 32];
type Nonce = [u8; 24];
type Secret = Zeroizing<Vec<u8>>;
type Suite = X25519HkdfSha256;
type PrivateKey = <Suite as Kem>::PrivateKey;
type PublicKey = <Suite as Kem>::PublicKey;
type EncappedKey = <Suite as Kem>::EncappedKey;

const FORMAT: u16 = 1;
const KDF_PROFILE: u16 = 1;
const TAG: usize = 16;
const NONCE: usize = 24;
const DAILY_LEN: usize = 128;
const REVEAL_LEN: usize = 32;
const HPKE_INFO: &[u8] = b"PVLT/field/v1";

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub vault_id: [u8; 16],
    pub salt: [u8; 16],
    pub daily_box: Vec<u8>,
    pub reveal_box: Vec<u8>,
}

// No Debug, Clone or serialization for unwrapped key material.
#[derive(Zeroize, ZeroizeOnDrop, Default)]
pub(crate) struct Daily {
    record: Key,
    otp: Key,
    backup: Key,
    public: Key,
}

impl Daily {
    fn decode(raw: &[u8]) -> Result<Self> {
        if raw.len() != DAILY_LEN {
            return Err(Error::Corrupt);
        }
        let mut daily = Self::default();
        daily.record.copy_from_slice(&raw[..32]);
        daily.otp.copy_from_slice(&raw[32..64]);
        daily.backup.copy_from_slice(&raw[64..96]);
        daily.public.copy_from_slice(&raw[96..128]);
        Ok(daily)
    }

    fn encode(&self) -> Zeroizing<[u8; DAILY_LEN]> {
        let mut raw = Zeroizing::new([0; DAILY_LEN]);
        raw[..32].copy_from_slice(&self.record);
        raw[32..64].copy_from_slice(&self.otp);
        raw[64..96].copy_from_slice(&self.backup);
        raw[96..].copy_from_slice(&self.public);
        raw
    }
}

pub(crate) struct Reveal(Zeroizing<Key>);

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    fill(&mut bytes)?;
    Ok(bytes)
}

fn fill(dst: &mut [u8]) -> Result<()> {
    OsRng.try_fill_bytes(dst).map_err(|_| Error::Crypto)
}

// The profile is fixed. Never allocate or iterate using a file-supplied cost.
fn derive(password: &str, salt: &[u8; 16]) -> Result<Zeroizing<Key>> {
    if password.is_empty() {
        return Err(Error::Invalid);
    }
    let params = Params::new(65_536, 3, 4, Some(32)).map_err(|_| Error::Crypto)?;
    let mut blocks = Zeroizing::new(Vec::<Block>::new());
    blocks
        .try_reserve_exact(params.block_count())
        .map_err(|_| Error::Crypto)?;
    blocks.resize(params.block_count(), Block::default());
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password.as_bytes(), salt, &mut key[..], &mut blocks[..])
        .map_err(|_| Error::Crypto)?;
    Ok(key)
}

// Prefix can be the nonce alone (a vault box), or the authenticated transfer
// header. Reserve once so the allocator never frees a plaintext copy on growth.
fn encrypt(key: &Key, nonce: &Nonce, aad: &[u8], prefix: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let len = plain
        .len()
        .checked_add(prefix.len() + TAG)
        .ok_or(Error::Invalid)?;
    let mut buf = Zeroizing::new(Vec::new());
    buf.try_reserve_exact(len).map_err(|_| Error::Crypto)?;
    buf.extend_from_slice(prefix);
    buf.extend_from_slice(plain);
    let tag = XChaCha20Poly1305::new(key.into())
        .encrypt_in_place_detached(nonce.into(), aad, &mut buf[prefix.len()..])
        .map_err(|_| Error::Crypto)?;
    buf.extend_from_slice(&tag);
    Ok(std::mem::take(&mut *buf))
}

fn decrypt(key: &Key, nonce: &Nonce, aad: &[u8], payload: &[u8]) -> Result<Secret> {
    if payload.len() < TAG {
        return Err(Error::Corrupt);
    }
    let mut buf = Zeroizing::new(Vec::new());
    buf.try_reserve_exact(payload.len())
        .map_err(|_| Error::Crypto)?;
    buf.extend_from_slice(payload);
    XChaCha20Poly1305::new(key.into())
        .decrypt_in_place(nonce.into(), aad, &mut *buf)
        .map_err(|_| Error::Corrupt)?;
    Ok(buf)
}

fn seal_box(key: &Key, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let nonce: Nonce = random()?;
    encrypt(key, &nonce, aad, &nonce, plain)
}

fn open_box(key: &Key, aad: &[u8], cipher: &[u8]) -> Result<Secret> {
    let nonce = cipher.get(..NONCE).ok_or(Error::Corrupt)?;
    decrypt(
        key,
        nonce.try_into().map_err(|_| Error::Corrupt)?,
        aad,
        &cipher[NONCE..],
    )
}

impl Header {
    fn aad(&self, purpose: &[u8; 8]) -> Vec<u8> {
        let mut aad = Vec::with_capacity(116);
        aad.extend_from_slice(purpose);
        aad.extend_from_slice(&FORMAT.to_be_bytes());
        aad.extend_from_slice(&KDF_PROFILE.to_be_bytes());
        aad.extend_from_slice(&self.vault_id);
        aad.extend_from_slice(&self.salt);
        aad
    }

    fn daily_aad(&self) -> Vec<u8> {
        let mut aad = self.aad(b"PVLT-DAY");
        aad.extend_from_slice(&self.reveal_box);
        aad
    }

    fn validate(&self) -> Result<()> {
        if self.daily_box.len() != NONCE + DAILY_LEN + TAG
            || self.reveal_box.len() != NONCE + REVEAL_LEN + TAG
            || self.daily_box[..NONCE] == self.reveal_box[..NONCE]
        {
            return Err(Error::Corrupt);
        }
        Ok(())
    }

    fn read_daily(&self, kek: &Key) -> Result<Daily> {
        self.validate()?;
        let raw = open_box(kek, &self.daily_aad(), &self.daily_box).map_err(|_| Error::Auth)?;
        Daily::decode(&raw)
    }

    fn read_both(&self, kek: &Key) -> Result<(Daily, Reveal)> {
        let daily = self.read_daily(kek)?;
        let raw = open_box(kek, &self.aad(b"PVLT-REV"), &self.reveal_box)?;
        let private = PrivateKey::from_bytes(&raw).map_err(|_| Error::Corrupt)?;
        let public = PublicKey::from_bytes(&daily.public).map_err(|_| Error::Corrupt)?;
        if Suite::sk_to_pk(&private) != public {
            return Err(Error::Corrupt);
        }
        let mut sk = Zeroizing::new([0; 32]);
        sk.copy_from_slice(&raw);
        Ok((daily, Reveal(sk)))
    }
}

fn wrap(vault_id: [u8; 16], password: &str, daily: &Daily, sk: &Reveal) -> Result<Header> {
    let mut header = Header {
        vault_id,
        salt: random()?,
        daily_box: Vec::new(),
        reveal_box: Vec::new(),
    };
    let kek = derive(password, &header.salt)?;
    header.reveal_box = seal_box(&kek, &header.aad(b"PVLT-REV"), &sk.0[..])?;
    header.daily_box = seal_box(&kek, &header.daily_aad(), &daily.encode()[..])?;
    // Validate both wire envelopes and the HPKE key pair before publication.
    header.read_both(&kek)?;
    Ok(header)
}

pub(crate) fn create(password: &str) -> Result<(Header, Daily)> {
    let mut daily = Daily::default();
    fill(&mut daily.record)?;
    fill(&mut daily.otp)?;
    fill(&mut daily.backup)?;
    let mut seed = Zeroizing::new([0; 32]);
    fill(&mut seed[..])?;
    let (private, public) = Suite::derive_keypair(&seed[..]);
    public.write_exact(&mut daily.public);
    let mut sk = Reveal(Zeroizing::new([0; 32]));
    private.write_exact(&mut sk.0[..]);
    let header = wrap(random()?, password, &daily, &sk)?;
    Ok((header, daily))
}

pub(crate) fn unlock(header: &Header, password: &str) -> Result<Daily> {
    header.validate()?;
    let kek = derive(password, &header.salt)?;
    header.read_daily(&kek)
}

pub(crate) fn authenticate(header: &Header, password: &str) -> Result<(Daily, Reveal)> {
    header.validate()?;
    let kek = derive(password, &header.salt)?;
    header.read_both(&kek)
}

pub(crate) fn verify(header: &Header, password: &str) -> Result<Reveal> {
    let (_, sk) = authenticate(header, password)?;
    Ok(sk)
}

pub(crate) fn rewrap(header: &Header, old: &str, new: &str) -> Result<Header> {
    let (daily, sk) = authenticate(header, old)?;
    wrap(header.vault_id, new, &daily, &sk)
}

// Device authorization protects a random key. It can open only the daily
// capabilities, never the password-derived key or the reveal private key.
pub(crate) fn device_secret() -> Result<Zeroizing<String>> {
    let mut key = Zeroizing::new([0u8; 32]);
    fill(&mut key[..])?;
    Ok(Zeroizing::new(data_encoding::HEXLOWER.encode(&key[..])))
}

fn device_key(secret: &str) -> Result<Zeroizing<Key>> {
    if secret.len() != 64 {
        return Err(Error::Auth);
    }
    let mut key = Zeroizing::new([0u8; 32]);
    data_encoding::HEXLOWER
        .decode_mut(secret.as_bytes(), &mut key[..])
        .map_err(|_| Error::Auth)?;
    Ok(key)
}

impl Header {
    fn device_aad(&self, id: &str, sealed: &str) -> Result<Vec<u8>> {
        self.validate()?;
        crate::records::key(id)?;
        if !(1..=4096).contains(&sealed.len()) {
            return Err(Error::Invalid);
        }
        // Fixed sizes for the authenticated header and local key alias.
        // The trailing platform-specific ciphertext or marker is variable.
        let mut aad = self.aad(b"PVLT-DEV");
        aad.extend(&self.daily_box);
        aad.extend(&self.reveal_box);
        aad.extend(id.as_bytes());
        aad.extend(sealed.as_bytes());
        Ok(aad)
    }

    pub(crate) fn seal_device(
        &self,
        id: &str,
        sealed: &str,
        secret: &str,
        daily: &Daily,
    ) -> Result<Vec<u8>> {
        let aad = self.device_aad(id, sealed)?;
        let key = device_key(secret)?;
        if sealed.contains(secret) {
            return Err(Error::Invalid);
        }
        seal_box(&key, &aad, &daily.encode()[..])
    }

    pub(crate) fn open_device(
        &self,
        id: &str,
        sealed: &str,
        secret: &str,
        envelope: &[u8],
    ) -> Result<Daily> {
        let aad = self.device_aad(id, sealed)?;
        let key = device_key(secret)?;
        let raw = open_box(&key, &aad, envelope).map_err(|_| Error::Auth)?;
        Daily::decode(&raw)
    }
}

pub(crate) fn seal(daily: &Daily, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    seal_box(&daily.record, aad, plain)
}

pub(crate) fn open(daily: &Daily, aad: &[u8], cipher: &[u8]) -> Result<Secret> {
    open_box(&daily.record, aad, cipher)
}

pub(crate) fn seal_otp(daily: &Daily, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    seal_box(&daily.otp, aad, plain)
}

pub(crate) fn open_otp(daily: &Daily, aad: &[u8], cipher: &[u8]) -> Result<Secret> {
    open_box(&daily.otp, aad, cipher)
}

// Base mode does not authenticate the sender. Always store enc || ct inside a
// K_record envelope. The stable field AAD must not include the row revision.
pub(crate) fn protect(daily: &Daily, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let public = PublicKey::from_bytes(&daily.public).map_err(|_| Error::Corrupt)?;
    // hpke 0.12 requires an infallible RNG. Check the OS source before use.
    let mut seed = Zeroizing::new([0; 32]);
    fill(&mut seed[..])?;
    let mut rng = ChaCha20Rng::from_seed(*seed);
    let mut out = Zeroizing::new(Vec::new());
    let size = plain.len().checked_add(32 + TAG).ok_or(Error::Invalid)?;
    out.try_reserve_exact(size).map_err(|_| Error::Crypto)?;
    out.resize(32, 0);
    out.extend_from_slice(plain);
    let (enc, tag) =
        hpke::single_shot_seal_in_place_detached::<ChaCha20Poly1305, HkdfSha256, Suite, _>(
            &OpModeS::Base,
            &public,
            HPKE_INFO,
            &mut out[32..],
            aad,
            &mut rng,
        )
        .map_err(|_| Error::Crypto)?;
    enc.write_exact(&mut out[..32]);
    out.extend_from_slice(&tag.to_bytes());
    Ok(std::mem::take(&mut *out))
}

pub(crate) fn reveal(sk: &Reveal, aad: &[u8], cipher: &[u8]) -> Result<Secret> {
    if cipher.len() < 32 + TAG {
        return Err(Error::Corrupt);
    }
    let private = PrivateKey::from_bytes(&sk.0[..]).map_err(|_| Error::Corrupt)?;
    let enc = EncappedKey::from_bytes(&cipher[..32]).map_err(|_| Error::Corrupt)?;
    let (body, tag_bytes) = cipher[32..].split_at(cipher.len() - 32 - TAG);
    let tag = hpke::aead::AeadTag::from_bytes(tag_bytes).map_err(|_| Error::Corrupt)?;
    let mut buf = Zeroizing::new(body.to_vec());
    hpke::single_shot_open_in_place_detached::<ChaCha20Poly1305, HkdfSha256, Suite>(
        &OpModeR::Base,
        &private,
        &enc,
        HPKE_INFO,
        &mut buf,
        aad,
        &tag,
    )
    .map_err(|_| Error::Corrupt)?;
    Ok(buf)
}

// kind 2 is the portable, independently password-protected JSON container.
// Its 61-byte prefix is fully authenticated, including the 24-byte nonce.
const TRANSFER_PREFIX: usize = 61;
const TRANSFER_MAX: usize = 64 * 1024 * 1024;
const TRANSFER_KIND: u8 = 2;
const MAGIC: &[u8; 8] = b"PVLTFILE";

pub(crate) fn encrypt_transfer(password: &str, data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty() || data.len() > TRANSFER_MAX {
        return Err(Error::Invalid);
    }
    let salt = random()?;
    let nonce: Nonce = random()?;
    let mut prefix = [0; TRANSFER_PREFIX];
    prefix[..8].copy_from_slice(MAGIC);
    prefix[8..10].copy_from_slice(&FORMAT.to_be_bytes());
    prefix[10] = TRANSFER_KIND;
    prefix[11..13].copy_from_slice(&KDF_PROFILE.to_be_bytes());
    prefix[13..29].copy_from_slice(&salt);
    prefix[29..37].copy_from_slice(&(data.len() as u64).to_be_bytes());
    prefix[37..].copy_from_slice(&nonce);
    let key = derive(password, &salt)?;
    encrypt(&key, &nonce, &prefix, &prefix, data)
}

pub(crate) fn decrypt_transfer(password: &str, data: &[u8]) -> Result<Secret> {
    if data.len() <= TRANSFER_PREFIX + TAG || data.len() > TRANSFER_PREFIX + TRANSFER_MAX + TAG {
        return Err(Error::Invalid);
    }
    let (prefix, payload) = data.split_at(TRANSFER_PREFIX);
    if &prefix[..8] != MAGIC
        || prefix[8..10] != FORMAT.to_be_bytes()
        || prefix[10] != TRANSFER_KIND
        || prefix[11..13] != KDF_PROFILE.to_be_bytes()
        || prefix[29..37] != ((payload.len() - TAG) as u64).to_be_bytes()
    {
        return Err(Error::Invalid);
    }
    let salt = prefix[13..29].try_into().map_err(|_| Error::Invalid)?;
    let nonce = prefix[37..].try_into().map_err(|_| Error::Invalid)?;
    let key = derive(password, salt)?;
    decrypt(&key, nonce, prefix, payload).map_err(|_| Error::Auth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hpke_opens_an_independent_wire_fixture() {
        // Python cryptography 50.0.0 hpke.Suite, X25519 / HKDF-SHA256 /
        // ChaCha20Poly1305, info = PVLT/field/v1, empty AAD for this vector.
        let sk = Reveal(Zeroizing::new(std::array::from_fn(|i| i as u8)));
        let field = [
            156, 146, 82, 166, 156, 63, 225, 253, 148, 240, 74, 207, 114, 91, 120, 60, 209, 163,
            15, 232, 44, 248, 201, 238, 243, 40, 243, 37, 103, 95, 169, 36, 250, 156, 213, 6, 128,
            58, 142, 114, 243, 121, 40, 18, 203, 131, 255, 185, 64, 74, 254, 69, 235, 85, 13, 56,
            88, 215,
        ];
        assert_eq!(&reveal(&sk, b"", &field).unwrap()[..], b"test field");
        assert!(reveal(&sk, b"changed", &field).is_err());
    }

    #[test]
    fn domains_nonces_and_aad_are_not_interchangeable() {
        let daily = Daily {
            record: [1; 32],
            otp: [2; 32],
            ..Daily::default()
        };
        let msg = b"test data";
        let record = seal(&daily, b"entry-v1", msg).unwrap();
        let mut otp = seal_otp(&daily, b"seed", msg).unwrap();
        assert_ne!(record, seal(&daily, b"entry-v1", msg).unwrap());
        assert_eq!(&open(&daily, b"entry-v1", &record).unwrap()[..], msg);
        assert_eq!(&open_otp(&daily, b"seed", &otp).unwrap()[..], msg);
        assert!(open(&daily, b"entry-v2", &record).is_err());
        assert!(open(&daily, b"seed", &otp).is_err());
        assert!(open_otp(&daily, b"entry-v1", &record).is_err());
        for n in 0..record.len() {
            assert!(open(&daily, b"entry-v1", &record[..n]).is_err());
        }
        otp[NONCE] ^= 1;
        assert!(open_otp(&daily, b"seed", &otp).is_err());
    }

    #[test]
    fn rewrap_preserves_ciphertexts_and_binds_the_private_key_envelope() {
        let (header, daily) = create(" old master ").unwrap();
        assert_eq!((header.daily_box.len(), header.reveal_box.len()), (168, 72));
        let mut field = protect(&daily, b"entry/field", b"test secret").unwrap();
        let row = seal(&daily, b"row", &field).unwrap();

        let mut damaged = header.clone();
        damaged.reveal_box[NONCE] ^= 1;
        assert!(matches!(unlock(&damaged, " old master "), Err(Error::Auth)));
        damaged.daily_box.truncate(1);
        assert!(matches!(
            unlock(&damaged, " old master "),
            Err(Error::Corrupt)
        ));

        let rotated = rewrap(&header, " old master ", "new master").unwrap();
        assert_ne!(header.salt, rotated.salt);
        assert_eq!(header.vault_id, rotated.vault_id);
        assert!(matches!(verify(&rotated, " old master "), Err(Error::Auth)));
        let (restored, sk) = authenticate(&rotated, "new master").unwrap();
        assert_eq!(&open(&restored, b"row", &row).unwrap()[..], field);
        assert_eq!(
            &reveal(&sk, b"entry/field", &field).unwrap()[..],
            b"test secret"
        );
        assert!(reveal(&sk, b"other/field", &field).is_err());
        assert!(reveal(&sk, b"entry/field", &field[..47]).is_err());
        field[32] ^= 1;
        assert!(reveal(&sk, b"entry/field", &field).is_err());
    }

    #[test]
    fn confidential_fields_are_bound_to_the_account_kind_and_position() -> Result<()> {
        use crate::{records::Codec, Entry, KeyValue};

        let (header, daily) = create("field-boundary-fixture")?;
        let sk = verify(&header, "field-boundary-fixture")?;
        let codec = Codec {
            vault_id: header.vault_id,
            daily: &daily,
        };
        let mut entry = Entry::default();
        entry.id = "01".repeat(16);
        entry.password = Some("fixture-password".into());
        entry.sensitive_note = Some("fixture-note".into());
        for value in ["first-key", "second-key"] {
            entry.keys.push(KeyValue {
                label: "same label".into(),
                value: value.into(),
            });
        }
        codec.seal_fields(&mut entry)?;
        assert!(codec.reveal(&entry, "key:0", &sk)? == "first-key");
        let rejected = |entry: &Entry, field| {
            assert!(matches!(
                codec.reveal(entry, field, &sk),
                Err(Error::Corrupt)
            ));
        };
        let mut other = entry.clone();
        other.id = "02".repeat(16);
        rejected(&other, "password");
        std::mem::swap(&mut entry.password, &mut entry.sensitive_note);
        rejected(&entry, "password");
        rejected(&entry, "sensitiveNote");
        entry.keys.swap(0, 1);
        rejected(&entry, "key:0");
        rejected(&entry, "key:1");
        Ok(())
    }

    #[test]
    fn encrypted_rows_are_bound_to_their_vault_id_account_and_revision() -> Result<()> {
        use crate::{records::Codec, store::Snapshot, Entry, Layout};

        let (header, daily) = create("row-boundary-fixture")?;
        let codec = Codec {
            vault_id: header.vault_id,
            daily: &daily,
        };
        let mut snapshot = Snapshot {
            header,
            device: None,
            layout: codec.seal_layout(1, &Layout::default())?,
            entries: Default::default(),
        };
        let mut entry = Entry::default();
        entry.id = "01".repeat(16);
        entry.password = Some("fixture-password".into());
        codec.seal_fields(&mut entry)?;
        codec.write(&mut snapshot, &entry)?;
        let original = codec.entry(&snapshot, &entry.id)?;
        assert!(original.password == entry.password);

        let mut copy = snapshot.clone();
        copy.entries.get_mut(&[1; 16]).unwrap().revision += 1;
        assert!(matches!(codec.entry(&copy, &entry.id), Err(Error::Corrupt)));
        copy.entries
            .insert([2; 16], snapshot.entries[&[1; 16]].clone());
        assert!(matches!(
            codec.entry(&copy, &"02".repeat(16)),
            Err(Error::Corrupt)
        ));
        let mut wrong_vault = codec.vault_id;
        wrong_vault[0] ^= 1;
        let other = Codec {
            vault_id: wrong_vault,
            daily: &daily,
        };
        assert!(matches!(
            other.entry(&snapshot, &entry.id),
            Err(Error::Corrupt)
        ));
        assert!(codec.entry(&snapshot, &entry.id)?.password == original.password);
        Ok(())
    }

    #[test]
    fn transfer_interoperates_with_external_argon2_and_xchacha_vector() {
        // Independent fixture: Node crypto.argon2Sync + libsodium XChaCha20-Poly1305.
        // Salt = 00..0f, nonce = 00..17. The password includes both spaces.
        let password = " example 密钥 ";
        let file = [
            80, 86, 76, 84, 70, 73, 76, 69, 0, 1, 2, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
            12, 13, 14, 15, 0, 0, 0, 0, 0, 0, 0, 15, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
            14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 243, 36, 238, 7, 177, 143, 83, 5, 232, 4, 146,
            33, 88, 188, 56, 149, 122, 107, 180, 244, 71, 11, 215, 30, 40, 23, 1, 59, 148, 44, 49,
        ];
        let body = br#"{"accounts":[]}"#;
        // Check both primitives independently, including the outgoing framing.
        // Node crypto.argon2Sync: Argon2id, memory 65536 KiB, passes 3, parallelism 4.
        let salt = std::array::from_fn(|i| i as u8);
        let nonce = std::array::from_fn(|i| i as u8);
        let key = derive(password, &salt).unwrap();
        assert_eq!(
            data_encoding::HEXLOWER.encode(&key[..]),
            "9f291a120bfbf4e061e9c6223010bd58cca54dbea818879475e08876744b9f7f"
        );
        let prefix = &file[..TRANSFER_PREFIX];
        assert_eq!(encrypt(&key, &nonce, prefix, prefix, body).unwrap(), file);
        assert_eq!(&decrypt_transfer(password, &file).unwrap()[..], body);
        for i in [0, 8, 10, 11, 29, 36] {
            let mut bad = file;
            bad[i] ^= 1;
            assert!(matches!(
                decrypt_transfer(password, &bad),
                Err(Error::Invalid)
            ));
        }
        for n in 0..file.len() {
            assert!(decrypt_transfer(password, &file[..n]).is_err());
        }
        let mut round_trip = encrypt_transfer(password, body).unwrap();
        assert_eq!(round_trip.len(), file.len());
        assert_eq!(&decrypt_transfer(password, &round_trip).unwrap()[..], body);
        round_trip[TRANSFER_PREFIX] ^= 1;
        assert!(matches!(
            decrypt_transfer(password, &round_trip),
            Err(Error::Auth)
        ));
    }
}
