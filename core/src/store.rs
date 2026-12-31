//! Files, settings, the timetable cache and downloading.
//!
//! ~/.config/todayclasses/config.toml   calendar links (mode 0600), optional time zone
//! ~/.local/share/todayclasses/hidden.json   hidden course titles of each calendar
//! ~/.local/share/todayclasses/important.json   classes marked as important
//! ~/.local/share/todayclasses/hidden-classes.json   single hidden classes
//! ~/.cache/todayclasses/calendar.json   expanded sessions + refresh status of each calendar
//! ~/.cache/todayclasses/changes.json    what changed in the last week
//!
//! All of it is only for the user (files 0600, folders 0700).

use crate::added;
use crate::calendars::{self, Calendar, Look};
use crate::changes::{self, Change};
use crate::ics::{self, Expanded, Occurrence, Problem, Span};
use crate::marks;
use crate::reminders;
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub const REFRESH_EVERY: i64 = 15 * 60;
pub const RETRY_AFTER: i64 = 60;
/// The same when the timetable is opened: after waking, the network takes some seconds.
const RETRY_OPENED: i64 = 10;
/// When the timetable is opened, it is downloaded if it is older than this.
pub const REFRESH_OPENED: i64 = 60;

/// What a refresh is for, and so how old a timetable may be.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// By itself, in the background.
    Time,
    /// The timetable was opened.
    Opened,
    /// Asked for: always, and an empty calendar is believed at once.
    ByHand,
}
/// A calendar that suddenly has no classes is believed after this long.
const BELIEVE_EMPTY_AFTER: i64 = 24 * 3600;
/// A hidden course without classes to come is forgotten after this long. Until then it stays hidden if its classes come back.
const FORGET_HIDDEN_AFTER: i64 = 7 * 86400;
const LOOKAHEAD_DAYS: i64 = 200;
const MAX_CALENDAR: u64 = 32 * 1024 * 1024;

pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback),
    }
}

impl Paths {
    pub fn new() -> Paths {
        // TODAYCLASSES_HOME keeps everything in one folder (used by the tests).
        if let Some(home) = std::env::var_os("TODAYCLASSES_HOME").filter(|h| !h.is_empty()) {
            let h = PathBuf::from(home);
            return Paths { config: h.clone(), data: h.clone(), cache: h };
        }
        Paths {
            config: xdg("XDG_CONFIG_HOME", ".config").join("todayclasses"),
            data: xdg("XDG_DATA_HOME", ".local/share").join("todayclasses"),
            cache: xdg("XDG_CACHE_HOME", ".cache").join("todayclasses"),
        }
    }

    /// Creates the folders, so that the widget can watch them before there is anything in them.
    pub fn create(&self) {
        for dir in [&self.config, &self.data, &self.cache] {
            let _ = create_dir(dir); // whoever writes there says what is wrong
        }
    }

    /// Closes files and folders of earlier versions that other users could read. Only the
    /// program's own: a folder given with TODAYCLASSES_HOME, and links, are left as they are.
    pub fn protect(&self) {
        let close = |path: &Path, mode: u32| {
            if let Ok(m) = fs::symlink_metadata(path) && !m.is_symlink() && m.permissions().mode() & 0o077 != 0 {
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
            }
        };
        for (dir, files) in [
            (&self.config, &["config.toml"][..]),
            (&self.data, &["hidden.json", "added.json", marks::IMPORTANT, marks::HIDDEN]),
            (&self.cache, &["calendar.json", "changes.json", "notified.json", "refresh.lock", "changes.lock", "notify.lock", "added.lock", "links.lock", "config.lock"]),
        ] {
            if dir.ends_with("todayclasses") {
                close(dir, 0o700);
            }
            files.iter().for_each(|f| close(&dir.join(f), 0o600));
        }
    }
}

/// Creates a folder that only the user can open. One that is already there stays as it is.
fn create_dir(dir: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// Writes through a temporary file and rename, so readers never see half a file. Only the user can read it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let dir = path.parent().unwrap();
    create_dir(dir)?;
    let part = (Utc::now().timestamp_micros(), std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let tmp = dir.join(format!(".{}.{}-{}-{}.tmp", path.file_name().unwrap().to_string_lossy(), part.0, part.1, part.2));
    // Always a new file, so that one left behind can't lend its permissions.
    let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let done = f.write_all(bytes).and_then(|_| f.sync_all()).and_then(|_| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// The only link, before version 3. [`Config::load`] makes it the first calendar.
    #[serde(default, skip_serializing)]
    url: Option<String>,
    /// IANA name such as Europe/Helsinki; empty means the system zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// How courses added by hand are shown.
    #[serde(default)]
    pub added: Look,
    #[serde(default)]
    pub calendars: Vec<Calendar>,
}

impl Config {
    pub fn load(p: &Paths) -> Result<Config, String> {
        match fs::read_to_string(p.config.join("config.toml")) {
            Ok(s) => {
                // Not the parser's own text: it quotes the line, which may be a link.
                let mut cfg: Config = toml::from_str(&s).map_err(|e| format!("config.toml is not valid: {}", e.message()))?;
                if let (Some(url), true) = (cfg.url.take(), cfg.calendars.is_empty()) {
                    cfg.calendars.push(calendars::new(&[], &cfg.added, &url));
                }
                Ok(cfg)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("cannot read config.toml: {e}")),
        }
    }
    pub fn save(&self, p: &Paths) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        write_atomic(&p.config.join("config.toml"), text.as_bytes()).map_err(|e| format!("cannot save settings: {e}"))
    }
    /// Changes the settings as they are now, also if another copy just saved something.
    pub fn change<T>(p: &Paths, change: impl FnOnce(&mut Config) -> Result<T, String>) -> Result<T, String> {
        let _guard = lock(p, "config.lock", true).ok_or("could not lock the settings")?;
        let mut cfg = Config::load(p)?;
        let out = change(&mut cfg)?;
        cfg.save(p)?;
        Ok(out)
    }
}

pub fn system_tz() -> Tz {
    if let Ok(name) = iana_time_zone::get_timezone()
        && let Some(tz) = ics::resolve_tz(&name) {
            return tz;
        }
    if let Ok(link) = fs::read_link("/etc/localtime") {
        let s = link.to_string_lossy();
        if let Some(i) = s.find("zoneinfo/")
            && let Some(tz) = ics::resolve_tz(&s[i + 9..]) {
                return tz;
            }
    }
    Tz::UTC
}

pub fn pick_tz(override_name: Option<&str>, cfg: &Config) -> Result<Tz, String> {
    let name = override_name.or(cfg.timezone.as_deref()).map(str::trim).filter(|s| !s.is_empty());
    match name {
        Some(n) => ics::resolve_tz(n).ok_or_else(|| format!("unknown time zone \"{n}\"")),
        None => Ok(system_tz()),
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Status {
    pub last_attempt: Option<i64>,
    pub last_success: Option<i64>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub skipped_events: usize,
    /// The update worked, but not all of it could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Since when the server has sent a calendar without classes, while saved ones remain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_since: Option<i64>,
}

/// What is saved of one calendar.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Cache {
    #[serde(default)]
    pub status: Status,
    /// Which link the sessions came from, so a changed link is never mixed up.
    #[serde(default)]
    pub url_fingerprint: u64,
    /// The time zone the sessions were worked out in.
    #[serde(default)]
    pub tz: String,
    #[serde(default)]
    pub occurrences: Vec<Occurrence>,
    /// Since when a hidden course has had no classes to come.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    hidden_gone: BTreeMap<String, i64>,
}

impl Cache {
    /// The hidden courses to forget, after an update at `now`. One that failed or lost something tells nothing about them.
    fn long_gone(&mut self, hidden: &BTreeSet<String>, tz: Tz, now: i64) -> Vec<String> {
        if self.status.last_error.is_some() || self.status.warning.is_some() || self.status.last_success.is_none_or(|t| t < now) {
            return Vec::new();
        }
        let ahead: BTreeSet<&str> = self.occurrences.iter().filter(|o| o.bounds(tz).1 > now).map(|o| o.title.as_str()).collect();
        let before = std::mem::take(&mut self.hidden_gone);
        let gone = hidden.iter().filter(|t| !ahead.contains(t.as_str())).map(|t| (t.clone(), before.get(t).copied().unwrap_or(now)));
        let (old, waiting) = gone.partition(|(_, since)| now - since >= FORGET_HIDDEN_AFTER);
        self.hidden_gone = waiting;
        let old: BTreeMap<String, i64> = old;
        old.into_keys().collect()
    }
}

pub fn fingerprint(url: &str) -> u64 {
    // FNV-1a: stable across runs and Rust versions.
    url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// The saved timetables, each under the fingerprint of its link.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    calendars: Vec<Cache>,
}

impl Saved {
    fn load(p: &Paths) -> Saved {
        let Ok(bytes) = fs::read(p.cache.join("calendar.json")) else { return Saved::default() };
        // Before version 3 the file held one timetable.
        serde_json::from_slice(&bytes).or_else(|_| serde_json::from_slice(&bytes).map(|c| Saved { calendars: vec![c] })).unwrap_or_default()
    }
    fn save(&self, p: &Paths) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        write_atomic(&p.cache.join("calendar.json"), &bytes).map_err(|e| format!("could not save the timetable cache: {e}"))
    }
    fn keep_only(&mut self, cfg: &Config) {
        let links: Vec<u64> = cfg.calendars.iter().map(|c| fingerprint(&c.url)).collect();
        self.calendars.retain(|c| links.contains(&c.url_fingerprint));
    }
    fn put(&mut self, cache: Cache) {
        self.calendars.retain(|c| c.url_fingerprint != cache.url_fingerprint);
        self.calendars.push(cache);
    }
    /// The timetable of `url`, empty if there is none.
    fn of(&self, url: &str) -> Cache {
        let fp = fingerprint(url);
        self.calendars.iter().find(|c| c.url_fingerprint == fp).cloned().unwrap_or(Cache { url_fingerprint: fp, ..Cache::default() })
    }
}

/// Deletes what is saved of links that are no longer in the settings, after the calendar `id`
/// was removed or got another link: timetables, change notices and the record of reminders.
/// Waits for a running download, which could otherwise bring them back.
pub fn forget(p: &Paths, id: &str) -> Result<(), String> {
    let _guard = lock(p, "refresh.lock", true).ok_or("could not lock the timetable")?;
    let cfg = Config::load(p)?;
    let mut saved = Saved::load(p);
    saved.keep_only(&cfg);
    saved.save(p)?;
    let own = cfg.calendars.iter().find(|c| c.id == id).map(|c| saved.of(&c.url).occurrences).unwrap_or_default();
    let all = titles(p);
    // Changes saved before version 3.1 don't say their calendar.
    changes::keep_only(p, |c| if c.calendar.is_empty() { all.contains(&c.course) } else { c.calendar != id || own.iter().any(|o| o.title == c.course) });
    reminders::forget(p, &all);
    marks::keep_only(p, &all);
    Ok(())
}

/// Every course in the saved timetables and the added ones.
pub fn titles(p: &Paths) -> BTreeSet<String> {
    let saved = Saved::load(p).calendars.into_iter().flat_map(|c| c.occurrences).map(|o| o.title);
    saved.chain(added::load(p).into_iter().map(|c| c.title)).collect()
}

/// The saved timetable of every calendar, in the order of the settings.
pub fn load_all(p: &Paths, cfg: &Config) -> Vec<Cache> {
    let saved = Saved::load(p);
    cfg.calendars.iter().map(|c| saved.of(&c.url)).collect()
}

/// Hidden course titles, by calendar id or [`calendars::ADDED`].
pub type Hidden = BTreeMap<String, BTreeSet<String>>;

pub fn load_hidden(p: &Paths) -> Hidden {
    let Ok(bytes) = fs::read(p.data.join("hidden.json")) else { return Hidden::default() };
    // Before version 3 one list was for everything.
    let one = |list: BTreeSet<String>| [calendars::FIRST, calendars::ADDED].map(|id| (id.to_string(), list.clone())).into();
    serde_json::from_slice(&bytes).or_else(|_| serde_json::from_slice(&bytes).map(one)).unwrap_or_default()
}

pub fn save_hidden(p: &Paths, hidden: &Hidden) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(hidden).map_err(|e| e.to_string())?;
    write_atomic(&p.data.join("hidden.json"), &bytes).map_err(|e| format!("could not save hidden courses: {e}"))
}

pub fn change_hidden(p: &Paths, change: impl FnOnce(&mut Hidden)) -> Result<(), String> {
    let _guard = lock(p, "config.lock", true).ok_or("could not lock the settings")?;
    let mut hidden = load_hidden(p);
    change(&mut hidden);
    save_hidden(p, &hidden)
}

/// Holds an exclusive lock on a file in the cache folder until dropped.
pub struct Lock(#[allow(dead_code)] File);

pub fn lock(p: &Paths, name: &str, wait: bool) -> Option<Lock> {
    create_dir(&p.cache).ok()?;
    let f = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(p.cache.join(name)).ok()?;
    let ok = if wait { f.lock().is_ok() } else { f.try_lock().is_ok() };
    ok.then_some(Lock(f))
}

/// The link that is downloaded. A calendar link is like a password, so it is only ever sent
/// encrypted: http:// and webcal:// become https://, also for links that were saved earlier.
pub fn normalize_url(url: &str) -> String {
    let u = url.trim();
    for (scheme, to) in [("webcal://", "https://"), ("webcals://", "https://"), ("http://", "https://"), ("https://", "https://"), ("file://", "file://")] {
        if u.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme)) {
            return format!("{to}{}", &u[scheme.len()..]);
        }
    }
    u.to_string()
}

/// Host part only, for showing which link is saved without revealing its token.
pub fn url_host(url: &str) -> String {
    if normalize_url(url).starts_with("file://") {
        return "local file".into();
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_string()
}

pub fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(25)))
        .https_only(true) // also after a redirect
        .user_agent(concat!("TurkuClasses/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| match e.kind() {
        ErrorKind::NotFound => "the calendar file was not found".to_string(),
        ErrorKind::PermissionDenied => "no permission to read the calendar file".into(),
        _ => format!("cannot read the calendar file: {e}"),
    };
    // Before opening it: a pipe or device could wait forever.
    if !fs::metadata(path).map_err(failed)?.is_file() {
        return Err("cannot read the calendar file: it is not an ordinary file".into());
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take(MAX_CALENDAR + 1).read_to_end(&mut bytes)).map_err(failed)?;
    if bytes.len() as u64 > MAX_CALENDAR {
        return Err("cannot read the calendar file: it is larger than 32 MB".into());
    }
    Ok(bytes)
}

/// An error text without anything that could be a part of the link, or of one it was redirected to.
fn redact(text: &str, url: &str) -> String {
    let host = url_host(url);
    let secret = |w: &str| {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        bare != host && (w.contains(['/', '?', '=', '&', '%', '@']) || (bare.len() >= 8 && bare.contains(|c: char| c.is_ascii_digit())) || (bare.len() >= 4 && url.contains(bare)))
    };
    let mut out: Vec<&str> = Vec::new();
    for w in text.split_whitespace() {
        match secret(w) {
            true if out.last() == Some(&"<link>") => {}
            true => out.push("<link>"),
            false => out.push(w),
        }
    }
    out.join(" ")
}

/// Whether an address could not be looked up. Rust has no kind of its own for this, only the system's text.
pub fn name_not_found(e: &std::io::Error) -> bool {
    e.to_string().contains("failed to lookup address")
}

/// What went wrong with the network, in plain words.
pub fn network_error(e: &std::io::Error, host: &str) -> String {
    match e.kind() {
        _ if name_not_found(e) => "no internet connection, or the address is wrong".into(),
        ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown => "no internet connection".into(),
        ErrorKind::ConnectionRefused | ErrorKind::HostUnreachable => format!("cannot connect to {host}"),
        ErrorKind::TimedOut | ErrorKind::WouldBlock => format!("{host} did not answer in time"),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof => format!("the connection to {host} was cut off"),
        _ => format!("network error: {e}"),
    }
}

fn download(link: &str) -> Result<Vec<u8>, String> {
    let url = &normalize_url(link);
    if let Some(path) = url.strip_prefix("file://") {
        return read_file(path);
    }
    if !url.starts_with("https://") {
        return Err("the subscription link must start with https:// or webcal://".into());
    }
    let result = fetch(url);
    // The settings keep such a link as it was typed.
    let plain = link.trim_start().get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"));
    if plain { result.map_err(|e| format!("{e} (the link starts with http://, but only https:// is used, to keep it private)")) } else { result }
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let agent = http_agent();
    let host = url_host(url);
    let mut resp = agent
        .get(url)
        .header("Accept", "text/calendar, text/plain;q=0.9, */*;q=0.5")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401) | ureq::Error::StatusCode(403) => {
                "the calendar server refused the link (HTTP 401/403); it may have expired".to_string()
            }
            ureq::Error::StatusCode(404) => "the calendar link was not found (HTTP 404)".into(),
            ureq::Error::StatusCode(c) => format!("the calendar server answered HTTP {c}"),
            ureq::Error::Timeout(_) => "the calendar server did not answer in time".into(),
            ureq::Error::HostNotFound => "no internet connection, or the address is wrong".into(),
            ureq::Error::ConnectionFailed => format!("cannot connect to {host}"),
            ureq::Error::BadUri(_) | ureq::Error::Http(_) => "the subscription link is not a valid address".into(),
            ureq::Error::RequireHttpsOnly(_) => "the calendar server sent the program on to an address without encryption (http://), which is not used".into(),
            ureq::Error::Io(io) => redact(&network_error(&io, &host), url),
            other => {
                let s = redact(&other.to_string(), url);
                if s.to_ascii_lowercase().contains("certificate") {
                    format!("certificate check failed for {host}: {s}")
                } else {
                    format!("download failed: {s}")
                }
            }
        })?;
    resp.body_mut()
        .with_config()
        .limit(MAX_CALENDAR)
        .read_to_vec()
        .map_err(|e| format!("download interrupted: {}", redact(&e.to_string(), url)))
}

/// Classes of entries that can't be read any more stay as they were last time: that an entry
/// is broken doesn't mean that its class is gone.
fn keep_unreadable(exp: &mut Expanded, old: &[Occurrence], tz: Tz) {
    let about = |p: &Problem, o: &Occurrence| match (p.uid.is_empty() || o.uid.is_empty(), p.title.is_empty()) {
        (false, _) => p.uid == o.uid,
        (true, false) => p.title == o.title,
        (true, true) => true, // it could be any
    };
    let there: BTreeSet<(&str, i64)> = exp.occurrences.iter().map(|o| (o.title.as_str(), o.bounds(tz).0)).collect();
    let known: BTreeSet<&str> = exp.occurrences.iter().map(|o| o.uid.as_str()).filter(|u| !u.is_empty()).collect();
    let mut kept: Vec<Occurrence> = Vec::new();
    for o in old.iter().filter(|o| !there.contains(&(o.title.as_str(), o.bounds(tz).0))) {
        let named = exp.problems.iter().any(|p| p.lost && about(p, o) && !(p.uid.is_empty() && p.title.is_empty()));
        let any = !known.contains(o.uid.as_str()) && exp.problems.iter().any(|p| p.lost && about(p, o));
        if named || any {
            kept.push(o.clone());
        }
    }
    // The start is known, but not the end.
    for o in exp.occurrences.iter_mut() {
        if let Span::Timed { start, end } = &mut o.span && start == end && exp.problems.iter().any(|p| p.title == o.title && p.uid == o.uid) {
            let before = old.iter().filter(|x| x.title == o.title && (x.uid == o.uid || x.uid.is_empty())).find_map(|x| match x.span {
                Span::Timed { start: s, end: e } if s == *start => Some(e),
                _ => None,
            });
            *end = before.unwrap_or(*end);
        }
    }
    exp.occurrences.extend(kept);
    exp.occurrences.sort_by_cached_key(|o| (o.bounds(tz), o.title.clone()));
}

fn warning(lost: usize) -> Option<String> {
    match lost {
        0 => None,
        1 => Some("1 entry of the calendar could not be read, so a class may be missing or out of date".into()),
        n => Some(format!("{n} entries of the calendar could not be read, so classes may be missing or out of date")),
    }
}

pub fn is_due(cache: &Cache, now: i64, why: Why) -> bool {
    let st = &cache.status;
    let every = match why {
        Why::ByHand => return true,
        Why::Opened => REFRESH_OPENED,
        Why::Time => REFRESH_EVERY,
    };
    let failed_last = match (st.last_attempt, st.last_success) {
        (Some(a), Some(s)) => a > s,
        (Some(_), None) => true,
        _ => false,
    };
    match (failed_last, st.last_attempt, st.last_success) {
        // A server that answers without classes isn't asked more often than usual.
        (true, Some(a), _) => now - a >= if st.empty_since.is_some() { REFRESH_EVERY } else if why == Why::Opened { RETRY_OPENED } else { RETRY_AFTER } || a > now,
        (false, _, Some(s)) => now - s >= every || s > now,
        _ => true,
    }
}

/// Downloads one calendar into `cache` and returns what changed.
/// Never discards the previous timetable on failure.
fn update(cache: &mut Cache, url: &str, tz: Tz, force: bool, hidden: &BTreeSet<String>) -> Vec<Change> {
    let now = Utc::now();
    cache.status.last_attempt = Some(now.timestamp());
    let result = download(url).and_then(|bytes| {
        let text = String::from_utf8_lossy(&bytes);
        let cal = ics::parse(&text);
        if !cal.is_calendar {
            let head = text.trim_start().chars().take(15).collect::<String>().to_ascii_lowercase();
            return Err(if head.starts_with("<!doctype") || head.starts_with("<html") {
                "the link returned a web page, not a calendar; copy the subscription (.ics) link instead".into()
            } else {
                "the link did not return an iCalendar feed".into()
            });
        }
        if !cal.complete {
            return Err("the calendar was cut off on the way; keeping the saved timetable".into());
        }
        Ok(ics::expand(&cal, tz, now - Duration::days(1), now + Duration::days(LOOKAHEAD_DAYS)))
    });
    let result = result.and_then(|mut exp| {
        if !exp.problems.is_empty() {
            keep_unreadable(&mut exp, &cache.occurrences, tz);
        }
        let upcoming = |list: &[Occurrence]| list.iter().any(|o| o.bounds(tz).1 > now.timestamp());
        if upcoming(&exp.occurrences) || !upcoming(&cache.occurrences) {
            return Ok(exp);
        }
        // Every class gone at once is more likely the server's fault than true.
        let since = *cache.status.empty_since.get_or_insert(now.timestamp());
        if force || now.timestamp() - since >= BELIEVE_EMPTY_AFTER {
            return Ok(exp);
        }
        Err("the calendar came back without classes; keeping the saved timetable for a day (refresh to accept it now)".into())
    });
    let mut changed = Vec::new();
    match result {
        Ok(exp) => {
            // In another zone every class without its own zone would seem to have moved.
            if let (Some(before), true) = (cache.status.last_success, cache.tz == tz.name()) {
                let horizon = before + LOOKAHEAD_DAYS * 86400;
                changed = changes::compare(&cache.occurrences, &exp.occurrences, hidden, now.timestamp(), horizon, tz);
            }
            cache.tz = tz.name().to_string();
            cache.status.empty_since = None;
            cache.occurrences = exp.occurrences;
            cache.status.skipped_events = exp.problems.len();
            cache.status.warning = warning(exp.problems.iter().filter(|p| p.lost).count());
            cache.status.last_success = Some(now.timestamp());
            cache.status.last_error = None;
        }
        Err(e) => cache.status.last_error = Some(e),
    }
    changed
}

/// Downloads the calendars that are due (all of them, by hand). One that fails
/// doesn't hold up the others. Returns them in the order of the settings.
pub fn refresh(p: &Paths, cfg: &Config, tz: Tz, why: Why) -> Vec<Cache> {
    let now = Utc::now().timestamp();
    let force = why == Why::ByHand;
    let due = |list: &[Cache]| list.iter().any(|c| is_due(c, now, why));
    let caches = load_all(p, cfg);
    if !due(&caches) {
        return caches;
    }
    // Another copy (tray and desktop widget) may be downloading right now.
    let Some(_guard) = lock(p, "refresh.lock", force) else { return caches };
    // Re-read: the copy that held the lock may have just refreshed.
    let mut caches = load_all(p, cfg);
    if !due(&caches) {
        return caches;
    }
    let hidden = load_hidden(p);
    let none = BTreeSet::new();
    let mut changed: Vec<Change> = std::thread::scope(|s| {
        let running: Vec<_> = cfg
            .calendars
            .iter()
            .zip(&mut caches)
            .filter(|(_, cache)| is_due(cache, now, why))
            .map(|(c, cache)| {
                let hidden = hidden.get(&c.id).unwrap_or(&none);
                s.spawn(move || {
                    let changed = update(cache, &c.url, tz, force, hidden);
                    changed.into_iter().map(|x| Change { calendar: c.id.clone(), ..x }).collect::<Vec<_>>()
                })
            })
            .collect();
        running.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let mut forget: Vec<(&str, Vec<String>)> = cfg.calendars.iter().zip(&mut caches).map(|(c, k)| (c.id.as_str(), k.long_gone(hidden.get(&c.id).unwrap_or(&none), tz, now))).collect();
    // An added course is deleted after its last class and doesn't come back by itself.
    let added: BTreeSet<String> = added::load(p).into_iter().map(|c| c.title).collect();
    forget.push((calendars::ADDED, hidden.get(calendars::ADDED).unwrap_or(&none).difference(&added).cloned().collect()));
    let all_changed = changed.clone();
    changed.retain(|x| cfg.calendars.iter().any(|c| c.mine && c.id == x.calendar));
    // The settings may have changed meanwhile: what was removed isn't saved again.
    let mut saved = Saved::load(p);
    caches.iter().for_each(|c| saved.put(c.clone()));
    if let Ok(now) = Config::load(p) {
        saved.keep_only(&now);
        // Marks can be on others' classes too, but only the user's own are announced.
        let same = |id: &str| now.calendars.iter().find(|c| c.id == id).is_some_and(|c| c.mine && cfg.calendars.iter().any(|x| x.id == id && x.url == c.url));
        changed.retain(|c| same(&c.calendar));
    }
    if let Err(e) = saved.save(p) {
        // Keep the downloaded timetables for this run even if they cannot be saved.
        caches.iter_mut().for_each(|c| c.status.last_error = Some(e.clone()));
    } else {
        if forget.iter().any(|(_, titles)| !titles.is_empty()) {
            // Not worth an error: the next update tries again.
            let _ = change_hidden(p, |hidden| forget.iter().for_each(|(id, titles)| if let Some(list) = hidden.get_mut(*id) { list.retain(|t| !titles.contains(t)) }));
        }
        marks::follow(p, &all_changed);
        changes::record(p, changed, now);
    }
    caches
}

/// Downloads `url` and saves its timetable, so that a link is known to work
/// before it goes into the settings. A failed one changes nothing.
pub fn try_link(p: &Paths, url: &str, tz: Tz) -> Result<Cache, String> {
    let mut cache = Cache { url_fingerprint: fingerprint(url), ..Cache::default() };
    update(&mut cache, url, tz, true, &BTreeSet::new());
    if let Some(e) = cache.status.last_error {
        return Err(e);
    }
    let _guard = lock(p, "refresh.lock", true).ok_or("could not lock the timetable")?;
    let mut saved = Saved::load(p);
    saved.put(cache.clone());
    saved.save(p)?;
    Ok(cache)
}

/// One status for all calendars: the oldest update, and every error with the calendar's name.
pub fn overall(cfg: &Config, caches: &[Cache]) -> Status {
    let all = |text: fn(&Status) -> &Option<String>| {
        let list: Vec<String> = cfg
            .calendars
            .iter()
            .zip(caches)
            .filter_map(|(c, k)| text(&k.status).as_ref().map(|e| if caches.len() > 1 { format!("{}: {e}", c.name) } else { e.clone() }))
            .collect();
        (!list.is_empty()).then(|| list.join("; "))
    };
    Status {
        last_attempt: caches.iter().filter_map(|c| c.status.last_attempt).max(),
        last_success: caches.iter().map(|c| c.status.last_success).min().flatten(),
        last_error: all(|s| &s.last_error),
        warning: all(|s| &s.warning),
        skipped_events: caches.iter().map(|c| c.status.skipped_events).sum(),
        empty_since: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_errors_are_plain() {
        let told = |e: std::io::Error| network_error(&e, "example.org");
        for text in ["Name or service not known", "No address associated with hostname"] {
            assert_eq!(told(std::io::Error::other(format!("failed to lookup address information: {text}"))), "no internet connection, or the address is wrong");
        }
        assert_eq!(told(ErrorKind::ConnectionRefused.into()), "cannot connect to example.org");
        assert_eq!(told(ErrorKind::TimedOut.into()), "example.org did not answer in time");
        assert_eq!(redact(&told(ErrorKind::ConnectionReset.into()), "https://example.org/secret/abc.ics"), "the connection to example.org was cut off");
        assert_eq!(read_file("/missing/a.ics").unwrap_err(), "the calendar file was not found");
    }

    #[test]
    fn a_bad_calendar_never_replaces_the_timetable() {
        let dir = std::env::temp_dir().join(format!("todayclasses-test-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.join("cache") };
        fs::create_dir_all(&dir).unwrap();
        let feed = dir.join("feed.ics");
        let url = format!("file://{}", feed.display());
        let cfg = Config { calendars: vec![calendars::new(&[], &Look::default(), &url)], ..Config::default() };
        cfg.save(&p).unwrap();
        let edit = |change: &dyn Fn(&mut Status)| {
            let mut saved = Saved { calendars: load_all(&p, &cfg) };
            change(&mut saved.calendars[0].status);
            saved.save(&p).unwrap();
        };
        let day = (Utc::now() + Duration::days(2)).format("%Y%m%dT100000Z");
        let event = |n| format!("BEGIN:VEVENT\r\nUID:{n}\r\nSUMMARY:Course {n}\r\nDTSTART:{day}\r\nDURATION:PT1H\r\nEND:VEVENT\r\n");
        let good = format!("BEGIN:VCALENDAR\r\n{}{}END:VCALENDAR\r\n", event(1), event(2));
        let empty = "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n";
        // Downloads as if the last attempt was long ago; `force` is the refresh button.
        let get = |text: &str, force| {
            fs::write(&feed, text).unwrap();
            edit(&|st| {
                st.last_attempt = st.last_attempt.map(|t| t - 7200);
                st.last_success = st.last_success.map(|t| t - 7201);
            });
            let c = refresh(&p, &cfg, Tz::UTC, if force { Why::ByHand } else { Why::Time }).remove(0);
            (c.occurrences.len(), c.status.last_error.is_some())
        };
        assert_eq!(get(empty, false), (0, false)); // nothing saved that could be lost
        assert_eq!(get(&good, false), (2, false));
        assert_eq!(get(&good[..good.len() - 60], false), (2, true)); // cut off
        assert_eq!(get(&good[..good.len() - 60], true), (2, true));
        let st = load_all(&p, &cfg).remove(0);
        let a = st.status.last_attempt.unwrap();
        assert_eq!([Why::Time, Why::Opened].map(|why| (0..100).find(|s| is_due(&st, a + s, why))), [Some(60), Some(10)]);
        assert!(is_due(&st, a - 5, Why::Time)); // the clock was ahead
        assert_eq!(get(empty, false), (2, true));
        let st = load_all(&p, &cfg).remove(0);
        let a = st.status.last_attempt.unwrap();
        assert!(!is_due(&st, a + 120, Why::Time) && is_due(&st, a + REFRESH_EVERY, Why::Time));
        assert!(!is_due(&st, a + 120, Why::Opened) && is_due(&st, a, Why::ByHand)); // opening doesn't hurry a server without classes
        assert_eq!(get(&good, false), (2, false)); // back again: the day starts over
        let st = load_all(&p, &cfg).remove(0);
        let s = st.status.last_success.unwrap();
        assert!(!is_due(&st, s + REFRESH_OPENED - 1, Why::Opened) && is_due(&st, s + REFRESH_OPENED, Why::Opened));
        assert!(!is_due(&st, s + REFRESH_OPENED, Why::Time));
        assert!(load_all(&p, &cfg)[0].status.empty_since.is_none());
        get(empty, false);
        edit(&|st| st.empty_since = st.empty_since.map(|t| t - BELIEVE_EMPTY_AFTER));
        assert_eq!(get(empty, false), (0, false)); // empty for a day: true
        get(&good, false);
        assert_eq!(get(empty, true), (0, false)); // refreshed by hand
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hidden_courses_without_classes_are_forgotten() {
        let dir = std::env::temp_dir().join(format!("todayclasses-hidden-gone-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        fs::create_dir_all(&dir).unwrap();
        let feed = dir.join("feed.ics");
        let cfg = Config { calendars: vec![calendars::new(&[], &Look::default(), &format!("file://{}", feed.display()))], ..Config::default() };
        cfg.save(&p).unwrap();
        let id = cfg.calendars[0].id.clone();
        let day = |n| (Utc::now() + Duration::days(n)).format("%Y%m%dT100000Z").to_string();
        let event = |title: &str, day: String| format!("BEGIN:VEVENT\r\nUID:{title}\r\nSUMMARY:{title}\r\nDTSTART:{day}\r\nDURATION:PT1H\r\nEND:VEVENT\r\n");
        let feed_of = |events: &[String]| format!("BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n", events.concat());
        // Updates after `days` more days, and tells what is still hidden in the calendar.
        let get = |text: &str, days: i64| {
            fs::write(&feed, text).unwrap();
            let mut saved = Saved { calendars: load_all(&p, &cfg) };
            saved.calendars[0].hidden_gone.values_mut().for_each(|t| *t -= days * 86400);
            saved.save(&p).unwrap();
            refresh(&p, &cfg, Tz::UTC, Why::ByHand);
            load_hidden(&p)[&id].iter().cloned().collect::<Vec<_>>().join(" ")
        };
        let names = |list: &[&str]| list.iter().map(|t| t.to_string()).collect::<BTreeSet<_>>();
        save_hidden(&p, &[(id.clone(), names(&["Ahead", "Gone"])), ("added".into(), names(&["Gone"]))].into()).unwrap();
        let other = event("Other", day(2));
        let without = feed_of(&[event("Ahead", day(3)), other.clone()]);
        let with = feed_of(&[event("Ahead", day(3)), event("Gone", day(4)), other.clone()]);
        assert_eq!(get(&without, 0), "Ahead Gone");
        assert!(load_hidden(&p)["added"].is_empty());
        assert_eq!(get(&without, 6), "Ahead Gone");
        assert_eq!(get(&with, 0), "Ahead Gone"); // back again: the week starts over
        assert_eq!(get(&without, 6), "Ahead Gone");
        // However long the calendar can't be read, nothing is forgotten.
        assert_eq!(get("<html>", 30), "Ahead Gone");
        assert_eq!(get(&with, 0), "Ahead Gone");
        assert_eq!(get(&without, 0), "Ahead Gone");
        assert_eq!(get(&without, 7), "Ahead");
        assert!(load_all(&p, &cfg)[0].hidden_gone.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn calendars_dont_disturb_each_other() {
        let dir = std::env::temp_dir().join(format!("todayclasses-several-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        fs::create_dir_all(&dir).unwrap();
        let day = (Utc::now() + Duration::days(2)).format("%Y%m%dT100000Z");
        let feed = |n: &str| {
            let f = dir.join(format!("{n}.ics"));
            fs::write(&f, format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:{n}\r\nSUMMARY:{n}\r\nDTSTART:{day}\r\nDURATION:PT1H\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")).unwrap();
            format!("file://{}", f.display())
        };
        let (a, b) = (feed("a"), feed("b"));
        // The settings, timetable and hidden courses of version 2.
        fs::write(dir.join("config.toml"), format!("url = \"{a}\"\ntimezone = \"UTC\"\n")).unwrap();
        fs::write(dir.join("hidden.json"), r#"["X"]"#).unwrap();
        let old = Cache { url_fingerprint: fingerprint(&a), status: Status { last_success: Some(5), ..Status::default() }, ..Cache::default() };
        fs::write(dir.join("calendar.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        let mut cfg = Config::load(&p).unwrap();
        assert_eq!((cfg.calendars.len(), cfg.calendars[0].url.as_str(), cfg.calendars[0].mine, cfg.timezone.as_deref()), (1, a.as_str(), true, Some("UTC")));
        assert_eq!(load_all(&p, &cfg)[0].status.last_success, Some(5));
        assert_eq!(load_hidden(&p), [("1", "X"), ("added", "X")].map(|(k, t)| (k.to_string(), [t.to_string()].into())).into());

        // A link that doesn't work changes nothing.
        assert!(try_link(&p, "file:///nowhere.ics", Tz::UTC).is_err());
        assert_eq!(load_all(&p, &cfg)[0].status.last_success, Some(5));
        assert_eq!(try_link(&p, &b, Tz::UTC).unwrap().occurrences[0].title, "b");
        cfg.calendars.push(calendars::new(&cfg.calendars, &cfg.added, &b));
        cfg.save(&p).unwrap();
        let cfg = Config::load(&p).unwrap();
        let titles = |list: &[Cache]| list.iter().map(|c| c.occurrences.iter().map(|o| o.title.as_str()).collect::<String>()).collect::<Vec<_>>();
        let all = refresh(&p, &cfg, Tz::UTC, Why::ByHand);
        assert_eq!((titles(&all), overall(&cfg, &all).last_error), (vec!["a".to_string(), "b".into()], None));

        // One fails: the other is updated, and the error says which.
        fs::remove_file(dir.join("b.ics")).unwrap();
        let all = refresh(&p, &cfg, Tz::UTC, Why::ByHand);
        assert_eq!(titles(&all), ["a", "b"]);
        assert!(all[0].status.last_error.is_none());
        assert!(overall(&cfg, &all).last_error.unwrap().starts_with("local file 2: the calendar file was not found"));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A made-up calendar, with one hour per event: (UID, title, days from now or a broken time).
    fn feed(dir: &Path, name: &str, events: &[(&str, &str, &str)]) -> String {
        let f = dir.join(format!("{name}.ics"));
        let event = |(uid, title, when): &(&str, &str, &str)| {
            let when = when.parse().map_or(when.to_string(), |d| (Utc::now() + Duration::days(d)).format("%Y%m%dT100000Z").to_string());
            format!("BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{title}\r\nDTSTART:{when}\r\nDURATION:PT1H\r\nEND:VEVENT\r\n")
        };
        fs::write(&f, format!("BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n", events.iter().map(event).collect::<String>())).unwrap();
        format!("file://{}", f.display())
    }
    fn folder(name: &str) -> (PathBuf, Paths) {
        let dir = std::env::temp_dir().join(format!("todayclasses-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        (dir.clone(), Paths { config: dir.clone(), data: dir.clone(), cache: dir })
    }
    fn shown(c: &Cache) -> String {
        c.occurrences.iter().map(|o| o.title.as_str()).collect()
    }

    #[test]
    fn an_unreadable_entry_is_not_a_removed_class() {
        let (dir, p) = folder("partial");
        let all = [("1", "A", "2"), ("2", "B", "3"), ("3", "C", "4")];
        let cfg = Config { calendars: vec![calendars::new(&[], &Look::default(), &feed(&dir, "f", &all))], ..Config::default() };
        cfg.save(&p).unwrap();
        // What is shown, whether there is a warning, and the notices since the last time.
        let get = |events: &[(&str, &str, &str)]| {
            feed(&dir, "f", events);
            let c = refresh(&p, &cfg, Tz::UTC, Why::ByHand).remove(0);
            let news = changes::recent(&p, 0).into_iter().map(|c| c.summary).collect::<Vec<_>>().join("; ");
            changes::keep_only(&p, |_| false);
            assert!(c.status.last_error.is_none());
            (shown(&c), c.status.warning.is_some(), news)
        };
        let out = |s: &str, w, n: &str| (s.to_string(), w, n.to_string());
        assert_eq!(get(&all), out("ABC", false, ""));
        // B is broken: kept, while a new class is still accepted and a real removal is told.
        assert_eq!(get(&[all[0], ("2", "B", "broken"), all[2], ("4", "D", "5")]), out("ABCD", true, "New course: D"));
        assert_eq!(get(&[all[0], ("2", "B", "broken"), ("4", "D", "5")]), out("ABD", true, "Course removed: C"));
        // Again the same, all broken, readable again, and then removed.
        assert_eq!(get(&[all[0], ("2", "B", "broken"), ("4", "D", "5")]), out("ABD", true, ""));
        assert_eq!(get(&[("1", "A", "x"), ("2", "B", "x"), ("4", "D", "x")]), out("ABD", true, ""));
        assert_eq!(get(&[all[0], all[1], ("4", "D", "5")]), out("ABD", false, ""));
        assert_eq!(get(&[all[0], all[1]]), out("AB", false, "Course removed: D"));
        // Without anything to know it by, nothing is taken for removed.
        assert_eq!(get(&[all[0], ("", "", "x")]), out("AB", true, ""));
        // An end that can't be read stays as it was.
        let f = dir.join("f.ics");
        fs::write(&f, fs::read_to_string(&f).unwrap().replace("PT1H", "soon")).unwrap();
        let c = refresh(&p, &cfg, Tz::UTC, Why::ByHand).remove(0);
        let (start, end) = c.occurrences[0].bounds(Tz::UTC);
        assert_eq!((end - start, changes::recent(&p, 0).len()), (3600, 0));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_is_left_of_a_removed_calendar() {
        let (dir, p) = folder("forget");
        let (a, b) = (feed(&dir, "a", &[("1", "Old", "2"), ("2", "Both", "3")]), feed(&dir, "b", &[("1", "Other", "2")]));
        for url in [&a, &b] {
            Config::change(&p, |cfg| {
                cfg.calendars.push(calendars::new(&cfg.calendars, &cfg.added, url));
                Ok(())
            }).unwrap();
        }
        let before = Config::load(&p).unwrap();
        refresh(&p, &before, Tz::UTC, Why::ByHand);
        feed(&dir, "a", &[("1", "Old", "4"), ("2", "Both", "5")]);
        feed(&dir, "b", &[("1", "Other", "6")]);
        refresh(&p, &before, Tz::UTC, Why::ByHand);
        let changed = || changes::recent(&p, 0).into_iter().map(|c| c.calendar + &c.course).collect::<Vec<_>>().join(" ");
        assert_eq!(changed(), "1Both 1Old 2Other");
        let file = || fs::read_to_string(dir.join("calendar.json")).unwrap();

        // Another link: only courses that it also has keep their changes. A link that fails changes nothing.
        assert!(try_link(&p, "file:///nowhere.ics", Tz::UTC).is_err() && file().contains("Old"));
        let c = feed(&dir, "c", &[("9", "New", "2"), ("2", "Both", "3")]);
        try_link(&p, &c, Tz::UTC).unwrap();
        Config::change(&p, |cfg| { cfg.calendars[0].url = c.clone(); Ok(()) }).unwrap();
        forget(&p, "1").unwrap();
        assert_eq!((file().contains("Old"), file().contains("New"), file().contains("Other"), changed().as_str()), (false, true, true, "1Both 2Other"));

        // A download that began with the old settings saves nothing of the old link.
        feed(&dir, "a", &[("1", "Old", "7")]);
        refresh(&p, &before, Tz::UTC, Why::ByHand);
        assert_eq!((file().contains("Old"), file().contains("New"), changed().contains("Old")), (false, true, false));

        // Removed, and the last one too.
        Config::change(&p, |cfg| Ok(cfg.calendars.remove(0))).unwrap();
        forget(&p, "1").unwrap();
        assert_eq!((file().contains("New"), file().contains("Other"), changed().as_str()), (false, true, "2Other"));
        Config::change(&p, |cfg| Ok(cfg.calendars.remove(0))).unwrap();
        forget(&p, "2").unwrap();
        assert_eq!((file().as_str(), changed().as_str()), (r#"{"calendars":[]}"#, ""));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn links_are_only_sent_encrypted() {
        for (typed, used) in [
            (" webcal://a.fi/x?k=1 ", "https://a.fi/x?k=1"),
            ("WebCals://a.fi/x", "https://a.fi/x"),
            ("http://a.fi/x", "https://a.fi/x"),
            ("HTTPS://a.fi/x", "https://a.fi/x"),
            ("file:///a.ics", "file:///a.ics"),
            ("wäbcal://a", "wäbcal://a"),
        ] {
            assert_eq!(normalize_url(typed), used);
        }
        assert!(download("ftp://a.fi/x").unwrap_err().contains("https://"));
        // The program that downloads refuses it as well, so a redirect can't lead there.
        assert!(matches!(http_agent().get("http://127.0.0.1:9/").call(), Err(ureq::Error::RequireHttpsOnly(_))));
        // A link saved as http:// is tried encrypted; this server only speaks http.
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!("http://{}/ical?token=SeCret123", server.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let mut first = [0u8; 1];
            server.accept().unwrap().0.read_exact(&mut first).unwrap();
            first[0]
        });
        let e = download(&link).unwrap_err();
        assert!(e.ends_with("only https:// is used, to keep it private)") && !e.contains("SeCret"), "{e}");
        assert_eq!(got.join().unwrap(), 0x16); // the start of an encrypted connection, not "GET"
    }

    #[test]
    fn errors_dont_show_the_link() {
        let url = "https://lukkarit.example.fi/ical/abcdefgh?key=SeCret123";
        for (text, want) in [
            ("tls: certificate for lukkarit.example.fi is not valid", "tls: certificate for lukkarit.example.fi is not valid"),
            ("cannot open https://lukkarit.example.fi/ical/abcdefgh?key=SeCret123: refused", "cannot open <link> refused"),
            ("moved to https://other.example.fi/x?t=OtherSecret9 (302)", "moved to <link> (302)"),
            ("bad query key=SeCret123 here", "bad query <link> here"),
            ("bad path 'abcdefgh'", "bad path <link>"),
            ("token SeCret123", "token <link>"),
        ] {
            assert_eq!(redact(text, url), want);
        }
    }

    #[test]
    fn only_ordinary_files_of_a_sensible_size_are_read() {
        let (dir, _) = folder("files");
        let get = |f: &Path| download(&format!("file://{}", f.display()));
        assert!(get(&dir).unwrap_err().contains("not an ordinary file"));
        assert!(get(Path::new("/dev/zero")).unwrap_err().contains("not an ordinary file"));
        let f = dir.join("big.ics");
        File::create(&f).unwrap().set_len(MAX_CALENDAR + 1).unwrap();
        assert!(get(&f).unwrap_err().contains("larger than 32 MB"));
        File::create(&f).unwrap().set_len(MAX_CALENDAR).unwrap();
        assert_eq!(get(&f).unwrap().len() as u64, MAX_CALENDAR);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_are_only_for_the_user() {
        let (dir, _) = folder("modes");
        let own = dir.join("todayclasses");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let set = |p: &Path, m| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
        set(&dir, 0o755);
        let p = Paths { config: own.clone(), data: own.clone(), cache: own.clone() };
        save_hidden(&p, &Hidden::new()).unwrap();
        drop(lock(&p, "refresh.lock", true));
        assert_eq!((mode(&own), mode(&own.join("hidden.json")), mode(&own.join("refresh.lock")), mode(&dir)), (0o700, 0o600, 0o600, 0o755));
        // As version 3.0 left them.
        set(&own, 0o755);
        set(&own.join("hidden.json"), 0o644);
        fs::write(own.join("mine.txt"), "").unwrap();
        set(&own.join("mine.txt"), 0o644);
        p.protect();
        assert_eq!((mode(&own), mode(&own.join("hidden.json")), mode(&own.join("mine.txt"))), (0o700, 0o600, 0o644));
        // A folder that the user chose stays as it is, and a failed save leaves nothing behind.
        let theirs = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        theirs.protect();
        save_hidden(&theirs, &Hidden::new()).unwrap();
        assert_eq!((mode(&dir), mode(&dir.join("hidden.json"))), (0o755, 0o600));
        fs::create_dir(own.join("busy")).unwrap();
        fs::write(own.join("busy/x"), "").unwrap();
        assert!(write_atomic(&own.join("busy"), b"x").is_err());
        assert!(fs::read_dir(&own).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        fs::remove_dir_all(&dir).unwrap();
    }
}
