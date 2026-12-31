//! Notices when classes are moved, added, cancelled or get another room.
//!
//! Every successful download is compared with the saved timetable. What changed waits in
//! ~/.cache/todayclasses/changes.json until a widget or the phone app has shown it.

use crate::ics::{Occurrence, Span, at};
use crate::store::{self, Paths};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Changes are listed for a week, but only announced while they are fresh.
const KEEP: i64 = 7 * 86400;
const ANNOUNCE: i64 = 86400;
/// A class that disappears and one that appears at most this far apart count as one moved class.
const MOVED_WITHIN: i64 = 7 * 86400;
const MAX_LINES: usize = 5;
/// More courses than this at once (a new term) become one notice.
const MAX_NOTICES: usize = 3;
/// A course with more changed classes than this isn't gone through class by class.
const MAX_CLASSES: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub at: i64,
    /// Id of the calendar, or [`crate::calendars::ADDED`]. Empty for those saved before version 3.1.
    #[serde(default)]
    pub calendar: String,
    pub course: String,
    pub summary: String,
    pub lines: Vec<String>,
    /// The classes that changed, as far as they are still in the timetable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<ClassChange>,
    /// The old name of a renamed course.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renamed_from: Option<String>,
    #[serde(default)]
    pub announced: bool,
}

/// One class that changed: when it begins now, when it did if that is something else, and what happened.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClassChange {
    pub start: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<i64>,
    pub line: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Notice {
    pub summary: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Slot {
    start: i64,
    end: i64,
    all_day: bool,
    room: String,
    cancelled: bool,
}

impl Slot {
    fn day(&self, tz: Tz) -> String {
        at(self.start, tz).format("%a %-d.%-m.").to_string()
    }
    fn hours(&self, tz: Tz) -> String {
        if self.all_day { "all day".into() } else { format!("{}–{}", at(self.start, tz).format("%H:%M"), at(self.end, tz).format("%H:%M")) }
    }
    fn when(&self, tz: Tz) -> String {
        format!("{} {}", self.day(tz), self.hours(tz))
    }
    fn with_room(&self, tz: Tz) -> String {
        if self.room.is_empty() { self.when(tz) } else { format!("{} · {}", self.when(tz), self.room) }
    }
}

type Courses = BTreeMap<String, Vec<Slot>>;

fn upcoming(occs: &[Occurrence], now: i64, horizon: i64, tz: Tz) -> Courses {
    let mut out = Courses::new();
    for o in occs {
        let (start, end) = o.bounds(tz);
        if start > now && start < horizon {
            let slot = Slot { start, end, all_day: matches!(o.span, Span::AllDay { .. }), room: o.location.trim().into(), cancelled: o.cancelled };
            out.entry(o.title.clone()).or_default().push(slot);
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| (a.start, a.end, &a.room).cmp(&(b.start, b.end, &b.room)));
    }
    out
}

/// Takes out pairs that `same` accepts and hands them to `found`.
fn pair(old: &mut Vec<Slot>, new: &mut Vec<Slot>, same: impl Fn(&Slot, &Slot) -> bool, mut found: impl FnMut(Slot, Slot)) {
    old.retain(|a| match new.iter().position(|b| same(a, b)) {
        Some(i) => {
            found(a.clone(), new.remove(i));
            false
        }
        None => true,
    });
}

/// What happened to one course: the text about each class, and the classes that are still there.
fn course_lines(mut old: Vec<Slot>, mut new: Vec<Slot>, tz: Tz) -> (Vec<String>, Vec<ClassChange>) {
    if old == new {
        return Default::default();
    }
    if old.len().max(new.len()) > MAX_CLASSES {
        return (vec![format!("{} before, {} now", count(old.len()), count(new.len()))], Vec::new());
    }
    // When the class begins, the text, and when it began before. None: it is gone.
    let mut out: Vec<(i64, String, Option<i64>)> = Vec::new();
    let same_time = |a: &Slot, b: &Slot| a.start == b.start && a.end == b.end;
    pair(&mut old, &mut new, |a, b| a == b, |_, _| ());
    pair(&mut old, &mut new, |a, b| same_time(a, b) && a.cancelled == b.cancelled, |a, b| {
        if !a.cancelled {
            let name = |r: &str| if r.is_empty() { "no room".to_string() } else { r.to_string() };
            out.push((b.start, format!("Room: {}, {} → {}", b.when(tz), name(&a.room), name(&b.room)), Some(a.start)));
        }
    });
    pair(&mut old, &mut new, same_time, |a, b| {
        out.push((b.start, format!("{}: {}", if b.cancelled { "Cancelled" } else { "Not cancelled after all" }, b.with_room(tz)), Some(a.start)));
    });
    // A cancelled class that disappears, or one that is only published as cancelled, is no news.
    old.retain(|s| !s.cancelled);
    new.retain(|s| !s.cancelled);
    // Moved: the closest pairs first.
    let mut pairs: Vec<(i64, usize, usize)> = (0..old.len())
        .flat_map(|i| (0..new.len()).map(move |j| (i, j)))
        .map(|(i, j)| ((old[i].start - new[j].start).abs(), i, j))
        .filter(|(gap, ..)| *gap <= MOVED_WITHIN)
        .collect();
    pairs.sort_unstable();
    let (mut old, mut new): (Vec<_>, Vec<_>) = (old.into_iter().map(Some).collect(), new.into_iter().map(Some).collect());
    for (_, i, j) in pairs {
        if old[i].is_none() || new[j].is_none() {
            continue;
        }
        let (Some(a), Some(b)) = (old[i].take(), new[j].take()) else { continue };
        let to = if a.day(tz) == b.day(tz) { b.hours(tz) } else { b.when(tz) };
        let room = if a.room == b.room || b.room.is_empty() { String::new() } else { format!(" · {}", b.room) };
        out.push((b.start, format!("Moved: {} → {to}{room}", a.when(tz)), Some(a.start)));
    }
    out.extend(old.iter().flatten().map(|s| (s.start, format!("Removed: {}", s.with_room(tz)), None)));
    out.extend(new.iter().flatten().map(|s| (s.start, format!("New: {}", s.with_room(tz)), Some(s.start))));
    out.sort();
    let classes = out.iter().filter_map(|(start, line, was)| was.map(|w| ClassChange { start: *start, was: Some(w).filter(|w| w != start), line: line.clone() })).collect();
    (out.into_iter().map(|(_, l, _)| l).collect(), classes)
}

pub fn count(n: usize) -> String {
    if n == 1 { "1 class".into() } else { format!("{n} classes") }
}

/// Compares two timetables. `horizon`: how far ahead the old one reached; later classes
/// only come into view as time passes and are not news.
pub fn compare(old: &[Occurrence], new: &[Occurrence], hidden: &BTreeSet<String>, now: i64, horizon: i64, tz: Tz) -> Vec<Change> {
    let known: BTreeSet<&str> = old.iter().map(|o| o.title.as_str()).collect();
    let (mut a, mut b) = (upcoming(old, now, horizon, tz), upcoming(new, now, horizon, tz));
    let mut out = Vec::new();
    let mut add = |course: &str, summary: String, mut lines: Vec<String>, classes: Vec<ClassChange>, renamed_from: Option<String>| {
        if lines.len() > MAX_LINES {
            let more = lines.len() - (MAX_LINES - 1);
            lines.truncate(MAX_LINES - 1);
            lines.push(format!("and {more} more"));
        }
        out.push(Change { at: now, calendar: String::new(), course: course.into(), summary, lines, classes, renamed_from, announced: false });
    };

    // The same class times under another name: a renamed course.
    let gone: Vec<String> = a.keys().filter(|t| !b.contains_key(*t) && !hidden.contains(*t)).cloned().collect();
    for title in gone {
        let times = |v: &[Slot]| v.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>();
        let to = b.iter().find(|(t, v)| !known.contains(t.as_str()) && times(v) == times(&a[&title])).map(|(t, _)| t.clone());
        if let Some(to) = to {
            add(&to, format!("Course renamed: {to}"), vec![format!("Before: {title}")], Vec::new(), Some(title.clone()));
            let slots = a.remove(&title).unwrap();
            a.insert(to, slots);
        }
    }

    let titles: BTreeSet<String> = a.keys().chain(b.keys()).filter(|t| !hidden.contains(*t)).cloned().collect();
    for t in titles {
        let (o, n) = (a.remove(&t).unwrap_or_default(), b.remove(&t).unwrap_or_default());
        if n.is_empty() && o.iter().any(|s| !s.cancelled) {
            add(&t, format!("Course removed: {t}"), vec![format!("{} gone, the next was {}", count(o.len()), o[0].when(tz))], Vec::new(), None);
        } else if !known.contains(t.as_str()) && o.is_empty() && n.iter().any(|s| !s.cancelled) {
            add(&t, format!("New course: {t}"), vec![format!("{}, the first is {}", count(n.len()), n[0].with_room(tz))], Vec::new(), None);
        } else {
            let (lines, classes) = course_lines(o, n, tz);
            if !lines.is_empty() {
                add(&t, format!("Timetable changed: {t}"), lines, classes, None);
            }
        }
    }
    out
}

fn load_from(p: &Paths) -> Vec<Change> {
    std::fs::read(p.cache.join("changes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(p: &Paths, list: &[Change]) {
    if let Ok(bytes) = serde_json::to_vec(list) {
        let _ = store::write_atomic(&p.cache.join("changes.json"), &bytes);
    }
}

/// The changes of the last week, oldest first.
pub fn recent(p: &Paths, now: i64) -> Vec<Change> {
    let mut list = load_from(p);
    list.retain(|c| c.at > now - KEEP);
    list
}

/// What was found at `start` or later, in a few words each: what a refresh by hand has brought.
pub fn since(p: &Paths, start: i64) -> Vec<String> {
    load_from(p).into_iter().filter(|c| c.at >= start).map(|c| c.summary).collect()
}

pub fn record(p: &Paths, new: Vec<Change>, now: i64) {
    if new.is_empty() {
        return;
    }
    let Some(_guard) = store::lock(p, "changes.lock", true) else { return };
    let mut list = recent(p, now);
    list.extend(new);
    save(p, &list);
}

/// Leaves out changes that no longer matter.
pub fn keep_only(p: &Paths, keep: impl Fn(&Change) -> bool) {
    let Some(_guard) = store::lock(p, "changes.lock", true) else { return };
    let mut list = load_from(p);
    let before = list.len();
    list.retain(keep);
    if list.len() < before {
        save(p, &list);
    }
}

fn notices(fresh: &[&Change]) -> Vec<Notice> {
    if fresh.len() <= MAX_NOTICES {
        return fresh.iter().map(|c| Notice { summary: c.summary.clone(), body: c.lines.join("\n") }).collect();
    }
    let mut lines: Vec<String> = fresh.iter().map(|c| c.summary.clone()).collect();
    if lines.len() > MAX_LINES + 3 {
        let more = lines.len() - (MAX_LINES + 2);
        lines.truncate(MAX_LINES + 2);
        lines.push(format!("and {more} more"));
    }
    vec![Notice { summary: format!("Timetable: {} changes", fresh.len()), body: lines.join("\n") }]
}

/// Announces fresh changes once, even with several widgets. If `show` fails, they stay for the next time.
pub fn announce(p: &Paths, now: i64, show: impl FnOnce(&[Notice]) -> bool) {
    let waiting = |c: &Change| !c.announced && c.at > now - ANNOUNCE;
    if !load_from(p).iter().any(waiting) {
        return;
    }
    let Some(_guard) = store::lock(p, "changes.lock", true) else { return };
    let mut list = recent(p, now);
    let mut fresh: Vec<&Change> = Vec::new();
    for c in list.iter().filter(|c| waiting(c)) {
        // Two calendars with the same course say the same.
        if !fresh.iter().any(|f| (f.at, &f.summary, &f.lines) == (c.at, &c.summary, &c.lines)) {
            fresh.push(c);
        }
    }
    if fresh.is_empty() || !show(&notices(&fresh)) {
        return;
    }
    list.iter_mut().for_each(|c| c.announced = true);
    save(p, &list);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    const TZ: Tz = chrono_tz::Europe::Helsinki;

    fn ts(x: &str) -> i64 {
        TZ.from_local_datetime(&chrono::NaiveDateTime::parse_from_str(x, "%Y-%m-%d %H:%M").unwrap()).unwrap().timestamp()
    }
    fn class(title: &str, day: &str, from: &str, to: &str, room: &str) -> Occurrence {
        let span = Span::Timed { start: ts(&format!("{day} {from}")), end: ts(&format!("{day} {to}")) };
        Occurrence { title: title.into(), location: room.into(), description: String::new(), cancelled: false, uid: String::new(), span }
    }
    fn diff(old: &[Occurrence], new: &[Occurrence]) -> Vec<(String, Vec<String>)> {
        compare(old, new, &["Hidden".to_string()].into(), ts("2027-01-10 12:00"), ts("2027-06-01 00:00"), TZ).into_iter().map(|c| (c.summary, c.lines)).collect()
    }

    #[test]
    fn says_what_happened() {
        let a = |d, f, t, r| class("Algebra", d, f, t, r);
        let old = [a("2027-01-15", "10:15", "12:00", "R1"), a("2027-01-22", "10:15", "12:00", "R1"), a("2027-01-29", "10:15", "12:00", "R1"), a("2027-02-05", "10:15", "12:00", "R1")];
        assert!(diff(&old, &old).is_empty());
        let one = |new: Occurrence| {
            let mut n = old.to_vec();
            n[0] = new;
            let mut d = diff(&old, &n);
            assert_eq!((d.len(), d[0].0.as_str(), d[0].1.len()), (1, "Timetable changed: Algebra", 1));
            d.remove(0).1.remove(0)
        };
        assert_eq!(one(a("2027-01-15", "12:15", "14:00", "R1")), "Moved: Fri 15.1. 10:15–12:00 → 12:15–14:00");
        assert_eq!(one(a("2027-01-18", "10:15", "12:00", "R2")), "Moved: Fri 15.1. 10:15–12:00 → Mon 18.1. 10:15–12:00 · R2");
        assert_eq!(one(a("2027-01-15", "10:15", "13:00", "R1")), "Moved: Fri 15.1. 10:15–12:00 → 10:15–13:00");
        assert_eq!(one(a("2027-01-15", "10:15", "12:00", "R2")), "Room: Fri 15.1. 10:15–12:00, R1 → R2");
        assert_eq!(one(Occurrence { cancelled: true, ..old[0].clone() }), "Cancelled: Fri 15.1. 10:15–12:00 · R1");
        assert_eq!(diff(&old, &old[1..])[0].1, ["Removed: Fri 15.1. 10:15–12:00 · R1"]);
        assert_eq!(diff(&old[1..], &old)[0].1, ["New: Fri 15.1. 10:15–12:00 · R1"]);
        assert_eq!(diff(&old, &[]), [("Course removed: Algebra".to_string(), vec!["4 classes gone, the next was Fri 15.1. 10:15–12:00".to_string()])]);
        assert_eq!(diff(&[], &old)[0], ("New course: Algebra".to_string(), vec!["4 classes, the first is Fri 15.1. 10:15–12:00 · R1".to_string()]));
        let renamed: Vec<_> = old.iter().map(|o| Occurrence { title: "Linear algebra".into(), ..o.clone() }).collect();
        assert_eq!(diff(&old, &renamed), [("Course renamed: Linear algebra".to_string(), vec!["Before: Algebra".to_string()])]);
    }

    #[test]
    fn says_which_class_changed() {
        let a = |d, r| class("Algebra", d, "10:15", "12:00", r);
        let at = |d: &str| ts(&format!("{d} 10:15"));
        let old = [a("2027-01-15", "R1"), a("2027-01-22", "R1"), a("2027-02-12", "R1")];
        let new = [a("2027-01-18", "R1"), a("2027-01-22", "R2"), a("2027-03-05", "R1")];
        let d = compare(&old, &new, &BTreeSet::new(), ts("2027-01-10 12:00"), ts("2027-06-01 00:00"), TZ);
        let seen: Vec<_> = d[0].classes.iter().map(|c| (c.start, c.was, c.line.split(':').next().unwrap())).collect();
        // The removed one is only in the text.
        assert_eq!(seen, [(at("2027-01-18"), Some(at("2027-01-15")), "Moved"), (at("2027-01-22"), None, "Room"), (at("2027-03-05"), None, "New")]);
        assert_eq!(d[0].lines.len(), 4);
        // Saved by version 3.1.
        let c: Change = serde_json::from_str(r#"{"at":1,"calendar":"1","course":"A","summary":"s","lines":[],"announced":true}"#).unwrap();
        assert!(c.classes.is_empty() && c.renamed_from.is_none());
    }

    #[test]
    fn stays_quiet_when_nothing_is_news() {
        let a = |t, d| class(t, d, "10:15", "12:00", "R1");
        // Over, hidden, or only now within reach of the 200 days.
        assert!(diff(&[a("Algebra", "2027-01-08")], &[]).is_empty());
        assert!(diff(&[a("Hidden", "2027-01-15")], &[]).is_empty());
        assert!(diff(&[], &[a("Hidden", "2027-01-15")]).is_empty());
        assert!(diff(&[], &[a("Algebra", "2027-06-04")]).is_empty());
        // A known course with nothing left gets a new class: not a new course.
        let d = diff(&[a("Algebra", "2027-01-08")], &[a("Algebra", "2027-01-08"), a("Algebra", "2027-01-15")]);
        assert_eq!(d[0].0, "Timetable changed: Algebra");
        // A cancelled class that disappears.
        let c = Occurrence { cancelled: true, ..a("Algebra", "2027-01-15") };
        assert!(diff(&[c, a("Algebra", "2027-01-22")], &[a("Algebra", "2027-01-22")]).is_empty());
    }

    #[test]
    fn long_lists_are_shortened_and_announced_once() {
        let days: Vec<_> = (11..29).map(|d| class("Algebra", &format!("2027-01-{d}"), "10:15", "12:00", "R1")).collect();
        let moved: Vec<_> = days.iter().map(|o| Occurrence { location: "R2".into(), ..o.clone() }).collect();
        let d = diff(&days, &moved);
        assert_eq!((d[0].1.len(), d[0].1[4].as_str()), (5, "and 14 more"));

        let dir = std::env::temp_dir().join(format!("todayclasses-changes-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        let c = |n: usize, at| Change { at, calendar: "1".into(), course: n.to_string(), summary: format!("New course: {n}"), lines: vec!["x".into()], classes: Vec::new(), renamed_from: None, announced: false };
        record(&p, (0..4).map(|n| c(n, 1_000_000)).collect(), 1_000_000);
        announce(&p, 1_000_060, |_| false); // could not be shown: kept
        let mut seen = 0;
        announce(&p, 1_000_060, |n| { seen = n.len(); assert_eq!(n[0].summary, "Timetable: 4 changes"); true });
        assert_eq!(seen, 1);
        announce(&p, 1_000_120, |_| panic!("twice"));
        record(&p, vec![c(9, 1_000_200)], 1_000_200);
        announce(&p, 1_000_200 + ANNOUNCE + 1, |_| panic!("too old"));
        assert_eq!(recent(&p, 1_000_300).len(), 5);
        assert_eq!((since(&p, 1_000_200), since(&p, 1_000_201).len()), (vec!["New course: 9".to_string()], 0), "what one refresh brought");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn huge_changes_are_quick() {
        let many = |n: usize, minute: i64| (0..n as i64).map(|i| {
            let start = ts("2027-01-15 08:00") + i * 3600 + minute * 60;
            Occurrence { title: "A".into(), location: String::new(), description: String::new(), cancelled: false, uid: String::new(), span: Span::Timed { start, end: start + 60 } }
        }).collect::<Vec<_>>();
        let began = std::time::Instant::now();
        assert_eq!(diff(&many(900, 0), &many(900, 5))[0].1[4], "and 896 more");
        assert_eq!(diff(&many(3000, 0), &many(2999, 5))[0].1, ["3000 classes before, 2999 classes now"]);
        assert!(diff(&many(3000, 0), &many(3000, 0)).is_empty());
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
    }
}
