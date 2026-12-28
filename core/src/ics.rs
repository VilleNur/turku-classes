//! Minimal iCalendar (RFC 5545) reader: enough for timetable feeds.
//! Handles line folding, quoted parameters, TZID (IANA, Mozilla and common
//! Windows names), all-day events, RRULE/RDATE/EXDATE, RECURRENCE-ID overrides and
//! several versions of one event (SEQUENCE). A calendar comes from outside, so nothing
//! in it may crash the program: what can't be read is reported as a [`Problem`].

use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Prop {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Prop {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

pub fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else if !line.trim().is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

pub fn parse_prop(line: &str) -> Option<Prop> {
    let mut in_quote = false;
    let mut colon = None;
    let mut seps = Vec::new();
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ';' if !in_quote => seps.push(i),
            ':' if !in_quote => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let head = &line[..colon];
    let mut parts = Vec::new();
    let mut start = 0;
    for &s in &seps {
        parts.push(&head[start..s]);
        start = s + 1;
    }
    parts.push(&head[start..]);
    let name = parts[0].trim().to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = parts[1..]
        .iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        })
        .collect();
    Some(Prop { name, params, value: line[colon + 1..].to_string() })
}

pub fn unescape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn decode_entities_once(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let end = after.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        if let Some(end) = end {
            let ent = &after[1..end];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = rep {
                out.push(ch);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

/// Without control characters, which could change how a terminal shows what follows.
pub fn printable(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

/// Decodes HTML entities; twice, because some feeds double-encode (&amp;amp;).
pub fn decode_entities(s: &str) -> String {
    let once = decode_entities_once(s);
    if once.contains('&') && once != s { decode_entities_once(&once) } else { once }
}

fn clean_text(v: &str) -> String {
    let t = printable(&decode_entities(&unescape_text(v)));
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_multiline(v: &str) -> String {
    let t = printable(&decode_entities(&unescape_text(v)));
    t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

const WINDOWS_ZONES: &[(&str, &str)] = &[
    ("FLE Standard Time", "Europe/Helsinki"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Romance Standard Time", "Europe/Paris"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Eastern Standard Time", "America/New_York"),
    ("Central Standard Time", "America/Chicago"),
    ("Mountain Standard Time", "America/Denver"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("China Standard Time", "Asia/Shanghai"),
    ("India Standard Time", "Asia/Kolkata"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("UTC", "UTC"),
    ("Coordinated Universal Time", "UTC"),
];

/// Resolves a TZID to an IANA zone. Accepts IANA names, Mozilla-style
/// prefixed names (/mozilla.org/.../Europe/Helsinki) and common Windows names.
pub fn resolve_tz(name: &str) -> Option<Tz> {
    let n = name.trim().trim_matches('"').trim_start_matches('/');
    if n.is_empty() {
        return None;
    }
    if let Ok(tz) = n.parse::<Tz>() {
        return Some(tz);
    }
    let segs: Vec<&str> = n.split('/').collect();
    for take in [3, 2] {
        if segs.len() >= take
            && let Ok(tz) = segs[segs.len() - take..].join("/").parse::<Tz>() {
                return Some(tz);
            }
    }
    for (win, iana) in WINDOWS_ZONES {
        if n.eq_ignore_ascii_case(win) {
            return iana.parse().ok();
        }
    }
    if n.contains("Helsinki") {
        return Some(chrono_tz::Europe::Helsinki);
    }
    None
}

/// The local time of a timestamp. One that no calendar has (beyond the year 9999) gives 1970, not a crash.
pub fn at(ts: i64, tz: Tz) -> DateTime<Tz> {
    let ts = if ts.unsigned_abs() < 1 << 38 { ts } else { 0 };
    tz.from_utc_datetime(&DateTime::from_timestamp(ts, 0).unwrap_or_default().naive_utc())
}

pub fn local_to_utc(n: NaiveDateTime, tz: Tz) -> DateTime<Utc> {
    let dt = match tz.from_local_datetime(&n) {
        LocalResult::Single(d) => d,
        LocalResult::Ambiguous(a, _) => a,
        // Inside a DST gap: shift forward an hour, like most calendar apps.
        LocalResult::None => tz
            .from_local_datetime(&(n + Duration::hours(1)))
            .earliest()
            .unwrap_or_else(|| tz.from_utc_datetime(&n)),
    };
    dt.with_timezone(&Utc)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stamp {
    Date(NaiveDate),
    Utc(NaiveDateTime),
    Zoned(NaiveDateTime, Tz),
}

impl Stamp {
    fn instant(&self) -> Option<DateTime<Utc>> {
        match *self {
            Stamp::Date(_) => None,
            Stamp::Utc(n) => Some(Utc.from_utc_datetime(&n)),
            Stamp::Zoned(n, tz) => Some(local_to_utc(n, tz)),
        }
    }
}

fn parse_stamp_value(v: &str, is_date: bool, tz: Tz) -> Option<Stamp> {
    let v = v.trim();
    if !v.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'T' | b'Z' | b'z')) {
        return None; // also a sign, which would allow years that can't be counted with
    }
    if is_date || (v.len() == 8 && v.bytes().all(|b| b.is_ascii_digit())) {
        return NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok().map(Stamp::Date);
    }
    let (body, utc) = match v.strip_suffix('Z').or_else(|| v.strip_suffix('z')) {
        Some(b) => (b, true),
        None => (v, false),
    };
    let n = NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M"))
        .ok()?;
    Some(if utc { Stamp::Utc(n) } else { Stamp::Zoned(n, tz) })
}

/// All values of a date/time property (EXDATE and RDATE may hold several).
fn parse_stamps(p: &Prop, default_tz: Tz) -> Vec<Stamp> {
    let is_date = p.param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE"));
    let tz = p.param("TZID").and_then(resolve_tz).unwrap_or(default_tz);
    p.value.split(',').filter_map(|v| parse_stamp_value(v, is_date, tz)).collect()
}

fn parse_stamp(p: &Prop, default_tz: Tz) -> Option<Stamp> {
    parse_stamps(p, default_tz).into_iter().next()
}

/// No class or holiday is longer; a longer one is a mistake.
const MAX_DAYS: i64 = 366;

/// ISO 8601 durations as used by iCalendar: [+-]P[nW][nD][T[nH][nM][nS]], up to a year.
pub fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (neg, s) = match s.as_bytes().first()? {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    let s = s.strip_prefix('P').or_else(|| s.strip_prefix('p'))?;
    let mut total = Duration::zero();
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c.to_ascii_uppercase() {
            'T' => in_time = true,
            d if d.is_ascii_digit() => num.push(d),
            unit => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                let part = match (unit, in_time) {
                    ('W', _) => Duration::try_weeks(n),
                    ('D', _) => Duration::try_days(n),
                    ('H', true) => Duration::try_hours(n),
                    ('M', true) => Duration::try_minutes(n),
                    ('S', true) => Duration::try_seconds(n),
                    _ => return None,
                };
                total = total.checked_add(&part?).filter(|t| *t <= Duration::days(MAX_DAYS))?;
            }
        }
    }
    Some(if neg { -total } else { total })
}

#[derive(Debug, Default, Clone)]
pub struct RawEvent {
    pub uid: String,
    pub summary: String,
    pub location: String,
    pub description: String,
    pub status: String,
    pub dtstart: Option<Prop>,
    pub dtend: Option<Prop>,
    pub duration: Option<String>,
    pub rrules: Vec<String>,
    pub exdates: Vec<Prop>,
    pub rdates: Vec<Prop>,
    pub recurrence_id: Option<Prop>,
    /// Which version of the event this is: a higher SEQUENCE replaces a lower one, then a later time.
    pub sequence: i64,
    pub stamp: Option<Prop>,
    pub modified: Option<Prop>,
    /// Its END:VEVENT is missing, so something may be lost.
    pub damaged: bool,
}

#[derive(Debug, Default)]
pub struct Calendar {
    pub events: Vec<RawEvent>,
    pub default_tz: Option<Tz>,
    pub is_calendar: bool,
    /// Reached its END:VCALENDAR, so it was not cut off on the way.
    pub complete: bool,
}

pub fn parse(text: &str) -> Calendar {
    let mut cal = Calendar::default();
    let mut stack: Vec<String> = Vec::new();
    let mut cur: Option<RawEvent> = None;
    for line in unfold(text.trim_start_matches('\u{feff}')) {
        let Some(p) = parse_prop(&line) else { continue };
        match p.name.as_str() {
            "BEGIN" => {
                let v = p.value.trim().to_ascii_uppercase();
                if v == "VCALENDAR" {
                    cal.is_calendar = true;
                    cal.complete = false;
                }
                if v == "VEVENT" && let Some(ev) = cur.take() {
                    cal.events.push(RawEvent { damaged: true, ..ev });
                    stack.truncate(stack.iter().rposition(|s| s == "VCALENDAR").map_or(0, |i| i + 1));
                }
                if v == "VEVENT" && stack.last().is_some_and(|s| s == "VCALENDAR") {
                    cur = Some(RawEvent::default());
                }
                stack.push(v);
            }
            "END" => {
                let v = p.value.trim().to_ascii_uppercase();
                if let Some(pos) = stack.iter().rposition(|s| *s == v) {
                    let whole = v == "VEVENT" && pos == stack.len() - 1;
                    if (v == "VEVENT" || v == "VCALENDAR") && let Some(ev) = cur.take() {
                        cal.events.push(RawEvent { damaged: !whole, ..ev });
                    }
                    stack.truncate(pos);
                    if v == "VCALENDAR" {
                        cal.complete = true;
                    }
                }
            }
            name => match stack.last().map(String::as_str) {
                Some("VCALENDAR") if name == "X-WR-TIMEZONE" => cal.default_tz = resolve_tz(&p.value),
                Some("VEVENT") => {
                    let Some(ev) = cur.as_mut() else { continue };
                    match name {
                        "UID" => ev.uid = p.value.trim().to_string(),
                        "SUMMARY" => ev.summary = clean_text(&p.value),
                        "LOCATION" => ev.location = clean_text(&p.value),
                        "DESCRIPTION" => ev.description = clean_multiline(&p.value),
                        "STATUS" => ev.status = p.value.trim().to_ascii_uppercase(),
                        "DTSTART" => ev.dtstart = Some(p),
                        "DTEND" => ev.dtend = Some(p),
                        "DURATION" => ev.duration = Some(p.value),
                        "RRULE" => ev.rrules.push(p.value.trim().to_string()),
                        "EXDATE" => ev.exdates.push(p),
                        "RDATE" => ev.rdates.push(p),
                        "RECURRENCE-ID" => ev.recurrence_id = Some(p),
                        "SEQUENCE" => ev.sequence = p.value.trim().parse().unwrap_or(0),
                        "DTSTAMP" => ev.stamp = Some(p),
                        "LAST-MODIFIED" => ev.modified = Some(p),
                        _ => {}
                    }
                }
                _ => {}
            },
        }
    }
    cal
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Span {
    Timed { start: i64, end: i64 },
    AllDay { start: NaiveDate, end: NaiveDate },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Occurrence {
    pub title: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub cancelled: bool,
    /// The event's UID, empty if it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uid: String,
    pub span: Span,
}

impl Occurrence {
    /// Start and end as UTC timestamps; all-day events use midnights in `tz`.
    pub fn bounds(&self, tz: Tz) -> (i64, i64) {
        match &self.span {
            Span::Timed { start, end } => (*start, *end),
            Span::AllDay { start, end } => {
                let s = local_to_utc(start.and_hms_opt(0, 0, 0).unwrap(), tz).timestamp();
                let e = local_to_utc(end.and_hms_opt(0, 0, 0).unwrap(), tz).timestamp();
                (s, e)
            }
        }
    }
}

/// Rewrites UNTIL to UTC, which the rrule crate requires when DTSTART has a zone.
fn normalize_rrule(rule: &str, start: &Stamp) -> String {
    rule.split(';')
        .map(|part| {
            let Some((k, v)) = part.split_once('=') else { return part.to_string() };
            if !k.trim().eq_ignore_ascii_case("UNTIL") {
                return part.to_string();
            }
            let v = v.trim();
            let tz = match start {
                Stamp::Zoned(_, tz) => *tz,
                _ => Tz::UTC,
            };
            let until = match parse_stamp_value(v, false, tz) {
                Some(Stamp::Date(d)) => match start {
                    // A date UNTIL includes that whole day.
                    Stamp::Date(_) => Some(Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())),
                    _ => Some(local_to_utc(d.and_hms_opt(23, 59, 59).unwrap(), tz)),
                },
                Some(s) => s.instant(),
                None => None,
            };
            match until {
                Some(u) => format!("UNTIL={}", u.format("%Y%m%dT%H%M%SZ")),
                None => part.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn expand_rrules(
    start: &Stamp,
    rules: &[String],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    deadline: Instant,
) -> Result<(Vec<DateTime<Utc>>, bool), String> {
    let dtstart = match start {
        Stamp::Date(d) => format!("DTSTART:{}T000000Z", d.format("%Y%m%d")),
        Stamp::Utc(n) => format!("DTSTART:{}Z", n.format("%Y%m%dT%H%M%S")),
        Stamp::Zoned(n, tz) => format!("DTSTART;TZID={}:{}", tz.name(), n.format("%Y%m%dT%H%M%S")),
    };
    let mut text = dtstart;
    for r in rules {
        text.push_str("\nRRULE:");
        text.push_str(&normalize_rrule(r, start));
    }
    let set: rrule::RRuleSet = text.parse().map_err(|e: rrule::RRuleError| e.to_string())?;
    // The library's own limit counts only dates between `from` and `to`, so an event that repeats
    // every second since the year 2000 would take minutes to get there.
    let mut out = Vec::new();
    for (steps, date) in set.limit().into_iter().enumerate() {
        let date = date.with_timezone(&Utc);
        if date > to {
            return Ok((out, false));
        }
        if steps >= MAX_STEPS || out.len() >= MAX_REPEATS || Instant::now() > deadline {
            return Ok((out, true));
        }
        if date >= from {
            out.push(date);
        }
    }
    // It ended: by its own rule, or because the library gave up looking for the next date.
    let ends = rules.iter().all(|r| r.to_ascii_uppercase().contains("COUNT=") || r.to_ascii_uppercase().contains("UNTIL="));
    Ok((out, !ends))
}

/// Most classes of one repeating event, and of a whole calendar, in the 200 days that are read.
const MAX_REPEATS: usize = 1000;
const MAX_OCCURRENCES: usize = 20_000;
/// Most dates to go through from the beginning of one repeating event: 50 years of days.
const MAX_STEPS: usize = 20_000;
/// Longest time for all repeating events of a calendar. An ordinary one takes milliseconds.
const MAX_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// Key that identifies one instance of a recurring event, for EXDATE and RECURRENCE-ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum InstanceKey {
    At(i64),
    Day(NaiveDate),
}

fn key_of(s: &Stamp) -> InstanceKey {
    match s {
        Stamp::Date(d) => InstanceKey::Day(*d),
        other => InstanceKey::At(other.instant().unwrap().timestamp()),
    }
}

/// An event that couldn't be read completely.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub uid: String,
    pub title: String,
    /// Some of its classes may be missing, not only details such as the end.
    pub lost: bool,
}

pub struct Expanded {
    pub occurrences: Vec<Occurrence>,
    pub problems: Vec<Problem>,
}

/// Which version of an event is newer. A cancellation is, if nothing else tells.
type Age = (i64, Option<i64>, Option<i64>, bool);

fn age(ev: &RawEvent, tz: Tz) -> Age {
    let time = |p: &Option<Prop>| p.as_ref().and_then(|p| parse_stamp(p, tz)).and_then(|s| s.instant()).map(|t| t.timestamp());
    (ev.sequence, time(&ev.stamp), time(&ev.modified), ev.status == "CANCELLED")
}

fn start_of(ev: &RawEvent, tz: Tz) -> Option<Stamp> {
    ev.dtstart.as_ref().and_then(|p| parse_stamp(p, tz))
}

/// The newest version of every event (RFC 5545, 3.8.7.4), whatever their order in the file.
///
/// Some feeds give all classes of a course the same UID. That shows when two events with the same
/// UID and SEQUENCE start at different times: then each start is an event of its own, because
/// showing an old time is better than losing a class.
fn newest_versions(events: &[RawEvent], tz: Tz) -> Vec<RawEvent> {
    let mut out = Vec::new();
    let mut groups: HashMap<(&str, Option<InstanceKey>), Vec<&RawEvent>> = HashMap::new();
    for ev in events {
        let instance = ev.recurrence_id.as_ref().map(|p| parse_stamp(p, tz).map(|s| key_of(&s)));
        match instance {
            _ if ev.uid.is_empty() => out.push(ev.clone()),
            Some(None) => out.push(ev.clone()), // of an unknown day
            _ => groups.entry((&ev.uid, instance.flatten())).or_default().push(ev),
        }
    }
    for group in groups.into_values() {
        let start = |ev: &RawEvent| start_of(ev, tz).map(|s| key_of(&s));
        let mut by_sequence: HashMap<i64, InstanceKey> = HashMap::new();
        let shared = group.iter().any(|ev| start(ev).is_some_and(|s| *by_sequence.entry(ev.sequence).or_insert(s.clone()) != s));
        if !shared {
            out.push(merge(group, tz));
            continue;
        }
        let mut by_start: HashMap<Option<InstanceKey>, Vec<&RawEvent>> = HashMap::new();
        group.into_iter().for_each(|ev| by_start.entry(start(ev)).or_default().push(ev));
        out.extend(by_start.into_values().map(|g| merge(g, tz)));
    }
    // A series that was cancelled later than one of its classes was moved.
    let gone: HashMap<String, i64> = out.iter().filter(|e| e.recurrence_id.is_none() && e.status == "CANCELLED" && !e.uid.is_empty()).map(|e| (e.uid.clone(), e.sequence)).collect();
    for ev in out.iter_mut().filter(|e| e.recurrence_id.is_some()) {
        if gone.get(&ev.uid).is_some_and(|s| *s > ev.sequence) {
            ev.status = "CANCELLED".into();
        }
    }
    out
}

/// The newest of `versions`, with what it lacks from the one before: a cancellation may have
/// only the UID, and an unreadable time is better shown as it was.
fn merge(mut versions: Vec<&RawEvent>, tz: Tz) -> RawEvent {
    let text = |e: &RawEvent| (e.summary.clone(), e.location.clone(), e.description.clone());
    versions.sort_by_key(|e| (age(e, tz), text(e)));
    let mut ev = versions.pop().unwrap().clone();
    let cancelled = ev.status == "CANCELLED";
    let Some(before) = versions.into_iter().rev().find(|e| start_of(e, tz).is_some()) else { return ev };
    if start_of(&ev, tz).is_none() {
        ev.damaged |= !(cancelled && ev.dtstart.is_none());
        let RawEvent { dtstart, dtend, duration, rrules, exdates, rdates, .. } = before.clone();
        ev = RawEvent { dtstart, dtend, duration, rrules, exdates, rdates, ..ev };
    } else if cancelled && ev.rrules.is_empty() && ev.rdates.is_empty() {
        let RawEvent { rrules, exdates, rdates, .. } = before.clone();
        ev = RawEvent { rrules, exdates, rdates, ..ev };
    }
    if cancelled && ev.summary.is_empty() {
        ev.summary = before.summary.clone();
        ev.location = before.location.clone();
    }
    ev
}

/// Expands all events into concrete occurrences overlapping [from, to).
pub fn expand(cal: &Calendar, fallback_tz: Tz, from: DateTime<Utc>, to: DateTime<Utc>) -> Expanded {
    let tz = cal.default_tz.unwrap_or(fallback_tz);
    let mut problems = Vec::new();
    let mut out: Vec<(Occurrence, Age)> = Vec::new();
    let events = newest_versions(&cal.events, tz);
    let deadline = Instant::now() + MAX_TIME;

    // Instances replaced by RECURRENCE-ID overrides, per UID.
    let mut overridden: HashMap<&str, HashSet<InstanceKey>> = HashMap::new();
    for ev in &events {
        if let Some(rid) = ev.recurrence_id.as_ref().and_then(|p| parse_stamp(p, tz)) {
            overridden.entry(ev.uid.as_str()).or_default().insert(key_of(&rid));
        }
    }

    let mut seen: HashMap<(String, String, i64), usize> = HashMap::new();
    for ev in &events {
        let mut lost = ev.damaged;
        let mut unclear = false;
        let dates = |list: &[Prop], bad: &mut bool| -> Vec<Stamp> {
            list.iter().flat_map(|p| {
                let found = parse_stamps(p, tz);
                *bad |= found.len() < p.value.split(',').count();
                found
            }).collect()
        };
        let problem = |lost| Problem { uid: ev.uid.clone(), title: ev.summary.clone(), lost };
        let Some(start) = start_of(ev, tz) else {
            problems.push(problem(true));
            continue;
        };
        let end = ev.dtend.as_ref().and_then(|p| parse_stamp(p, tz));
        let dur = ev.duration.as_deref().and_then(parse_duration);
        unclear |= (ev.dtend.is_some() && end.is_none()) || (ev.duration.is_some() && dur.is_none());
        lost |= ev.recurrence_id.as_ref().is_some_and(|p| parse_stamp(p, tz).is_none());
        let base = Occurrence {
            title: if ev.summary.is_empty() { "(untitled)".into() } else { ev.summary.clone() },
            location: ev.location.clone(),
            description: ev.description.chars().take(400).collect(),
            cancelled: ev.status == "CANCELLED",
            uid: ev.uid.clone(),
            span: Span::Timed { start: 0, end: 0 },
        };

        // Length of one instance.
        let length = match (&start, &end) {
            (Stamp::Date(s), Some(Stamp::Date(e))) => Duration::days((*e - *s).num_days().max(1)),
            (Stamp::Date(_), _) => dur.filter(|d| *d >= Duration::days(1)).unwrap_or(Duration::days(1)),
            (s, Some(e)) if !matches!(e, Stamp::Date(_)) => {
                (e.instant().unwrap() - s.instant().unwrap()).max(Duration::zero())
            }
            _ => dur.unwrap_or(Duration::zero()).max(Duration::zero()),
        };

        // Instance start points.
        let mut starts: Vec<Stamp> = Vec::new();
        let recurring = ev.recurrence_id.is_none() && (!ev.rrules.is_empty() || !ev.rdates.is_empty());
        if recurring {
            starts.push(start);
            if !ev.rrules.is_empty() {
                let lookback = from - length - Duration::days(1);
                match expand_rrules(&start, &ev.rrules, lookback, to, deadline) {
                    Ok((list, limited)) => {
                        lost |= limited;
                        starts = list
                            .into_iter()
                            .map(|d| match start {
                                Stamp::Date(_) => Stamp::Date(d.date_naive()),
                                _ => Stamp::Utc(d.naive_utc()),
                            })
                            .collect();
                    }
                    Err(_) => lost = true, // the first session is still shown
                }
            }
            starts.extend(dates(&ev.rdates, &mut lost));
            let mut excluded: HashSet<InstanceKey> = HashSet::new();
            let mut excluded_days: HashSet<NaiveDate> = HashSet::new();
            for s in dates(&ev.exdates, &mut unclear) {
                if let Stamp::Date(d) = s {
                    excluded_days.insert(d);
                }
                excluded.insert(key_of(&s));
            }
            if let Some(o) = overridden.get(ev.uid.as_str()) {
                excluded.extend(o.iter().cloned());
            }
            starts.retain(|s| {
                let k = key_of(s);
                if excluded.contains(&k) {
                    return false;
                }
                match s {
                    Stamp::Date(_) => true,
                    other => {
                        let local = other.instant().unwrap().with_timezone(&tz).date_naive();
                        !excluded_days.contains(&local)
                    }
                }
            });
        } else {
            starts.push(start);
        }

        let age = age(ev, tz);
        for s in starts {
            let span = match s {
                Stamp::Date(d) => d.checked_add_signed(length).map(|end| Span::AllDay { start: d, end }),
                other => {
                    let st = other.instant().unwrap();
                    st.checked_add_signed(length).map(|end| Span::Timed { start: st.timestamp(), end: end.timestamp() })
                }
            };
            let Some(span) = span else {
                lost = true;
                continue;
            };
            let occ = Occurrence { span, ..base.clone() };
            let (s_ts, e_ts) = occ.bounds(tz);
            let e_ts = e_ts.max(s_ts + 1);
            if e_ts <= from.timestamp() || s_ts >= to.timestamp() {
                continue;
            }
            if out.len() >= MAX_OCCURRENCES {
                lost = true;
                break;
            }
            // Some feeds repeat the same event; keep one copy, and the same one whatever their order.
            match seen.entry((occ.title.clone(), occ.location.clone(), s_ts)) {
                Entry::Vacant(v) => {
                    v.insert(out.len());
                    out.push((occ, age));
                }
                Entry::Occupied(at) => {
                    let (old, old_age) = &mut out[*at.get()];
                    // Two events of their own: one still takes place. Else two versions of one.
                    let own = !old.uid.is_empty() && !occ.uid.is_empty() && old.uid != occ.uid;
                    let rank = |o: &Occurrence, a: Age| (own && !o.cancelled, if own { Age::default() } else { a }, o.bounds(tz).1, o.description.clone(), o.uid.clone());
                    if rank(&occ, age) > rank(old, *old_age) {
                        (*old, *old_age) = (occ, age);
                    }
                }
            }
        }
        if lost || unclear {
            problems.push(problem(lost));
        }
    }
    let mut occurrences: Vec<Occurrence> = out.into_iter().map(|(o, _)| o).collect();
    occurrences.sort_by_cached_key(|o| (o.bounds(tz), o.title.clone(), o.location.clone()));
    Expanded { occurrences, problems }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_and_params() {
        let lines = unfold("SUMMARY:Hello\r\n  world\r\nLOCATION;LANGUAGE=\"fi:x\":A;B\r\n");
        assert_eq!(lines[0], "SUMMARY:Hello world");
        let p = parse_prop(&lines[1]).unwrap();
        assert_eq!(p.param("language"), Some("fi:x"));
        assert_eq!(p.value, "A;B");
    }

    #[test]
    fn entities_and_escapes() {
        assert_eq!(clean_text("R&amp;D\\, lab &#228; &amp;amp; x"), "R&D, lab ä & x");
        assert_eq!(decode_entities("AT&T rocks"), "AT&T rocks");
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(parse_duration("P1W"), Some(Duration::days(7)));
        assert_eq!(parse_duration("-P1DT2H"), Some(-Duration::hours(26)));
    }

    #[test]
    fn zones() {
        assert_eq!(resolve_tz("FLE Standard Time"), Some(chrono_tz::Europe::Helsinki));
        assert_eq!(resolve_tz("/mozilla.org/20050126_1/Europe/Helsinki"), Some(chrono_tz::Europe::Helsinki));
        assert_eq!(resolve_tz("America/Argentina/Buenos_Aires").map(|t| t.name()), Some("America/Argentina/Buenos_Aires"));
    }

    fn when(x: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(x).unwrap().with_timezone(&Utc)
    }
    /// Reads events between 1 January and 1 July 2027 as "title day.month hour:minute", with "-" before cancelled ones.
    fn read(events: &[&str]) -> (Vec<String>, Vec<Problem>) {
        let text = events.iter().map(|e| format!("BEGIN:VEVENT\n{e}\nEND:VEVENT\n")).collect::<String>();
        let tz = chrono_tz::Europe::Helsinki;
        let x = expand(&parse(&format!("BEGIN:VCALENDAR\n{text}END:VCALENDAR\n")), tz, when("2027-01-01T00:00:00Z"), when("2027-07-01T00:00:00Z"));
        let show = |o: &Occurrence| format!("{}{} {}", if o.cancelled { "-" } else { "" }, o.title, at(o.bounds(tz).0, tz).format("%d.%m %H:%M"));
        (x.occurrences.iter().map(show).collect(), x.problems)
    }
    /// The same in both orders, without problems.
    fn both_ways(events: &[&str], want: &[&str]) {
        let mut turned = events.to_vec();
        turned.reverse();
        for list in [events.to_vec(), turned] {
            assert_eq!(read(&list), (want.iter().map(|s| s.to_string()).collect(), vec![]), "{list:#?}");
        }
    }

    #[test]
    fn the_newest_version_counts_in_any_order() {
        let first = "UID:1\nSEQUENCE:0\nSUMMARY:A\nDTSTART:20270112T080000\nDURATION:PT1H";
        let off = "UID:1\nSEQUENCE:1\nSTATUS:CANCELLED\nSUMMARY:A\nDTSTART:20270112T080000\nDURATION:PT1H";
        both_ways(&[first, off], &["-A 12.01 08:00"]);
        // On again, moved, and moved twice.
        both_ways(&[first, off, &first.replace("SEQUENCE:0", "SEQUENCE:2")], &["A 12.01 08:00"]);
        let moved = "UID:1\nSEQUENCE:3\nSUMMARY:A\nDTSTART:20270113T100000\nDURATION:PT1H";
        both_ways(&[first, moved], &["A 13.01 10:00"]);
        both_ways(&[first, off, moved], &["A 13.01 10:00"]);
        // Without SEQUENCE the times tell, and without them a cancellation is the later one.
        let stamped = |t: &str, more: &str| format!("UID:1\nDTSTAMP:{t}\nSUMMARY:A\nDTSTART:20270112T080000{more}");
        both_ways(&[&stamped("20270101T080000Z", ""), &stamped("20270102T080000Z", "\nSTATUS:CANCELLED")], &["-A 12.01 08:00"]);
        both_ways(&[&stamped("20270103T080000Z", ""), &stamped("20270102T080000Z", "\nSTATUS:CANCELLED")], &["A 12.01 08:00"]);
        both_ways(&["UID:1\nSUMMARY:A\nDTSTART:20270112T080000", "UID:1\nSUMMARY:A\nDTSTART:20270112T080000\nSTATUS:CANCELLED"], &["-A 12.01 08:00"]);
        both_ways(&["SUMMARY:A\nDTSTART:20270112T080000", "SUMMARY:A\nDTSTART:20270112T080000\nSTATUS:CANCELLED"], &["-A 12.01 08:00"]);
        // A cancellation may have only the UID.
        both_ways(&[first, "UID:1\nSEQUENCE:1\nSTATUS:CANCELLED"], &["-A 12.01 08:00"]);
    }

    #[test]
    fn separate_events_stay_separate() {
        // One UID for all classes of a course.
        both_ways(&["UID:c\nSUMMARY:A\nDTSTART:20270112T080000", "UID:c\nSUMMARY:A\nDTSTART:20270119T080000", "UID:c\nSEQUENCE:2\nSUMMARY:A\nDTSTART:20270126T080000"],
            &["A 12.01 08:00", "A 19.01 08:00", "A 26.01 08:00"]);
        // A cancelled class, and a new event in its place.
        both_ways(&["UID:1\nSEQUENCE:9\nSTATUS:CANCELLED\nSUMMARY:A\nDTSTART:20270112T080000", "UID:2\nSUMMARY:A\nDTSTART:20270112T080000"], &["A 12.01 08:00"]);
        // The same class twice, and two groups in different rooms.
        both_ways(&["UID:1\nSUMMARY:A\nDTSTART:20270112T080000", "UID:2\nSUMMARY:A\nDTSTART:20270112T080000"], &["A 12.01 08:00"]);
        both_ways(&["UID:1\nSUMMARY:A\nLOCATION:R1\nDTSTART:20270112T080000", "UID:2\nSUMMARY:A\nLOCATION:R2\nDTSTART:20270112T080000"], &["A 12.01 08:00", "A 12.01 08:00"]);
    }

    #[test]
    fn single_classes_of_a_series_change() {
        let series = "UID:s\nSUMMARY:S\nDTSTART:20270316T100000\nDURATION:PT1H\nRRULE:FREQ=WEEKLY;COUNT=4";
        // Summer time starts on 28 March; the class stays at ten.
        both_ways(&[series], &["S 16.03 10:00", "S 23.03 10:00", "S 30.03 10:00", "S 06.04 10:00"]);
        let one = |seq, more: &str| format!("UID:s\nSEQUENCE:{seq}\nRECURRENCE-ID:20270330T100000\nSUMMARY:S\n{more}");
        let (moved, off) = (one(1, "DTSTART:20270331T120000"), one(2, "DTSTART:20270330T100000\nSTATUS:CANCELLED"));
        both_ways(&[series, &moved], &["S 16.03 10:00", "S 23.03 10:00", "S 31.03 12:00", "S 06.04 10:00"]);
        both_ways(&[series, &moved, &off], &["S 16.03 10:00", "S 23.03 10:00", "-S 30.03 10:00", "S 06.04 10:00"]);
        // The whole series cancelled, also the class that had moved.
        both_ways(&[series, &moved, "UID:s\nSEQUENCE:5\nSTATUS:CANCELLED\nSUMMARY:S\nDTSTART:20270316T100000\nDURATION:PT1H"],
            &["-S 16.03 10:00", "-S 23.03 10:00", "-S 31.03 12:00", "-S 06.04 10:00"]);
    }

    #[test]
    fn clocks_change_in_helsinki() {
        // 28 March 2027: 03:30 doesn't exist. 31 October 2027: 03:30 comes twice.
        let utc = |x: &str| local_to_utc(NaiveDateTime::parse_from_str(x, "%Y-%m-%d %H:%M").unwrap(), chrono_tz::Europe::Helsinki).to_rfc3339();
        assert_eq!(utc("2027-03-27 08:00"), "2027-03-27T06:00:00+00:00");
        assert_eq!(utc("2027-03-28 03:30"), "2027-03-28T01:30:00+00:00");
        assert_eq!(utc("2027-03-29 08:00"), "2027-03-29T05:00:00+00:00");
        assert_eq!(utc("2027-10-31 03:30"), "2027-10-31T00:30:00+00:00");
    }

    #[test]
    fn broken_events_never_crash() {
        let ok = "UID:ok\nSUMMARY:Ok\nDTSTART:20270112T080000";
        for (bad, lost, shown) in [
            ("DTSTART;VALUE=DATE:2027ä1ö1", true, false),
            ("DTSTART:äöäö", true, false),
            ("DTSTART:+2621421231T000000", true, false),
            ("X:none", true, false),
            ("DTSTART:20270113T080000\nDURATION:P9999999999999999W", false, true),
            ("DTSTART:20270113T080000\nDURATION:PT9000000000000000S", false, true),
            ("DTSTART:20270113T080000\nDURATION:PT9000000000000S", false, true),
            ("DTSTART:20270113T080000\nDURATION:P300DT9000000H", false, true),
            ("DTSTART:20270113T080000\nDTEND:soon", false, true),
            ("DTSTART:20270113T080000\nRRULE:FREQ=SOMETIMES", true, true),
            ("DTSTART:20270113T080000\nRDATE:later", true, true),
        ] {
            let (got, problems) = read(&[ok, &format!("UID:bad\nSUMMARY:Bad\n{bad}")]);
            assert_eq!(got.len(), 1 + shown as usize, "{bad}");
            assert_eq!(problems, [Problem { uid: "bad".into(), title: "Bad".into(), lost }], "{bad}");
        }
        assert_eq!(parse_duration("P366D"), Some(Duration::days(366)));
        assert_eq!((parse_duration("P367D"), parse_duration("PT")), (None, Some(Duration::zero())));
        // An unreadable new version: the old time is shown, and it is said.
        let (got, problems) = read(&["UID:1\nSUMMARY:A\nDTSTART:20270112T080000", "UID:1\nSEQUENCE:1\nSUMMARY:A\nDTSTART:x"]);
        assert_eq!((got, problems.len()), (vec!["A 12.01 08:00".to_string()], 1));
        // An event without its end.
        let cal = parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nBEGIN:VEVENT\nUID:2\nEND:VEVENT\nBEGIN:VEVENT\nUID:3\nEND:VCALENDAR\n");
        assert_eq!(cal.events.iter().map(|e| (e.uid.as_str(), e.damaged)).collect::<Vec<_>>(), [("1", true), ("2", false), ("3", true)]);
        // Endless repeating takes neither long nor much memory.
        for rule in ["FREQ=SECONDLY", "FREQ=MINUTELY", "FREQ=DAILY;BYMONTHDAY=31;BYMONTH=2"] {
            let (got, problems) = read(&[&format!("UID:1\nSUMMARY:A\nDTSTART:20000101T080000\nRRULE:{rule}")]);
            assert!(got.len() <= 1000 && problems.len() == 1, "{rule}: {} {problems:?}", got.len());
        }
        assert_eq!(at(i64::MAX, Tz::UTC).timestamp(), 0);
        assert_eq!(clean_text("a\u{1b}[31mb\u{9b}c"), "a[31mbc");
    }
}
