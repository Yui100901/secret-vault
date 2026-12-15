//! Bind an import decision to an immutable, sealed batch and the reviewed session.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize)]
#[serde(untagged)]
pub enum ImportOutcome {
    Done(ImportResult),
    Review(ImportPreview),
}

#[derive(Serialize)]
pub struct ImportPreview {
    pub token: String,
    pub mapping: Option<Vec<String>>,
    pub total: usize,
    pub added: usize,
    pub issues: Vec<Problem>,
}

#[derive(Serialize)]
pub struct Problem {
    pub row: usize,
    pub reason: &'static str,
    pub target: Option<String>,
    pub earlier: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    row: usize,
    entry: Entry,
    conflict: bool,
}

#[derive(Serialize, Deserialize)]
struct Batch {
    total: usize,
    accepted: Vec<Record>,
    layout: Option<Layout>,
}

pub(super) struct Pending {
    token: String,
    version: String,
    mapping: bool,
    cipher: Vec<u8>,
}

fn decode(bytes: &[u8], password: Option<&str>) -> Result<Zeroizing<Vec<u8>>> {
    if bytes.starts_with(b"PVLTSNP") {
        return Err(Error::UseRestore);
    }
    if bytes.starts_with(b"PVLTFILE") {
        let decrypted = crypto::decrypt_transfer(password.ok_or(Error::Auth)?, bytes)?;
        if !decrypted.trim_ascii_start().starts_with(b"{") {
            return Err(Error::Invalid);
        }
        return Ok(decrypted);
    }
    if bytes.is_empty() || bytes.len() > MAX_BYTES || password.is_some_and(|p| !p.is_empty()) {
        return Err(Error::Invalid);
    }
    let plain = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    Ok(Zeroizing::new(plain.to_vec()))
}

enum Input {
    Mapping(Vec<String>, usize),
    Rows(Vec<Option<Entry>>, Option<Layout>),
}

fn parse(bytes: &[u8], mapping: Option<&[String]>) -> Result<Input> {
    let first = bytes.trim_ascii_start();
    // A truncated JSON object can begin with a quoted property and a colon.
    // Never offer its remaining lines as CSV rows, even with a custom mapping.
    let missing_brace = first
        .strip_prefix(b"\"")
        .and_then(|rest| rest.splitn(2, |b| *b == b'"').nth(1))
        .is_some_and(|tail| tail.trim_ascii_start().starts_with(b":"));
    if first
        .strip_prefix(b"[")
        .is_some_and(|rest| rest.trim_ascii_start().starts_with(b"{"))
        || missing_brace
        || first.starts_with(b"PVLT")
    {
        return Err(Error::Invalid);
    }
    if first.starts_with(b"{") {
        let doc = transfer::parse_json(bytes)?;
        return Ok(Input::Rows(
            doc.entries.into_iter().map(Some).collect(),
            Some(doc.layout),
        ));
    }
    match transfer::read_csv(bytes, mapping)? {
        transfer::Csv::Map(h, n) => Ok(Input::Mapping(h, n)),
        transfer::Csv::Rows(rows) => Ok(Input::Rows(rows, None)),
    }
}

impl Vault {
    pub(super) fn direct_import(
        &mut self,
        bytes: &[u8],
        password: Option<&str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportResult> {
        self.session()?;
        check()?;
        let data = decode(bytes, password)?;
        let Input::Rows(rows, layout) = parse(&data, None)? else {
            return Err(Error::Unsupported);
        };
        let (batch, _) = self.classify(rows, layout, &check)?;
        self.apply_batch(batch, &[], check)
    }

    pub fn preview_import(
        &mut self,
        version: &str,
        bytes: &[u8],
        password: Option<&str>,
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportOutcome> {
        self.require_version(version)?;
        self.session()?.pending = None;
        check()?;
        let data = decode(bytes, password)?;
        self.review(&data, None, check)
    }

    fn review(
        &mut self,
        data: &[u8],
        mapping: Option<&[String]>,
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportOutcome> {
        let token = random_id()?;
        let (preview, source) = match parse(data, mapping)? {
            Input::Mapping(h, total) => (
                ImportPreview {
                    token,
                    mapping: Some(h),
                    added: 0,
                    total,
                    issues: vec![],
                },
                Zeroizing::new(data.to_vec()),
            ),
            Input::Rows(rows, layout) => {
                let (batch, issues) = self.classify(rows, layout, &check)?;
                if issues.is_empty() && mapping.is_none() {
                    return self.apply_batch(batch, &[], check).map(ImportOutcome::Done);
                }
                let preview = ImportPreview {
                    token,
                    mapping: None,
                    total: batch.total,
                    added: batch.total - issues.len(),
                    issues,
                };
                (
                    preview,
                    Zeroizing::new(serde_json::to_vec(&batch).map_err(|_| Error::Invalid)?),
                )
            }
        };
        check()?;
        let s = self.session()?;
        let cipher = crypto::seal(&s.daily, preview.token.as_bytes(), &source)?;
        s.pending = Some(Pending {
            token: preview.token.clone(),
            version: s.version.clone(),
            mapping: preview.mapping.is_some(),
            cipher,
        });
        Ok(ImportOutcome::Review(preview))
    }

    pub fn dismiss_import(&mut self, token: &str) -> Result<()> {
        let s = self.session()?;
        if s.pending.as_ref().is_some_and(|p| p.token == token) {
            s.pending = None
        }
        Ok(())
    }

    pub fn confirm_import(
        &mut self,
        token: &str,
        mapping: Option<&[String]>,
        keep: &[usize],
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportOutcome> {
        let s = self.session()?;
        let pending = s
            .pending
            .as_ref()
            .filter(|p| p.token == token)
            .ok_or(Error::Conflict)?;
        if pending.mapping != mapping.is_some() || (pending.mapping && !keep.is_empty()) {
            return Err(Error::Invalid);
        }
        let version = pending.version.clone();
        let data = crypto::open(&s.daily, token.as_bytes(), &pending.cipher)?;
        self.require_version(&version)?;
        check()?;
        if mapping.is_some() {
            return self.review(&data, mapping, check);
        }
        let batch = serde_json::from_slice(&data).map_err(|_| Error::Corrupt)?;
        let result = self.apply_batch(batch, keep, check)?;
        self.session()?.pending = None;
        Ok(ImportOutcome::Done(result))
    }

    fn classify(
        &mut self,
        rows: Vec<Option<Entry>>,
        layout: Option<Layout>,
        check: impl Fn() -> Result<()>,
    ) -> Result<(Batch, Vec<Problem>)> {
        let s = self.session()?;
        let known = s
            .codec()
            .layout(&s.snapshot)?
            .all_ids
            .iter()
            .map(|id| s.entry(id))
            .collect::<Result<Vec<_>>>()?;
        let total = rows.len();
        let mut accepted: Vec<Record> = Vec::new();
        let mut issues = Vec::new();
        let mut fingerprints = HashMap::new();
        for (i, entry) in rows.into_iter().enumerate() {
            check()?;
            let row = i + 1;
            let Some(entry) = entry else {
                issues.push(Problem {
                    row,
                    reason: "invalid",
                    target: None,
                    earlier: None,
                });
                continue;
            };
            let mut conflict = false;
            if layout.is_none() {
                use sha2::{Digest, Sha256};
                let bytes = Zeroizing::new(serde_json::to_vec(&entry).map_err(|_| Error::Invalid)?);
                let digest = Sha256::digest(&*bytes);
                if let Some(&earlier) = fingerprints.get(&digest) {
                    issues.push(Problem {
                        row,
                        reason: "duplicate",
                        target: None,
                        earlier: Some(earlier),
                    });
                    continue;
                }
                fingerprints.insert(digest, row);
            }
            // A restored copy may have the same login as its original. Report
            // the exact ID first, regardless of the destination's display order.
            let existing =
                if !entry.id.is_empty() && s.snapshot.entries.contains_key(&key(&entry.id)?) {
                    Some(("sameId", entry.id.clone()))
                } else {
                    known
                        .iter()
                        .find(|e| transfer::conflicts(e, &entry))
                        .map(|e| ("conflict", e.id.clone()))
                };
            if let Some((reason, target)) = existing {
                conflict = true;
                issues.push(Problem {
                    row,
                    reason,
                    target: Some(target),
                    earlier: None,
                });
            } else if layout.is_none() {
                if let Some(previous) = accepted
                    .iter()
                    .find(|r| transfer::conflicts(&r.entry, &entry))
                {
                    conflict = true;
                    issues.push(Problem {
                        row,
                        reason: "conflict",
                        target: None,
                        earlier: Some(previous.row),
                    });
                }
            }
            accepted.push(Record {
                row,
                entry,
                conflict,
            })
        }
        Ok((
            Batch {
                total,
                accepted,
                layout,
            },
            issues,
        ))
    }

    fn apply_batch(
        &mut self,
        batch: Batch,
        keep: &[usize],
        check: impl Fn() -> Result<()>,
    ) -> Result<ImportResult> {
        let s = self.session()?;
        let codec = s.codec();
        let mut next = s.snapshot.clone();
        let mut layout = codec.layout(&next)?;
        let now = timestamp()?;
        let mut accepted = Vec::new();
        let mut ids = HashMap::new();
        let mut choices: HashSet<_> = keep.iter().copied().collect();
        if choices.len() != keep.len() {
            return Err(Error::Invalid);
        }
        for record in batch.accepted {
            check()?;
            if record.conflict && !choices.remove(&record.row) {
                continue;
            }
            let mut entry = record.entry;
            if batch.layout.is_none() {
                entry.id = random_id()?;
                entry.created_at = now.clone();
                entry.updated_at = now.clone();
                layout.all_ids.push(entry.id.clone());
            } else {
                let source = entry.id.clone();
                if next.entries.contains_key(&key(&source)?) {
                    entry.id = random_id()?;
                }
                ids.insert(source, entry.id.clone());
            }
            accepted.push(entry)
        }
        if !choices.is_empty() {
            return Err(Error::Invalid);
        }
        let added = accepted.len();
        let mut modes_changed = false;
        if let Some(source) = batch.layout {
            if layout.all_ids.is_empty() {
                modes_changed = layout.all_mode != source.all_mode
                    || layout.favorites_mode != source.favorites_mode;
                layout.all_mode = source.all_mode;
                layout.favorites_mode = source.favorites_mode;
            }
            layout
                .all_ids
                .extend(source.all_ids.iter().filter_map(|id| ids.get(id).cloned()));
            layout.favorite_ids.extend(
                source
                    .favorite_ids
                    .iter()
                    .filter_map(|id| ids.get(id).cloned()),
            );
        }
        for mut entry in accepted {
            check()?;
            if next.entries.contains_key(&key(&entry.id)?) {
                return Err(Error::Conflict);
            }
            detach_links(&mut entry, |target| ids.contains_key(target));
            for link in &mut entry.login_links {
                if let Some(target) = &mut link.account_id {
                    *target = ids[target.as_str()].clone();
                }
            }
            codec.seal_fields(&mut entry)?;
            codec.write(&mut next, &entry)?;
        }
        check()?;
        let state = if added == 0 && !modes_changed {
            self.list()?
        } else {
            self.commit(next, Some(layout), check)?
        };
        Ok(ImportResult {
            state,
            added,
            skipped: batch.total - added,
        })
    }
}
