//! Minimal iCalendar (RFC 5545) reader: enough for timetable feeds.
//! Handles line folding, quoted parameters, TZID (IANA, Mozilla and common
//! Windows names), all-day events, RRULE/RDATE/EXDATE and RECURRENCE-ID overrides.

use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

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

/// Decodes HTML entities; twice, because some feeds double-encode (&amp;amp;).
pub fn decode_entities(s: &str) -> String {
    let once = decode_entities_once(s);
    if once.contains('&') && once != s { decode_entities_once(&once) } else { once }
}

fn clean_text(v: &str) -> String {
    let t = decode_entities(&unescape_text(v));
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_multiline(v: &str) -> String {
    let t = decode_entities(&unescape_text(v));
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
        if segs.len() >= take {
            if let Ok(tz) = segs[segs.len() - take..].join("/").parse::<Tz>() {
                return Some(tz);
            }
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
    if is_date || (v.len() == 8 && v.bytes().all(|b| b.is_ascii_digit())) {
        return NaiveDate::parse_from_str(&v[..v.len().min(8)], "%Y%m%d").ok().map(Stamp::Date);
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

/// ISO 8601 durations as used by iCalendar: [+-]P[nW][nD][T[nH][nM][nS]].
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
                total += match (unit, in_time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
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
                if v == "VEVENT" && stack.last().is_some_and(|s| s == "VCALENDAR") {
                    cur = Some(RawEvent::default());
                }
                stack.push(v);
            }
            "END" => {
                let v = p.value.trim().to_ascii_uppercase();
                if let Some(pos) = stack.iter().rposition(|s| *s == v) {
                    if v == "VEVENT" && pos == stack.len() - 1 {
                        if let Some(ev) = cur.take() {
                            cal.events.push(ev);
                        }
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
) -> Result<Vec<DateTime<Utc>>, String> {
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
    let res = set
        .after(from.with_timezone(&rrule::Tz::UTC))
        .before(to.with_timezone(&rrule::Tz::UTC))
        .all(u16::MAX);
    Ok(res.dates.into_iter().map(|d| d.with_timezone(&Utc)).collect())
}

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

pub struct Expanded {
    pub occurrences: Vec<Occurrence>,
    pub skipped: usize,
}

/// Expands all events into concrete occurrences overlapping [from, to).
pub fn expand(cal: &Calendar, fallback_tz: Tz, from: DateTime<Utc>, to: DateTime<Utc>) -> Expanded {
    let tz = cal.default_tz.unwrap_or(fallback_tz);
    let mut skipped = 0;
    let mut out: Vec<Occurrence> = Vec::new();

    // Instances replaced by RECURRENCE-ID overrides, per UID.
    let mut overridden: HashMap<&str, HashSet<InstanceKey>> = HashMap::new();
    for ev in &cal.events {
        if let Some(rid) = ev.recurrence_id.as_ref().and_then(|p| parse_stamp(p, tz)) {
            overridden.entry(ev.uid.as_str()).or_default().insert(key_of(&rid));
        }
    }

    let mut seen: HashSet<(String, String, i64)> = HashSet::new();
    for ev in &cal.events {
        let Some(start) = ev.dtstart.as_ref().and_then(|p| parse_stamp(p, tz)) else {
            skipped += 1;
            continue;
        };
        let end = ev.dtend.as_ref().and_then(|p| parse_stamp(p, tz));
        let dur = ev.duration.as_deref().and_then(parse_duration);
        let base = Occurrence {
            title: if ev.summary.is_empty() { "(untitled)".into() } else { ev.summary.clone() },
            location: ev.location.clone(),
            description: ev.description.chars().take(400).collect(),
            cancelled: ev.status == "CANCELLED",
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
                match expand_rrules(&start, &ev.rrules, lookback, to) {
                    Ok(list) => {
                        starts = list
                            .into_iter()
                            .map(|d| match start {
                                Stamp::Date(_) => Stamp::Date(d.date_naive()),
                                _ => Stamp::Utc(d.naive_utc()),
                            })
                            .collect();
                    }
                    Err(e) => {
                        eprintln!("todayclasses: recurrence of \"{}\" not understood ({e}); showing first session only", base.title);
                        skipped += 1;
                    }
                }
            }
            for p in &ev.rdates {
                starts.extend(parse_stamps(p, tz));
            }
            let mut excluded: HashSet<InstanceKey> = HashSet::new();
            let mut excluded_days: HashSet<NaiveDate> = HashSet::new();
            for p in &ev.exdates {
                for s in parse_stamps(p, tz) {
                    if let Stamp::Date(d) = s {
                        excluded_days.insert(d);
                    }
                    excluded.insert(key_of(&s));
                }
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

        for s in starts {
            let span = match s {
                Stamp::Date(d) => Span::AllDay { start: d, end: d + length },
                other => {
                    let st = other.instant().unwrap();
                    Span::Timed { start: st.timestamp(), end: (st + length).timestamp() }
                }
            };
            let occ = Occurrence { span, ..base.clone() };
            let (s_ts, e_ts) = occ.bounds(tz);
            let e_ts = e_ts.max(s_ts + 1);
            if e_ts <= from.timestamp() || s_ts >= to.timestamp() {
                continue;
            }
            // Some feeds repeat the same event; keep one copy.
            if !seen.insert((occ.title.clone(), occ.location.clone(), s_ts)) {
                continue;
            }
            out.push(occ);
        }
    }
    out.sort_by_key(|o| o.bounds(tz).0);
    Expanded { occurrences: out, skipped }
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
}
