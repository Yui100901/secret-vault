# Whole-vault snapshot format v1

English · [简体中文](snapshots.md) · [Restore instructions](user-guide.en.md#backup-and-restore)

Secret Vault has supported `.svault` snapshots since 0.6.0. Version 1 corresponds to database schema 2, header format 1 and KDF configuration 1. Older apps cannot restore snapshots. Use encrypted `.pvault` transfer for a separate file password, a selection of accounts or a merge.

## Binary layout

Integers are unsigned and big-endian. The file limit is 64 MiB. Encrypted data retains the original ciphertext from the database.

| Order | Data | Bytes |
| --- | --- | --- |
| 1 | ASCII `PVLTSNP1`, with the version in the last byte | 8 |
| 2 | `vault_id`, `salt`, `daily_box`, `reveal_box` | 16 + 16 + 168 + 72 |
| 3 | Account layout row | Variable |
| 4 | Account count | 4 |
| 5 | Accounts in strictly increasing raw ID order, each with an ID and record row | 16 + row length per account |
| 6 | Random XChaCha20-Poly1305 nonce and authentication tag | 24 + 16 |

Each row contains an eight-byte revision, a four-byte ciphertext length and the ciphertext itself. Revision and length follow the SQLite table constraints. The last part uses the daily record key and empty plaintext. All preceding bytes are authenticated as additional data, covering purpose, version, header, layout, count, IDs and records. Row ciphertext and sensitive fields keep their own independent verification. Language preferences, background protection settings, clipboard contents, authorizations and unsaved edits are excluded.

## What happens during restore

Saving checks the session version against the vault on disk, writes a new file, syncs it and reads it back. An existing vault requires verification of its current master password and a verified rollback copy before replacement.

The app checks the source password, whole-file authentication, every field, linked sign-ins and both list orders in memory. It then holds only encrypted data pending confirmation. The confirmation token lasts up to five minutes. Cancelling or locking revokes it. A single SQLite IMMEDIATE transaction rechecks the old vault, reads the replacement back and checks the lock state before commit. A failure during the transaction rolls it back.

Use the master password in effect when the snapshot was saved. Changing that password later leaves older copies valid. Snapshots share the original encryption keys. If credentials have leaked, replace them at the affected services. Check the destination path before saving and keep a backup you have verified on another device.

## Samples and verification

The following tests generate empty vaults, linked accounts, snapshots using an earlier password and damaged inputs in temporary directories. They cover cancellation, destination changes, rollback after interruption and isolated restore.

```sh
cargo test --locked -p vault-core --test flows restore
cargo test --locked -p vault-core --test flows snapshot
```

Platform installation checks use [fictional records](../crates/vault-core/tests/fixtures/transfer/all.json) to compare fields and layout.
