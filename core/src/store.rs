//! Files, settings, the timetable cache and downloading.
//!
//! ~/.config/todayclasses/config.toml   calendar links (mode 0600), optional time zone
//! ~/.local/share/todayclasses/hidden.json   hidden course titles of each calendar
//! ~/.cache/todayclasses/calendar.json   expanded sessions + refresh status of each calendar
//! ~/.cache/todayclasses/changes.json    what changed in the last week

use crate::calendars::{self, Calendar, Look};
use crate::changes::{self, Change};
use crate::ics::{self, Occurrence};
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const REFRESH_EVERY: i64 = 15 * 60;
pub const RETRY_AFTER: i64 = 60;
/// A calendar that suddenly has no classes is believed after this long.
const BELIEVE_EMPTY_AFTER: i64 = 24 * 3600;
const LOOKAHEAD_DAYS: i64 = 200;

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
        if let Some(home) = std::env::var_os("TODAYCLASSES_HOME") {
            let h = PathBuf::from(home);
            return Paths { config: h.clone(), data: h.clone(), cache: h };
        }
        Paths {
            config: xdg("XDG_CONFIG_HOME", ".config").join("todayclasses"),
            data: xdg("XDG_DATA_HOME", ".local/share").join("todayclasses"),
            cache: xdg("XDG_CACHE_HOME", ".cache").join("todayclasses"),
        }
    }
}

/// Writes through a temporary file and rename, so readers never see half a file.
pub fn write_atomic(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    if private {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let tmp = dir.join(format!(".{}.{}.tmp", path.file_name().unwrap().to_string_lossy(), std::process::id()));
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(if private { 0o600 } else { 0o644 })
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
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
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("cannot read config.toml: {e}")),
        }
    }
    pub fn save(&self, p: &Paths) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        write_atomic(&p.config.join("config.toml"), text.as_bytes(), true).map_err(|e| format!("cannot save settings: {e}"))
    }
}

pub fn system_tz() -> Tz {
    if let Ok(name) = iana_time_zone::get_timezone() {
        if let Some(tz) = ics::resolve_tz(&name) {
            return tz;
        }
    }
    if let Ok(link) = fs::read_link("/etc/localtime") {
        let s = link.to_string_lossy();
        if let Some(i) = s.find("zoneinfo/") {
            if let Some(tz) = ics::resolve_tz(&s[i + 9..]) {
                return tz;
            }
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
        write_atomic(&p.cache.join("calendar.json"), &bytes, true).map_err(|e| format!("could not save the timetable cache: {e}"))
    }
    /// The timetable of `url`, empty if there is none.
    fn of(&self, url: &str) -> Cache {
        let fp = fingerprint(url);
        self.calendars.iter().find(|c| c.url_fingerprint == fp).cloned().unwrap_or(Cache { url_fingerprint: fp, ..Cache::default() })
    }
}

/// Deletes the saved timetable of a removed link.
pub fn forget(p: &Paths, url: &str) {
    if let Some(_guard) = lock(p, "refresh.lock", true) {
        let mut saved = Saved::load(p);
        saved.calendars.retain(|c| c.url_fingerprint != fingerprint(url));
        let _ = saved.save(p);
    }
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
    write_atomic(&p.data.join("hidden.json"), &bytes, false).map_err(|e| format!("could not save hidden courses: {e}"))
}

/// Holds an exclusive lock on a file in the cache folder until dropped.
pub struct Lock(#[allow(dead_code)] File);

pub fn lock(p: &Paths, name: &str, wait: bool) -> Option<Lock> {
    fs::create_dir_all(&p.cache).ok()?;
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(p.cache.join(name)).ok()?;
    let ok = if wait { f.lock().is_ok() } else { f.try_lock().is_ok() };
    ok.then_some(Lock(f))
}

pub fn normalize_url(url: &str) -> String {
    let u = url.trim();
    for scheme in ["webcal://", "webcals://"] {
        if u.len() > scheme.len() && u[..scheme.len()].eq_ignore_ascii_case(scheme) {
            return format!("https://{}", &u[scheme.len()..]);
        }
    }
    u.to_string()
}

/// Host part only, for showing which link is saved without revealing its token.
pub fn url_host(url: &str) -> String {
    if url.starts_with("file://") {
        return "local file".into();
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_string()
}

pub fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(25)))
        .user_agent(concat!("TurkuClasses/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file://") {
        return fs::read(path).map_err(|e| format!("cannot read calendar file: {e}"));
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("the subscription link must start with https://, http:// or webcal://".into());
    }
    let agent = http_agent();
    let host = url_host(url);
    let redact = |s: String| s.replace(url, "<link>");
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
            ureq::Error::HostNotFound => format!("cannot find {host}: offline?"),
            ureq::Error::ConnectionFailed => format!("cannot connect to {host}: offline?"),
            ureq::Error::BadUri(_) => "the subscription link is not a valid address".into(),
            ureq::Error::Io(io) => format!("network error: {}", redact(io.to_string())),
            other => {
                let s = redact(other.to_string());
                if s.to_ascii_lowercase().contains("certificate") {
                    format!("certificate check failed for {host}: {s}")
                } else {
                    format!("download failed: {s}")
                }
            }
        })?;
    resp.body_mut()
        .with_config()
        .limit(32 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("download interrupted: {}", redact(e.to_string())))
}

pub fn is_due(cache: &Cache, now: i64) -> bool {
    let st = &cache.status;
    let failed_last = match (st.last_attempt, st.last_success) {
        (Some(a), Some(s)) => a > s,
        (Some(_), None) => true,
        _ => false,
    };
    match (failed_last, st.last_attempt, st.last_success) {
        // A server that answers without classes isn't asked more often than usual.
        (true, Some(a), _) => now - a >= if st.empty_since.is_some() { REFRESH_EVERY } else { RETRY_AFTER },
        (false, _, Some(s)) => now - s >= REFRESH_EVERY || s > now,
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
    let result = result.and_then(|exp| {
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
            cache.status.skipped_events = exp.skipped;
            cache.status.last_success = Some(now.timestamp());
            cache.status.last_error = None;
        }
        Err(e) => cache.status.last_error = Some(e),
    }
    changed
}

/// Downloads the calendars that are due (or all, with `force`). One that fails
/// doesn't hold up the others. Returns them in the order of the settings.
pub fn refresh(p: &Paths, cfg: &Config, tz: Tz, force: bool) -> Vec<Cache> {
    let now = Utc::now().timestamp();
    let due = |list: &[Cache]| list.iter().any(|c| force || is_due(c, now));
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
    let changed: Vec<Change> = std::thread::scope(|s| {
        let running: Vec<_> = cfg
            .calendars
            .iter()
            .zip(&mut caches)
            .filter(|(_, cache)| force || is_due(cache, now))
            .map(|(c, cache)| {
                let hidden = hidden.get(&c.id).unwrap_or(&none);
                s.spawn(move || {
                    let changed = update(cache, &c.url, tz, force, hidden);
                    if c.mine { changed } else { Vec::new() }
                })
            })
            .collect();
        running.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    // Timetables of links that are no longer in the settings are left out here.
    if let Err(e) = (Saved { calendars: caches.clone() }).save(p) {
        // Keep the downloaded timetables for this run even if they cannot be saved.
        caches.iter_mut().for_each(|c| c.status.last_error = Some(e.clone()));
    } else {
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
    saved.calendars.retain(|c| c.url_fingerprint != cache.url_fingerprint);
    saved.calendars.push(cache.clone());
    saved.save(p)?;
    Ok(cache)
}

/// One status for all calendars: the oldest update, and every error with the calendar's name.
pub fn overall(cfg: &Config, caches: &[Cache]) -> Status {
    let errors: Vec<String> = cfg
        .calendars
        .iter()
        .zip(caches)
        .filter_map(|(c, k)| k.status.last_error.as_ref().map(|e| if caches.len() > 1 { format!("{}: {e}", c.name) } else { e.clone() }))
        .collect();
    Status {
        last_attempt: caches.iter().filter_map(|c| c.status.last_attempt).max(),
        last_success: caches.iter().map(|c| c.status.last_success).min().flatten(),
        last_error: (!errors.is_empty()).then(|| errors.join("; ")),
        skipped_events: caches.iter().map(|c| c.status.skipped_events).sum(),
        empty_since: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_calendar_never_replaces_the_timetable() {
        let dir = std::env::temp_dir().join(format!("todayclasses-test-{}", std::process::id()));
        let p = Paths { cache: dir.join("cache"), ..Paths::new() };
        fs::create_dir_all(&dir).unwrap();
        let feed = dir.join("feed.ics");
        let url = format!("file://{}", feed.display());
        let cfg = Config { calendars: vec![calendars::new(&[], &Look::default(), &url)], ..Config::default() };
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
            let c = refresh(&p, &cfg, Tz::UTC, force).remove(0);
            (c.occurrences.len(), c.status.last_error.is_some())
        };
        assert_eq!(get(empty, false), (0, false)); // nothing saved that could be lost
        assert_eq!(get(&good, false), (2, false));
        assert_eq!(get(&good[..good.len() - 60], false), (2, true)); // cut off
        assert_eq!(get(&good[..good.len() - 60], true), (2, true));
        assert_eq!(get(empty, false), (2, true));
        let st = load_all(&p, &cfg).remove(0);
        let a = st.status.last_attempt.unwrap();
        assert!(!is_due(&st, a + 120) && is_due(&st, a + REFRESH_EVERY));
        assert_eq!(get(&good, false), (2, false)); // back again: the day starts over
        assert!(load_all(&p, &cfg)[0].status.empty_since.is_none());
        get(empty, false);
        edit(&|st| st.empty_since = st.empty_since.map(|t| t - BELIEVE_EMPTY_AFTER));
        assert_eq!(get(empty, false), (0, false)); // empty for a day: true
        get(&good, false);
        assert_eq!(get(empty, true), (0, false)); // refreshed by hand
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
        let all = refresh(&p, &cfg, Tz::UTC, true);
        assert_eq!((titles(&all), overall(&cfg, &all).last_error), (vec!["a".to_string(), "b".into()], None));

        // One fails: the other is updated, and the error says which.
        fs::remove_file(dir.join("b.ics")).unwrap();
        let all = refresh(&p, &cfg, Tz::UTC, true);
        assert_eq!(titles(&all), ["a", "b"]);
        assert!(all[0].status.last_error.is_none());
        assert!(overall(&cfg, &all).last_error.unwrap().starts_with("local file 2: cannot read"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
