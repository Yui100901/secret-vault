//! Plaintext transfer boundary. Keep input values out of errors and logs.

use crate::{otp, Entry, Error, Layout, Result, Transfer};
use csv::{ReaderBuilder, StringRecord, WriterBuilder};
use std::collections::HashSet;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use url::Url;

pub(crate) fn parse_time(value: &str) -> Result<OffsetDateTime> {
    if !value.ends_with('Z') {
        return Err(Error::Invalid);
    }
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| Error::Invalid)
}

pub(crate) fn validate_layout(layout: &Layout, entries: &[Entry]) -> Result<()> {
    let valid_mode = |mode: &str| matches!(mode, "manual" | "nameAsc" | "updatedDesc");
    if !valid_mode(&layout.all_mode) || !valid_mode(&layout.favorites_mode) {
        return Err(Error::Invalid);
    }

    let ids: HashSet<_> = entries.iter().map(|item| &item.id).collect();
    let all: HashSet<_> = layout.all_ids.iter().collect();
    let favorites: HashSet<_> = layout.favorite_ids.iter().collect();
    if ids.len() != entries.len()
        || all.len() != layout.all_ids.len()
        || ids != all
        || favorites.len() != layout.favorite_ids.len()
        || !favorites.is_subset(&ids)
        // A deliberately omitted provider is encoded as null. A non-null ID
        // must resolve inside this file before the user makes conflict choices.
        || entries.iter()
            .flat_map(|entry| &entry.login_links)
            .filter_map(|link| link.account_id.as_ref())
            .any(|target| !ids.contains(target))
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(crate) fn parse_json(data: &[u8]) -> Result<Transfer> {
    let document: Transfer = serde_json::from_slice(data).map_err(|_| Error::Invalid)?;
    let linked = document.entries.iter().any(|e| !e.login_links.is_empty());
    if document.format != "personal-vault" || document.version != if linked { 2 } else { 1 } {
        return Err(Error::Unsupported);
    }

    parse_time(&document.exported_at)?;
    for entry in &document.entries {
        let id = &entry.id;
        if id.len() != 32
            || !id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || parse_time(&entry.updated_at)? < parse_time(&entry.created_at)?
        {
            return Err(Error::Invalid);
        }
        validate_entry(entry)?;
    }
    validate_layout(&document.layout, &document.entries)?;
    Ok(document)
}

// Whitespace on headers is incidental. Whitespace on values may be part of a credential.
#[derive(Default)]
struct Columns {
    name: Option<usize>,
    url: Option<usize>,
    username: Option<usize>,
    password: Option<usize>,
    email: Option<usize>,
    phone: Option<usize>,
    note: Option<usize>,
    totp: Option<usize>,
}

impl Columns {
    // Only normalized column names may reach this point, from either header
    // detection or the user's explicit mapping. Reject ambiguous assignments.
    fn parse(names: &[String]) -> Result<Self> {
        let mut columns = Self::default();
        for (i, name) in names.iter().enumerate() {
            let slot = match name.as_str() {
                "" => continue,
                "name" => &mut columns.name,
                "url" => &mut columns.url,
                "username" => &mut columns.username,
                "password" => &mut columns.password,
                "email" => &mut columns.email,
                "phone" => &mut columns.phone,
                "note" => &mut columns.note,
                "totp" => &mut columns.totp,
                _ => return Err(Error::Invalid),
            };
            if slot.replace(i).is_some() {
                return Err(Error::Invalid);
            }
        }
        if [
            columns.username,
            columns.password,
            columns.email,
            columns.phone,
        ]
        .iter()
        .all(Option::is_none)
        {
            return Err(Error::Unsupported);
        }
        Ok(columns)
    }
}

// Return a safe field hint and whether the header is recognized for automatic
// import. Never echo an arbitrary cell from a file without a header into the UI.
fn column_hint(header: &str) -> (&'static str, bool) {
    match header.trim().to_ascii_lowercase().as_str() {
        "name" | "title" => ("name", true),
        "url" | "website" | "origin" => ("url", true),
        "username" | "login" => ("username", true),
        "password" => ("password", true),
        "email" => ("email", true),
        "phone" => ("phone", true),
        "note" | "notes" => ("note", true),
        "otpauth" | "totp" => ("totp", true),
        // Firefox metadata has no corresponding vault fields.
        "httprealm"
        | "formactionorigin"
        | "guid"
        | "timecreated"
        | "timelastused"
        | "timepasswordchanged" => ("", true),
        "服务" | "名称" | "标题" => ("name", false),
        "入口" | "网址" => ("url", false),
        "账号" | "用户名" => ("username", false),
        "口令" | "密码" => ("password", false),
        "邮箱" => ("email", false),
        "电话" => ("phone", false),
        "说明" | "备注" => ("note", false),
        _ => ("", false),
    }
}

pub(crate) enum Csv {
    Map(Vec<String>, usize),
    Rows(Vec<Option<Entry>>),
}

pub(crate) fn read_csv(bytes: &[u8], mapping: Option<&[String]>) -> Result<Csv> {
    if bytes.contains(&0) {
        return Err(Error::Invalid);
    }
    let mut reader = ReaderBuilder::new().from_reader(bytes);
    let headers = reader.headers().map_err(|_| Error::Invalid)?;
    if headers.is_empty() || headers.len() > 256 {
        return Err(Error::Invalid);
    }
    let columns = if let Some(names) = mapping {
        if names.len() != headers.len() {
            return Err(Error::Invalid);
        }
        Columns::parse(names)?
    } else {
        // A partially recognized header could silently drop a password.
        let mut automatic = true;
        let mut hints = Vec::with_capacity(headers.len());
        for header in headers {
            let (field, known) = column_hint(header);
            automatic &= known;
            hints.push(field.to_owned());
        }
        match Columns::parse(&hints) {
            Ok(columns) if automatic => columns,
            _ => {
                let count = reader.records().count();
                if count == 0 {
                    return Err(Error::Invalid);
                }
                return Ok(Csv::Map(hints, count));
            }
        }
    };
    Ok(Csv::Rows(
        reader
            .records()
            .map(|r| r.ok().and_then(|row| columns.entry(&row).ok()))
            .collect(),
    ))
}

#[cfg(test)]
pub(crate) fn parse_csv(bytes: &[u8]) -> Result<(Vec<Entry>, usize)> {
    let Csv::Rows(rows) = read_csv(bytes, None)? else {
        return Err(Error::Unsupported);
    };
    let skipped = rows.iter().filter(|r| r.is_none()).count();
    Ok((rows.into_iter().flatten().collect(), skipped))
}

fn has_identity(entry: &Entry) -> bool {
    !entry.username.is_empty() || !entry.email.is_empty() || !entry.phone.is_empty()
}

fn site(value: &str) -> Result<Url> {
    // The effective origin defaults to HTTPS for bare domains. The original
    // spelling stays in the record and no network request is made.
    let value = value.trim();
    let url = if value.contains("://") {
        Url::parse(value)
    } else {
        Url::parse(&format!("https://{value}"))
    }
    .map_err(|_| Error::Invalid)?;
    // Never place provisioning URIs or embedded secrets into a visible URL.
    let private_query = url.query_pairs().any(|(name, _)| {
        matches!(
            name.to_ascii_lowercase().as_str(),
            "secret" | "token" | "access_token" | "refresh_token" | "password" | "api_key"
        )
    });
    if !url.has_host()
        || url.password().is_some()
        || matches!(url.scheme(), "otpauth" | "otpauth-migration")
        || private_query
    {
        return Err(Error::Invalid);
    }
    Ok(url)
}

// Validate the actual stored URL before handing it to the OS. A legacy entry can
// contain non-web schemes, but those must never launch a local handler.
pub(crate) fn browser_url(raw: &str) -> Result<String> {
    let text = raw.trim();
    if text.contains(['\\', '\r', '\n', '\t']) || text.starts_with('/') || text.is_empty() {
        return Err(Error::Invalid);
    }
    let authority = text
        .split_once("://")
        .map_or(text, |(_, tail)| tail)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(Error::Invalid);
    }
    if !text.contains("://") {
        if let Some((host, port)) = authority.rsplit_once(':') {
            if !authority.ends_with(']')
                && (port.parse::<u16>().is_err()
                    || !(host.contains('.') || host == "localhost" || host.ends_with(']')))
            {
                return Err(Error::Invalid);
            }
        }
    }
    let url = site(text)?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() {
        return Err(Error::Invalid);
    }
    Ok(url.into())
}

pub(crate) fn conflicts(a: &Entry, b: &Entry) -> bool {
    if !a.id.is_empty() && a.id == b.id {
        return true;
    }
    let shared = (!a.username.is_empty() && a.username == b.username)
        || (!a.email.is_empty() && a.email == b.email)
        || (!a.phone.is_empty() && a.phone == b.phone);
    if a.urls.is_empty() || b.urls.is_empty() {
        return a.urls.is_empty() && b.urls.is_empty() && shared && a.name == b.name;
    }
    if !shared && (has_identity(a) || has_identity(b)) {
        return false;
    }
    a.urls.iter().filter_map(|s| site(s).ok()).any(|left| {
        b.urls.iter().filter_map(|s| site(s).ok()).any(|right| {
            left.scheme() == right.scheme()
                && left.host() == right.host()
                && left.port_or_known_default() == right.port_or_known_default()
        })
    })
}

fn unique_values(values: &[String]) -> bool {
    let mut seen = HashSet::new();
    values
        .iter()
        .all(|s| !s.trim().is_empty() && seen.insert(s))
}

pub(crate) fn validate_entry(entry: &Entry) -> Result<()> {
    validate_edit(entry, false)
}

// Only trusted vault state can establish that unchanged secrets remain sealed.
pub(crate) fn validate_edit(entry: &Entry, has_retained_secret: bool) -> Result<()> {
    let mut links = HashSet::new();
    for link in &entry.login_links {
        if link.provider.trim().is_empty()
            || link.provider.trim() != link.provider
            || link.provider.chars().any(char::is_control)
            || !links.insert((link.provider.to_lowercase(), link.account_id.as_deref()))
            || link.account_id.as_ref().is_some_and(|target| {
                target == &entry.id || target.len() != 32 || crate::records::key(target).is_err()
            })
        {
            return Err(Error::Invalid);
        }
    }
    let has_content = has_retained_secret
        || !entry.login_links.is_empty()
        || has_identity(entry)
        || !entry.urls.is_empty()
        || entry.password.as_ref().is_some_and(|s| !s.is_empty())
        || !entry.keys.is_empty()
        || entry.totp.is_some()
        || !entry.backup_codes.is_empty()
        || !entry.note.trim().is_empty()
        || entry
            .sensitive_note
            .as_ref()
            .is_some_and(|s| !s.trim().is_empty())
        || !entry.fields.is_empty();
    if !has_content
        || !unique_values(&entry.aliases)
        || !unique_values(&entry.urls)
        || entry.password.as_ref().is_some_and(String::is_empty)
        || entry.sensitive_note.as_ref().is_some_and(String::is_empty)
        || entry
            .keys
            .iter()
            .any(|key| key.label.trim().is_empty() || key.value.is_empty())
        || entry
            .fields
            .iter()
            .any(|field| field.label.trim().is_empty() || field.value.is_empty())
    {
        return Err(Error::Invalid);
    }
    for url in &entry.urls {
        site(url)?;
    }
    if let Some(token) = &entry.totp {
        otp::validate(token)?;
    }
    for code in &entry.backup_codes {
        if code.value.trim().is_empty() {
            return Err(Error::Invalid);
        }
        if let Some(used_at) = &code.used_at {
            parse_time(used_at)?;
        }
    }
    Ok(())
}

impl Columns {
    fn entry(&self, row: &StringRecord) -> Result<Entry> {
        let cell = |index: Option<usize>| index.and_then(|i| row.get(i)).unwrap_or_default();
        let mut entry = Entry::default();
        entry.username = cell(self.username).to_owned();
        entry.email = cell(self.email).to_owned();
        entry.phone = cell(self.phone).to_owned();
        let password = cell(self.password);
        if !password.is_empty() {
            entry.password = Some(password.to_owned());
        } else if !has_identity(&entry) {
            return Err(Error::Invalid);
        }
        let url = cell(self.url).trim();
        entry.name = cell(self.name).trim().to_owned();
        if !url.is_empty() {
            if entry.name.is_empty() {
                entry.name = site(url)?.host_str().ok_or(Error::Invalid)?.to_owned();
            }
            entry.urls.push(url.to_owned());
        }
        if entry.name.is_empty() {
            entry.name = [&entry.username, &entry.email, &entry.phone]
                .into_iter()
                .find(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| "未命名".to_owned());
        }
        let note = cell(self.note);
        if !note.is_empty() {
            entry.sensitive_note = Some(note.to_owned());
        }
        let token = cell(self.totp).trim();
        if !token.is_empty() {
            entry.totp = Some(otp::parse(token)?);
        }
        validate_entry(&entry)?;
        Ok(entry)
    }
}

/// Browser interchange only. Do not use spreadsheet-specific escaping, which
/// would change passwords. No private note, OTP seed or recovery code leaves here.
pub(crate) fn export_csv(entries: &[Entry]) -> Result<Vec<u8>> {
    let mut writer = WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer
        .write_record(["name", "url", "username", "password", "note"])
        .map_err(|_| Error::Io)?;
    let mut wrote = false;
    for entry in entries {
        let (Some(url), Some(password)) = (entry.urls.first(), &entry.password) else {
            continue;
        };
        if url.is_empty() || password.is_empty() {
            continue;
        }
        writer
            .write_record([&entry.name, url, &entry.username, password, &entry.note])
            .map_err(|_| Error::Io)?;
        wrote = true;
    }
    if !wrote {
        return Err(Error::Invalid);
    }
    writer.into_inner().map_err(|_| Error::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BackupCode, Field, KeyValue};

    fn account() -> Entry {
        let mut account = Entry::default();
        account.id = "0123456789abcdef0123456789abcdef".into();
        account.name = "示例".into();
        account.username = "someone".into();
        account.urls = vec!["https://example.com/account".into()];
        account.password = Some("secret".into());
        account.created_at = "2026-01-01T00:00:00Z".into();
        account.updated_at = "2026-01-02T03:00:00.123Z".into();
        account
    }

    #[test]
    fn chromium_bom_unicode_whitespace_and_multiline_notes() {
        let text = "\u{feff}name,url,username,password,note\r\n\
                    例子,https://example.org, alice@x.test ,\" a,\"\"b\"\" \",\"first\nsecond\"\r\n";
        let (entries, invalid) = parse_csv(text.as_bytes()).unwrap();
        assert_eq!(invalid, 0);
        let entry = &entries[0];
        assert_eq!(entry.name, "例子");
        assert_eq!(entry.username, " alice@x.test ");
        assert!(entry.email.is_empty());
        assert_eq!(entry.password.as_deref(), Some(" a,\"b\" "));
        assert_eq!(entry.sensitive_note.as_deref(), Some("first\nsecond"));
        assert!(entry.note.is_empty());
        assert!(entry.id.is_empty());
    }

    #[test]
    fn firefox_and_apple_csv() {
        let firefox = "url,username,password,httpRealm,formActionOrigin,guid,timeCreated,timeLastUsed,timePasswordChanged\n\
                       https://EXAMPLE.org/login,user,password,,,,1,2,3";
        let (entries, _) = parse_csv(firefox.as_bytes()).unwrap();
        assert_eq!(entries[0].name, "example.org");
        assert_eq!(entries[0].urls, ["https://EXAMPLE.org/login"]);
        let apple = "Title,URL,Username,Password,Notes,OTPAuth\n\
                     Example,https://example.org,user,pass,private,otpauth://totp/name?secret=JBSWY3DPEHPK3PXP";
        let (entries, _) = parse_csv(apple.as_bytes()).unwrap();
        assert!(entries[0].totp.is_some());
        assert_eq!(entries[0].sensitive_note.as_deref(), Some("private"));
    }

    #[test]
    fn count_bad_rows_without_discarding_valid_ones() {
        let csv = b"name,url,username,password,email,phone\n\
                    A,https://example.org,,,,\n\
                    B,https://example.org,broken\n\
                    C,https://example.org,,password,,\n\
                    D,https://example.org,,,mail@example.org,\n\
                    E,https://example.org,,,,01234";
        let (entries, invalid) = parse_csv(csv).unwrap();
        assert_eq!(invalid, 2);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].email, "mail@example.org");
        assert_eq!(entries[2].phone, "01234");
        assert!(parse_csv(b"login,username,password\nme,me,abc").is_err());
        assert!(parse_csv(b"title,url,note\na,b,c").is_err());
    }

    #[test]
    fn export_is_exactly_the_browser_subset() {
        let mut entry = account();
        entry.urls.push("https://other.example".into());
        entry.sensitive_note = Some("omit".into());
        entry.totp = Some(otp::parse("JBSWY3DPEHPK3PXP").unwrap());
        entry.backup_codes.push(BackupCode {
            value: "remove".into(),
            used_at: None,
        });
        entry.note = "hello, world".into();
        entry.password = Some("=123".into());
        let mut no_password = account();
        no_password.password = None;
        let mut no_website = account();
        no_website.urls.clear();
        assert!(export_csv(std::slice::from_ref(&no_password)).is_err());
        let bytes = export_csv(&[entry, no_password, no_website]).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(), "name,url,username,password,note\r\n示例,https://example.com/account,someone,=123,\"hello, world\"\r\n");
    }

    #[test]
    fn conflict_requires_shared_origin_and_matching_identity_or_id() {
        let mut a = account();
        let mut b = account();
        b.username.clear();
        b.urls = vec!["https://unrelated.example".into()];
        assert!(conflicts(&a, &b));
        a.id.clear();
        b.id.clear();
        assert!(!conflicts(&a, &b));
        b.urls.push("https://EXAMPLE.com:443/register".into());
        assert!(!conflicts(&a, &b));
        a.username.clear();
        assert!(conflicts(&a, &b));
        a.phone = "01".into();
        assert!(!conflicts(&a, &b));
        b.phone = "01".into();
        assert!(conflicts(&a, &b));
        b.urls = vec![
            "https://example.com:9443".into(),
            "http://example.com".into(),
        ];
        assert!(!conflicts(&a, &b));
        a.urls.clear();
        assert!(!conflicts(&a, &b));
        b.urls.clear();
        assert!(conflicts(&a, &b));
        b.name = "other".into();
        assert!(!conflicts(&a, &b));
    }

    #[test]
    fn retained_secrets_count_as_content_but_do_not_bypass_validation() {
        let mut draft = Entry::default();
        assert!(validate_entry(&draft).is_err());
        assert!(validate_edit(&draft, true).is_ok());
        draft.keys.push(KeyValue {
            label: "key".into(),
            value: String::new(),
        });
        assert!(validate_edit(&draft, true).is_err());
    }

    #[test]
    fn reject_empty_and_incomplete_content() {
        let mut entry = Entry::default();
        entry.name = "service".into();
        entry.aliases.push("alias".into());
        assert!(validate_entry(&entry).is_err());
        entry.keys.push(KeyValue {
            label: "token".into(),
            value: "secret".into(),
        });
        assert!(validate_entry(&entry).is_ok());
        entry.fields.push(Field {
            label: "".into(),
            value: "private".into(),
            sensitive: true,
        });
        assert!(validate_entry(&entry).is_err());
        entry.fields[0].label = "custom".into();
        assert!(validate_entry(&entry).is_ok());
        entry.backup_codes.push(BackupCode {
            value: "123".into(),
            used_at: Some("invalid".into()),
        });
        assert!(validate_entry(&entry).is_err());
    }

    #[test]
    fn supplied_browser_exports_and_conflicts() {
        let files: &[&[u8]] = &[
            include_bytes!("../tests/fixtures/csv/01-chromium.csv"),
            include_bytes!("../tests/fixtures/csv/02-edge-like.csv"),
            include_bytes!("../tests/fixtures/csv/03-firefox.csv"),
            include_bytes!("../tests/fixtures/csv/04-aliases.csv"),
        ];
        let mut existing = Vec::new();
        for (file, (expected_new, expected_conflicts, expected_invalid)) in
            files
                .iter()
                .zip([(3, 2, 1), (2, 1, 0), (1, 1, 0), (2, 0, 0)])
        {
            let (entries, invalid) = parse_csv(file).unwrap();
            assert_eq!(invalid, expected_invalid);
            let mut inserted = 0;
            let mut skipped = 0;
            for entry in entries {
                if existing.iter().any(|old| conflicts(old, &entry)) {
                    skipped += 1;
                } else {
                    existing.push(entry);
                    inserted += 1;
                }
            }
            assert_eq!((inserted, skipped), (expected_new, expected_conflicts));
        }
        assert_eq!(existing[0].password.as_deref(), Some("  test,only\"01  "));
        assert_eq!(existing.last().unwrap().password.as_deref(), Some("  0123"));
        assert!(matches!(
            parse_csv(include_bytes!("../tests/fixtures/csv/05-needs-mapping.csv")),
            Err(Error::Unsupported)
        ));
    }

    #[test]
    fn supplied_transfer_examples_and_bare_domains() {
        let all = parse_json(include_bytes!("../tests/fixtures/transfer/all.json")).unwrap();
        let selected =
            parse_json(include_bytes!("../tests/fixtures/transfer/selected.json")).unwrap();
        assert_eq!(all.entries.len(), 3);
        assert_eq!(selected.entries.len(), 2);
        assert!(all.entries[1].name.is_empty());
        assert_eq!(all.layout.favorite_ids, selected.layout.favorite_ids);
        let mut a = account();
        let b = account();
        a.id.clear();
        a.urls = vec!["example.com".into()];
        assert!(conflicts(&a, &b));
        assert!(validate_entry(&a).is_ok());
        a.urls.push(a.urls[0].clone());
        assert!(validate_entry(&a).is_err());
    }

    #[test]
    fn nullable_fields_are_required_and_seeds_are_canonical_in_json() {
        let source = include_bytes!("../tests/fixtures/transfer/all.json");
        let document: serde_json::Value = serde_json::from_slice(source).unwrap();
        for field in ["totp", "sensitiveNote", "password"] {
            let mut invalid = document.clone();
            invalid["entries"][2].as_object_mut().unwrap().remove(field);
            assert!(parse_json(&serde_json::to_vec(&invalid).unwrap()).is_err());
        }
        let mut invalid = document.clone();
        invalid["entries"][0]["backupCodes"][0]
            .as_object_mut()
            .unwrap()
            .remove("usedAt");
        assert!(parse_json(&serde_json::to_vec(&invalid).unwrap()).is_err());
        let mut invalid = document;
        invalid["entries"][0]["totp"]["secret"] = serde_json::json!("jbswy3dpehpk3pxp");
        assert!(parse_json(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }

    #[test]
    fn complete_json_round_trip_and_schema_integrity() {
        let mut entry = account();
        entry.totp = Some(otp::parse("JBSWY3DPEHPK3PXP").unwrap());
        entry.backup_codes.push(BackupCode {
            value: "0012".into(),
            used_at: Some(entry.updated_at.clone()),
        });
        let mut doc = Transfer {
            format: "personal-vault".into(),
            version: 1,
            exported_at: entry.updated_at.clone(),
            layout: Layout {
                all_ids: vec![entry.id.clone()],
                favorite_ids: vec![entry.id.clone()],
                all_mode: "manual".into(),
                favorites_mode: "nameAsc".into(),
            },
            entries: vec![entry],
        };
        let parse = |doc: &Transfer| parse_json(&serde_json::to_vec(doc).unwrap());
        let loaded = parse(&doc).unwrap();
        assert_eq!(
            serde_json::to_vec(&doc).unwrap(),
            serde_json::to_vec(&loaded).unwrap()
        );
        doc.version = 2;
        assert!(matches!(parse(&doc), Err(Error::Unsupported)));
        doc.version = 1;
        doc.layout.favorite_ids.push(doc.entries[0].id.clone());
        assert!(parse(&doc).is_err());
        doc.layout.favorite_ids = vec!["f".repeat(32)];
        assert!(parse(&doc).is_err());
        doc.layout.favorite_ids.clear();
        doc.layout.all_ids.clear();
        assert!(parse(&doc).is_err());
        doc.layout.all_ids.push(doc.entries[0].id.clone());
        doc.entries.push(doc.entries[0].clone());
        assert!(parse(&doc).is_err());
        doc.entries.pop();
        doc.entries[0].created_at = "2026-01-01T00:00:00+00:00".into();
        assert!(parse(&doc).is_err());
    }

    #[test]
    fn provisioning_urls_cannot_become_visible_metadata() {
        for value in [
            "otpauth://totp/test?secret=JBSWY3DPEHPK3PXP",
            "otpauth-migration://offline?data=EXAMPLE",
            "https://example.test/confirm?%74oken=demo",
            "https://test:demo@example.test/",
        ] {
            assert!(site(value).is_err());
        }
    }
}
