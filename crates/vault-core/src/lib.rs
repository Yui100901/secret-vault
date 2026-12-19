//! Secret Vault local core. All untrusted data crosses a typed boundary.
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Error {
    Auth,
    DeviceBlocked,
    DeviceCooldown,
    DeviceCredentialRequired,
    DeviceKeyInvalid,
    UseRestore,
    UseImport,
    BadSnapshot,
    Invalid,
    Locked,
    Crypto,
    Corrupt,
    Storage,
    Conflict,
    Unsupported,
    Cancelled,
    Io,
    FileBusy,
    Browser,
    Expired,
}
pub type Result<T> = std::result::Result<T, Error>;

macro_rules! data {
    ($name:ident { $($field:ident: $t:ty),* $(,)? $(; $($extra:ident: $et:ty),+ )? }) => {
        #[derive(Default,Clone,Serialize,Deserialize,Zeroize,ZeroizeOnDrop)]
        #[serde(rename_all="camelCase",deny_unknown_fields)]
        pub struct $name { $(#[serde(deserialize_with="Deserialize::deserialize")] pub $field:$t,)*
            $($(#[serde(default,skip_serializing_if="Vec::is_empty")] pub $extra:$et,)+)?
        }
    }
}

data!(Entry {
    id:String, name:String, aliases:Vec<String>, urls:Vec<String>,
    username:String, email:String, phone:String,
    password:Option<String>, keys:Vec<KeyValue>, totp:Option<Otp>,
    backup_codes:Vec<BackupCode>, note:String, sensitive_note:Option<String>,
    fields:Vec<Field>, created_at:String, updated_at:String,
    ; login_links:Vec<LoginLink>
});
data!(LoginLink { provider:String, account_id:Option<String> });
data!(KeyValue {
    label: String,
    value: String
});
data!(Otp {
    secret: String,
    issuer: String,
    account: String,
    algorithm: String,
    digits: u32,
    period: u64
});
data!(BackupCode {value:String,used_at:Option<String>});
data!(Field {
    label: String,
    value: String,
    sensitive: bool
});

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layout {
    pub all_ids: Vec<String>,
    pub favorite_ids: Vec<String>,
    pub all_mode: String,
    pub favorites_mode: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transfer {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub layout: Layout,
    pub entries: Vec<Entry>,
}

mod crypto;
mod store;
pub use store::DeviceBinding;

mod otp;
mod transfer;

data!(FieldEdit {
    label: String,
    value: String,
    sensitive: bool,
    remove: bool
});

data!(Draft {
    name:String, aliases:Vec<String>, urls:Vec<String>, username:String, email:String,
    phone:String, note:String, password:String, keys:Vec<KeyValue>, totp:String,
    backup_codes:Vec<String>, sensitive_note:String,
    ; login_links:Vec<LoginLink>, remove_backups:Vec<usize>, clear:Vec<String>, remove_keys:Vec<usize>, field_edits:Vec<FieldEdit>
});

/// Public projection. Never return a decrypted Entry to a webview.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub urls: Vec<String>,
    pub username: String,
    pub email: String,
    pub phone: String,
    pub note: String,
    pub has_password: bool,
    pub has_totp: bool,
    pub has_sensitive_note: bool,
    pub key_labels: Vec<String>,
    pub backup_count: usize,
    pub login_links: Vec<LoginLink>,
    pub fields: Vec<Field>,
    pub sensitive_fields: Vec<(usize, String)>,
    pub updated_at: String,
}
#[derive(Serialize)]
pub struct State {
    /// Opaque version of the entire reviewed session, including layout.
    pub version: String,
    pub entries: Vec<Account>,
    pub layout: Layout,
    pub background: BackgroundSettings,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    pub code: String,
    pub expires_at: u64,
}
#[derive(Serialize)]
pub struct ImportResult {
    pub state: State,
    pub added: usize,
    pub skipped: usize,
}

mod records;
mod vault;
pub use vault::{
    BackgroundSettings, ImportOutcome, ImportPreview, RestoreReview, RollbackCopy, TotpReview,
    Vault, ViewGrant,
};
