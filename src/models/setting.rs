use bogtrap_gate::net;
use bogtrap_gate::policy::Policy;
use laravel::crypt::Encrypted;
use laravel::model::{create, model};
use laravel::time::Timestamp;

/// The one row with what the gate has to do. The gate has a copy, so it works without the panel.
#[model]
pub struct Setting {
    pub id: u64,
    pub prefix: String,
    pub block: bool,
    pub block_hours: u32,
    pub drip_seconds: u32,
    pub folders: bool,
    pub secrets: bool,
    pub token: bool,
    pub notice: bool,
    pub login: bool,
    /// Addresses and networks that are never caught, as somebody typed them.
    pub allow: String,
    /// Whoever knows this address can send messages, so it is stored encrypted.
    #[serde(skip)]
    pub webhook_url: Option<Encrypted<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Setting {
    /// The settings, made with the gate's own defaults the first time.
    pub async fn current() -> laravel::Result<Self> {
        if let Some(setting) = Self::query().first().await? {
            return Ok(setting);
        }
        let d = Policy::default();
        let setting = create!(Setting {
            prefix: d.prefix,
            block: d.block,
            block_hours: d.block_hours,
            drip_seconds: d.drip_seconds,
            folders: d.folders,
            secrets: d.secrets,
            token: d.token,
            notice: d.notice,
            login: d.login,
            allow: "",
        })
        .await?;
        Ok(setting)
    }

    pub fn policy(&self) -> Policy {
        Policy {
            prefix: self.prefix.clone(),
            block: self.block,
            block_hours: self.block_hours,
            drip_seconds: self.drip_seconds,
            folders: self.folders,
            secrets: self.secrets,
            token: self.token,
            notice: self.notice,
            login: self.login,
            // Checked when it was saved.
            allow: net::parse_list(&self.allow).unwrap_or_default(),
            webhook_url: self.webhook_url.as_ref().map(|url| url.to_string()).unwrap_or_default(),
        }
    }
}
