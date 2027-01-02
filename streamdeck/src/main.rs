//! Next Class — an OpenDeck key/dial showing your current or next class,
//! with a live countdown, from the Vartti timetable (`todayclasses`).
//!
//! Key: press for the whole day of that class, hold for the next day that has
//! classes; both can be changed. Dial: turn through upcoming classes, press/tap
//! for the next one again, hold/long-touch to refresh too.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use deck_sdk::{Deck, EventExt, svg_data_uri, xml_escape};
use jiff::tz::TimeZone;
use serde_json::{Value, json};

const ACTION: &str = "dev.deckplugins.nextclass.next";
/// After a failed read, try again this often.
const FETCH_EVERY: Duration = Duration::from_secs(60);
/// Reread anyway this often, in case a change was missed.
const SAFETY_REFETCH: Duration = Duration::from_secs(30 * 60);
const RENDER_EVERY: Duration = Duration::from_secs(10);
const PULSE_EVERY: Duration = Duration::from_secs(1);
const IDLE_RETURN: Duration = Duration::from_secs(20);
/// The network is back about 4 s after a wake-up. A download before that fails,
/// and Vartti then doesn't try again for a minute.
const WAKE_WAIT: Duration = Duration::from_secs(8);
/// For this long after a wake-up a failed download is not shown, because the
/// next try usually works. The Vartti widget may also try too early.
const WAKE_GRACE: Duration = Duration::from_secs(120);
const LONG_PRESS: Duration = Duration::from_millis(600);
const MAX_ITEMS: usize = 12;

#[derive(Debug, Clone, Default)]
struct Class {
    title: String,
    location: String,
    /// The location in short, as todayclasses gives it: "AGO sh250".
    room: String,
    start: String,
    end: String,
    start_ts: i64,
    end_ts: i64,
    date: String,
    /// "Today", "Tomorrow" or an English weekday, as todayclasses labels the day.
    day_label: String,
    /// A week or more ahead, so that the weekday alone would sound like the coming one.
    far: bool,
}

#[derive(Debug, Clone, Default)]
struct Agenda {
    has_source: bool,
    classes: Vec<Class>,
    last_error: Option<String>,
}

enum Msg {
    Deck(Value),
    /// What a read gave, and whether someone had asked for a refresh.
    Agenda(Result<Agenda, String>, bool),
}

enum Job {
    /// Read the saved timetable, without the network.
    Saved,
    /// Read it, and download first when it is due or `refresh` asks for it.
    Fetch { refresh: bool },
}

struct Instance {
    context: Value,
    controller: String,
    settings: Value,
    /// Which of the upcoming classes is shown, 0 being the next one.
    index: usize,
    /// A key shows the other view than its first one: the day instead of the class, or the class instead of the day.
    other: bool,
    /// The day that holding the key went on to.
    day: Option<String>,
    last_input: Instant,
    /// When the key or dial was pressed; a turn while pressed clears it.
    press_at: Option<Instant>,
    /// This press has already counted as a hold, so letting go does nothing.
    held: bool,
    last_render: String,
}

impl Instance {
    fn fi(&self) -> bool {
        self.settings["lang"].as_str() == Some("fi")
    }

    fn is_dial(&self) -> bool {
        self.controller == "Encoder"
    }

    /// Whether the key shows a whole day, unless holding it has already chosen one.
    fn shows_day(&self) -> bool {
        !self.is_dial() && (self.settings["first"] == "day") != self.other
    }

    fn at_first(&self) -> bool {
        self.index == 0 && !self.other && self.day.is_none()
    }

    /// Back to the first view.
    fn home(&mut self) {
        (self.index, self.other, self.day) = (0, false, None);
    }
}

struct App {
    deck: Deck,
    jobs: Sender<Job>,
    instances: HashMap<String, Instance>,
    agenda: Option<Agenda>,
    error: Option<String>,
    /// How many reads have been asked for and not answered yet.
    reads: usize,
    last_fetch: Option<Instant>,
    /// What the last read was based on; see [`source_signature`].
    last_source: Option<Vec<u128>>,
    /// When the computer last woke up, until someone asks for a refresh.
    woke_at: Option<Instant>,
    /// Keys and dials that asked for a refresh and wait for its result.
    waiting: Vec<Value>,
    /// Settings pages that asked for one, and get the new status.
    menus: Vec<Value>,
}

fn key(ctx: &Value) -> String {
    match ctx {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Unix time; `NEXTCLASS_NOW` (unix seconds) pins it for tests.
fn now_ts() -> i64 {
    if let Some(t) = std::env::var("NEXTCLASS_NOW").ok().and_then(|s| s.parse().ok()) {
        return t;
    }
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Unix seconds → "YYYY-MM-DDTHH:MM:SSZ" (for todayclasses --now in tests).
fn rfc3339_utc(ts: i64) -> String {
    let (days, sod) = (ts.div_euclid(86400), ts.rem_euclid(86400));
    // Howard Hinnant's civil-from-days.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", sod / 3600, sod % 3600 / 60, sod % 60)
}

// ---------- talking to todayclasses ----------

fn is_program(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The program that linux/install.sh installs, as in the Plasma widget, or else another one on PATH.
fn find_in(home: &Path, path: Option<OsString>) -> Option<PathBuf> {
    let own = [home.join(".local/bin"), home.join(".cargo/bin")];
    let others = path.map(|p| std::env::split_paths(&p).filter(|d| d.is_absolute()).collect::<Vec<_>>()).unwrap_or_default();
    own.into_iter().chain(others).map(|d| d.join("todayclasses")).find(|p| is_program(p))
}

fn find_binary() -> Option<PathBuf> {
    find_in(&PathBuf::from(std::env::var_os("HOME").unwrap_or_default()), std::env::var_os("PATH"))
}

/// The files that `todayclasses agenda` reads, found the same way as it does.
fn source_files(var: impl Fn(&str) -> Option<OsString>) -> [PathBuf; 5] {
    let set = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = |name: &str, fallback: &str| match set("TODAYCLASSES_HOME") {
        Some(all) => all,
        None => set(name).unwrap_or_else(|| set("HOME").unwrap_or_default().join(fallback)).join("todayclasses"),
    };
    [
        dir("XDG_CACHE_HOME", ".cache").join("calendar.json"),
        dir("XDG_DATA_HOME", ".local/share").join("hidden.json"),
        dir("XDG_DATA_HOME", ".local/share").join("hidden-classes.json"),
        dir("XDG_DATA_HOME", ".local/share").join("added.json"),
        dir("XDG_CONFIG_HOME", ".config").join("config.toml"),
    ]
}

/// Modification times of everything `todayclasses agenda` reads, plus today's
/// date. When this is unchanged, its output is too (apart from the clock,
/// which this plugin applies itself).
fn source_signature() -> Vec<u128> {
    let files = source_files(|name| std::env::var_os(name)).into_iter().chain([find_binary().unwrap_or_default()]);
    let mut sig: Vec<u128> = files
        .map(|f| {
            std::fs::metadata(f)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos())
        })
        .collect();
    sig.push(day_number(jiff::Timestamp::now().as_second(), TimeZone::system()).unwrap_or(0) as u128);
    sig
}

/// Longest time for Vartti to answer: it may download several calendars and course pages.
const ONLINE: Duration = Duration::from_secs(120);
const OFFLINE: Duration = Duration::from_secs(10);

/// Runs a program, but stops it when it isn't ready in `time`: a read that never ends would
/// otherwise keep the key from ever being updated again.
fn output_within(cmd: &mut Command, time: Duration) -> Result<Output, String> {
    fn read(mut from: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = from.read_to_end(&mut bytes);
            bytes
        })
    }
    let failed = |e| format!("could not run todayclasses: {e}");
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { return Err("could not run todayclasses".into()) };
    let (out, err) = (read(out), read(err));
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            return Ok(Output { status, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() });
        }
        if began.elapsed() >= time {
            let _ = child.kill();
            let _ = child.wait();
            return Err("todayclasses took too long and was stopped".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn todayclasses(args: &[&str]) -> Result<Output, String> {
    let bin = find_binary().ok_or("todayclasses is not installed")?;
    let mut cmd = Command::new(bin);
    cmd.args(args);
    if std::env::var("NEXTCLASS_NOW").is_ok() && args.first() == Some(&"agenda") {
        cmd.args(["--now", &rfc3339_utc(now_ts())]);
    }
    output_within(&mut cmd, if args.contains(&"--offline") { OFFLINE } else { ONLINE })
}

fn fetch(refresh: bool) -> Result<Agenda, String> {
    if refresh {
        let _ = todayclasses(&["refresh"]);
    }
    read_agenda(&[])
}

fn read_agenda(more: &[&str]) -> Result<Agenda, String> {
    parse_output(&todayclasses(&[&["agenda", "--json", "--days", "5"], more].concat())?)
}

fn parse_output(out: &Output) -> Result<Agenda, String> {
    let v: Option<Value> = serde_json::from_slice(&out.stdout).ok();
    // With --json also an error is JSON.
    if let Some(e) = v.as_ref().and_then(|v| v["error"].as_str()) {
        return Err(e.to_string());
    }
    match v {
        Some(v) if out.status.success() => Ok(parse_agenda(&v)),
        _ => {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if said.is_empty() { "todayclasses gave no proper answer".into() } else { said })
        }
    }
}

fn parse_agenda(v: &Value) -> Agenda {
    let mut classes = Vec::new();
    // Not "days": that has other people's calendars too.
    for day in v["mine_days"].as_array().into_iter().flatten() {
        for it in day["items"].as_array().into_iter().flatten() {
            if it["cancelled"].as_bool().unwrap_or(false) || it["all_day"].as_bool().unwrap_or(false) {
                continue;
            }
            let s = |k: &str| it[k].as_str().unwrap_or("").to_string();
            classes.push(Class {
                title: s("title"),
                location: s("location"),
                room: s("room"),
                start: s("start"),
                end: s("end"),
                start_ts: it["start_ts"].as_i64().unwrap_or(0),
                end_ts: it["end_ts"].as_i64().unwrap_or(0),
                date: day["date"].as_str().unwrap_or("").to_string(),
                day_label: day["label"].as_str().unwrap_or("").to_string(),
                far: day["far"].as_bool().unwrap_or(false),
            });
        }
    }
    classes.sort_by_key(|c| c.start_ts);
    let has_source = v["has_url"].as_bool().unwrap_or(false) || v["added"].as_array().is_some_and(|a| !a.is_empty());
    let last_error = v["calendars"].as_array().into_iter().flatten().filter(|c| c["mine"] == true).find_map(|c| c["last_error"].as_str());
    Agenda { has_source, classes, last_error: last_error.map(String::from) }
}

// ---------- wording ----------

fn tr(fi: bool, en: &'static str, fin: &'static str) -> &'static str {
    if fi { fin } else { en }
}

fn weekday_short(english: &str, fi: bool) -> &'static str {
    let i = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"].iter().position(|d| *d == english);
    match i {
        Some(i) if fi => ["Ma", "Ti", "Ke", "To", "Pe", "La", "Su"][i],
        Some(i) => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i],
        None => "",
    }
}

fn short_date(date: &str) -> String {
    let p: Vec<&str> = date.split('-').collect();
    if p.len() == 3 { format!("{}.{}.", p[2].trim_start_matches('0'), p[1].trim_start_matches('0')) } else { String::new() }
}

/// Whether a word is a course or group code, such as "MATH1234-3001", "TKO_2100" or Turku AMK's "TE00AB12-3001".
fn is_code(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    let letters = w.chars().take_while(char::is_ascii_uppercase).count();
    let rest = w[letters..].trim_start_matches(['_', '-']);
    let shape: String = w.chars().take(9).map(|c| if c.is_ascii_uppercase() { 'A' } else if c.is_ascii_digit() { '0' } else { c }).collect();
    if shape == "AA00AA00" || shape == "AA00AA00-" {
        return true;
    }
    letters >= 2 && rest.chars().take_while(char::is_ascii_digit).count() >= 3 && !rest.contains(char::is_lowercase)
}

/// A course name as the setting `name` wants it: "full", "nocode" (without
/// course codes) or else short (also without what follows a comma, a colon, a
/// bracket or a dash). A name that would disappear stays as it is.
fn trim_name(title: &str, mode: &str) -> String {
    if mode == "full" {
        return title.to_string();
    }
    let no_code = title.split_whitespace().filter(|w| !is_code(w)).collect::<Vec<_>>().join(" ");
    let no_code = no_code.trim_matches([' ', ',', ';', ':', '-', '–', '/']);
    let no_code = if no_code.is_empty() { title } else { no_code };
    if mode == "nocode" {
        return no_code.to_string();
    }
    let end = [", ", "; ", ": ", " (", " - ", " – "].iter().filter_map(|p| no_code.find(p)).filter(|&i| i > 0).min();
    no_code[..end.unwrap_or(no_code.len())].to_string()
}

/// The name to show for `c`. Two different courses never get the same name:
/// then more of it is shown ("Statistics, lecture" and "Statistics, exercises").
fn shown_name(c: &Class, all: &[Class], s: &Value) -> String {
    let first = s["name"].as_str().unwrap_or("short");
    for mode in [first, "nocode"] {
        let name = trim_name(&c.title, mode);
        if !all.iter().any(|o| o.title != c.title && trim_name(&o.title, mode) == name) {
            return name;
        }
    }
    c.title.clone()
}

fn duration_text(mins: i64) -> String {
    if mins < 60 {
        format!("{mins} min")
    } else if mins % 60 == 0 || mins >= 180 {
        format!("{} h", (mins + 30) / 60)
    } else {
        format!("{} h {} min", mins / 60, mins % 60)
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Ongoing,
    Soon,
    Later,
}

/// How many seconds before a class it starts "soon".
fn lead(s: &Value) -> i64 {
    seconds(s, "lead", 15) as i64 * 60
}

/// What changes when a class is near.
#[derive(Clone, Copy)]
struct Near {
    /// Seconds before a class that it starts "soon".
    lead: i64,
    /// Minutes before a class that the top line counts down to it; 0: never.
    count: i64,
}
fn near(s: &Value) -> Near {
    Near { lead: lead(s), count: seconds(s, "countFrom", 90) as i64 }
}

/// (status line, phase, progress 0–100 while ongoing)
fn status(c: &Class, now: i64, fi: bool, near: Near) -> (String, Phase, f64) {
    if c.start_ts <= now && now < c.end_ts {
        let left = (c.end_ts - now + 59) / 60;
        let progress = (now - c.start_ts) as f64 * 100.0 / (c.end_ts - c.start_ts).max(1) as f64;
        let text = if fi { format!("Nyt · {} jäljellä", duration_text(left)) } else { format!("Now · {} left", duration_text(left)) };
        return (text, Phase::Ongoing, progress);
    }
    let mins = minutes_to(c, now);
    if mins <= 0 {
        return (tr(fi, "Starting", "Alkaa").into(), Phase::Soon, 0.0);
    }
    let phase = if c.start_ts - now <= near.lead { Phase::Soon } else { Phase::Later };
    if mins <= near.count {
        let text = if fi { format!("{} päästä", duration_text(mins)) } else { format!("in {}", duration_text(mins)) };
        return (text, phase, 0.0);
    }
    (format!("{} {}", day_text(c, fi), c.start), phase, 0.0)
}

/// "Today", "Tomorrow", "Fri" or, from a week ahead, "Fri 15.1."
fn day_text(c: &Class, fi: bool) -> String {
    match c.day_label.as_str() {
        "Today" => tr(fi, "Today", "Tänään").to_string(),
        "Tomorrow" => tr(fi, "Tomorrow", "Huomenna").to_string(),
        other if c.far => format!("{} {}", weekday_short(other, fi), short_date(&c.date)),
        other => weekday_short(other, fi).to_string(),
    }
}

/// "10:15–12": a full hour at the end needs no minutes.
fn times_short(c: &Class) -> String {
    format!("{}–{}", c.start, c.end.strip_suffix(":00").unwrap_or(&c.end))
}

/// The room as the settings want it; empty when it is hidden.
fn shown_room(c: &Class, s: &Value) -> String {
    match s["room"].as_str() {
        Some("hidden") => String::new(),
        Some("full") => c.location.clone(),
        _ => c.room.clone(),
    }
}

/// The calendar day of a moment, counted from 1970.
fn day_number(ts: i64, tz: TimeZone) -> Option<i64> {
    let day = jiff::Timestamp::from_second(ts).ok()?.to_zoned_datetime(tz).date();
    Some(day.duration_since(jiff::civil::date(1970, 1, 1)).as_hours() / 24)
}

fn minutes_to(c: &Class, now: i64) -> i64 {
    (c.start_ts - now + 59) / 60
}

fn seconds(s:&Value,k:&str,d:u64)->u64{
    s[k].as_str().and_then(|v|v.parse().ok()).unwrap_or(d).min(3600)
}
fn reminder(c:&Class,s:&Value,now:i64)->Option<&'static str>{
    if s["classColors"]==false || now>=c.end_ts{return None}
    if now>=c.start_ts{return Some("ongoing")}
    if c.start_ts-now<=lead(s){return Some("soon")}
    let day=|t|day_number(t,TimeZone::system());
    match day(c.start_ts)?-day(now)?{0=>Some("today"),1=>Some("tomorrow"),_=>None}
}
/// The key pulses while a class is "starting soon" and the pulse option is on.
fn pulses(c:&Class,s:&Value,now:i64)->bool{
    s["pulse"]==true && reminder(c,s,now)==Some("soon")
}
/// One breath every 4 s, redrawn each second: faint, medium, strong, medium.
fn pulse_opacity(now:i64)->&'static str{
    ["0.18","0.38","0.62","0.38"][now.rem_euclid(4) as usize]
}
/// Until 1.7 these were slightly other colours than those of Ville's other plugins. Saved settings may still have them.
fn shared_colour(c:&str)->&str{
    match c{"#ffb64d"=>"#ffbf56","#56caff"=>"#60bfff","#72deaa"=>"#6bdcca","#c7a6ff"=>"#c2a2ff","#ffffff"=>"#f4f7ff",_=>c}
}
fn day_color<'a>(c:&Class,s:&'a Value)->Option<&'a str>{
    let k=reminder(c,s,now_ts())?;
    let default=match k{"today"=>"#ffbf56","tomorrow"=>"#60bfff","soon"=>"#ff716c",_=>"#6bdcca"};
    let col=shared_colour(s[k].as_str().unwrap_or(default));
    (col.len()==7 && col.starts_with('#') && col[1..].bytes().all(|v|v.is_ascii_hexdigit())).then_some(col)
}
/// Where the start and end are shown, unless the top line counts down.
#[derive(PartialEq, Clone, Copy)]
enum Times {
    /// On the top line, the end only if there is room for it.
    Line,
    /// Only the start, on the top line.
    Start,
    /// Under the name.
    Below,
}

/// The top line, and whether it says when the class starts.
fn header(c: &Class, now: i64, fi: bool, times: Times, near: Near) -> (String, bool, Phase, f64) {
    let (text, phase, progress) = status(c, now, fi, near);
    let both = format!("{} {}", day_text(c, fi), times_short(c));
    let (line, has_start) = match times {
        _ if minutes_to(c, now) <= near.count.max(0) => (text, false),
        Times::Below => (day_text(c, fi), false),
        // In a week or more the end doesn't matter yet.
        Times::Line if !c.far && text_width(&both) * 14.0 <= ROOM => (both, true),
        _ => (text, true),
    };
    (line, has_start, phase, progress)
}
fn phase_color(p: Phase) -> &'static str {
    match p {
        Phase::Ongoing => "#81c784",
        Phase::Soon => "#ffb74d",
        Phase::Later => "#90caf9",
    }
}

/// How wide bold text is at most, in units of its font size.
fn text_width(s: &str) -> f64 {
    let em = |c: char| match c {
        ' ' | '.' | ',' | ':' | ';' | '!' | '·' | '\'' | '’' | 'i' | 'j' | 'l' => 0.31,
        '-' | '(' | ')' | 'J' => 0.35,
        't' | 'r' | 'f' | 'I' | '/' | '_' => 0.46,
        's' | 'š' | 'z' | 'ž' | 'c' | '–' | '"' | '?' => 0.53,
        '0'..='9' | 'a' | 'ä' | 'å' | 'e' | 'é' | 'v' | 'x' | 'y' | 'E' | 'F' | 'L' | 'S' | 'Š' | 'T' | 'Z' | 'Ž' | '+' => 0.6,
        'A' | 'Å' | 'Ä' | 'B' | 'C' | 'K' | 'P' | 'R' | 'V' | 'X' | 'Y' => 0.7,
        'w' | '…' | '&' | 'ß' => 0.9,
        'm' | 'M' | 'W' | '%' | '—' | 'æ' | 'Æ' | 'œ' | 'Œ' => 1.0,
        c if c.is_lowercase() => 0.66,
        c if c.is_uppercase() => 0.82,
        _ => 1.25, // emoji are the widest
    };
    s.chars().map(em).sum()
}

/// The width for text on a key, clear of the coloured frame.
const ROOM: f64 = 132.0;

/// `s` ending in "…", shortened to `room` (see [`text_width`]).
fn shorten(s: &str, room: f64) -> String {
    let mut s = s.to_string();
    while text_width(&s) + text_width("…") > room && s.pop().is_some() {}
    s.trim_end().to_string() + "…"
}

/// One line of text at most `room` wide, and its font size: smaller if it is
/// too long, then shortened.
fn one_line(s: &str, room: f64, largest: f64, smallest: f64) -> (String, f64) {
    let size = (room / text_width(s).max(0.1)).clamp(smallest, largest);
    let fits = text_width(s) * size <= room + 0.01;
    (if fits { s.to_string() } else { shorten(s, room / size) }, size)
}

fn widest(lines: &[String]) -> f64 {
    lines.iter().map(|l| text_width(l)).fold(0.1, f64::max)
}

/// Split words over `n` lines so that the longest line is as short as possible.
fn split(words: &[&str], n: usize) -> Vec<String> {
    if n < 2 || words.len() < 2 {
        return vec![words.join(" ")];
    }
    (1..words.len())
        .map(|i| {
            let mut lines = vec![words[..i].join(" ")];
            lines.extend(split(&words[i..], n - 1));
            lines
        })
        .min_by(|a, b| widest(a).total_cmp(&widest(b)))
        .unwrap()
}

/// Where to break a word so that `fits` accepts the part before it: after its
/// own hyphen or slash, or else before a consonant and a vowel, as in Finnish
/// ("tie-teel-li-nen"). Codes such as "DTEK2042" stay whole.
fn break_point(word: &str, fits: impl Fn(&str) -> bool) -> Option<usize> {
    let vowel = |c: char| "aeiouyåäöéü".contains(c.to_lowercase().next().unwrap_or(c));
    let c: Vec<(usize, char)> = word.char_indices().collect();
    let last = |good: &dyn Fn(usize) -> bool| (3..c.len().saturating_sub(2)).rev().filter(|&i| good(i)).map(|i| c[i].0).find(|&i| fits(&word[..i]));
    let code = c.iter().any(|(_, c)| c.is_ascii_digit());
    let psy = |i: usize| word[c[i].0..].to_lowercase().starts_with("psy");
    last(&|i| OWN_BREAK.contains(&c[i - 1].1)).or_else(|| {
        last(&|i| !code && c[i - 1].1.is_alphabetic() && c[i].1.is_alphabetic() && !vowel(c[i].1) && (psy(i) || (vowel(c[i + 1].1) && !psy(i - 1))))
    })
}

/// Characters after which a word can be broken without adding a hyphen.
const OWN_BREAK: [char; 3] = ['-', '–', '/'];

/// Fill lines of `room`, breaking the words that are longer than a line.
fn fill(words: &[&str], room: f64) -> Vec<String> {
    let fits = |s: &str| text_width(s) <= room;
    let mut lines = vec![String::new()];
    for word in words {
        let mut rest = *word;
        loop {
            let line = lines.last_mut().unwrap();
            let start = if line.is_empty() { String::new() } else { format!("{line} ") };
            let part = |p: &str| if p.ends_with(OWN_BREAK) { format!("{start}{p}") } else { format!("{start}{p}-") };
            if fits(&format!("{start}{rest}")) {
                *line = format!("{start}{rest}");
                break;
            }
            let at = if fits(rest) { None } else { break_point(rest, |p| fits(&part(p))) };
            if let Some(i) = at {
                *line = part(&rest[..i]);
                rest = &rest[i..];
            } else if line.is_empty() {
                *line = rest.to_string(); // can't be broken; too long
                break;
            }
            lines.push(String::new());
        }
    }
    lines
}

/// Line spacing, in units of the font size.
const LEADING: f64 = 1.13;

/// The largest font with which `n` lines fit in `height`. Letters reach 0.72 em
/// above the line and 0.2 em below it.
fn largest_font(n: usize, height: f64) -> f64 {
    (height / (0.92 + LEADING * (n as f64 - 1.0))).min(if n > 2 { 21.0 } else { 24.0 })
}

/// A name as one to three lines in the space of `height`, and their font size,
/// as large as possible. Text under 14 px can't be read on the key, so rather
/// than that, long words are broken and the rest is cut.
fn name_lines(name: &str, height: f64) -> (Vec<String>, f64) {
    // No key holds more than this, and laying out a text without end takes long.
    let start: String = name.chars().take(120).collect();
    let words: Vec<&str> = start.split_whitespace().collect();
    let mut best = (vec![String::new()], 0.0);
    for n in 1..=3 {
        let lines = split(&words, n);
        let size = largest_font(lines.len(), height).min(ROOM / widest(&lines));
        // One more line only if it makes the text clearly larger.
        if size > best.1 + 0.5 {
            best = (lines, size);
        }
    }
    // Whole words are easier to read, but not when that makes them small.
    if best.1 >= 16.0 {
        return best;
    }
    // Two lines at a good size are better than a word in three pieces.
    for (most, smallest) in [(2, 18), (3, 14)] {
        for size in (smallest..=24).rev().map(f64::from).filter(|&size| size > best.1) {
            let lines = fill(&words, ROOM / size);
            if lines.len() <= most && size <= largest_font(lines.len(), height) && widest(&lines) <= ROOM / size {
                return (lines, size);
            }
        }
    }
    if best.1 >= 14.0 {
        return best;
    }
    let (room, size) = (ROOM / 14.0, 14.0);
    (cut(fill(&words, room), 3, room), size)
}

/// At most `most` lines of at most `room`; what doesn't fit ends in "…".
fn cut(mut lines: Vec<String>, most: usize, room: f64) -> Vec<String> {
    if lines.len() > most {
        let last = &lines[most - 1];
        let last = if last.ends_with('-') { last.trim_end_matches('-').to_string() } else { format!("{last} {}", lines[most]) };
        lines.truncate(most - 1);
        lines.push(shorten(&last, room));
    }
    lines.iter().map(|l| if text_width(l) > room { shorten(l, room) } else { l.clone() }).collect()
}

/// A small clock whose hands show the class's start time.
fn clock_svg(hhmm: &str, color: &str) -> String {
    let h: f64 = hhmm.get(..2).and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let m: f64 = hhmm.get(3..5).and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let ah = ((h % 12.0) + m / 60.0) * 30.0;
    let am = m * 6.0;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><circle cx="32" cy="32" r="27" fill="#1c2733" stroke="{color}" stroke-width="5"/><g stroke="#ffffff" stroke-linecap="round"><line x1="32" y1="32" x2="32" y2="17" stroke-width="5" transform="rotate({ah:.0} 32 32)"/><line x1="32" y1="32" x2="32" y2="11" stroke-width="3" transform="rotate({am:.0} 32 32)"/></g><circle cx="32" cy="32" r="3.5" fill="{color}"/></svg>"##
    )
}

// ---------- rendering ----------

/// A red "!" around `x` and `y`, for a timetable that couldn't be updated. It goes
/// before the last `</svg>`: the empty screen has the logo's own one inside.
fn stale_badge(mut svg: String, (x, y): (f64, f64)) -> String {
    if let Some(i) = svg.rfind("</svg>") {
        svg.insert_str(i, &format!(r##"<g font-family="Noto Sans, Cantarell, sans-serif" font-weight="700"><circle cx="{x}" cy="{y}" r="9" fill="#ef4444"/><text x="{x}" y="{}" font-size="14" text-anchor="middle" fill="white">!</text></g>"##, y + 5.0));
    }
    svg
}

/// Where the red "!" fits: at the bottom, or on the top line when the rows go down to the bottom.
fn badge_place(app: &App, inst: &Instance) -> (f64, f64) {
    match screen(app, inst) {
        Screen::Class(..) if inst.settings["large"] == "name" => BOTTOM_LEFT,
        Screen::Empty => BOTTOM_LEFT,
        _ => TOP_LEFT,
    }
}
const BOTTOM_LEFT: (f64, f64) = (16.0, 121.0);
const TOP_LEFT: (f64, f64) = (18.0, 17.0);

enum Screen<'a> {
    /// Nothing to show (no link, no classes, loading, Vartti missing):
    /// just a small dimmed icon. The reason is in the property inspector.
    Empty,
    /// One class, its place among the upcoming ones and how many there are.
    Class(&'a Class, usize, usize),
    /// What is left of one day; never empty.
    Day(Vec<&'a Class>),
}

impl<'a> Screen<'a> {
    /// The class that gives the colour.
    fn leading(&self) -> Option<&'a Class> {
        match self {
            Screen::Empty => None,
            Screen::Class(c, ..) => Some(c),
            Screen::Day(day) => day.first().copied(),
        }
    }
}

fn screen<'a>(app: &'a App, inst: &Instance) -> Screen<'a> {
    let upcoming = app.upcoming();
    let Some(next) = upcoming.first() else { return Screen::Empty };
    let chosen = inst.day.as_ref().filter(|d| upcoming.iter().any(|c| c.date == **d));
    if let Some(date) = chosen.or(inst.shows_day().then_some(&next.date)) {
        return Screen::Day(upcoming.iter().filter(|c| c.date == *date).copied().collect());
    }
    let n = upcoming.len().min(MAX_ITEMS);
    let i = inst.index.min(n - 1);
    Screen::Class(upcoming[i], i, n)
}

/// The Vartti logo (the orange), a little dimmed, for the empty state.
const LOGO: &str = include_str!("../dev.deckplugins.nextclass.sdPlugin/icons/todayclasses.svg");

fn idle_icon(x: f64, y: f64, size: f64) -> String {
    // The logo is a 64×64 SVG; nest it as a positioned <svg>.
    let inner = LOGO.trim().replacen("<svg ", &format!(r#"<svg x="{x}" y="{y}" opacity="0.8" "#), 1);
    inner.replacen(r#"width="64" height="64""#, &format!(r#"width="{size}" height="{size}""#), 1)
}

fn text(x: f64, y: f64, size: f64, weight: u32, anchor: &str, color: &str, s: &str) -> String {
    format!(r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="{color}">{}</text>"#, xml_escape(s))
}

/// The top line, with room for the red "!" when the timetable is old.
fn top_line(line: &str, color: &str, stale: bool) -> String {
    let mark = if stale { 24.0 } else { 0.0 };
    let (line, size) = one_line(line, ROOM - mark, 19.0, if stale { 12.0 } else { 13.0 });
    format!(r#"<rect width="144" height="30" fill="{color}" opacity="0.18"/>"#) + &text(72.0 + mark / 2.0, 15.0 + size * 0.36, size, 700, "middle", color, &line)
}

/// During a class the colour and the bar say "now" too, so a long line can leave it out.
fn without_now(line: String, room: f64) -> String {
    match line.split_once(" · ") {
        Some((_, left)) if text_width(&line) * 14.0 > room => left.to_string(),
        _ => line,
    }
}

/// A name as at most two small lines, and their font size.
fn small_name(name: &str) -> (Vec<String>, f64) {
    let start: String = name.chars().take(120).collect();
    let size = (ROOM / text_width(&start).max(0.1)).min(16.0);
    if size >= 14.0 {
        return (vec![start], size);
    }
    (cut(fill(&start.split_whitespace().collect::<Vec<_>>(), ROOM / 14.0), 2, ROOM / 14.0), 14.0)
}

/// The time and the room large, and the course name small below them. `bar`: with the progress bar at the bottom.
fn time_and_room(time: &str, room: &str, name: &str, bar: bool) -> String {
    let (lines, small) = small_name(name);
    let two = lines.len() > 1 && !room.is_empty();
    let (time, size) = one_line(time, ROOM, if two { 34.0 } else { 40.0 }, 14.0);
    let mut body = text(72.0, if two { 51.0 } else { 56.0 } + size * 0.36, size, 700, "middle", "#ffffff", &time);
    if room.is_empty() {
        // The name has the space of the room too.
        let (top, bottom) = (76.0, if bar { BAR_TOP - 2.0 } else { 134.0 });
        let (lines, size) = name_lines(name, bottom - top);
        let tall = size * (0.92 + LEADING * (lines.len() - 1) as f64);
        let first = top + (bottom - top - tall) / 2.0 + size * 0.72;
        for (k, l) in lines.iter().enumerate() {
            body += &text(72.0, first + k as f64 * size * LEADING, size, 600, "middle", "#cfd8dc", l);
        }
        return body;
    }
    let (room, size) = one_line(room, ROOM, if two { 22.0 } else { 24.0 }, 14.0);
    body += &text(72.0, if two { 88.0 } else { 99.0 }, size, 700, "middle", "#eceff1", &room);
    for (k, l) in lines.iter().enumerate() {
        body += &text(72.0, if two { 108.0 + 16.0 * k as f64 } else { 125.0 }, small, 600, "middle", "#b0bec5", l);
    }
    body
}

/// One class of a day: when, where, what, and the colour if it is going on now.
struct Row {
    start: String,
    room: String,
    name: String,
    now: Option<String>,
}

/// A day with two or more classes. Two have space for their names too.
fn day_rows(rows: &[Row]) -> String {
    let (left, right) = (12.0, 133.0);
    let line = |y: f64, size: f64, r: &Row, what: &str| {
        let (what, small) = one_line(what, right - left - text_width(&r.start) * size - 6.0, size - 2.0, 12.0);
        let color = |usual| r.now.as_deref().unwrap_or(usual);
        text(left, y, size, 700, "start", color("#ffffff"), &r.start) + &text(right, y, small, 600, "end", color("#cfd8dc"), &what)
    };
    if rows.len() == 2 {
        let both = rows.iter().zip([55.0, 105.0]).map(|(r, y)| {
            let (name, size) = one_line(&r.name, right - left, 15.0, 13.0);
            line(y, 16.5, r, &r.room) + &text(left, y + 20.0, size, 600, "start", "#b0bec5", &name)
        });
        return both.collect();
    }
    // Six or more would be too small: the last line says how many there are besides.
    let shown = if rows.len() > 5 { 4 } else { rows.len() };
    let (step, size) = match rows.len() {
        3 => (32.0, 16.5),
        4 => (26.0, 16.5),
        _ => (20.5, 15.0),
    };
    let lines = if shown < rows.len() { 5 } else { shown };
    let y = |k: usize| 85.0 + step * (k as f64 - (lines - 1) as f64 / 2.0) + size * 0.36;
    let mut body: String = rows[..shown].iter().enumerate().map(|(k, r)| line(y(k), size, r, if r.room.is_empty() { &r.name } else { &r.room })).collect();
    if shown < rows.len() {
        body += &text(72.0, y(shown), 14.0, 600, "middle", "#90a4ae", &format!("+{}", rows.len() - shown));
    }
    body
}

const BAR_TOP: f64 = 132.0;

/// Inside the frame, which has the same colour and would cover it at the very edge.
fn progress_bar(progress: f64, color: &str) -> String {
    format!(r##"<rect x="14" y="{BAR_TOP}" width="116" height="4" rx="2" fill="#37474f"/><rect x="14" y="{BAR_TOP}" width="{:.1}" height="4" rx="2" fill="{color}"/>"##, progress * 1.16)
}

fn render_key(app: &App, inst: &Instance) -> String {
    let fi = inst.fi();
    let mut body = String::new();
    let t = |x: f64, y: f64, size: f64, weight: u32, color: &str, s: &str| text(x, y, size, weight, "middle", color, s);
    match screen(app, inst) {
        Screen::Empty => body += &idle_icon(44.0, 44.0, 56.0),
        Screen::Day(day) => {
            let (s, now) = (&inst.settings, now_ts());
            let c = day[0];
            let color = |c: &Class| day_color(c, s).unwrap_or(phase_color(status(c, now, fi, near(s)).1)).to_string();
            body += &top_line(&format!("{} · {}", day_text(c, fi), day.len()), &color(c), app.stale());
            body += &match day[..] {
                // There is space for more of the name.
                [_] => time_and_room(&times_short(c), &shown_room(c, s), &trim_name(&c.title, if s["name"] == "full" { "full" } else { "nocode" }), false),
                _ => day_rows(&day.iter().map(|c| Row {
                    start: c.start.clone(),
                    room: shown_room(c, s),
                    name: shown_name(c, app.agenda.as_ref().map_or(&[], |a| &a.classes), s),
                    now: (c.start_ts <= now).then(|| color(c)),
                }).collect::<Vec<_>>()),
            };
        }
        Screen::Class(c, i, n) if inst.settings["large"] != "name" => {
            let s = &inst.settings;
            let (line, _, phase, progress) = header(c, now_ts(), fi, Times::Below, near(s));
            let color = day_color(c, s).unwrap_or(phase_color(phase));
            let number = if i > 0 { format!(" · {}/{n}", i + 1) } else { String::new() };
            let space = ROOM - if app.stale() { 24.0 } else { 0.0 } - text_width(&number) * 14.0;
            body += &top_line(&(without_now(line, space) + &number), color, app.stale());
            // Once it has begun, the end is what matters.
            let time = if phase == Phase::Ongoing { times_short(c) } else { c.start.clone() };
            body += &time_and_room(&time, &shown_room(c, s), &shown_name(c, app.agenda.as_ref().map_or(&[], |a| &a.classes), s), phase == Phase::Ongoing);
            if phase == Phase::Ongoing {
                body += &progress_bar(progress, color);
            }
        }
        Screen::Class(c, i, n) => {
            let s = &inst.settings;
            let times = times_short(c);
            let name = shown_name(c, app.agenda.as_ref().map_or(&[], |a| &a.classes), s);
            let room = shown_room(c, s);
            let place = match s["time"].as_str() {
                Some("below") => Times::Below,
                Some("top") => Times::Start,
                _ => Times::Line,
            };
            let (line, has_start, phase, progress) = header(c, now_ts(), fi, place, near(s));
            let color = day_color(c, s).unwrap_or(phase_color(phase));
            body += &top_line(&without_now(line, ROOM), color, false);

            // The rows under the name. What is already on the key is left out.
            let mut rows: Vec<&str> = Vec::new();
            if !has_start {
                rows.push(&times);
            }
            if !room.is_empty() {
                rows.push(&room);
            }
            let number = if i > 0 { format!("{}/{n}", i + 1) } else { String::new() };
            let stale = app.stale();
            if rows.is_empty() && (i > 0 || stale) {
                rows.push("");
            }
            let row_y = |k: usize| 126.0 - 22.0 * (rows.len() - 1 - k) as f64;

            let (top, bottom) = (33.0, if rows.is_empty() { 134.0 } else { row_y(0) - 16.0 });
            let (lines, size) = name_lines(&name, bottom - top);
            let tall = size * (0.92 + LEADING * (lines.len() - 1) as f64);
            let first = top + (bottom - top - tall) / 2.0 + size * 0.72;
            for (k, l) in lines.iter().enumerate() {
                body += &t(72.0, first + k as f64 * size * LEADING, size, 700, "#ffffff", l);
            }
            for (k, row) in rows.iter().enumerate() {
                // The number of the class shares the first row.
                let taken = if k == 0 && i > 0 { text_width(&number) * 14.0 + 11.0 } else { 0.0 };
                if taken > 0.0 {
                    body += &text(134.0, row_y(k), 14.0, 600, "end", "#90a4ae", &number);
                }
                // The red "!" is left of the last one.
                let badge = if stale && k == rows.len() - 1 { 22.0 } else { 0.0 };
                let (text, size) = one_line(row, ROOM - taken - badge, 17.0, 14.0);
                body += &t(72.0 + (badge - taken) / 2.0, row_y(k), size, 600, if *row == times { "#cfd8dc" } else { "#eceff1" }, &text);
            }
            if phase == Phase::Ongoing {
                body += &progress_bar(progress, color);
            }
        }
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="#0d1117"/><g font-family="Noto Sans, Cantarell, sans-serif">{body}</g></svg>"##
    )
}

fn render_strip(app: &App, inst: &Instance) -> Value {
    let fi = inst.fi();
    match screen(app, inst) {
        // A dial never shows a day.
        Screen::Empty | Screen::Day(_) => json!({
            "icon": svg_data_uri(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 72 72">{}</svg>"#, idle_icon(0.0, 0.0, 72.0))),
            "title": {"value": ""},
            "value": {"value": ""},
            "detail": {"value": ""},
            "detail2": {"value": ""},
            "progress": {"value": 0, "enabled": false},
        }),
        Screen::Class(c, i, n) => {
            // The strip has a line of its own for the times.
            let place = if inst.settings["time"] == "top" { Times::Start } else { Times::Below };
            let (line, has_start, phase, progress) = header(c, now_ts(), fi, place, near(&inst.settings));
            let color = day_color(c,&inst.settings).unwrap_or(phase_color(phase));
            let room = shown_room(c, &inst.settings);
            let times = times_short(c);
            let (detail, detail2) = if has_start { (room.as_str(), "") } else { (times.as_str(), room.as_str()) };
            let name = shown_name(c, app.agenda.as_ref().map_or(&[], |a| &a.classes), &inst.settings);
            let pos = if i > 0 { format!("  {}/{n}", i + 1) } else { String::new() };
            json!({
                "icon": svg_data_uri(&clock_svg(&c.start, color)),
                "title": {"value": format!("{line}{pos}"), "color": color},
                "value": {"value": name},
                "detail": {"value": detail},
                "detail2": {"value": detail2},
                "progress": {"value": progress, "enabled": phase == Phase::Ongoing, "bar_fill_c": color},
            })
        }
    }
}

impl App {
    fn render(&mut self, ctx: &str) {
        let Some(inst) = self.instances.get(ctx) else { return };
        if inst.is_dial() {
            let mut fb = render_strip(self, inst);
            if let Some(c)=screen(self,inst).leading() && let Some(color)=day_color(c,&inst.settings){fb["value"]["color"]=json!(color);}
            if self.stale(){fb["title"]=json!({"value":tr(inst.fi(),"Stale timetable","Vanha lukujärjestys"),"color":"#ff735a"});}
            let sig = fb.to_string();
            if sig != inst.last_render {
                self.deck.set_feedback(&inst.context, fb);
                self.instances.get_mut(ctx).unwrap().last_render = sig;
            }
        } else {
            let mut svg = render_key(self, inst);
            if let Some(c)=screen(self,inst).leading() && let Some(color)=day_color(c,&inst.settings){
                let pulse=pulses(c,&inst.settings,now_ts());
                let style=inst.settings["style"].as_str().unwrap_or("border");
                if style=="border"{svg=deck_sdk::frame(svg,color);}
                if style=="fill" || pulse{
                    let opacity=if pulse{pulse_opacity(now_ts())}else{"0.23"};
                    svg=svg.replacen("<g font-family",&format!(r#"<rect width="144" height="144" fill="{color}" opacity="{opacity}"/><g font-family"#),1);
                }
            }
            if self.stale(){
                svg=stale_badge(svg,badge_place(self,inst));
            }
            if svg != inst.last_render {
                self.deck.set_image(&inst.context, &svg_data_uri(&svg));
                self.instances.get_mut(ctx).unwrap().last_render = svg;
            }
        }
    }

    fn render_all(&mut self) {
        let keys: Vec<String> = self.instances.keys().cloned().collect();
        for k in keys {
            self.render(&k);
        }
    }

    fn woke_within(&self, time: Duration) -> bool {
        self.woke_at.is_some_and(|t| t.elapsed() < time)
    }

    /// Whether the timetable couldn't be read or updated last time.
    fn failed(&self) -> bool {
        self.error.is_some() || self.agenda.as_ref().is_some_and(|a| a.last_error.is_some())
    }

    /// Whether to mark the timetable as out of date.
    fn stale(&self) -> bool {
        self.error.is_some() || (self.failed() && !self.woke_within(WAKE_GRACE))
    }

    fn request(&mut self, refresh: bool) {
        if self.reads > 0 && !refresh {
            return;
        }
        if refresh {
            self.woke_at = None; // someone asked, so show it if this fails
        }
        self.last_fetch = Some(Instant::now());
        self.ask(Job::Fetch { refresh });
    }

    /// The reads run one after another, so one that is ready doesn't mean that all are.
    fn ask(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.reads += 1;
        }
    }

    /// The classes that aren't over yet, or none without a calendar link or added courses.
    fn upcoming(&self) -> Vec<&Class> {
        let now = now_ts();
        self.agenda.iter().filter(|a| a.has_source).flat_map(|a| &a.classes).filter(|c| c.end_ts > now).collect()
    }

    fn upcoming_count(&self) -> usize {
        self.upcoming().len().min(MAX_ITEMS)
    }

    /// The dial is turned.
    fn turn(&mut self, ctx: &str, delta: i64) {
        let n = self.upcoming_count();
        if let Some(inst) = self.instances.get_mut(ctx) {
            if n > 0 {
                inst.index = (inst.index as i64 + delta).clamp(0, n as i64 - 1) as usize;
            }
            inst.last_input = Instant::now();
        }
        self.render(ctx);
    }

    /// A short press of a key, as chosen in the settings: between the class and its day
    /// ("switch", the usual), through the following classes ("classes"), or "none".
    fn press(&mut self, ctx: &str) {
        let n = self.upcoming_count();
        let Some(inst) = self.instances.get_mut(ctx) else { return };
        let through = match inst.settings["press"].as_str() {
            Some("none") => return,
            other => other == Some("classes"),
        };
        if inst.day.is_some() {
            inst.home();
        } else if !through {
            inst.other = !inst.other;
        } else if inst.shows_day() {
            inst.other = true; // from the day, which is the first view, to its first class
        } else if inst.index + 1 < n {
            inst.index += 1;
        } else {
            inst.home();
        }
        inst.last_input = Instant::now();
        self.render(ctx);
    }

    /// A long press, as chosen in the settings.
    fn hold(&mut self, ctx: &str) {
        let Some(inst) = self.instances.get_mut(ctx) else { return };
        let (first, refresh) = if inst.is_dial() {
            // Back to the next class ("next"), download the timetable ("refresh"), or else both.
            let what = inst.settings["hold"].as_str();
            (what != Some("refresh"), what != Some("next"))
        } else {
            match inst.settings["keyHold"].as_str() {
                Some("none") => return,
                Some("first") => (true, false),
                Some("refresh") => (false, true),
                _ => return self.next_day(ctx),
            }
        };
        let context = inst.context.clone();
        if first {
            inst.home();
            self.render(ctx);
        }
        if refresh {
            self.refresh_for(context);
        }
    }

    /// Show the next day that has classes after the one shown, and the first view after the last.
    fn next_day(&mut self, ctx: &str) {
        let Some(inst) = self.instances.get(ctx) else { return };
        let shown = screen(self, inst).leading().map(|c| c.date.clone());
        // Dates such as "2027-01-15" are in order as text too.
        let next = self.upcoming().iter().map(|c| c.date.clone()).filter(|d| Some(d) > shown.as_ref()).min();
        let inst = self.instances.get_mut(ctx).unwrap();
        inst.home();
        inst.day = next;
        inst.last_input = Instant::now();
        self.render(ctx);
    }

    /// Refresh for a key or dial, which gets a tick or a warning when it's done.
    fn refresh_for(&mut self, context: Value) {
        self.waiting.push(context);
        self.request(true);
    }

    /// Take in what a read gave.
    fn receive(&mut self, result: Result<Agenda, String>, refreshed: bool) {
        self.reads = self.reads.saturating_sub(1);
        match result {
            Ok(a) => {
                self.agenda = Some(a);
                self.error = None;
            }
            Err(e) => {
                self.deck.log(&format!("nextclass: {e}"));
                self.error = Some(e);
            }
        }
        self.render_all();
        if refreshed {
            for context in std::mem::take(&mut self.waiting) {
                if self.failed() { self.deck.show_alert(&context) } else { self.deck.show_ok(&context) }
            }
            for context in std::mem::take(&mut self.menus) {
                self.pi_status(&context);
            }
        }
    }

    /// How long until something that is pressed now counts as held.
    fn until_hold(&self) -> Option<Duration> {
        self.instances.values().filter_map(|i| i.press_at).map(|t| LONG_PRESS.saturating_sub(t.elapsed())).min()
    }

    /// Hold what has been pressed long enough, without waiting for it to be let go.
    fn check_holds(&mut self) {
        let long = |i: &Instance| i.press_at.is_some_and(|t| t.elapsed() >= LONG_PRESS);
        let due: Vec<String> = self.instances.iter().filter(|(_, i)| long(i)).map(|(k, _)| k.clone()).collect();
        for ctx in due {
            let inst = self.instances.get_mut(&ctx).unwrap();
            inst.press_at = None;
            inst.held = true;
            self.hold(&ctx);
        }
    }

    fn pi_status(&self, context: &Value) {
        let (status, last_error) = match (&self.agenda, &self.error) {
            (_, Some(e)) => (e.clone(), None),
            (Some(a), None) if !a.has_source => ("No calendar link set in Vartti yet, so the key shows only the Vartti logo.".to_string(), None),
            (Some(a), None) => {
                let now = now_ts();
                let status = match (self.upcoming_count(), a.classes.iter().find(|c| c.end_ts > now)) {
                    (n, Some(c)) => format!("{n} upcoming class{}, the next: {} {}", if n == 1 { "" } else { "es" }, day_text(c, false), times_short(c)),
                    _ => "No upcoming classes, so the key shows only the Vartti logo.".to_string(),
                };
                (status, a.last_error.clone())
            }
            (None, None) => ("Loading…".to_string(), None),
        };
        let bin = find_binary().map(|p| p.display().to_string()).unwrap_or_else(|| "not found".into());
        self.deck.send_to_pi(context, ACTION, json!({"status": status, "lastError": last_error, "binary": bin}));
    }

    fn handle_deck(&mut self, ev: Value) {
        let ctx = key(&ev["context"]);
        match ev.event() {
            "willAppear" => {
                self.instances.insert(
                    ctx.clone(),
                    Instance {
                        context: ev.context(),
                        controller: ev.controller().to_string(),
                        settings: ev.settings(),
                        index: 0,
                        other: false,
                        day: None,
                        last_input: Instant::now(),
                        press_at: None,
                        held: false,
                        last_render: String::new(),
                    },
                );
                if self.agenda.is_none() {
                    self.request(false);
                }
                self.render(&ctx);
            }
            "willDisappear" => {
                self.instances.remove(&ctx);
            }
            "didReceiveSettings" => {
                if let Some(inst) = self.instances.get_mut(&ctx) {
                    inst.settings = ev.settings();
                }
                self.render(&ctx);
            }
            "keyDown" | "dialDown" => {
                if let Some(inst) = self.instances.get_mut(&ctx) {
                    inst.press_at = Some(Instant::now());
                    inst.held = false;
                }
            }
            "keyUp" | "dialUp" => {
                let Some(inst) = self.instances.get_mut(&ctx) else { return };
                let press = inst.press_at.take();
                if std::mem::take(&mut inst.held) {
                    return;
                }
                if press.is_none() && ev.event() == "dialUp" {
                    return; // turned while pressed, so only the turn counts, or pressed before this page was shown
                }
                let held = press.is_some_and(|t| t.elapsed() >= LONG_PRESS);
                let context = inst.context.clone();
                let at_first = inst.at_first();
                if held {
                    self.hold(&ctx);
                } else if ev.event() == "dialUp" && at_first {
                    self.refresh_for(context);
                } else if ev.event() == "keyUp" {
                    self.press(&ctx);
                } else {
                    self.instances.get_mut(&ctx).unwrap().home();
                    self.render(&ctx);
                }
            }
            "dialRotate" => {
                let ticks = ev["payload"]["ticks"].as_i64().unwrap_or(0);
                if ticks != 0 && let Some(inst) = self.instances.get_mut(&ctx) {
                    inst.press_at = None;
                }
                self.turn(&ctx, ticks);
            }
            "touchTap" => {
                if ev["payload"]["hold"].as_bool().unwrap_or(false) {
                    self.hold(&ctx);
                } else if let Some(inst) = self.instances.get_mut(&ctx) {
                    inst.home();
                    self.render(&ctx);
                }
            }
            "propertyInspectorDidAppear" => self.pi_status(&ev.context()),
            "sendToPlugin" => {
                let p = &ev["payload"];
                if p["request"].as_str() == Some("status") {
                    self.pi_status(&ev.context());
                } else if p["refresh"].as_bool() == Some(true) {
                    self.menus.push(ev.context());
                    self.request(true);
                }
            }
            "systemDidWakeUp" => {
                self.woke_at = Some(Instant::now());
                self.last_fetch = None; // `tick` downloads after WAKE_WAIT
                // "Tomorrow" may be today by now, and that needs no network.
                self.ask(Job::Saved);
            }
            _ => {}
        }
    }

    /// True while any key is pulsing, so the main loop redraws every second instead of every 10 s.
    fn pulsing(&self) -> bool {
        self.instances.values().any(|inst| !inst.is_dial()
            && screen(self, inst).leading().is_some_and(|c| pulses(c,&inst.settings,now_ts()) && day_color(c,&inst.settings).is_some()))
    }

    fn tick(&mut self) {
        // Vartti only needs to be run when its answer can change: its
        // timetable, hidden or added classes, settings or program changed, or a new day
        // started ("Today"/"Tomorrow" and which days are read). Checking
        // that is six file dates, instead of starting a program each minute.
        let source = source_signature();
        let changed = self.last_source.as_ref() != Some(&source);
        let every = if self.failed() { FETCH_EVERY } else { SAFETY_REFETCH };
        // Not while a read is running: `request` would skip it, and the change would count as seen.
        if self.reads == 0 && !self.woke_within(WAKE_WAIT) && (changed || self.last_fetch.is_none_or(|t| t.elapsed() >= every)) {
            self.last_source = Some(source);
            self.request(false);
        }
        for inst in self.instances.values_mut() {
            let idle=seconds(&inst.settings,"returnAfter",IDLE_RETURN.as_secs());
            if !inst.at_first() && idle>0 && inst.last_input.elapsed().as_secs()>=idle {
                inst.home();
            }
        }
        self.render_all();
    }
}

fn worker(jobs: mpsc::Receiver<Job>, tx: Sender<Msg>) {
    for job in jobs {
        let msg = match job {
            Job::Saved => Msg::Agenda(read_agenda(&["--offline"]), false),
            Job::Fetch { refresh } => Msg::Agenda(fetch(refresh), refresh),
        };
        if tx.send(msg).is_err() {
            return;
        }
    }
}

fn main() {
    let args = deck_sdk::Args::parse();
    let (deck, deck_rx) = match deck_sdk::connect(&args) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("failed to connect to OpenDeck: {e}");
            std::process::exit(1);
        }
    };
    let (tx, rx) = mpsc::channel::<Msg>();
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for ev in deck_rx {
                if tx.send(Msg::Deck(ev)).is_err() {
                    break;
                }
            }
            std::process::exit(0);
        });
    }
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    {
        let tx = tx.clone();
        std::thread::spawn(move || worker(job_rx, tx));
    }

    let mut app = App { deck, jobs: job_tx, instances: HashMap::new(), agenda: None, error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
    let mut last_tick = Instant::now();
    let mut last_pulse = Instant::now();
    loop {
        let wait = if app.pulsing() { Duration::from_millis(250) } else { Duration::from_secs(2) };
        let wait = app.until_hold().map_or(wait, |t| t.min(wait));
        match rx.recv_timeout(wait) {
            Ok(Msg::Deck(ev)) => app.handle_deck(ev),
            Ok(Msg::Agenda(r, refreshed)) => app.receive(r, refreshed),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        app.check_holds();
        if last_tick.elapsed() >= RENDER_EVERY {
            last_tick = Instant::now();
            last_pulse = Instant::now();
            app.tick();
        } else if last_pulse.elapsed() >= PULSE_EVERY && app.pulsing() {
            last_pulse = Instant::now();
            app.render_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(start_ts: i64, end_ts: i64) -> Class {
        Class { title: "Linear Algebra".into(), start: "10:15".into(), end: "11:45".into(), start_ts, end_ts, day_label: "Today".into(), ..Default::default() }
    }

    #[test]
    fn names_fit_the_key() {
        // The space above two rows (time and room), one row and none.
        let (two, one, none) = (55.0, 77.0, 101.0);
        let lines = |s: &str| name_lines(s, two).0;
        assert_eq!(name_lines("Kemia", two), (vec!["Kemia".to_string()], 24.0));
        assert_eq!(lines("Data Structures"), ["Data", "Structures"]);
        assert_eq!(lines("Linear Algebra & Geometry"), ["Linear Algebra", "& Geometry"]);
        // A word longer than a line is broken before a syllable or after its own hyphen,
        // and into two pieces rather than three also when there is more space.
        for height in [two, one, none] {
            let (lines, size) = name_lines("Diplomityöseminaari", height);
            assert_eq!(lines, ["Diplomityö-", "seminaari"]);
            assert!(size >= 18.0);
        }
        assert_eq!(lines("Tutkimusmenetelmät"), ["Tutkimus-", "menetelmät"]);
        assert_eq!(lines("Yhteiskuntatieteellinen tutkimusmenetelmä"), ["Yhteiskuntatie-", "teellinen tutki-", "musmenetelmä"]);
        assert_eq!(break_point("Työ-ilta", |p| p.chars().count() < 6), Some("Työ-".len()));
        assert_eq!(break_point("MTK", |_| true), None);
        assert_eq!(lines("DTEK2042/DTEK2043 Ohjelmointi"), ["DTEK2042/", "DTEK2043", "Ohjelmointi"]);
        // Only what doesn't fit in three lines is cut.
        assert_eq!(lines("Software Engineering Project Management"), ["Software", "Engineering", "Project Manage…"]);

        // Widths of Noto Sans Bold, from the font itself.
        let real = [("il", 0.305), ("t", 0.434), ("n", 0.657), ("e", 0.59), ("M", 0.94), ("W", 0.967), ("Ä", 0.69), ("ö", 0.62), ("…", 0.845), ("0", 0.572),
            ("m", 0.982), ("w", 0.857), ("k", 0.62), ("g", 0.633), ("u", 0.657), ("s", 0.497), ("r", 0.454), ("f", 0.387), ("G", 0.724), ("K", 0.664), ("N", 0.813), ("OQÖ", 0.795), ("U", 0.764), ("H", 0.765), ("D", 0.74), ("S", 0.551), ("&", 0.748), ("%", 0.902), ("_", 0.411)];
        for (chars, width) in real {
            chars.chars().for_each(|c| assert!(text_width(&c.to_string()) >= width, "{c} is wider than assumed"));
        }
        for name in ["", "-", "MMMMMMMMMMMMMMMMMMMM WWWWWWWWWWWWWWWWWWWW", "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii", "ÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄ", "漢字漢字漢字漢字漢字漢字漢字漢字", &"kasvatuspsykologia ".repeat(30)] {
            for height in [two, one, none] {
                let (lines, size) = name_lines(name, height);
                assert!(lines.len() <= 3 && (14.0..=24.0).contains(&size), "{name}: {lines:?} at {size}");
                assert!(size <= largest_font(lines.len(), height), "{name}: {lines:?} at {size} in {height}");
                assert!(widest(&lines) * size <= ROOM + 0.01, "{name}: {lines:?} at {size}");
            }
        }
        assert_eq!(one_line("Agora XX", ROOM, 17.0, 14.0), ("Agora XX".to_string(), 17.0));
        assert_eq!(one_line("Educarium, Edu 2 (EDU2)", ROOM, 17.0, 14.0), ("Educarium, Edu…".to_string(), 14.0));
    }

    #[test]
    fn names_can_be_shorter() {
        for (full, no_code, short) in [
            ("Kandidaattiseminaari, biokemia BIOK0020-3006", "Kandidaattiseminaari, biokemia", "Kandidaattiseminaari"),
            ("Linear Algebra & Geometry MATH1234-3001", "Linear Algebra & Geometry", "Linear Algebra & Geometry"),
            ("TKO_2100 Ohjelmointi: harjoitukset", "Ohjelmointi: harjoitukset", "Ohjelmointi"),
            ("DTEK2042/DTEK2043 - Statistics (online)", "Statistics (online)", "Statistics"),
            ("Robotiikka TE00AB12-3001", "Robotiikka", "Robotiikka"),
            ("Projektityö TE00AB13", "Projektityö", "Projektityö"),
            // Not codes, and names that would disappear.
            ("COVID-19 and society", "COVID-19 and society", "COVID-19 and society"),
            ("English B2", "English B2", "English B2"),
            ("MATH1234-3001", "MATH1234-3001", "MATH1234-3001"),
            (", ", ", ", ", "),
            ("", "", ""),
        ] {
            assert_eq!([trim_name(full, "full"), trim_name(full, "nocode"), trim_name(full, "short")], [full, no_code, short]);
        }
        // Different courses keep different names; the same course twice is fine.
        let all: Vec<Class> = ["Statistics, lecture STAT1-3001", "Statistics, exercises STAT1001-3002", "Physics PHYS1001-1", "Physics PHYS1001-2", "Chemistry, lab", "Chemistry, lab"]
            .map(|t| Class { title: t.into(), ..Default::default() })
            .into();
        let names: Vec<_> = all.iter().map(|c| shown_name(c, &all, &json!({}))).collect();
        assert_eq!(names, ["Statistics, lecture STAT1-3001", "Statistics, exercises", "Physics PHYS1001-1", "Physics PHYS1001-2", "Chemistry", "Chemistry"]);
        assert_eq!(shown_name(&all[4], &all, &json!({"name": "full"})), "Chemistry, lab");
    }

    #[test]
    fn the_start_is_shown_once() {
        let c = Class { date: "2027-01-15".into(), day_label: "Friday".into(), ..class(1_000_000, 1_006_300) };
        for (time, far) in [("line", false), ("line", true), ("below", true), ("top", false)] {
            for room in ["short", "hidden"] {
                for before in [5 * 86400, 1800, -600] {
                    let settings = json!({"large": "name", "time": time, "room": room});
                    let c = Class { far, room: "Agora XX".into(), start_ts: now_ts() + before, end_ts: now_ts() + before + 6300, ..c.clone() };
                    let (deck, _sent) = Deck::unconnected();
                    let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes: vec![c], last_error: None }), error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
                    app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": settings}}));
                    assert_eq!(render_key(&app, &app.instances["k"]).matches("10:15").count(), 1, "{settings}, {before}");
                    assert_eq!(render_strip(&app, &app.instances["k"]).to_string().matches("10:15").count(), 1, "strip, {settings}, {before}");
                }
            }
        }
    }

    #[test]
    fn the_top_line_is_short() {
        let top = |label: &str, far: bool, end: &str, fi: bool, times: Times| {
            let c = Class { date: "2027-01-15".into(), day_label: label.into(), far, end: end.into(), ..class(1_000_000, 1_006_300) };
            header(&c, 0, fi, times, near(&Value::Null)).0
        };
        let (en, fi) = (false, true);
        assert_eq!(top("Friday", false, "12:00", en, Times::Line), "Fri 10:15–12");
        assert_eq!(top("Friday", false, "11:45", fi, Times::Line), "Pe 10:15–11:45");
        assert_eq!(top("Today", false, "11:45", en, Times::Line), "Today 10:15–11:45");
        // The end is left out when the text would be small, and a week or more ahead.
        assert_eq!(top("Tomorrow", false, "11:45", en, Times::Line), "Tomorrow 10:15");
        assert_eq!(top("Friday", true, "12:00", fi, Times::Line), "Pe 15.1. 10:15");
        assert_eq!(top("Friday", false, "12:00", en, Times::Start), "Fri 10:15");
        assert_eq!(top("Friday", false, "12:00", en, Times::Below), "Fri");
        assert_eq!(top("Friday", true, "12:00", en, Times::Below), "Fri 15.1.");
    }

    #[test]
    fn only_own_classes_count() {
        let class = |title: &str| json!({"title": title, "location": "Edu2, Luentosali Edu2", "room": "Edu2", "start_ts": 5, "end_ts": 9});
        let calendar = |mine: bool, error: Value| json!({"mine": mine, "last_error": error});
        let v = json!({
            "has_url": true,
            "days": [{"items": [class("Partner's"), class("Own")]}],
            "mine_days": [{"items": [class("Own")]}],
            "calendars": [calendar(true, Value::Null), calendar(false, json!("offline"))],
        });
        let a = parse_agenda(&v);
        assert_eq!(a.classes.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Own"]);
        assert_eq!(a.last_error, None);
        let v = json!({"calendars": [calendar(true, json!("offline"))]});
        assert_eq!(parse_agenda(&v).last_error.as_deref(), Some("offline"));
        for (setting, room) in [(json!({}), "Edu2"), (json!({"room": "full"}), "Edu2, Luentosali Edu2"), (json!({"room": "hidden"}), "")] {
            assert_eq!(shown_room(&a.classes[0], &setting), room);
        }
    }

    #[test]
    fn holding_goes_back_and_refreshes() {
        let dial = [("Encoder", "dialDown", "dialUp"), ("Encoder", "", "touchTap")];
        let key = [("Keypad", "keyDown", "keyUp")];
        for (on, setting, index, refreshes) in [
            (&dial[..], json!({}), 0, 1),
            (&dial, json!({"hold": "both"}), 0, 1),
            (&dial, json!({"hold": "next"}), 0, 0),
            (&dial, json!({"hold": "refresh"}), 2, 1),
            (&key, json!({"keyHold": "first"}), 0, 0),
            (&key, json!({"keyHold": "refresh"}), 2, 1),
            (&key, json!({"keyHold": "none"}), 2, 0),
        ] {
            for &(controller, down, up) in on {
                let (deck, _sent) = Deck::unconnected();
                let (jobs, asked) = mpsc::channel();
                let classes = (1..5).map(|i| class(now_ts() + i * 86400, now_ts() + i * 86400 + 3600)).collect();
                let mut app = App { deck, jobs, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes, last_error: None }), error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
                let send = |app: &mut App, event: &str| app.handle_deck(json!({"event": event, "context": "k", "payload": {"controller": controller, "settings": setting, "hold": true}}));
                send(&mut app, "willAppear");
                app.instances.get_mut("k").unwrap().index = 2;
                if !down.is_empty() {
                    send(&mut app, down);
                    app.instances.get_mut("k").unwrap().press_at = Instant::now().checked_sub(LONG_PRESS);
                }
                send(&mut app, up);
                assert_eq!((app.instances["k"].index, asked.try_iter().count()), (index, refreshes), "{setting}, {up}");
            }
        }
    }

    /// What a key shows: a class as its start, or a day as its date and the number of its classes.
    fn shows(app: &App) -> String {
        match screen(app, &app.instances["k"]) {
            Screen::Empty => "nothing".into(),
            Screen::Class(c, i, _) => format!("{i} {}", c.start),
            Screen::Day(day) => format!("{} {}", day[0].date, day.len()),
        }
    }

    #[test]
    fn a_press_and_a_hold_show_the_days() {
        let at = |day: i64, start: &str, date: &str| Class { start: start.into(), date: date.into(), ..class(now_ts() + day * 86400 + if start == "10:15" { 60 } else { 7200 }, now_ts() + day * 86400 + 9000) };
        let classes = vec![at(1, "10:15", "2027-01-31"), at(1, "14:15", "2027-01-31"), at(4, "10:15", "2027-02-03")];
        for (settings, does, want) in [
            // Between the class and its day; holding goes on from what is shown, and after the last day back.
            (json!({}), "pppp", "0 10:15,2027-01-31 2,0 10:15,2027-01-31 2,0 10:15"),
            (json!({}), "hhhpp", "0 10:15,2027-02-03 1,0 10:15,2027-02-03 1,0 10:15,2027-01-31 2"),
            (json!({}), "ph", "0 10:15,2027-01-31 2,2027-02-03 1"),
            (json!({"first": "day"}), "pph", "2027-01-31 2,0 10:15,2027-01-31 2,2027-02-03 1"),
            (json!({"press": "classes"}), "pppph", "0 10:15,1 14:15,2 10:15,0 10:15,1 14:15,2027-02-03 1"),
            (json!({"press": "classes", "first": "day"}), "pppph", "2027-01-31 2,0 10:15,1 14:15,2 10:15,2027-01-31 2,2027-02-03 1"),
            (json!({"press": "none", "keyHold": "none"}), "ph", "0 10:15,0 10:15,0 10:15"),
            (json!({"keyHold": "first"}), "ph", "0 10:15,2027-01-31 2,0 10:15"),
            // The choices of a dial, or of older versions, mean nothing here.
            (json!({"hold": "refresh", "keyHold": "both"}), "h", "0 10:15,2027-02-03 1"),
        ] {
            let (deck, _sent) = Deck::unconnected();
            let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes: classes.clone(), last_error: None }), error: None, reads: 0, last_fetch: None, last_source: Some(source_signature()), woke_at: None, waiting: Vec::new(), menus: Vec::new() };
            app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": settings}}));
            let mut seen = vec![shows(&app)];
            for c in does.chars() {
                if c == 'h' { app.hold("k") } else { app.press("k") }
                seen.push(shows(&app));
            }
            assert_eq!(seen.join(","), want, "{settings}, {does}");
            // It goes back by itself, and also when the day it shows is over.
            app.instances.get_mut("k").unwrap().last_input = Instant::now().checked_sub(IDLE_RETURN).unwrap();
            app.tick();
            assert_eq!(shows(&app), seen[0]);
            app.instances.get_mut("k").unwrap().day = Some("2027-01-01".into());
            assert_eq!(shows(&app), seen[0]);
            app.agenda = None;
            app.press("k");
            app.hold("k");
            assert_eq!(shows(&app), "nothing");
        }
    }

    #[test]
    fn the_menu_hears_when_a_refresh_is_done() {
        let (deck, sent) = Deck::unconnected();
        let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: None, error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
        let answers = || sent.try_iter().filter(|m| format!("{m:?}").contains("sendToPropertyInspector")).count();
        app.handle_deck(json!({"event": "sendToPlugin", "context": "k", "payload": {"refresh": true}}));
        app.receive(Ok(Agenda::default()), false);
        assert_eq!(answers(), 0, "an ordinary read is no answer");
        app.receive(Err("offline".into()), true);
        app.receive(Ok(Agenda::default()), true);
        assert_eq!(answers(), 1);
    }

    #[test]
    fn soon_is_what_the_settings_say() {
        let c = class(10_000, 13_000);
        for (lead, soon) in [(900, false), (1800, true)] {
            assert!((status(&c, 10_000 - 1500, false, Near { lead, count: 90 }).1 == Phase::Soon) == soon);
        }
    }

    #[test]
    fn a_hold_counts_before_letting_go() {
        for (controller, down, up, refreshes) in [("Keypad", "keyDown", "keyUp", 0), ("Encoder", "dialDown", "dialUp", 1)] {
            let (deck, _sent) = Deck::unconnected();
            let (jobs, asked) = mpsc::channel();
            let classes = (1..5).map(|i| class(now_ts() + i * 86400, now_ts() + i * 86400 + 3600)).collect();
            let mut app = App { deck, jobs, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes, last_error: None }), error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
            let send = |app: &mut App, event: &str| app.handle_deck(json!({"event": event, "context": "k", "payload": {"controller": controller, "settings": {"press": "classes", "keyHold": "first"}}}));
            send(&mut app, "willAppear");
            app.instances.get_mut("k").unwrap().index = 2;
            assert_eq!(app.until_hold(), None);
            send(&mut app, down);
            app.check_holds();
            assert_eq!((app.instances["k"].index, asked.try_iter().count()), (2, 0), "too early");
            assert!(app.until_hold().unwrap() <= LONG_PRESS);
            app.instances.get_mut("k").unwrap().press_at = Instant::now().checked_sub(LONG_PRESS);
            app.check_holds();
            assert_eq!((app.instances["k"].index, asked.try_iter().count()), (0, refreshes), "while pressed");
            app.check_holds();
            send(&mut app, up);
            assert_eq!((app.instances["k"].index, asked.try_iter().count()), (0, 0), "letting go does nothing more");
            // The next short press works as usual.
            send(&mut app, down);
            send(&mut app, up);
            assert_eq!(app.instances["k"].index, usize::from(up == "keyUp"));
        }
    }

    #[test]
    fn a_refresh_is_answered_when_it_is_done() {
        for (last_error, answer) in [(None, "showOk"), (Some("offline".to_string()), "showAlert")] {
            let (deck, sent) = Deck::unconnected();
            let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: None, error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
            app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": {"keyHold": "refresh"}}}));
            let answers = || sent.try_iter().map(|m| format!("{m:?}")).filter(|m| m.contains("showOk") || m.contains("showAlert")).collect::<Vec<_>>();
            app.hold("k");
            assert!(answers().is_empty());
            let read = Agenda { has_source: true, classes: vec![], last_error };
            app.receive(Ok(read.clone()), false);
            assert!(answers().is_empty(), "an ordinary read is no answer");
            app.receive(Ok(read.clone()), true);
            let got = answers();
            assert!(got.len() == 1 && got[0].contains(answer), "{got:?}");
            app.receive(Ok(read), true);
            assert!(answers().is_empty());
        }
    }

    /// No text goes over the edge, the red mark or another text.
    fn check(svg: &str, mark: Option<(f64, f64)>, what: &str) {
        let attr = |tag: &str, k: &str| -> f64 { tag.split_once(&format!(" {k}=\"")).unwrap().1.split('"').next().unwrap().parse().unwrap() };
        // Left, right, top and bottom of each text.
        let mut boxes: Vec<_> = svg
            .split("<text")
            .skip(1)
            .map(|t| {
                let (tag, rest) = t.split_once('>').unwrap();
                let (x, y, size) = (attr(tag, "x"), attr(tag, "y"), attr(tag, "font-size"));
                let text = rest.split('<').next().unwrap();
                let width = size * text_width(text);
                let left = if tag.contains("\"end\"") { x - width } else if tag.contains("\"start\"") { x } else { x - width / 2.0 };
                assert!(size >= 12.0, "{text} is too small, {what}");
                (left, left + width, y - size * 0.72, y, text)
            })
            .collect();
        assert!(boxes.len() > 1 && boxes[0].3 <= 30.0 && boxes[1..].iter().all(|b| b.2 >= 30.0), "{boxes:?}, {what}");
        if let Some((x, y)) = mark {
            boxes.push((x - 9.0, x + 9.0, y - 9.0, y + 9.0, "the red mark"));
        }
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.0 >= 5.9 && a.1 <= 138.1 && a.3 <= 134.0, "{a:?} is outside, {what}");
            for b in &boxes[i + 1..] {
                assert!(a.1 <= b.0 || b.1 <= a.0 || a.3 <= b.2 || b.3 <= a.2, "{a:?} is on {b:?}, {what}");
            }
        }
    }

    #[test]
    fn usual_rooms_are_whole_in_a_day() {
        for n in 2..5 {
            for room in ["ICT_C2036", "AGO sh250", "AUR-C104", "QUA XVII", "EDU_K1022"] {
                let rows: Vec<Row> = (0..n).map(|_| Row { start: "10:15".into(), room: room.into(), name: "Kemia".into(), now: None }).collect();
                assert_eq!(day_rows(&rows).matches(&format!(">{room}<")).count(), n, "{room}, {n} classes");
            }
        }
    }

    #[test]
    fn days_are_drawn_inside_the_key() {
        for (room, name) in [("Educarium, Edu 2 (EDU2)", "Yhteiskuntatieteellinen tutkimusmenetelmä, luento"), ("AUR-C104", "Kemia"), ("", "Tutkimusmenetelmät")] {
            for (n, stale, fi, begins) in (1..9).flat_map(|n| [false, true].into_iter().flat_map(move |s| [false, true].into_iter().flat_map(move |f| [-600, 600, 86400].map(|b| (n, s, f, b))))) {
                let (deck, _sent) = Deck::unconnected();
                let classes = (0..n).map(|i| { let start = now_ts() + begins + i * 60; Class { title: name.into(), room: room.into(), location: room.into(), date: "2027-01-31".into(), day_label: if begins == 86400 { "Wednesday" } else { "Tomorrow" }.into(), far: begins == 86400, ..class(start, start + 3600) } }).collect();
                let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes, last_error: stale.then(|| "offline".into()) }), error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
                for first in ["day", "class"] {
                    app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": {"first": first, "lang": if fi { "fi" } else { "en" }}}}));
                    let svg = render_key(&app, &app.instances["k"]);
                    check(&svg, stale.then_some(TOP_LEFT), &format!("{n} times {name}, {first}, {begins}, {fi}"));
                    if first == "day" && n > 5 {
                        assert!(svg.contains(&format!(">+{}<", n - 4)));
                    }
                }
            }
        }
    }

    #[test]
    fn the_progress_bar_is_not_covered() {
        let num = |tag: &str, k: &str| -> f64 { tag.split_once(&format!(" {k}=\"")).unwrap().1.split('"').next().unwrap().parse().unwrap() };
        for name in ["Yhteiskuntatieteellinen tutkimusmenetelmä", "Psychology", "Kemia"] {
            for (stale, settings) in [false, true].into_iter().flat_map(|f| {
                [json!({}), json!({"room": "hidden"}), json!({"name": "full"}), json!({"large": "name"}), json!({"large": "name", "room": "hidden"})].map(|m| (f, m))
            }) {
                let (deck, _sent) = Deck::unconnected();
                let start = now_ts() - 1800;
                let classes = vec![Class { title: name.into(), room: "AGO sh250".into(), ..class(start, start + 3600) }];
                let mut app = App { deck, jobs: mpsc::channel().0, instances: HashMap::new(), agenda: Some(Agenda { has_source: true, classes, last_error: stale.then(|| "offline".into()) }), error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
                app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": settings}}));
                let svg = render_key(&app, &app.instances["k"]);
                check(&svg, stale.then(|| badge_place(&app, &app.instances["k"])), &format!("{name}, {settings}"));
                // Inside the frame, whose inner edge is at 5.5 and 138.5.
                let bar = svg.split("<rect").find(|t| t.contains("#37474f")).expect("no bar");
                assert!(num(bar, "x") > 5.5 && num(bar, "x") + num(bar, "width") < 138.5 && num(bar, "y") + num(bar, "height") < 138.5, "{bar}");
                // And under the text, with the parts of its letters that go below the line.
                for t in svg.split("<text").skip(1) {
                    assert!(num(t, "y") + num(t, "font-size") * 0.2 <= num(bar, "y"), "{t}, {settings}");
                }
            }
        }
    }

    #[test]
    fn colours_are_the_shared_ones() {
        for (old, new) in [("#ffb64d", "#ffbf56"), ("#56caff", "#60bfff"), ("#72deaa", "#6bdcca"), ("#c7a6ff", "#c2a2ff"), ("#ffffff", "#f4f7ff"), ("#ff716c", "#ff716c"), ("off", "off")] {
            assert_eq!(shared_colour(old), new);
            assert_eq!(shared_colour(new), new);
        }
        // What the page offers, and the usual ones here, are in it.
        let page = include_str!("../dev.deckplugins.nextclass.sdPlugin/pi/nextclass.html");
        for (id, usual) in [("today", "#ffbf56"), ("tomorrow", "#60bfff"), ("soon", "#ff716c"), ("ongoing", "#6bdcca")] {
            let list = page.split(&format!("id=\"{id}\">")).nth(1).unwrap().split("</select>").next().unwrap();
            assert!(list.contains(&format!("value=\"{usual}\" selected")), "{id}");
        }
    }

    #[test]
    fn long_names_are_drawn_inside_the_key() {
        for name in ["Yhteiskuntatieteellinen tutkimusmenetelmä", "Software Engineering Project Management", "Tutkimusmenetelmät", "Kemia"] {
            for (index, stale, settings) in [0, 1, 11].into_iter().flat_map(|i| [false, true].map(|f| (i, f))).flat_map(|(i, f)| {
                [
                    json!({"large": "name"}), json!({"large": "name", "name": "full"}), json!({"large": "name", "time": "below"}), json!({"large": "name", "time": "below", "room": "full"}),
                    json!({"large": "name", "time": "top"}), json!({"large": "name", "room": "hidden"}), json!({"large": "name", "time": "below", "room": "hidden"}),
                    json!({}), json!({"room": "full", "lang": "fi"}), json!({"room": "hidden"}), json!({"name": "full"}),
                ].map(|m| (i, f, m))
            }) {
                let (deck, _sent) = Deck::unconnected();
                let named = |start| Class { title: name.into(), room: "Educarium, Edu 2 (EDU2)".into(), ..class(start, start + 3600) };
                let mut app = App {
                    deck,
                    jobs: mpsc::channel().0,
                    instances: HashMap::new(),
                    agenda: Some(Agenda { has_source: true, classes: (0..12).map(|i| named(now_ts() + 86400 + i * 3600)).collect(), last_error: stale.then(|| "offline".into()) }),
                    error: None,
                    reads: 0,
                    last_fetch: None,
                    last_source: None,
                    woke_at: None,
                    waiting: Vec::new(),
            menus: Vec::new(),
                };
                app.handle_deck(json!({"event": "willAppear", "context": "k", "payload": {"controller": "Keypad", "settings": settings}}));
                app.instances.get_mut("k").unwrap().index = index;
                let svg = render_key(&app, &app.instances["k"]);
                check(&svg, stale.then(|| badge_place(&app, &app.instances["k"])), &format!("{settings}, {index}"));
            }
        }
    }

    #[test]
    fn waking_up_waits_for_the_network() {
        let ago = |s: u64| Instant::now().checked_sub(Duration::from_secs(s));
        let (deck, _sent) = Deck::unconnected();
        let (jobs, asked) = mpsc::channel();
        let failed = Agenda { has_source: true, classes: vec![], last_error: Some("offline?".into()) };
        // Read just now, so that only the wake-up gives a reason to read again.
        let mut app = App {
            deck,
            jobs,
            instances: HashMap::new(),
            agenda: Some(Agenda { last_error: None, ..failed.clone() }),
            error: None,
            reads: 0,
            last_fetch: Some(Instant::now()),
            last_source: Some(source_signature()),
            woke_at: None,
            waiting: Vec::new(),
            menus: Vec::new(),
        };
        let reads = || asked.try_iter().map(|j| matches!(j, Job::Fetch { .. })).collect::<Vec<_>>();
        app.tick();
        app.handle_deck(json!({"event": "systemDidWakeUp"}));
        assert_eq!(reads(), [false], "the saved timetable first");
        app.reads = 0;
        app.last_source = None; // a new day is no reason to hurry either
        app.tick();
        assert_eq!(reads(), Vec::<bool>::new());
        app.woke_at = ago(9);
        app.tick();
        assert_eq!(reads(), [true]);

        // A failure shows only when it lasts, and is tried again after a minute.
        app.reads = 0;
        app.agenda = Some(failed);
        app.last_source = Some(source_signature());
        assert!(!app.stale());
        app.tick();
        assert_eq!(reads(), Vec::<bool>::new());
        app.last_fetch = ago(61);
        app.tick();
        assert_eq!(reads(), [true]);
        app.woke_at = ago(121);
        assert!(app.stale());

        // Asking for a refresh shows a failure at once.
        app.handle_deck(json!({"event": "systemDidWakeUp"}));
        assert!(!app.stale());
        app.request(true);
        assert!(app.stale());

        // A missing program has nothing to do with the network.
        app.handle_deck(json!({"event": "systemDidWakeUp"}));
        app.error = Some("not installed".into());
        assert!(app.stale());
    }

    #[test]
    fn turning_while_pressed_is_not_a_press() {
        let (deck, _sent) = Deck::unconnected();
        let (jobs, asked) = mpsc::channel();
        let classes = (1..5).map(|i| class(now_ts() + i * 86400, now_ts() + i * 86400 + 3600)).collect();
        let mut app = App {
            deck,
            jobs,
            instances: HashMap::new(),
            agenda: Some(Agenda { has_source: true, classes, last_error: None }),
            error: None,
            reads: 0,
            last_fetch: None,
            last_source: None,
            woke_at: None,
            waiting: Vec::new(),
            menus: Vec::new(),
        };
        let mut send = |event: &str, ticks: i64| {
            app.handle_deck(json!({"event": event, "context": "d", "payload": {"controller": "Encoder", "settings": {}, "ticks": ticks}}));
            (app.instances["d"].index, asked.try_iter().count())
        };
        assert_eq!(send("willAppear", 0), (0, 0));
        // Only the turn counts, also when it ends on the first class.
        for (ticks, index) in [(2, 2), (-1, 1), (-1, 0)] {
            send("dialDown", 0);
            assert_eq!(send("dialRotate", ticks), (index, 0));
            assert_eq!(send("dialUp", 0), (index, 0));
        }
        // The next press works, also with a turn of 0 ticks: back to the first class, then a refresh.
        send("dialRotate", 2);
        for refreshes in [0, 1] {
            send("dialDown", 0);
            send("dialRotate", 0);
            assert_eq!(send("dialUp", 0), (0, refreshes));
        }
    }

    #[test]
    fn days_change_at_local_midnight() {
        // Finland's rule: summer time from the last Sunday of March to that of October.
        let day = |ts| day_number(ts, TimeZone::posix("EET-2EEST,M3.5.0/3,M10.5.0/4").unwrap()).unwrap();
        // The midnights around 28.3.2027 and 31.10.2027, days of 23 and 25 hours.
        for (midnight, hours) in [(1_806_184_800, 23), (1_824_930_000, 25)] {
            assert_eq!(day(midnight) - day(midnight - 1), 1);
            assert_eq!(day(midnight + hours * 3600 - 1), day(midnight));
            assert_eq!(day(midnight + hours * 3600), day(midnight) + 1);
        }
        assert_eq!(day_number(i64::MAX, TimeZone::UTC), None);
    }
    #[test]
    fn stale_badge_is_outside_the_logo() {
        let logo = idle_icon(44.0, 44.0, 56.0);
        let svg = stale_badge(format!("<svg><g>{logo}</g></svg>"), BOTTOM_LEFT);
        assert!(svg.find("#ef4444").unwrap() > svg.find("</svg>").unwrap());
        assert!(svg.ends_with("!</text></g></svg>"));
    }

    #[test]
    fn reminders(){
        let c=class(1704110400,1704114000);let s=json!({"lead":"30"});
        assert_eq!(reminder(&c,&s,c.start_ts-86400),Some("tomorrow"));
        assert_eq!(reminder(&c,&s,c.start_ts-3600),Some("today"));
        assert_eq!(reminder(&c,&s,c.start_ts-1800),Some("soon"));
        assert_eq!(reminder(&c,&s,c.start_ts),Some("ongoing"));
        assert_eq!(reminder(&c,&s,c.end_ts),None);
        assert_eq!(reminder(&c,&json!({"classColors":false}),c.start_ts),None);
    }
    #[test]
    fn source_signature_is_stable_until_something_changes(){
        let a = source_signature();
        assert_eq!(a.len(), 7);
        assert_eq!(a, source_signature());
    }

    #[test]
    fn the_files_are_found_like_todayclasses_does() {
        let files = |vars: &[(&str, &str)]| source_files(|name| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| v.into())).map(|p| p.display().to_string());
        let usual = ["/h/.cache/todayclasses/calendar.json", "/h/.local/share/todayclasses/hidden.json", "/h/.local/share/todayclasses/hidden-classes.json", "/h/.local/share/todayclasses/added.json", "/h/.config/todayclasses/config.toml"];
        assert_eq!(files(&[("HOME", "/h")]), usual);
        // Empty means not set.
        assert_eq!(files(&[("HOME", "/h"), ("XDG_CACHE_HOME", ""), ("XDG_CONFIG_HOME", ""), ("TODAYCLASSES_HOME", "")]), usual);
        assert_eq!(files(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/c")])[0], "/c/todayclasses/calendar.json");
        assert_eq!(files(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/c"), ("TODAYCLASSES_HOME", "/t")]), ["/t/calendar.json", "/t/hidden.json", "/t/hidden-classes.json", "/t/added.json", "/t/config.toml"]);
    }

    #[test]
    fn the_installed_program_comes_first() {
        let dir = std::env::temp_dir().join(format!("nextclass-find-{}", std::process::id()));
        let program = |at: &str, mode| {
            let f = dir.join(at).join("todayclasses");
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, "").unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
            f
        };
        let other = program("other", 0o755);
        let find = || find_in(&dir, Some(dir.join("other").into_os_string()));
        assert_eq!(find(), Some(other.clone()));
        program(".local/bin", 0o644); // not a program
        assert_eq!(find(), Some(other));
        let own = program(".local/bin", 0o755);
        assert_eq!(find(), Some(own));
        assert_eq!(find_in(&dir.join("empty"), Some("other:.".into())), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hanging_program_is_stopped() {
        let sh = |script: &str, ms| output_within(Command::new("/bin/sh").args(["-c", script]), Duration::from_millis(ms));
        let began = Instant::now();
        assert!(sh("exec sleep 30", 200).unwrap_err().contains("took too long"));
        assert!(began.elapsed() < Duration::from_secs(5));
        // More than fits in a pipe.
        assert_eq!(sh("head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2", 20_000).unwrap().stdout.len(), 300_000);
        assert!(output_within(&mut Command::new("/nowhere/x"), OFFLINE).unwrap_err().starts_with("could not run"));
        // What went wrong is said in JSON, on the other output than usual.
        let said = |script: &str| parse_output(&sh(script, 20_000).unwrap()).unwrap_err();
        assert_eq!(said(r#"echo '{"error":"config.toml is not valid"}'; exit 1"#), "config.toml is not valid");
        assert_eq!(said("echo broken >&2; exit 1"), "broken");
        assert_eq!(said("echo '{'"), "todayclasses gave no proper answer");
    }

    #[test]
    fn every_read_is_waited_for() {
        let (deck, _sent) = Deck::unconnected();
        let (jobs, asked) = mpsc::channel();
        let mut app = App { deck, jobs, instances: HashMap::new(), agenda: None, error: None, reads: 0, last_fetch: None, last_source: None, woke_at: None, waiting: Vec::new(), menus: Vec::new() };
        app.handle_deck(json!({"event": "systemDidWakeUp"}));
        app.request(true);
        app.woke_at = None;
        assert_eq!(asked.try_iter().count(), 2);
        app.receive(Ok(Agenda::default()), false);
        app.last_source = None; // something changed, while the refresh is still running
        app.tick();
        assert_eq!(asked.try_iter().count(), 0);
        app.receive(Ok(Agenda::default()), true);
        app.tick();
        assert_eq!(asked.try_iter().count(), 1);
    }

    #[test]
    fn pulse_breathes_each_second(){
        let c=class(10_000,13_000); let s=json!({"pulse":true,"lead":"30"});
        assert!(pulses(&c,&s,10_000-600));
        assert!(!pulses(&c,&s,10_000-3600));      // too early
        assert!(!pulses(&c,&s,10_100));           // already started
        assert!(!pulses(&c,&json!({"lead":"30"}),10_000-600));  // option off
        let seq:Vec<_>=(0..4).map(pulse_opacity).collect();
        assert_eq!(seq,["0.18","0.38","0.62","0.38"]);
        assert_eq!(pulse_opacity(4),pulse_opacity(0));
        assert_eq!(pulse_opacity(-1),pulse_opacity(3));
    }

    #[test]
    fn the_countdown_begins_when_chosen() {
        let c = Class { day_label: "Today".into(), start: "10:15".into(), ..class(10_000, 13_000) };
        let top = |mins: i64, s: Value| {
            let (line, _, phase, _) = header(&c, 10_000 - mins * 60, false, Times::Below, near(&s));
            (line, phase == Phase::Soon)
        };
        let t = |line: &str, soon| (line.to_string(), soon);
        assert_eq!((top(90, json!({})), top(91, json!({}))), (t("in 1 h 30 min", false), t("Today", false)));
        assert_eq!(top(40, json!({"countFrom": "30"})), t("Today", false));
        assert_eq!(top(170, json!({"countFrom": "180"})), t("in 2 h 50 min", false));
        // Without a countdown the colour still tells that it starts soon, and a class that is on says so.
        let never = json!({"countFrom": "0"});
        assert_eq!(top(10, never.clone()), t("Today", true));
        assert!(top(0, never).0.starts_with("Now"));
    }

    #[test]
    fn countdown_wording() {
        let usual = near(&Value::Null);
        let c = class(10_000, 10_000 + 90 * 60);
        assert_eq!(status(&c, 10_000 - 25 * 60, false, usual).0, "in 25 min");
        assert_eq!(status(&c, 10_000 - 25 * 60, true, usual).0, "25 min päästä");
        assert!(status(&c, 10_000 - 10 * 60, false, usual).1 == Phase::Soon);
        let (line, phase, p) = status(&c, 10_000 + 45 * 60, false, usual);
        assert_eq!(line, "Now · 45 min left");
        assert!(phase == Phase::Ongoing && (p - 50.0).abs() < 0.1);
        assert_eq!(status(&c, 10_000 - 5 * 3600, false, usual).0, "Today 10:15");
    }

    #[test]
    fn formats_rfc3339() {
        assert_eq!(rfc3339_utc(1797335400), "2026-12-15T11:50:00Z");
    }
}
