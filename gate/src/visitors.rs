//! Who did something suspicious, what they did, and who is blocked. In memory, saved to
//! visitors.json. Ordinary visitors of your site are never recorded.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use serde::{Deserialize, Serialize};

use crate::{
    detect::{CAUGHT, Client, Signal},
    policy::Policy,
    sign::now,
};

/// Most visitors remembered. Suspicious but not caught ones are forgotten after a day.
const MAX_VISITORS: usize = 20_000;
const MAX_CAUGHT: usize = 2_000;
const MAX_TRAIL: usize = 60;
const FORGET: u64 = 24 * 3600;
const GUESSES: u32 = 3;
/// Folder pages after which somebody is digging, however short the path.
const DEEP_PAGES: u32 = 12;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Seen {
    pub signal: Signal,
    #[serde(default)]
    pub detail: String,
    pub at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub at: u64,
    pub method: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Visitor {
    pub id: String,
    /// IPv4 address, or IPv6 network.
    pub address: String,
    pub first_at: u64,
    pub last_at: u64,
    pub requests: u64,
    pub host: String,
    pub agents: Vec<String>,
    pub tools: Vec<String>,
    pub signals: Vec<Seen>,
    /// The newest requests to decoys, oldest first.
    pub trail: Vec<Step>,
    pub folders: u32,
    pub logins: u32,
    /// Seconds of slow answers it sat through.
    pub held_seconds: u64,
    /// Requests refused at the check.
    pub refused: u64,
    pub caught_at: Option<u64>,
    pub blocked_until: Option<u64>,
    pub note: String,
}

impl Visitor {
    pub fn score(&self) -> u32 {
        self.signals.iter().map(|s| s.signal.points()).sum()
    }

    pub fn has(&self, signal: Signal) -> bool {
        self.signals.iter().any(|s| s.signal == signal)
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked_until.is_some_and(|until| until > now())
    }

    fn add(&mut self, signal: Signal, detail: &str) {
        if !self.has(signal) {
            self.signals.push(Seen { signal, detail: clean(detail, 200), at: now() });
        }
    }

    fn met(&mut self, client: Client) {
        let name = client.name();
        if self.tools.iter().any(|t| t == name) {
            return;
        }
        self.tools.push(name.into());
        match client {
            Client::Artex => self.add(Signal::Artex, ""),
            Client::Scanner(_) if self.has(Signal::Scanner) => self.add(Signal::SecondScanner, name),
            Client::Scanner(_) => self.add(Signal::Scanner, name),
            Client::Script(_) => {}
        }
        if self.tools.len() >= 3 {
            let tools = self.tools.join(", ");
            self.add(Signal::Toolbox, &tools);
        }
    }
}

/// One request, as far as it matters here.
#[derive(Clone, Debug, Default)]
pub struct Hit<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub host: &'a str,
    pub user_agent: &'a str,
    pub client: Option<Client>,
    pub signals: Vec<(Signal, String)>,
    pub folder: bool,
    pub login: bool,
    /// Keep the request itself: it was for a decoy.
    pub trail: bool,
}

/// Text from outside, for storage: no control characters, and not too long.
fn clean(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

pub struct Visitors {
    path: PathBuf,
    all: Mutex<HashMap<String, Visitor>>,
    dirty: AtomicBool,
}

impl Visitors {
    pub fn open(root: &Path) -> io::Result<Self> {
        let path = root.join("visitors.json");
        let list: Vec<Visitor> = match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        let all = list.into_iter().map(|v| (v.address.clone(), v)).collect();
        Ok(Self { path, all: Mutex::new(all), dirty: AtomicBool::new(false) })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Visitor>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds a request. Returns the visitor when this request is what gets it caught.
    pub fn record(&self, address: &str, id: &str, hit: Hit, policy: &Policy) -> Option<Visitor> {
        let mut all = self.lock();
        if !all.contains_key(address) && all.len() >= MAX_VISITORS {
            make_room(&mut all);
        }
        let v = all.entry(address.to_string()).or_insert_with(|| Visitor {
            id: id.into(),
            address: address.into(),
            first_at: now(),
            ..Default::default()
        });
        self.dirty.store(true, Relaxed);
        v.last_at = now();
        v.requests += 1;
        if !hit.host.is_empty() {
            v.host = clean(hit.host, 100);
        }
        let agent = clean(hit.user_agent, 200);
        if !agent.is_empty() && v.agents.len() < 10 && !v.agents.contains(&agent) {
            v.agents.push(agent);
        }
        if let Some(client) = hit.client {
            v.met(client);
        }
        for (signal, detail) in &hit.signals {
            v.add(*signal, detail);
        }
        if hit.folder {
            v.folders = v.folders.saturating_add(1);
            // Only for its own link: another site can open somebody else's in a browser.
            if v.folders >= DEEP_PAGES && v.has(Signal::LeakedLink) {
                v.add(Signal::Deep, &format!("{DEEP_PAGES} folders"));
            }
        }
        if hit.login {
            v.logins = v.logins.saturating_add(1);
            v.add(Signal::Login, "");
            if v.logins >= GUESSES {
                v.add(Signal::LoginGuessing, "");
            }
        }
        if hit.trail {
            if v.trail.len() >= MAX_TRAIL {
                v.trail.remove(0);
            }
            v.trail.push(Step { at: now(), method: clean(hit.method, 10), path: clean(hit.path, 300) });
        }
        if v.score() < CAUGHT {
            return None;
        }
        let first = v.caught_at.is_none();
        if first {
            v.caught_at = Some(now());
        }
        // Still at it: the block starts again.
        if policy.block {
            let until = now() + u64::from(policy.block_hours) * 3600;
            v.blocked_until = Some(v.blocked_until.unwrap_or(0).max(until));
        }
        first.then(|| v.clone())
    }

    pub fn is_blocked(&self, address: &str) -> bool {
        self.lock().get(address).is_some_and(Visitor::is_blocked)
    }

    pub fn refused(&self, address: &str) {
        if let Some(v) = self.lock().get_mut(address) {
            v.refused += 1;
            v.last_at = now();
            self.dirty.store(true, Relaxed);
        }
    }

    pub fn held(&self, address: &str, seconds: u64) {
        if let Some(v) = self.lock().get_mut(address) {
            v.held_seconds += seconds;
            self.dirty.store(true, Relaxed);
        }
    }

    pub fn block(&self, address: &str, id: &str, hours: u32, note: &str) -> Visitor {
        let mut all = self.lock();
        let v = all.entry(address.to_string()).or_insert_with(|| Visitor {
            id: id.into(),
            address: address.into(),
            first_at: now(),
            last_at: now(),
            ..Default::default()
        });
        v.add(Signal::Manual, note);
        v.note = clean(note, 200);
        v.caught_at.get_or_insert_with(now);
        v.blocked_until = Some(now() + u64::from(hours) * 3600);
        self.dirty.store(true, Relaxed);
        v.clone()
    }

    /// Lets a visitor in again, with a clean slate.
    pub fn forget(&self, id: &str) -> Option<Visitor> {
        let mut all = self.lock();
        let address = all.values().find(|v| v.id == id)?.address.clone();
        self.dirty.store(true, Relaxed);
        all.remove(&address)
    }

    pub fn find(&self, id: &str) -> Option<Visitor> {
        self.lock().values().find(|v| v.id == id).cloned()
    }

    /// Newest first. Those not caught are only listed when something counts against them.
    pub fn list(&self, caught: bool) -> Vec<Visitor> {
        let wanted = |v: &&Visitor| v.caught_at.is_some() == caught && !v.signals.is_empty();
        let mut list: Vec<_> = self.lock().values().filter(wanted).cloned().collect();
        list.sort_by_key(|v| std::cmp::Reverse(v.caught_at.unwrap_or(v.last_at)));
        list
    }

    pub fn blocked(&self) -> Vec<String> {
        let mut list: Vec<_> = self.lock().values().filter(|v| v.is_blocked()).map(|v| v.address.clone()).collect();
        list.sort();
        list
    }

    /// Forgets old visitors.
    pub fn sweep(&self) {
        let mut all = self.lock();
        let before = all.len();
        all.retain(|_, v| v.caught_at.is_some() || v.last_at + FORGET > now());
        let mut caught: Vec<_> = all
            .values()
            .filter(|v| v.caught_at.is_some())
            .map(|v| (v.is_blocked(), v.last_at, v.address.clone()))
            .collect();
        if caught.len() > MAX_CAUGHT {
            caught.sort();
            let extra = caught.len() - MAX_CAUGHT;
            for (_, _, address) in &caught[..extra] {
                all.remove(address);
            }
        }
        if all.len() != before {
            self.dirty.store(true, Relaxed);
        }
    }

    /// Writes the file when something changed.
    pub fn save(&self) -> io::Result<()> {
        if !self.dirty.swap(false, Relaxed) {
            return Ok(());
        }
        let list: Vec<Visitor> = self.lock().values().cloned().collect();
        let data = serde_json::to_vec(&list)?;
        crate::state::write_atomic(&self.path, &data).inspect_err(|_| self.dirty.store(true, Relaxed))
    }
}

/// Drops a tenth, the longest silent first. Those who are caught stay.
fn make_room(all: &mut HashMap<String, Visitor>) {
    let mut rest: Vec<_> = all.values().map(|v| (v.caught_at.is_some(), v.last_at, v.address.clone())).collect();
    rest.sort();
    let drop: HashSet<_> = rest.into_iter().take(MAX_VISITORS / 10).map(|(_, _, a)| a).collect();
    all.retain(|address, _| !drop.contains(address));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (tempfile::TempDir, Visitors) {
        let dir = tempfile::tempdir().unwrap();
        let v = Visitors::open(dir.path()).unwrap();
        (dir, v)
    }

    fn signal(s: Signal) -> Hit<'static> {
        Hit { signals: vec![(s, String::new())], ..Default::default() }
    }

    #[test]
    fn caught_once_and_blocked() {
        let (_dir, v) = open();
        let p = Policy::default();
        assert!(v.record("192.0.2.1", "a", signal(Signal::LeakedLink), &p).is_none());
        assert!(v.record("192.0.2.1", "a", signal(Signal::LeakedLink), &p).is_none(), "a signal counts once");
        assert!(!v.is_blocked("192.0.2.1"));
        assert!(v.record("192.0.2.1", "a", signal(Signal::Deep), &p).is_some());
        assert!(v.record("192.0.2.1", "a", signal(Signal::Notice), &p).is_none(), "one alert per catch");
        assert!(v.is_blocked("192.0.2.1"));
        assert_eq!(v.blocked(), ["192.0.2.1"]);
    }

    #[test]
    fn watching_only() {
        let (_dir, v) = open();
        let p = Policy { block: false, ..Default::default() };
        assert!(v.record("192.0.2.1", "a", signal(Signal::Notice), &p).is_some());
        assert!(!v.is_blocked("192.0.2.1"));
    }

    #[test]
    fn tools_add_up() {
        let (_dir, v) = open();
        let p = Policy::default();
        let with = |c| Hit { client: Some(c), ..Default::default() };
        for c in [Client::Script("curl"), Client::Script("Go"), Client::Script("aiohttp"), Client::Script("wget")] {
            assert!(v.record("192.0.2.1", "a", with(c), &p).is_none());
        }
        assert!(v.record("192.0.2.1", "a", with(Client::Scanner("ffuf")), &p).is_some());
        assert!(v.record("192.0.2.2", "b", with(Client::Artex), &p).is_some());
    }

    #[test]
    fn a_second_visit_starts_clean_after_forgetting() {
        let (_dir, v) = open();
        v.block("192.0.2.1", "a", 1, "test");
        assert!(v.is_blocked("192.0.2.1"));
        assert_eq!(v.forget("a").unwrap().address, "192.0.2.1");
        assert!(!v.is_blocked("192.0.2.1"));
        assert!(v.find("a").is_none());
    }

    #[test]
    fn survives_a_restart() {
        let (dir, v) = open();
        v.record("192.0.2.1", "a", signal(Signal::Notice), &Policy::default());
        v.save().unwrap();
        let again = Visitors::open(dir.path()).unwrap();
        assert!(again.is_blocked("192.0.2.1"));
    }

    #[test]
    fn memory_is_bounded() {
        let (_dir, v) = open();
        let p = Policy::default();
        v.record("caught", "c", signal(Signal::Notice), &p);
        for n in 0..MAX_VISITORS + 500 {
            v.record(&n.to_string(), "x", signal(Signal::Probe), &p);
        }
        assert!(v.lock().len() <= MAX_VISITORS);
        assert!(v.is_blocked("caught"));
        let long = "x".repeat(10_000);
        for _ in 0..200 {
            let hit = Hit { path: &long, user_agent: &long, trail: true, ..Default::default() };
            v.record("caught", "c", hit, &p);
        }
        let caught = v.find("c").unwrap();
        assert_eq!(caught.trail.len(), MAX_TRAIL);
        assert_eq!(caught.trail[0].path.len(), 300);
    }
}
