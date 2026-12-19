# Secret Vault user guide

English · [简体中文](user-guide.md) · [Installation and upgrades](../README.md#download-and-install)

[First steps](#first-steps) · [Everyday use](#everyday-use) · [Quick unlock](#quick-unlock-and-your-master-password) · [One-time codes](#one-time-codes-and-backup-codes) · [Migration](#import-and-migration) · [Snapshots](#backup-and-restore) · [Troubleshooting](#troubleshooting)

## First steps

Each phone or computer keeps its own vault. Changes do not sync automatically. **There is no master password reset.** Keep recovery information outside the vault and a verified encrypted backup in a separate place.

Use only files from a backup you trust. Choose the starting point that matches what you have.

| Goal | Where to start | Password to use |
| --- | --- | --- |
| Start a new vault | Select **Create vault** | Set a new master password on this device |
| Bring in accounts from another device | Select **Import existing accounts**, or **Import** in an open vault | Use your local master password to create or unlock the vault. A `.pvault` also needs the backup password set during export |
| Import browser passwords | Select **Import** and choose the CSV exported by the browser | Use the local master password. Leave the backup password blank |
| Restore the entire vault | Select **Restore from a snapshot**, or **Backup** in an open vault | Use the master password from the time the `.svault` was created. To replace an existing vault, verify its current password first |

### Try it with a sample account

1. Enter a new master password twice. Use at least eight characters. Choose a long, unique passphrase. Select **Create vault**. You can set up quick unlock later.
2. Select **Add account** or **New**. Call it Work email. Enter `https://mail.example.test`, the username `lin-demo` and a password used only for this example. Select **Save account**.
3. Select the star beside the account and find it in **Favorites**. In the account details, select the copy button beside the password. Enter the master password when asked. Keep passwords out of chats, search boxes and logs.
4. Select **Lock**. Unlock with the master password and check the saved entry. Practice [saving a snapshot](#backup-and-restore) and restoring it to a separate empty vault before moving real accounts.

On a narrow screen, the list and details appear separately. Some buttons show only an icon. Select **English** or **简体中文** on the setup screen, unlock screen or toolbar to change languages. The preference stays on this device. Open **User guide** on the setup or unlock screen, or below your account list, to read this guide offline in the selected language.

## Everyday use

### Add a login from your Android password manager

1. Select **New**. Enter the name, website and notes you want to keep. Tap **Account name**, **Username** or **Password** and open the list of saved logins in Android's suggestions. The wording varies by device.
2. Verify your identity if prompted and choose one login. **If Android fills both the username and password without a conflict, Secret Vault adds the account automatically.** If Android puts the login in **Account name**, Secret Vault moves it to **Username** and keeps your original name.
3. Review the form if a field is missing, the login matches a saved username, email or phone number, or the suggestion conflicts with your draft. **Save account** creates a separate entry. To update an existing account, cancel and edit that account instead.

Cancelling a supported picker returns to your draft without saving. You have 90 seconds to return, even if you set a shorter background lock delay. Locking the screen, switching to another app or timing out during selection locks the vault and clears the draft. If your phone shows no suggestions or moves the app fully into the background when the picker opens, enter the details manually.

### Search, organize and edit

- **Search** by name, alias, website or contact detail. If an account is missing, switch to **All** and clear the search. Choose **Manual** and use the up and down arrows to reorder entries. Reordering pauses while searching. **All** and **Favorites** keep separate orders. You can also sort by name or last update.
- **Open a website** in your system browser. Check the address first. The app accepts HTTP and HTTPS. A bare domain opens with HTTPS. Copying the address preserves the original text. Keep tokens out of saved URLs.
- **Edit** aliases and URLs one per line. You can save multiple keys or a key without a password. Existing secrets stay hidden in the editor. Leave a value blank to keep it or explicitly remove it. New keys or backup codes replace the entire corresponding set. Check every entry before saving.
- **Custom fields** start as sensitive. If you make one regular, it becomes readable as soon as the vault is unlocked. Names, usernames, email, phone numbers and regular notes are also visible then. Use a sensitive field or sensitive note for private information.
- **Delete** requires the master password. Back up first. Deletion cannot be undone in the app. Removing a local entry leaves the website account, its password and third-party access unchanged.

### Reveal, copy and lock

| Action | Verification and visibility |
| --- | --- |
| Read regular details or read and copy the current one-time code | Unlock the vault |
| Copy a hidden value | Verify the master password to copy just that value without revealing it |
| Select the eye icon | Verify to reveal one field for 15 seconds |
| Select **Show all** | Verify to reveal the current account's sensitive fields for up to 120 seconds |
| Change saved secrets, delete an account, export or change security settings | Verify the master password as prompted |

You can copy a revealed value directly. Copying does not extend the timer. Select **Hide now**, switch accounts or return to the list to hide revealed values. After about 30 seconds, the app tries to clear the clipboard if its contents still match. Clipboard history, sync, other clipboard apps or closing Secret Vault early can leave copies.

The vault locks after five minutes of inactivity. Select **Lock** before leaving your device. On desktop, use Ctrl+F to search, Ctrl+N to add an account and Ctrl+L to lock. On macOS, use ⌘ in place of Ctrl. On Android, Back can hide a revealed field, close a dialog, return to the list, clear a search or lock the vault.

### Background protection

Open **Settings → Security and unlock → Background protection**. Adjust either setting, enter your current master password and select **Save and lock**. Both settings stay on this device and are excluded from transfers and snapshots.

- **Hide passwords immediately in the background** is on by default. If you turn it off, you can return to a password revealed with its eye icon during the original 15 seconds. Switching apps never restarts that timer. The password remains visible in an unfocused desktop window. Other sensitive fields and anything revealed with **Show all** still hide immediately.
- **Lock vault in the background** defaults to 30 seconds. Choose immediately, 15 or 30 seconds, or 1, 2 or 5 minutes. The timer starts when you leave the app on Android or the main window loses focus on desktop. Return before it expires to continue. After that, unlock again. Locking immediately always hides all revealed values.

A manual lock, a system lock notification or five minutes of inactivity can end the session sooner. On Android, system authentication prompts and file pickers have their own time limits. You have up to 90 seconds to pick a file.

## Quick unlock and your master password

Open **Settings** to see **Security and unlock**. Verify your current master password and follow the prompts to enable or disable quick unlock. After setup the vault locks. Try unlocking it once. If you cancel during initial setup, the master password still opens the new vault.

**Quick unlock opens only the vault on this device.** Revealing secrets and exporting still require your master password. Enabling quick unlock for the first time upgrades the local vault to v3. Save a snapshot first, as older clients might be unable to open the upgraded vault.

### Fingerprint retries on Android

Enroll a supported strong biometric in Android settings first. You may see two system prompts during setup. One protects the credential and the other checks that it can be read. Secret Vault does not collect fingerprints.

Since v0.14.3 you can try again in the same Android prompt after a mismatch. **Your phone controls the attempt limit and cooldown.** For example, if your phone allows five tries, failing three times, cancelling and unlocking with the vault password may leave only two tries next time. The app adds no separate three-attempt limit on Android. Your vault password cannot reset the phone's counter.

| Message or symptom | What to do |
| --- | --- |
| Android has temporarily locked biometrics | Wait until the system allows another try or use your master password |
| Android requires device credentials | Unlock your phone at the system lock screen using its password, PIN or pattern, then retry. Never enter phone credentials in the vault |
| Quick unlock is paused after an upgrade | Open the vault once with the correct master password. Lock it and try again after any system cooldown |
| The quick unlock key is invalid | Open with the master password. Disable and re-enable quick unlock in **Security and unlock**, especially after changing enrolled fingerprints |

Cancelling or timing out leaves the vault locked. Each verification request expires after 60 seconds. A system cooldown has its own duration.

### Desktop unlock and password changes

Windows Hello may offer a fingerprint, face or PIN. Touch ID needs a macOS build with the appropriate keychain access. Use the master password on the macOS preview and on Linux. On supported desktops, three failed attempts or a system lockout require the master password. A successful master unlock clears the app's failure count. Cancelling consumes no attempt.

To change the master password, open **Security and unlock**, enter the current password and the new password twice, then select **Change and lock**. Unlock with the new password. Set up quick unlock again if needed after a password change, whole-vault restore or device change. **Old snapshots and transfers keep their original passwords.** Make a new verified backup and look after older copies.

## One-time codes and backup codes

### Add a time-based one-time password

1. In the website's two-step verification settings, choose an authenticator. Keep your existing sign-in method and recovery information. Select **OTP** in the account list, or edit an existing entry to avoid creating a duplicate.
2. Select **Scan QR code** and point the camera at one TOTP setup code. Without camera access, use **Import QR image** or enter the Base32 secret or a complete `otpauth://totp/…` URI. A website address, a current six-digit code or a HOTP setup code cannot serve as a TOTP secret.
3. Check the issuer, account, algorithm, digits and period. Name the entry and select **Save account**. Identical names can coexist. Save within five minutes of scanning. Cancelling or locking discards the scan.
4. Enter the current code on the correct website to finish setup. If the countdown is almost over, wait for a new code. Verify it works before retiring the previous method. Keep the site's backup codes somewhere safe so your phone is never the only way back in.

Scanning happens locally and stops on completion or cancellation. A PNG or JPEG image must be at most 8 MiB, 4,096 pixels on either side and 8,388,608 pixels in total. Crop images with several codes locally. **Anyone with the setup QR code or raw secret can generate future codes.** Protect screenshots and any copies in photo libraries or sync services.

### Manage backup codes and linked sign-ins

- Store one backup code per line. Verify to copy a code. Copying leaves it in place and does not mark it as used. After using a code, open **Edit** and **Manage backup codes**, check the row, remove it, verify and save. You can undo removal before saving. Replace the whole set when the site issues new codes. Existing usage flags appear after verification.
- If you use GitHub to sign in to Hugging Face, open the Hugging Face entry, select **Add sign-in**, enter GitHub as the provider and choose the matching GitHub account. You can also save the provider name alone. Links help you navigate between accounts. They grant no permissions on the website. Unlinking or deleting the provider leaves the site's own information intact.

## Import and migration

**Use `.pvault` to move or merge accounts and `.svault` to restore an entire vault.** The source and destination vaults can have different master passwords.

**Moving from 0.x.** Once 1.0 is available, choose the latest stable release on Windows and Android. Before switching packages, export all accounts to a `.pvault` outside the app. Test it in an empty vault on another device. Check accounts, links and one-time codes. If the upgraded app already opens your existing vault correctly, skip reimporting it.

| File | When to use it | What to expect |
| --- | --- | --- |
| Encrypted transfer `.pvault` | Moving devices or importing selected accounts | Complete entries, favorites and order. Uses a separate backup password. Include both ends of any links you want to keep |
| Whole-vault snapshot `.svault` | Recovery or rollback | Full vault, links, favorites and layout. Replaces the entire vault. Requires the master password from backup time |
| Plaintext JSON | A complete, readable copy of selected records | Includes passwords, raw keys and backup codes. Anyone with the file can read them |
| Plaintext CSV | Exchanging data with a browser | Exports entries with both a website and password. Keeps only name, first URL, username, password and regular note. Imported notes become sensitive notes |

### Transfer between Windows and Android

1. Unlock the source device. Choose **Export** for all or selected accounts, or **Export account** in the details of one entry. Searching does not clear selections outside the current results. Check the total and any linked accounts.
2. Choose **Encrypted backup · .pvault**. Set and confirm a separate backup password. Enter the local master password and select **Verify and export**. Choose a new filename outside the app. Changing the format or selection requires verification again.
3. Transfer the file securely. On the destination, create or unlock the local vault and select **Import**. Enter the **backup password** before choosing the file. During initial setup, you can also choose **Import existing accounts** and **Create and import**.
4. Some files import immediately. If you see a preview, check invalid entries, duplicates and conflicts. Select **Keep both** where needed, then **Confirm import**. Conflicts are skipped by default, keeping local records. If the file changed, cancel and select it again.
5. Check the numbers added and skipped. Lock and reopen the vault. Check passwords, keys, links, codes, favorites and order. An empty target preserves the source layout most closely. Keep the original device, file and passwords until you verify recovery.

Exporting a site alone leaves the provider's credentials behind. Links connect accounts successfully imported together. If the provider is omitted or skipped, its name remains. A file referencing an absent ID is rejected. Export again from the source. Linked sign-ins require a version that supports [transfer v2](../contracts/transfer-v2.schema.json).

### What if names match?

In `.pvault` and JSON imports, **a matching name alone never overwrites or merges an account**. For example, two independently created OTP-only entries named Work email can coexist. Importing the same file again finds the existing IDs.

- **Same ID** takes priority, even after a rename. Skipping keeps the local entry. **Keep both** gives the copy a new ID.
- **Different IDs with websites** conflict if a pair of URLs shares a scheme, host and effective port and at least one corresponding nonempty username, email or phone number matches. If neither account has any of those identity fields, the same site is enough.
- **No websites on either side** requires the same name and at least one matching nonempty identity field. When only one side has a website, the app does not match by name.

If you are unsure which record is newer, keep both and compare before renaming or deleting. A snapshot restore replaces the entire vault without asking about individual conflicts.

### Move accounts to a browser

1. In **Export**, select accounts and **Plaintext CSV**. Check the eligible and skipped counts. Entries missing a password or website are skipped. Only the first website is exported.
2. Save in a trusted local folder and import the CSV in the browser's password manager. Check the count, then search by site and compare usernames and regular notes.
3. **Keep the original vault and try signing in to important accounts.** If the password looks different in the browser editor, cancel editing to avoid saving a changed value. Remove plaintext files and copies after checking the results.

In a Windows test with Chrome 159, the browser displayed the site instead of the original account name. The exported password retained its line break, but Chrome's editor joined the lines. Regular notes retained Chinese characters, commas, quotes and line breaks. Other browsers and versions may behave differently. Use `.pvault` between Secret Vault devices or `.svault` for full recovery.

### Import a browser CSV

Export to a trusted local folder. Select **Import**, leave the backup password blank and choose the CSV. If **Review mapping** appears, match each column to the header row. Assign each field once. Ignored columns are skipped. Check values with commas, line breaks or leading zeros.

**Locking the app does not protect CSV or JSON files.** Avoid opening the CSV in a spreadsheet. Keep plaintext away from cloud sync folders, chats and repositories. Remove unnecessary files and copies after verification.

## Backup and restore

To save a snapshot, open **Backup** and select **Save encrypted snapshot**. Choose a new `.svault` file outside the app. Wait for confirmation that the file was saved and checked. Record the date. Store the password used at that time separately from the file. Test recovery in an empty vault on a trusted second device.

**Restoring replaces the entire vault.** To keep and merge existing accounts, use [import and migration](#import-and-migration).

1. On a new device, select **Restore from a snapshot** at setup. If a vault exists, unlock it first and open **Backup**, then **Restore from a snapshot**.
2. For an existing vault, enter its **current master password** and select **Verify and back up vault**. Save a separate rollback snapshot. Wait until the copy has been read back successfully.
3. Enter the **master password from the time the source snapshot was created**. Select **Choose and check snapshot**, then choose the source `.svault`. Keep it distinct from the rollback copy you just made.
4. Check the account count. In an empty vault, select **Confirm restore**. To replace an existing vault, select **Replace my entire vault**, then **Confirm replacement**. The app locks.
5. Unlock with the source snapshot's master password. Check important accounts, links and order. Review background protection and set up quick unlock again if needed. To roll back, repeat the procedure with the snapshot from step 2.

## Troubleshooting

| Problem | What to try |
| --- | --- |
| The site keeps rejecting codes | Check the device clock, wait for the next period and verify the account, algorithm, digits and period. Keep the previous authenticator and backup codes |
| The vault changed | Close other instances, lock and unlock, then review the latest data before editing, deleting or exporting again |
| Android cannot select a file | Use local Downloads, preserve the correct extension and choose a new name for exports. Unlock and select again after a timeout or screen lock |
| File verification fails | Check the file type, password, app version, storage space and permissions. Keep the original vault and try a verified backup |
| Android reports a signing conflict | Keep the installed app until you have verified a [transfer to another device](android.en.md#install-and-upgrade) |
| You forgot the master password | There is no online reset. Look for your recovery notes or a backup whose password you still know. A fingerprint cannot authorize sensitive actions |

A compromised device can capture screens, keystrokes or process memory despite extra verification. Review the [security notes](../SECURITY.en.md) and [snapshot details](snapshots.en.md). When reporting a problem, provide the version, platform and steps using sample data. Never post credentials, setup codes, databases or backups.
