//! Imports class times from the public Peppi study guides of the University of
//! Turku (opas.peppi.utu.fi) and Åbo Akademi (studiehandboken.abo.fi).
//!
//!   GET https://<host>/api/course/<id>?period=…               course name and code
//!   GET https://<host>/api/realizations/course/<id>?period=…  offerings with their sessions
//!
//! A course page without published sessions may point to the same course at the
//! other university (UTU courses taught by Åbo Akademi do); those links are followed.

use crate::added::{self, Session};
use crate::ics;
use crate::store;
use chrono::{Datelike, Utc};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

const HOSTS: &[(&str, &str)] = &[("opas.peppi.utu.fi", "UTU"), ("studiehandboken.abo.fi", "Åbo Akademi")];
const MAX_DEPTH: usize = 2;
/// Course pages looked at for one course. Each takes up to four requests.
const MAX_PAGES: usize = 5;
/// No new page is begun after this long, so that a slow server can't hold up everything.
const MAX_TIME: Duration = Duration::from_secs(40);

static COURSE_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://(studiehandboken\.abo\.fi|opas\.peppi\.utu\.fi)/(fi|en|sv)/(?:course|kurs|opintojakso)/([^/\s"<>)?#]+)/([0-9]+)/?(?:\?([^\s"<>)#]*))?"#).unwrap()
});
static PERIOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{4}$").unwrap());
static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());

#[derive(Debug, Clone, PartialEq)]
pub struct CourseLink {
    pub host: String,
    pub lang: String,
    pub code: String,
    pub id: String,
    pub period: Option<String>,
}

impl CourseLink {
    pub fn university(&self) -> &'static str {
        HOSTS.iter().find(|(h, _)| *h == self.host).map(|(_, u)| *u).unwrap_or("")
    }
    pub fn url(&self) -> String {
        let kind = match self.lang.as_str() {
            "fi" => "opintojakso",
            "sv" => "kurs",
            _ => "course",
        };
        let mut u = format!("https://{}/{}/{}/{}/{}", self.host, self.lang, kind, self.code, self.id);
        if let Some(p) = &self.period {
            u.push_str("?period=");
            u.push_str(p);
        }
        u
    }
}

pub fn parse_link(text: &str) -> Result<CourseLink, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("paste a course page link".into());
    }
    let t = t.strip_prefix("http://").map(|r| format!("https://{r}")).unwrap_or_else(|| t.to_string());
    let Some(c) = COURSE_LINK.captures(&t) else {
        if !HOSTS.iter().any(|(h, _)| t.contains(h)) {
            return Err("use a course link from the UTU (opas.peppi.utu.fi) or Åbo Akademi (studiehandboken.abo.fi) study guide".into());
        }
        return Err("open the course itself in the study guide and copy that link; it contains the course number (search and list pages do not work)".into());
    };
    let period = c.get(5).and_then(|q| {
        q.as_str().split('&').find_map(|kv| kv.strip_prefix("period=")).filter(|p| PERIOD.is_match(p)).map(str::to_string)
    });
    Ok(CourseLink { host: c[1].to_string(), lang: c[2].to_string(), code: c[3].to_string(), id: c[4].to_string(), period })
}

/// Localised text from {"valueFi": …, "valueEn": …, "valueSv": …}, preferring `lang`.
fn localized(v: &Value, lang: &str) -> String {
    let key = |l: &str| match l {
        "fi" => "valueFi",
        "sv" => "valueSv",
        _ => "valueEn",
    };
    for l in [lang, "en", "fi", "sv"] {
        if let Some(s) = v.get(key(l)).and_then(Value::as_str) {
            let s = clean(s);
            if !s.is_empty() {
                return s;
            }
        }
    }
    String::new()
}

fn clean(s: &str) -> String {
    let no_tags = TAGS.replace_all(s, " ");
    ics::printable(&ics::decode_entities(&no_tags)).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn academic_year(offset: i32) -> String {
    let now = Utc::now();
    let y = if now.month() >= 8 { now.year() } else { now.year() - 1 } + offset;
    format!("{y}-{}", y + 1)
}

fn get_json(link: &CourseLink, path: &str, period: &str) -> Result<Value, String> {
    let url = format!("https://{}/api/{path}?period={period}", link.host);
    let mut resp = store::http_agent()
        .get(&url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => "the study guide does not know this course (HTTP 404)".to_string(),
            ureq::Error::StatusCode(c) => format!("the study guide answered HTTP {c}"),
            ureq::Error::Timeout(_) => "the study guide did not answer in time".into(),
            ureq::Error::HostNotFound => "no internet connection".into(),
            ureq::Error::Io(io) if store::name_not_found(&io) => "no internet connection".into(),
            ureq::Error::ConnectionFailed => format!("cannot connect to {}", link.host),
            ureq::Error::Io(io) => store::network_error(&io, &link.host),
            other => format!("download failed: {other}"),
        })?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("download interrupted: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|_| "the study guide sent something unexpected".into())
}

#[derive(Debug, Clone, Serialize)]
pub struct Offering {
    pub realisation_id: String,
    pub code: String,
    /// Course name, used as the title in the agenda.
    pub course: String,
    /// Offering name, e.g. "English for Natural Sciences, Spring 2027, Group 6".
    pub name: String,
    pub university: String,
    pub teachers: Vec<String>,
    pub start_date: Option<i64>,
    pub end_date: Option<i64>,
    /// Sessions that have not ended yet.
    pub upcoming: usize,
    pub first: Option<i64>,
    pub last: Option<i64>,
    pub link: String,
    #[serde(skip)]
    pub sessions: Vec<Session>,
    /// Entries in the study guide that could not be read as class times.
    pub skipped: usize,
}

fn sessions_of(r: &Value, lang: &str) -> (Vec<Session>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0;
    // Structured times, when present.
    if let Some(list) = r.get("reservations").and_then(Value::as_array) {
        for x in list {
            let (Some(s), Some(e)) = (x.get("startTime").and_then(Value::as_i64), x.get("endTime").and_then(Value::as_i64)) else {
                skipped += 1;
                continue;
            };
            let (s, e) = (s / 1000, e / 1000);
            if !added::plausible(s, e) {
                skipped += 1;
                continue;
            }
            let loc = x.get("location").and_then(Value::as_str).map(clean).unwrap_or_default();
            out.push(Session { start: s, end: e, location: loc });
        }
    }
    // Otherwise the printed timetable, e.g. "Mon 11.01.2027 08:00-10:00 AGO sh245".
    if out.is_empty() {
        let entries = r.pointer("/reservationContent/content").and_then(Value::as_array).cloned().unwrap_or_default();
        for x in entries {
            let text = x.get("content").map(|c| localized(c, lang)).unwrap_or_default();
            match added::parse_line(&text, chrono_tz::Europe::Helsinki) {
                Ok(Some(s)) => out.push(s),
                Ok(None) => {}
                Err(_) => skipped += 1,
            }
        }
    }
    out.sort_by_key(|s| s.start);
    out.dedup();
    (out, skipped)
}

fn fetch_one(link: &CourseLink, period: &str, now: i64) -> Result<(Vec<Offering>, String), String> {
    let course = get_json(link, &format!("course/{}", link.id), period)?;
    let course_name = course.get("name").map(|n| localized(n, &link.lang)).unwrap_or_default();
    let reals = get_json(link, &format!("realizations/course/{}", link.id), period)?;
    let list = reals.as_array().cloned().unwrap_or_default();
    let mut offerings = Vec::new();
    for r in &list {
        let (sessions, skipped) = sessions_of(r, &link.lang);
        let code = r.get("code").and_then(Value::as_str).unwrap_or("").to_string();
        let name = r.get("name").map(|n| localized(n, &link.lang)).unwrap_or_default();
        offerings.push(Offering {
            realisation_id: r.get("realisationId").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default(),
            course: if course_name.is_empty() { name.clone() } else { course_name.clone() },
            name,
            code,
            university: link.university().to_string(),
            teachers: r.get("teachers").and_then(Value::as_array).map(|t| t.iter().filter_map(Value::as_str).map(clean).collect()).unwrap_or_default(),
            start_date: r.get("startDate").and_then(Value::as_i64).map(|t| t / 1000),
            end_date: r.get("endDate").and_then(Value::as_i64).map(|t| t / 1000),
            upcoming: sessions.iter().filter(|s| s.end > now).count(),
            first: sessions.first().map(|s| s.start),
            last: sessions.last().map(|s| s.end),
            link: link.url(),
            sessions,
            skipped,
        });
    }
    // Raw text, to look for links to the same course at the other university.
    let raw = format!("{course}\n{reals}");
    Ok((offerings, raw))
}

pub struct Found {
    pub offerings: Vec<Offering>,
    /// Every course page looked at, the pasted one first.
    pub checked: Vec<CourseLink>,
}

/// All published offerings of the course behind `link`, following references.
pub fn offerings(link_text: &str) -> Result<Found, String> {
    let start = parse_link(link_text)?;
    let now = Utc::now().timestamp();
    let began = Instant::now();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut queue = vec![(start.clone(), 0usize)];
    let mut found: Vec<Offering> = Vec::new();
    let mut first_error = None;
    let mut checked: Vec<CourseLink> = Vec::new();
    while let Some((link, depth)) = queue.pop() {
        if checked.len() >= MAX_PAGES || began.elapsed() > MAX_TIME {
            break;
        }
        if !seen.insert((link.host.clone(), link.id.clone())) {
            continue;
        }
        checked.push(link.clone());
        let periods = match &link.period {
            Some(p) => vec![p.clone(), academic_year(0)],
            None => vec![academic_year(0), academic_year(1)],
        };
        let mut raw_all = String::new();
        for period in periods {
            match fetch_one(&link, &period, now) {
                Ok((offs, raw)) => {
                    for o in offs {
                        if !found.iter().any(|f| f.realisation_id == o.realisation_id && f.university == o.university) {
                            found.push(o);
                        }
                    }
                    raw_all.push_str(&raw);
                    if found.iter().any(|o| o.upcoming > 0) {
                        break;
                    }
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        if depth < MAX_DEPTH && !found.iter().any(|o| o.upcoming > 0) {
            for c in COURSE_LINK.find_iter(&raw_all.replace("\\/", "/")) {
                if let Ok(l) = parse_link(c.as_str())
                    && (l.id != link.id || l.host != link.host) {
                        queue.push((l, depth + 1));
                    }
            }
        }
    }
    if found.is_empty()
        && let Some(e) = first_error {
            return Err(e);
        }
    found.sort_by_key(|o| (o.upcoming == 0, o.first.unwrap_or(i64::MAX)));
    Ok(Found { offerings: found, checked })
}

/// "Also checked the same course at Åbo Akademi (410304.0)." when references were followed.
pub fn also_checked(found: &Found) -> Option<String> {
    let others: Vec<String> = found.checked.iter().skip(1).map(|l| format!("{} ({})", l.university(), l.code)).collect();
    (!others.is_empty()).then(|| format!("Also checked the same course at {}.", others.join(", ")))
}

/// Picks an offering by realisation id or code (case-insensitive).
pub fn choose<'a>(offs: &'a [Offering], choice: Option<&str>) -> Result<&'a Offering, String> {
    let usable: Vec<&Offering> = offs.iter().filter(|o| o.upcoming > 0).collect();
    match choice {
        Some(c) => offs
            .iter()
            .find(|o| o.realisation_id == c || o.code.eq_ignore_ascii_case(c))
            .ok_or_else(|| format!("no offering \"{c}\" on this course page")),
        None if usable.len() == 1 => Ok(usable[0]),
        None if usable.is_empty() => Err(if offs.iter().any(|o| !o.sessions.is_empty()) {
            "all published classes of this course are already over".into()
        } else {
            "no published classes were found. Course start and end dates alone are not class times; paste the timetable instead".into()
        }),
        None => Err(format!(
            "this course has {} offerings with classes to come; choose one with --offering:\n{}",
            usable.len(),
            usable.iter().map(|o| format!("  {}  {} ({})", o.code, o.name, crate::changes::count(o.upcoming))).collect::<Vec<_>>().join("\n")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let l = parse_link(" https://opas.peppi.utu.fi/en/course/KIEN2318/100113?period=2024-2027 ").unwrap();
        assert_eq!((l.host.as_str(), l.lang.as_str(), l.code.as_str(), l.id.as_str()), ("opas.peppi.utu.fi", "en", "KIEN2318", "100113"));
        assert_eq!(l.period.as_deref(), Some("2024-2027"));
        assert_eq!(l.university(), "UTU");
        let a = parse_link("https://studiehandboken.abo.fi/sv/kurs/IT00AB12/4567/").unwrap();
        assert_eq!((a.university(), a.period.clone()), ("Åbo Akademi", None));
        assert_eq!(a.url(), "https://studiehandboken.abo.fi/sv/kurs/IT00AB12/4567");
        assert!(parse_link("https://opas.peppi.utu.fi/en/search?q=x").unwrap_err().contains("course itself"));
        assert!(parse_link("https://example.com/course/1/2").unwrap_err().contains("UTU"));
    }

    #[test]
    fn finds_references_in_course_text() {
        // As in UTU's page for ÅA__8798, which Åbo Akademi organises.
        let text = r#"{"valueEn":"The course is organised by Åbo Akademi.  [Course description.]( https://studiehandboken.abo.fi/sv/kurs/410304.0/1307?period=2024-2027)","links":"* [See ÅA's Study Guide](http://studiehandboken.abo.fi/en/course/410304.0/1307)"}"#;
        let found: Vec<CourseLink> = COURSE_LINK.find_iter(text).map(|m| parse_link(m.as_str()).unwrap()).collect();
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|l| l.host == "studiehandboken.abo.fi" && l.id == "1307" && l.code == "410304.0"));
        assert_eq!(found[0].period.as_deref(), Some("2024-2027"));
        let utu = parse_link("https://opas.peppi.utu.fi/fi/opintojakso/%C3%85A__8798/8629?period=2024-2027").unwrap();
        assert_eq!((utu.code.as_str(), utu.id.as_str()), ("%C3%85A__8798", "8629"));
    }

    #[test]
    fn printed_sessions_fallback() {
        let r: Value = serde_json::json!({
            "reservations": [],
            "reservationContent": {"content": [
                {"content": {"valueFi": "ma 11.01.2027 08:00-10:00 AGO sh245", "valueEn": "Mon 11.01.2027 08:00-10:00 AGO sh245"}},
                {"content": {"valueEn": "Lecture recordings online"}}
            ]}
        });
        let (s, skipped) = sessions_of(&r, "en");
        assert_eq!((s.len(), skipped), (1, 1));
        assert_eq!(s[0].location, "AGO sh245");
        // Times that no calendar has, and a class that ends before it starts.
        let odd = |a: i64, b: i64| serde_json::json!({"startTime": a, "endTime": b, "location": "R"});
        let r = serde_json::json!({"reservations": [odd(i64::MIN, i64::MAX), odd(1_800_000_000_000, 1_700_000_000_000), odd(1_800_000_000_000, 1_800_003_600_000)]});
        let (s, skipped) = sessions_of(&r, "en");
        assert_eq!((s.len(), skipped, s[0].start), (1, 2, 1_800_000_000));
    }
}
