use std::{
    fs, io,
    path::Path,
    sync::{Arc, RwLock},
};

use tokio::sync::Semaphore;

use crate::{admin::Metrics, alerts::Alerts, config::Settings, policy::Policy, sign::Signer, visitors::Visitors};

pub struct App {
    pub settings: Settings,
    pub signer: Signer,
    pub visitors: Visitors,
    pub metrics: Metrics,
    pub alerts: Alerts,
    /// One for every slow answer that may run at the same time.
    pub slots: Arc<Semaphore>,
    policy: RwLock<Arc<Policy>>,
}

impl App {
    pub fn new(settings: Settings) -> Result<Arc<Self>, String> {
        let data = settings.data.clone();
        let at = |name: &str, e: io::Error| format!("{}: {e}", data.join(name).display());
        fs::create_dir_all(&data).map_err(|e| at("", e))?;

        let secret = match fs::read(data.join("secret")) {
            Ok(s) if s.len() >= 32 => s,
            _ => {
                let mut s = vec![0u8; 32];
                getrandom::fill(&mut s).map_err(|e| e.to_string())?;
                write_atomic(&data.join("secret"), &s).map_err(|e| at("secret", e))?;
                s
            }
        };
        let policy = match fs::read(data.join("policy.json")) {
            Ok(d) => serde_json::from_slice(&d).map_err(|e| format!("policy.json: {e}"))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Policy::default(),
            Err(e) => return Err(at("policy.json", e)),
        };
        Ok(Arc::new(Self {
            signer: Signer::new(secret),
            visitors: Visitors::open(&data).map_err(|e| at("visitors.json", e))?,
            metrics: Metrics::default(),
            alerts: Alerts::new()?,
            slots: Arc::new(Semaphore::new(settings.max_held)),
            policy: RwLock::new(Arc::new(policy)),
            settings,
        }))
    }

    pub fn policy(&self) -> Arc<Policy> {
        self.policy.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_policy(&self, policy: Policy) -> io::Result<()> {
        write_atomic(&self.settings.data.join("policy.json"), &serde_json::to_vec_pretty(&policy)?)?;
        *self.policy.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(policy);
        Ok(())
    }

    pub fn held_now(&self) -> usize {
        self.settings.max_held.saturating_sub(self.slots.available_permits())
    }
}

/// Only this program may read the file: it can hold the secret or a webhook address.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("new");
    let mut file = fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
    io::Write::write_all(&mut file, data)?;
    file.sync_all()?;
    fs::rename(&tmp, path)
}
