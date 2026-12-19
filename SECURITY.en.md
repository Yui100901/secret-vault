# Secret Vault security notes

English · [简体中文](SECURITY.md) · [User guide](docs/user-guide.en.md)

Secret Vault has not undergone an independent security audit. Evaluate it with fictional data. Keep your existing password management method until independent review, device testing and a successful migration exercise are complete.

## Data and access

- The app stores `vault.sqlite3` in its local data directory. It encrypts account contents, favorites and ordering before writing them to SQLite. The database structure, number of entries, random IDs, revision numbers and ciphertext lengths remain observable.
- Argon2id derives a key from the master password with 64 MiB of memory, three iterations, four lanes and a random salt. An ordinary unlocked session keeps the daily keys and the public key needed to write sensitive fields. It does not retain the master password, its derived key or the private key used to reveal fields.
- XChaCha20-Poly1305 encrypts records, layout and TOTP seeds. TOTP uses a separate daily key. HPKE adds another layer for passwords, application keys, backup codes and sensitive notes. After master password verification, the Rust backend returns the requested field or the sensitive fields of the current account. An export can include one, several or all accounts, as selected.
- A single reveal lasts 15 seconds. Revealing all sensitive fields of the current account lasts up to 120 seconds. The native layer keeps an encrypted copy of the authorized fields in memory. Copying checks the authorization token, record version, field and expiry. That authorization cannot export, delete or edit a record. Switching accounts, leaving details or locking requires verification again.
- By default, leaving the app on Android or losing window focus on desktop hides revealed values immediately and locks the vault after 30 seconds. If you turn off immediate hiding in [Background protection](docs/user-guide.en.md#background-protection), only a password revealed individually can stay visible for the remainder of its original 15 seconds. Locking revokes all reveals. Anyone with access to the device can return to the unlocked vault during the delay. Lock it before stepping away.
- Opening a website hands a stored HTTP or HTTPS URL to the system browser. Linked sign-ins describe how you log in and let you navigate between entries. The app does not submit credentials to the website.
- Generating codes in an unlocked session requires the native process to access the TOTP seed. The native interface requires verification to display a raw seed. Someone who controls that process could still extract it. Keeping both the password and TOTP seed on one device makes both depend on that device.
- Changing the master password rewraps the existing keys and locks the app. It leaves prior database copies, snapshots and transfer files valid. If a password or key has leaked, rotate the affected credentials at the corresponding services.

## Limits of protection

Encryption protects against disclosure of an offline data file. It cannot prevent malware, keylogging, screen capture, process memory access or rollback by replacing the database with an intact older copy. The app limits how long plaintext remains available. Copies may persist in the runtime, keyboard or operating system caches.

The app tries to clear matching clipboard content after about 30 seconds. Closing early, clipboard managers, cross-device sync and system history can retain copies. After unlock, regular notes, names, aliases and URLs are visible. Keep keys and links containing secret parameters out of those fields.

A whole-vault snapshot reuses the vault's keys and the master password from backup time. It can be saved after unlock. Its format, random identifiers, revisions and length metadata are visible. Store the backup and its password separately. Restore verifies the source snapshot. Replacing an existing vault also requires verifying and backing up the current vault. Several backups can all be authentic. Check their versions and dates to pick the right one.

Use an encrypted file for a complete transfer. Plaintext JSON exposes all exported secrets and CSV can include passwords. Work on a trusted device. After verifying the result, protect or remove plaintext files and their copies.

## Report a security concern

**Keep real credentials, QR codes, databases, transfer files, clipboard contents and unreviewed logs out of public issues.** If private vulnerability reporting is enabled, use the repository's [Security page](https://github.com/Yui100901/secret-vault/security). Otherwise contact the maintainer to arrange a private channel first. Include the app version, platform, expected behavior and reproduction steps with fictional data only.

Implementation references include [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html), [RFC 9180](https://www.rfc-editor.org/rfc/rfc9180.html), [RFC 6238](https://www.rfc-editor.org/rfc/rfc6238.html) and the [Tauri capability model](https://v2.tauri.app/security/capabilities/).
