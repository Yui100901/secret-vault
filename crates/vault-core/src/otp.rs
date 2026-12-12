//! RFC 6238 calculations. Never include the URI or the secret in parse errors.

use crate::{Error, Otp, Result};
use data_encoding::{BASE32, BASE32_NOPAD};
use hmac::{digest::KeyInit, Hmac, Mac};
use percent_encoding::percent_decode_str;
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use url::Url;
use zeroize::{Zeroize, Zeroizing};

fn decode(secret: &str) -> Result<Zeroizing<Vec<u8>>> {
    // Some authenticators group the key for readability and some retain padding.
    let mut clean = Zeroizing::new(Vec::with_capacity(secret.len()));
    clean.extend(
        secret
            .bytes()
            .filter(|c| !c.is_ascii_whitespace() && *c != b'-')
            .map(|c| c.to_ascii_uppercase()),
    );
    if clean.is_empty() {
        return Err(Error::Invalid);
    }
    let encoding = if clean.ends_with(b"=") {
        BASE32
    } else {
        BASE32_NOPAD
    };
    let len = encoding
        .decode_len(clean.len())
        .map_err(|_| Error::Invalid)?;
    let mut key = Zeroizing::new(vec![0u8; len]);
    let count = encoding
        .decode_mut(&clean, &mut key)
        .map_err(|_| Error::Invalid)?;
    key.truncate(count);
    Ok(key)
}

// RFC 4226 §5.3 dynamic truncation. The three supported digests are all >= 20 bytes.
fn truncate<M: Mac + KeyInit>(key: &[u8], counter: u64) -> Result<u32> {
    let mut mac = <M as Mac>::new_from_slice(key).map_err(|_| Error::Invalid)?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let i = (digest[digest.len() - 1] & 0x0f) as usize;
    let bytes = [digest[i], digest[i + 1], digest[i + 2], digest[i + 3]];
    Ok(u32::from_be_bytes(bytes) & 0x7fff_ffff)
}

fn checked_key(otp: &Otp) -> Result<Zeroizing<Vec<u8>>> {
    if !matches!(otp.digits, 6 | 8)
        || !matches!(otp.algorithm.as_str(), "SHA1" | "SHA256" | "SHA512")
        || otp.period == 0
        || otp.period > 86_400
    {
        return Err(Error::Invalid);
    }
    decode(&otp.secret)
}

pub(crate) fn validate(otp: &Otp) -> Result<()> {
    // The portable representation has one spelling for a key. Relaxed
    // grouping and padding are only accepted at the provisioning boundary.
    if !otp
        .secret
        .bytes()
        .all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
    {
        return Err(Error::Invalid);
    }
    checked_key(otp).map(|_| ())
}

pub(crate) fn generate(otp: &Otp, unix: u64) -> Result<String> {
    let key = checked_key(otp)?;
    let counter = unix / otp.period;
    let value = match otp.algorithm.as_str() {
        "SHA1" => truncate::<Hmac<Sha1>>(&key, counter)?,
        "SHA256" => truncate::<Hmac<Sha256>>(&key, counter)?,
        "SHA512" => truncate::<Hmac<Sha512>>(&key, counter)?,
        _ => return Err(Error::Invalid),
    };
    let code = value % 10u32.pow(otp.digits);
    let width = otp.digits as usize;
    Ok(format!("{code:0width$}"))
}

pub(crate) fn parse(input: &str) -> Result<Otp> {
    let input = input.trim();
    let mut otp = Otp {
        secret: String::new(),
        issuer: String::new(),
        account: String::new(),
        algorithm: "SHA1".into(),
        digits: 6,
        period: 30,
    };
    if input.contains("://") {
        // Keep the seed out of the URL parser's owned serialization.
        let (label_uri, query) = input.split_once('?').ok_or(Error::Invalid)?;
        let uri = Url::parse(label_uri).map_err(|_| Error::Invalid)?;
        if uri.scheme() != "otpauth"
            || !uri
                .host_str()
                .is_some_and(|h| h.eq_ignore_ascii_case("totp"))
            || !uri.username().is_empty()
            || uri.password().is_some()
            || uri.port().is_some()
            || input.contains('#')
        {
            return Err(Error::Invalid);
        }
        let label = percent_decode_str(uri.path().trim_start_matches('/'))
            .decode_utf8()
            .map_err(|_| Error::Invalid)?;
        let (issuer, account) = label.split_once(':').unwrap_or(("", &label));
        otp.issuer = issuer.trim().to_string();
        otp.account = account.trim().to_string();
        let mut seen = std::collections::HashSet::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            let key = key.to_ascii_lowercase();
            if !seen.insert(key.clone()) {
                return Err(Error::Invalid);
            }
            match key.as_str() {
                "secret" => otp.secret = value.into_owned(),
                "issuer" => otp.issuer = value.into_owned(),
                "algorithm" => otp.algorithm = value.to_ascii_uppercase().replace("SHA-", "SHA"),
                "digits" => otp.digits = value.parse().map_err(|_| Error::Invalid)?,
                "period" => otp.period = value.parse().map_err(|_| Error::Invalid)?,
                "counter" => return Err(Error::Invalid),
                _ => {}
            }
        }
    } else {
        otp.secret = input.to_string();
    }
    let key = checked_key(&otp)?;
    otp.secret.zeroize();
    otp.secret = BASE32_NOPAD.encode(&key);
    Ok(otp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_appendix_b() {
        let cases = [
            (59, ["94287082", "46119246", "90693936"]),
            (1_111_111_109, ["07081804", "68084774", "25091201"]),
            (1_111_111_111, ["14050471", "67062674", "99943326"]),
            (1_234_567_890, ["89005924", "91819424", "93441116"]),
            (2_000_000_000, ["69279037", "90698825", "38618901"]),
            (20_000_000_000, ["65353130", "77737706", "47863826"]),
        ];
        let seed = b"1234567890".repeat(7);
        for (i, (algorithm, length)) in [("SHA1", 20), ("SHA256", 32), ("SHA512", 64)]
            .iter()
            .enumerate()
        {
            let secret = BASE32_NOPAD.encode(&seed[..*length]);
            let otp = parse(&format!(
                "otpauth://totp/Test?secret={secret}&algorithm={algorithm}&digits=8"
            ))
            .unwrap();
            for (instant, expected) in cases {
                assert_eq!(generate(&otp, instant).unwrap(), expected[i]);
            }
        }
    }

    #[test]
    fn grouped_secret_and_nondefault_period() {
        let otp = parse("gezd gnbv-gy3t qojq gezd gnbv gy3t qojq").unwrap();
        assert_eq!(generate(&otp, 59).unwrap(), "287082");
        let custom =
            parse("otpauth://totp/Test?period=60&secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        assert_eq!(generate(&custom, 60).unwrap(), "287082");
        assert_ne!(generate(&custom, 59).unwrap(), "287082");
    }

    #[test]
    fn uri_preserves_plus_signs_and_canonicalizes_the_seed() {
        let otp = parse("otpauth://totp/Ex%20Ample%3Auser+tag%40example.test?secret=jbswy3dpehpk3pxp&algorithm=SHA-256").unwrap();
        assert_eq!(otp.account, "user+tag@example.test");
        assert_eq!(otp.issuer, "Ex Ample");
        assert_eq!(otp.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(otp.algorithm, "SHA256");
    }

    #[test]
    fn reject_invalid_or_ambiguous_provisioning() {
        for input in [
            "",
            "----",
            "   ",
            "invalid-key!",
            "otpauth://hotp/Test?secret=JBSWY3DPEHPK3PXP&counter=0",
            "otpauth://totp/Test",
            "otpauth://totp/Test?secret=JBSWY3DPEHPK3PXP&secret=GEZDGNBV",
            "otpauth://totp/Test?secret=JBSWY3DPEHPK3PXP&digits=18",
            "otpauth://totp/Test?secret=JBSWY3DPEHPK3PXP&period=0",
            "otpauth://totp/Test?secret=JBSWY3DPEHPK3PXP&period=86401",
            "otpauth://totp/Test?secret=JBSWY3DPEHPK3PXP&algorithm=md5",
            "https://example.com/?secret=JBSWY3DPEHPK3PXP",
        ] {
            assert!(parse(input).is_err());
        }
    }
}
