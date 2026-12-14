//! Interpret explicit edit intent before resealing any position-bound fields.
use super::*;
use crate::{Field, KeyValue};

#[derive(Default)]
pub(super) struct Changes {
    pub clear_password: bool,
    pub clear_totp: bool,
    pub clear_note: bool,
    pub codes: Vec<BackupCode>,
    pub fields: Vec<Field>,
    pub retained: HashSet<String>,
}

fn removals(rows: &[usize], count: usize, replacing: bool) -> Result<HashSet<usize>> {
    let positions: HashSet<_> = rows.iter().copied().collect();
    if positions.len() != rows.len() || rows.iter().any(|&i| replacing || i >= count) {
        return Err(Error::Invalid);
    }
    Ok(positions)
}

pub(super) fn prepare(
    session: &Session,
    old: Option<&Entry>,
    draft: &mut Draft,
    master: Option<&str>,
) -> Result<Changes> {
    let mut out = Changes::default();
    let empty = Entry::default();
    let e = old.unwrap_or(&empty);
    for kind in &draft.clear {
        let flag = match kind.as_str() {
            "password" if e.password.is_some() && draft.password.is_empty() => {
                &mut out.clear_password
            }
            "totp" if e.totp.is_some() && draft.totp.is_empty() => &mut out.clear_totp,
            "sensitiveNote" if e.sensitive_note.is_some() && draft.sensitive_note.is_empty() => {
                &mut out.clear_note
            }
            _ => return Err(Error::Invalid),
        };
        if *flag {
            return Err(Error::Invalid);
        }
        *flag = true;
    }
    let keys = removals(&draft.remove_keys, e.keys.len(), !draft.keys.is_empty())?;
    let codes = removals(
        &draft.remove_backups,
        e.backup_codes.len(),
        !draft.backup_codes.is_empty(),
    )?;
    let mut verify = !draft.clear.is_empty()
        || !keys.is_empty()
        || !codes.is_empty()
        || (!draft.password.is_empty() && e.password.is_some())
        || (!draft.totp.is_empty() && e.totp.is_some())
        || (!draft.sensitive_note.is_empty() && e.sensitive_note.is_some())
        || (!draft.keys.is_empty() && !e.keys.is_empty())
        || (!draft.backup_codes.is_empty() && !e.backup_codes.is_empty());
    // Edits have one slot per original field, including tombstones, then new rows.
    if !draft.field_edits.is_empty() && draft.field_edits.len() < e.fields.len() {
        return Err(Error::Invalid);
    }
    let mut shifted = false;
    for (i, edit) in draft.field_edits.iter().enumerate() {
        let field = e.fields.get(i);
        if edit.remove && (field.is_none() || !edit.value.is_empty()) {
            return Err(Error::Invalid);
        }
        if let Some(f) = field {
            verify |= f.sensitive
                && (shifted
                    || edit.remove
                    || !edit.value.is_empty()
                    || !edit.sensitive
                    || edit.label != f.label);
        }
        shifted |= edit.remove;
    }
    let secret = if verify {
        Some(crypto::verify(
            &session.snapshot.header,
            master.ok_or(Error::Auth)?,
        )?)
    } else {
        None
    };
    let reveal = |name: &str| {
        session
            .codec()
            .reveal(e, name, secret.as_ref().ok_or(Error::Auth)?)
    };
    if !keys.is_empty() {
        for (i, k) in e.keys.iter().enumerate() {
            if !keys.contains(&i) {
                draft.keys.push(KeyValue {
                    label: k.label.clone(),
                    value: reveal(&format!("key:{i}"))?,
                });
            }
        }
    }
    if !codes.is_empty() {
        for (i, c) in e.backup_codes.iter().enumerate() {
            if !codes.contains(&i) {
                out.codes.push(BackupCode {
                    used_at: c.used_at.clone(),
                    value: reveal(&format!("backup:{i}"))?,
                });
            }
        }
    }
    if draft.field_edits.is_empty() {
        out.fields = e.fields.clone();
        for (i, f) in e.fields.iter().enumerate() {
            if f.sensitive {
                out.retained.insert(format!("field:{i}"));
            }
        }
    }
    for (i, edit) in draft.field_edits.iter_mut().enumerate() {
        if edit.remove {
            continue;
        }
        let value = if let Some(f) = e
            .fields
            .get(i)
            .filter(|f| f.sensitive && edit.value.is_empty())
        {
            let key = format!("field:{i}");
            if edit.sensitive && i == out.fields.len() {
                out.retained.insert(key);
                f.value.clone()
            } else {
                reveal(&key)?
            }
        } else {
            take(&mut edit.value)
        };
        out.fields.push(Field {
            label: take(&mut edit.label),
            value,
            sensitive: edit.sensitive,
        });
    }
    Ok(out)
}
