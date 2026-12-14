use tempfile::tempdir;
use vault_core::{Draft, Error, FieldEdit, KeyValue, Result, Vault};
const M: &str = "synthetic-fixture-a";
const P: &str = "  00004\n\n中文\"\r\n  ";
const K: &str = "  00000\n\n第三行\r\n ";
fn field(label: &str, value: &str, private: bool) -> FieldEdit {
    FieldEdit {
        label: label.into(),
        value: value.into(),
        sensitive: private,
        remove: false,
    }
}
#[test]
fn all_key_positions_and_last() -> Result<()> {
    for idx in [0, 1, 2] {
        let dir = tempdir().unwrap();
        let mut v = Vault::open(&dir.path().join("db"))?;
        v.create(M)?;
        let mut draft = Draft::default();
        draft.username = "demo".into();
        draft.password = P.into();
        let mut values = vec![K, "second", "third"];
        for val in values.iter() {
            draft.keys.push(KeyValue {
                label: "same".into(),
                value: (*val).into(),
            })
        }
        let id = v.save(draft, None, None)?.layout.all_ids[0].clone();
        for index in [idx, 0, 0] {
            let mut edit = Draft::default();
            edit.username = "demo".into();
            edit.remove_keys = vec![index];
            let grant = v.show(&id, "all", M)?;
            assert_eq!(
                v.save(edit.clone(), Some(&id), None).err(),
                Some(Error::Auth)
            );
            v.save(edit, Some(&id), Some(M))?;
            assert!(v.visible_value(&id, "password", &grant.token).is_err());
            values.remove(index);
            v.lock();
            let state = v.unlock(M)?;
            assert_eq!(state.entries[0].key_labels.len(), values.len());
            let grant = v.show(&id, "all", M)?;
            assert!(v.visible_value(&id, "password", &grant.token)? == P);
            for (i, val) in values.iter().enumerate() {
                assert!(v.visible_value(&id, &format!("key:{i}"), &grant.token)? == *val);
            }
        }
    }
    Ok(())
}
#[test]
fn full_transfer_custom_edits() -> Result<()> {
    let dir = tempdir().unwrap();
    let mut v = Vault::open(&dir.path().join("db"))?;
    v.create(M)?;
    let mut draft = Draft::default();
    draft.username = "demo".into();
    draft.keys.push(KeyValue {
        label: "multi".into(),
        value: K.into(),
    });
    draft.password = P.into();
    draft.field_edits = vec![
        field("a", "some", false),
        field("b", K, true),
        field("c", "visible", false),
        field("d", P, true),
    ];
    let id = v.save(draft, None, None)?.layout.all_ids[0].clone();
    let mut edit = Draft::default();
    edit.name = "renamed".into();
    v.save(edit.clone(), Some(&id), None)?;
    edit.field_edits = vec![
        field("a", "", false),
        field("b", "", true),
        field("c", "updated", false),
        field("d", "", true),
    ];
    edit.field_edits[0].remove = true;
    assert!(v.save(edit.clone(), Some(&id), None).is_err());
    v.save(edit, Some(&id), Some(M))?;
    for (fmt, pass) in [("json", None), ("encrypted", Some("synthetic-transfer"))] {
        let data = v.export(fmt, M, pass, None)?;
        let path = dir.path().join(fmt);
        let mut other = Vault::open(&path)?;
        other.create(M)?;
        other.import(&data, pass)?;
        drop(other);
        let mut other = Vault::open(&path)?;
        let state = other.unlock(M)?;
        let id = &state.layout.all_ids[0];
        assert_eq!(state.entries[0].fields.len(), 3);
        assert!(other.reveal(id, "plain:1", "")? == "updated");
        let grant = other.show(id, "all", M)?;
        for (f, val) in [
            ("password", P),
            ("key:0", K),
            ("field:0", K),
            ("field:2", P),
        ] {
            assert!(other.visible_value(id, f, &grant.token)? == val);
        }
    }
    Ok(())
}
