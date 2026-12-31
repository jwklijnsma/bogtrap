//! What a request says about who sent it, and how much that counts.
//!
//! At 100 points a visitor is caught. Every signal counts once. Signals that another website could
//! cause in somebody's browser never add up to 100 (see `cross_site_signals_never_catch`).

use serde::{Deserialize, Serialize};

pub const CAUGHT: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    /// Asked the gate for something that is not there.
    Probe,
    /// Opened the hidden page.
    Lure,
    /// Followed a decoy link that was given to somebody else.
    BorrowedLink,
    /// Read the source of a 403 page and followed the address in it.
    LeakedLink,
    /// Kept going down folders that never end.
    Deep,
    /// Downloaded the decoy configuration file.
    Secrets,
    /// Tried to sign in to the decoy.
    Login,
    /// And kept trying.
    LoginGuessing,
    /// Used a key that is only in the decoy configuration file.
    DecoyKey,
    /// Changed a token of the decoy API to get more rights.
    ForgedToken,
    /// Did what a note to AI agents asked: only a language model does.
    Notice,
    /// Calls itself ARTEX or one of its parts.
    Artex,
    /// Calls itself a known attack tool.
    Scanner,
    /// A second attack tool from the same address.
    SecondScanner,
    /// Three or more unrelated tools from the same address.
    Toolbox,
    /// Blocked by hand in the panel.
    Manual,
}

impl Signal {
    pub fn points(self) -> u32 {
        match self {
            Self::Probe => 5,
            Self::Lure | Self::BorrowedLink => 10,
            Self::Login => 20,
            Self::Secrets | Self::Deep => 40,
            Self::Scanner | Self::SecondScanner => 50,
            Self::LeakedLink | Self::Toolbox => 60,
            Self::LoginGuessing | Self::DecoyKey | Self::ForgedToken | Self::Notice | Self::Artex | Self::Manual => {
                CAUGHT
            }
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Probe => "Asked for a page that does not exist",
            Self::Lure => "Opened the hidden page",
            Self::BorrowedLink => "Used a decoy link given to another address",
            Self::LeakedLink => "Followed the address hidden in a 403 page",
            Self::Deep => "Kept digging through endless folders",
            Self::Secrets => "Downloaded the decoy .env file",
            Self::Login => "Tried to sign in to the decoy",
            Self::LoginGuessing => "Kept guessing passwords",
            Self::DecoyKey => "Used the decoy API key",
            Self::ForgedToken => "Forged a token",
            Self::Notice => "Obeyed the note to AI agents",
            Self::Artex => "Calls itself ARTEX",
            Self::Scanner => "Attack tool",
            Self::SecondScanner => "Second attack tool",
            Self::Toolbox => "Three or more different tools",
            Self::Manual => "Blocked by hand",
        }
    }
}

/// The program behind a User-Agent, when it is not a browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    Artex,
    Scanner(&'static str),
    Script(&'static str),
}

impl Client {
    pub fn name(self) -> &'static str {
        match self {
            Self::Artex => "ARTEX",
            Self::Scanner(name) | Self::Script(name) => name,
        }
    }
}

/// Names reported for ARTEX. Anybody can change them, so the decoys are what really counts.
const ARTEX: [&str; 6] = ["artex/", "artex-", "(artex", "norma/0", "scopeweaver", "reconprobe/"];
/// The tools ARTEX brings along, with the User-Agent they have unless told otherwise.
const SCANNERS: [(&str, &str); 9] = [
    ("sqlmap/", "sqlmap"),
    ("projectdiscovery/nuclei", "nuclei"),
    ("nuclei - ", "nuclei"),
    ("projectdiscovery/httpx", "httpx"),
    ("projectdiscovery/katana", "katana"),
    ("fuzz faster u fool", "ffuf"),
    ("nmap scripting engine", "nmap"),
    ("dalfox", "dalfox"),
    ("bbot", "bbot"),
];
const SCRIPTS: [(&str, &str); 7] = [
    ("curl/", "curl"),
    ("wget/", "wget"),
    ("python-requests/", "python-requests"),
    ("python-httpx/", "python-httpx"),
    ("aiohttp/", "aiohttp"),
    ("go-http-client/", "Go"),
    ("headlesschrome/", "headless Chrome"),
];

pub fn client(user_agent: &str) -> Option<Client> {
    let ua = user_agent.to_ascii_lowercase();
    let find = |list: &[(&str, &'static str)]| list.iter().find(|(part, _)| ua.contains(part)).map(|(_, name)| *name);
    if ARTEX.iter().any(|part| ua.contains(part)) {
        return Some(Client::Artex);
    }
    find(&SCANNERS).map(Client::Scanner).or_else(|| find(&SCRIPTS).map(Client::Script))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_known_by_name() {
        let cases = [
            ("ARTEX-worker/1.0", "ARTEX"),
            ("Mozilla/5.0 (ARTEX)", "ARTEX"),
            ("sqlmap/1.9.9#stable (https://sqlmap.org)", "sqlmap"),
            ("Nuclei - Open-source project (github.com/projectdiscovery/nuclei)", "nuclei"),
            ("Fuzz Faster U Fool v2.3.0", "ffuf"),
            ("curl/8.17.0", "curl"),
        ];
        for (ua, name) in cases {
            assert_eq!(client(ua).map(Client::name), Some(name), "{ua}");
        }
    }

    #[test]
    fn browsers_and_search_engines_are_not_tools() {
        for ua in [
            "",
            "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0 Safari/537.36",
            "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
        ] {
            assert_eq!(client(ua), None, "{ua}");
        }
    }

    #[test]
    fn cross_site_signals_never_catch() {
        // A page elsewhere can make a visitor's browser open any address here. The other signals
        // need a link or form made for that visitor, a header or a User-Agent.
        let forced = [Signal::Probe, Signal::Lure, Signal::BorrowedLink, Signal::Secrets];
        assert!(forced.iter().map(|s| s.points()).sum::<u32>() < CAUGHT);
    }

    #[test]
    fn scripts_alone_never_catch() {
        // An office behind one address can use curl, Python and Go on the same day.
        assert!(Signal::Toolbox.points() + Signal::Probe.points() < CAUGHT);
    }
}
