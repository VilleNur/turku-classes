//! Courses added by hand: pasted timetables and study-guide course links.
//! Stored in ~/.local/share/todayclasses/added.json. A course deletes itself
//! after its final session; linked courses re-check the study guide every three hours.

use crate::ics::{self, Occurrence, Span};
use crate::store::{self, Paths, Why};
use chrono::{NaiveDate, NaiveTime};
use chrono_tz::Tz;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const LINK_RECHECK: i64 = 3 * 3600;
/// After a check that failed.
const LINK_RETRY: i64 = 3600;
/// Sooner when the timetable is opened.
const LINK_OPENED: i64 = 15 * 60;
/// By hand, or opened after a check that failed. Not each time, to go easy on the study guide.
const LINK_SOONEST: i64 = 60;
const MAX_LINES: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub start: i64,
    pub end: i64,
    #[serde(default)]
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddedCourse {
    pub id: String,
    pub title: String,
    /// "pasted" or "link"
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realisation_id: Option<String>,
    /// Offering code and name, e.g. "KIEN2318-3028 · Spring 2027, Group 6"
    #[serde(default)]
    pub offering: String,
    #[serde(default)]
    pub university: String,
    pub sessions: Vec<Session>,
    pub added: i64,
    /// Last time a linked course was checked against the study guide.
    #[serde(default)]
    pub checked: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_error: Option<String>,
}

/// Whether a class can have these times: it ends after it starts, before the year 4000.
pub fn plausible(start: i64, end: i64) -> bool {
    0 < start && start < end && end < 1 << 36
}

impl AddedCourse {
    pub fn remaining(&self, now: i64) -> usize {
        self.sessions.iter().filter(|s| s.end > now).count()
    }
    /// Whether a linked course should be checked against the study guide.
    pub fn is_due(&self, now: i64, why: Why) -> bool {
        let every = match (why, self.check_error.is_some()) {
            (Why::ByHand, _) | (Why::Opened, true) => LINK_SOONEST,
            (Why::Opened, false) => LINK_OPENED,
            (Why::Time, true) => LINK_RETRY,
            (Why::Time, false) => LINK_RECHECK,
        };
        // Later than now: the clock was wrong then.
        self.source == "link" && self.link.is_some() && (now - self.checked >= every || self.checked > now)
    }
    pub fn last_end(&self) -> i64 {
        self.sessions.iter().map(|s| s.end).max().unwrap_or(0)
    }
}

pub fn load(p: &Paths) -> Vec<AddedCourse> {
    std::fs::read(p.data.join("added.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(p: &Paths, list: &[AddedCourse]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    store::write_atomic(&p.data.join("added.json"), &bytes).map_err(|e| format!("could not save added courses: {e}"))
}

/// Loads, applies `change`, drops finished courses and saves, all under a lock.
pub fn modify<T>(p: &Paths, now: i64, change: impl FnOnce(&mut Vec<AddedCourse>) -> Result<T, String>) -> Result<T, String> {
    let _guard = store::lock(p, "added.lock", true).ok_or("could not lock the course list")?;
    let mut list = load(p);
    let out = change(&mut list)?;
    list.retain(|c| c.remaining(now) > 0);
    save(p, &list)?;
    Ok(out)
}

/// Removes finished courses; saves only if something changed.
pub fn prune(p: &Paths, now: i64) -> Vec<AddedCourse> {
    let list = load(p);
    if list.iter().all(|c| c.remaining(now) > 0) {
        return list;
    }
    modify(p, now, |_| Ok(())).ok();
    load(p)
}

pub fn occurrences(list: &[AddedCourse]) -> Vec<Occurrence> {
    let mut out = Vec::new();
    for c in list {
        let description = [c.university.as_str(), c.offering.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        for s in &c.sessions {
            out.push(Occurrence {
                title: c.title.clone(),
                location: s.location.clone(),
                description: description.clone(),
                cancelled: false,
                uid: c.id.clone(),
                span: Span::Timed { start: s.start, end: s.end },
            });
        }
    }
    out
}

pub fn short_id(prefix: &str, key: &str) -> String {
    format!("{prefix}-{:08x}", store::fingerprint(&key.to_lowercase()) as u32)
}

static LINE: LazyLock<Regex> = LazyLock::new(|| {
    // Optional weekday, d.m.yyyy, optional "klo"/"kl."/"at", h:mm-h:mm (also h.mm, en dash), optional room.
    Regex::new(r"^\s*(?:[^\d\s]+\.?,?\s+)?([0-9]{1,2})\.([0-9]{1,2})\.([0-9]{4})\s*,?\s+(?:(?i:klo|kl\.?|at)\s+)?([0-9]{1,2})[:.]([0-9]{2})\s*[-–—]\s*([0-9]{1,2})[:.]([0-9]{2})\s*,?\s*(.*?)\s*$").unwrap()
});

/// Parses one timetable line, e.g. "tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium".
pub fn parse_line(line: &str, tz: Tz) -> Result<Option<Session>, String> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let c = LINE.captures(t).ok_or("use date, start–end time and an optional room")?;
    let n = |i: usize| c[i].parse::<u32>().unwrap_or(u32::MAX);
    let date = NaiveDate::from_ymd_opt(n(3).min(9999) as i32, n(2), n(1)).ok_or("the date is invalid")?;
    let st = NaiveTime::from_hms_opt(n(4), n(5), 0).ok_or("the start time is invalid")?;
    let et = NaiveTime::from_hms_opt(n(6), n(7), 0).ok_or("the end time is invalid")?;
    if et <= st {
        return Err("the class must end after it starts".into());
    }
    let room = ics::printable(&ics::decode_entities(&c[8]));
    Ok(Some(Session {
        start: ics::local_to_utc(date.and_time(st), tz).timestamp(),
        end: ics::local_to_utc(date.and_time(et), tz).timestamp(),
        location: room.trim().to_string(),
    }))
}

pub fn parse_pasted(text: &str, tz: Tz) -> Result<Vec<Session>, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > MAX_LINES {
        return Err(format!("this timetable is too large (over {MAX_LINES} lines)"));
    }
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match parse_line(line, tz) {
            Ok(Some(s)) => {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
            Ok(None) => {}
            Err(e) => {
                return Err(format!(
                    "line {}: {e}. Example: tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium\n  → {}",
                    i + 1,
                    line.trim()
                ));
            }
        }
    }
    if out.is_empty() {
        return Err("paste at least one class, e.g. tis 01.09.2026 08:15-09:45 AUR-C104".into());
    }
    out.sort_by_key(|s| s.start);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn when_a_linked_course_is_checked() {
        let at = 1_000_000;
        let mut c = AddedCourse {
            id: "l-1".into(), title: "Course".into(), source: "link".into(), link: Some("https://example.org".into()), realisation_id: None, offering: String::new(),
            university: String::new(), sessions: vec![], added: at, checked: at, check_error: None,
        };
        // The first second when it is due: by itself, opened, by hand.
        let first = |c: &AddedCourse| [Why::Time, Why::Opened, Why::ByHand].map(|why| (0..20_000).find(|s| c.is_due(at + s, why)).unwrap());
        assert_eq!(first(&c), [3 * 3600, 900, 60]);
        c.check_error = Some("no internet connection".into());
        assert_eq!(first(&c), [3600, 60, 60]);
        assert!(c.is_due(at - 1, Why::Time)); // the clock was ahead
        c.source = "pasted".into();
        assert!(!c.is_due(at + 1_000_000, Why::ByHand));
    }

    #[test]
    fn pasted_lines() {
        let tz = chrono_tz::Europe::Helsinki;
        let text = "tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium\n\n\
                    Mon 11.01.2027 08:00–10:00 AGO sh245, Agora &amp; more\n\
                    5.1.2027 klo 12.15-14.00\n\
                    # comment\n\
                    mån 11.01.2027 08:00-10:00 AGO sh245, Agora &amp; more\n";
        let s = parse_pasted(text, tz).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].start, tz.with_ymd_and_hms(2026, 9, 1, 8, 15, 0).unwrap().timestamp());
        assert_eq!(s[0].location, "AUR-C104, Aurum Rhodium");
        assert_eq!(s[1].location, "");
        assert_eq!(s[2].location, "AGO sh245, Agora & more");
        let err = parse_pasted("01.09.2026 10:00-09:00", tz).unwrap_err();
        assert!(err.starts_with("line 1: the class must end"), "{err}");
        assert!(parse_pasted("hello", tz).unwrap_err().starts_with("line 1:"));
        assert!(parse_pasted("31.02.2026 10:00-11:00", tz).unwrap_err().contains("date is invalid"));
        // Digits of other scripts are digits too, but not here.
        assert!(parse_pasted("١٥.01.2027 10:15-12:00 R1", tz).unwrap_err().starts_with("line 1: use date"));
        assert_eq!(parse_pasted("15.1.2027 10:15-12:00 R\u{1b}[31m1", tz).unwrap()[0].location, "R[31m1");
    }
}
