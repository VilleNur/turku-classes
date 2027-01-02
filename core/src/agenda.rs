//! Turns cached sessions into the day-by-day agenda the widget and terminal show.

use crate::ics::{Occurrence, Span, at};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use crate::marks::{Mark, Marks};
use crate::{names, rooms};

pub const MAX_DAYS: usize = 5;

/// From this many days ahead a bare weekday name would sound like the coming week.
pub const FAR_DAYS: i64 = 7;

/// The most days the week view shows at once, and how far ahead it can start.
pub const MAX_SCHEDULE: i64 = 7;
pub const MAX_FROM: i64 = 400;

/// One calendar, or the courses added by hand.
#[derive(Debug, Default)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub colour: String,
    pub mine: bool,
    pub hidden: BTreeSet<String>,
    pub occurrences: Vec<Occurrence>,
    /// What changed lately, by course and start.
    pub changes: HashMap<(String, i64), String>,
    pub important: Rc<Marks>,
    /// Single hidden classes. `hidden` has whole courses.
    pub hidden_classes: Rc<Marks>,
}

impl Source {
    fn hides_class(&self, o: &Occurrence, start: i64) -> bool {
        self.hidden_classes.contains(&Mark { title: o.title.clone(), start })
    }
    fn hides(&self, o: &Occurrence, tz: Tz) -> bool {
        self.hidden.contains(&o.title) || (!self.hidden_classes.is_empty() && self.hides_class(o, o.bounds(tz).0))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub title: String,
    pub location: String,
    /// The location in short: "AGO sh250"
    pub room: String,
    pub description: String,
    pub start_ts: i64,
    pub end_ts: i64,
    /// "08:15"; empty for all-day sessions.
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub cancelled: bool,
    pub ongoing: bool,
    /// The user's own class; others are only shown.
    pub mine: bool,
    /// Names of the calendars it is in, and those of their colours that are set.
    pub calendars: Vec<String>,
    pub colours: Vec<String>,
    pub calendar_ids: Vec<String>,
    /// What changed about it in the last week: "Moved: …"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub change: String,
    /// Marked by the user.
    pub important: bool,
    /// Only here because hidden ones were asked for: the class, its course or both are hidden.
    pub hidden: bool,
    pub course_hidden: bool,
    pub class_hidden: bool,
}

#[derive(Debug, Serialize)]
pub struct Day {
    pub date: String,
    pub weekday: String,
    /// "Today", "Tomorrow" or the weekday name.
    pub label: String,
    /// "Today · 15.12."; from a week ahead "Friday · 15.1.2027 · in 19 days", with the year only when it is another one
    pub heading: String,
    /// Calendar days from today.
    pub days_away: i64,
    /// A week or more ahead: shown with its date and in another color.
    pub far: bool,
    pub items: Vec<Item>,
}

/// A class in the week view, with its place on that day in minutes from midnight (0 to 1440).
#[derive(Debug, Serialize)]
pub struct Slot {
    #[serde(flatten)]
    pub item: Item,
    /// The title without the course code, as the boxes are small.
    pub name: String,
    pub from_min: u32,
    pub to_min: u32,
}

#[derive(Debug, Serialize)]
pub struct ScheduleDay {
    pub date: String,
    pub weekday: String,
    pub label: String,
    pub days_away: i64,
    pub weekend: bool,
    pub items: Vec<Slot>,
}

/// A day with classes, other than cancelled ones.
#[derive(Debug, Serialize)]
pub struct Later {
    pub date: String,
    pub weekday: String,
    pub days_away: i64,
}

/// The week view: every day from the first to the last, also empty ones, with finished classes too.
#[derive(Debug, Serialize)]
pub struct Schedule {
    pub today: String,
    /// Days from today to the first day.
    pub from: i64,
    /// The time now, in minutes from midnight.
    pub now_min: u32,
    pub days: Vec<ScheduleDay>,
    /// The first day with classes from today on, so that the week view can say when there are none before it.
    pub next: Option<Later>,
    /// The first one after the days shown.
    pub later: Option<Later>,
}

#[derive(Debug, Serialize)]
pub struct Course {
    pub title: String,
    /// Id and name of the calendar it is in.
    pub calendar: String,
    pub calendar_name: String,
    pub hidden: bool,
    pub sessions: usize,
    pub next_ts: i64,
    /// "subscription", "pasted" or "link"
    pub origin: String,
    /// Set for added courses, for removing them.
    pub added_id: Option<String>,
    /// Why the last check of an added course failed.
    pub check_error: Option<String>,
}

fn hm(ts: i64, tz: Tz) -> String {
    at(ts, tz).format("%H:%M").to_string()
}

fn local_date(ts: i64, tz: Tz) -> NaiveDate {
    at(ts, tz).date_naive()
}

/// Adds a class to a day. The same class from another calendar becomes one with both colours.
fn put(day: &mut Vec<Item>, item: Item) {
    let same = |i: &Item| {
        (i.start_ts, i.end_ts, i.all_day, i.cancelled) == (item.start_ts, item.end_ts, item.all_day, item.cancelled)
            && i.title == item.title
            && i.location == item.location
            && i.hidden == item.hidden
            && !i.calendars.contains(&item.calendars[0])
    };
    match day.iter_mut().find(|i| same(i)) {
        Some(i) => {
            i.mine |= item.mine;
            i.calendars.extend(item.calendars);
            i.colours.extend(item.colours);
            i.calendar_ids.extend(item.calendar_ids);
            i.course_hidden |= item.course_hidden;
            i.class_hidden |= item.class_hidden;
            if i.change.is_empty() {
                i.change = item.change;
            }
        }
        None => day.push(item),
    }
}

fn item_of(source: &Source, o: &Occurrence, now_ts: i64, tz: Tz) -> Item {
    let (s, e) = o.bounds(tz);
    let all_day = matches!(o.span, Span::AllDay { .. });
    Item {
        title: o.title.clone(),
        location: o.location.clone(),
        room: rooms::short(&o.location),
        description: o.description.clone(),
        start_ts: s,
        end_ts: e,
        start: if all_day { String::new() } else { hm(s, tz) },
        end: if all_day { String::new() } else { hm(e, tz) },
        all_day,
        cancelled: o.cancelled,
        ongoing: !all_day && s <= now_ts && now_ts < e,
        mine: source.mine,
        calendars: vec![source.name.clone()],
        colours: Some(source.colour.clone()).filter(|c| !c.is_empty()).into_iter().collect(),
        calendar_ids: vec![source.id.clone()],
        change: source.changes.get(&(o.title.clone(), s)).cloned().unwrap_or_default(),
        important: source.important.contains(&Mark { title: o.title.clone(), start: s }),
        hidden: source.hidden.contains(&o.title) || source.hides_class(o, s),
        course_hidden: source.hidden.contains(&o.title),
        class_hidden: source.hides_class(o, s),
    }
}

fn short_names(sources: &[Source]) -> HashMap<&str, String> {
    let titles: BTreeSet<&str> = sources.iter().flat_map(|s| &s.occurrences).map(|o| o.title.as_str()).collect();
    names::short(&titles)
}

/// The titles that are shorter without their course codes, and what they become. The same as in the week view.
pub fn names(sources: &[Source]) -> BTreeMap<&str, String> {
    short_names(sources).into_iter().filter(|(title, name)| title != name).collect()
}

/// All-day ones first, then by time, the user's own before others'.
fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| (!a.all_day, a.start_ts, !a.mine, &a.title).cmp(&(!b.all_day, b.start_ts, !b.mine, &b.title)));
}

fn weekday(date: NaiveDate) -> String {
    date.format("%A").to_string()
}

/// "15.1.", or "15.1.2027" when that isn't the year of `today`.
pub fn short_date(date: NaiveDate, today: NaiveDate) -> String {
    date.format(if date.year() == today.year() { "%-d.%-m." } else { "%-d.%-m.%Y" }).to_string()
}

fn label(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        _ => weekday(date),
    }
}

/// Up to `max_days` days that still have unfinished, visible sessions.
/// With `only_mine`, just the user's own classes that take place at a time: an exam week or cancelled
/// days would otherwise use up the days, and hide the next class. With `all`, hidden ones too.
pub fn build_days(sources: &[Source], only_mine: bool, all: bool, now: DateTime<Utc>, tz: Tz, max_days: usize) -> Vec<Day> {
    let now_ts = now.timestamp();
    let today = now.with_timezone(&tz).date_naive();
    let mut by_day: BTreeMap<NaiveDate, Vec<Item>> = BTreeMap::new();

    let classes = sources.iter().filter(|s| s.mine || !only_mine).flat_map(|s| s.occurrences.iter().map(move |o| (s, o)));
    for (source, o) in classes {
        if !all && source.hides(o, tz) || only_mine && (o.cancelled || matches!(o.span, Span::AllDay { .. })) {
            continue;
        }
        let (s, e) = o.bounds(tz);
        if e <= now_ts {
            continue;
        }
        let item = item_of(source, o, now_ts, tz);
        match &o.span {
            Span::AllDay { start, end } => {
                let mut d = (*start).max(today);
                let mut n = 0;
                while d < *end && n < 14 {
                    put(by_day.entry(d).or_default(), item.clone());
                    d += Duration::days(1);
                    n += 1;
                }
            }
            Span::Timed { .. } => put(by_day.entry(local_date(s, tz).max(today)).or_default(), item),
        }
    }

    by_day
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .take(max_days)
        .map(|(date, mut items)| {
            sort(&mut items);
            let days_away = (date - today).num_days();
            let far = days_away >= FAR_DAYS;
            let label = label(date, today);
            Day {
                date: date.format("%Y-%m-%d").to_string(),
                heading: format!("{label} · {}{}", short_date(date, today), if far { format!(" · in {days_away} days") } else { String::new() }),
                days_away,
                far,
                weekday: weekday(date),
                label,
                items,
            }
        })
        .collect()
}

/// The first and last day of a class. One that ends at midnight is not on the next day.
fn dates(o: &Occurrence, tz: Tz) -> (NaiveDate, NaiveDate) {
    let (first, last) = match &o.span {
        Span::AllDay { start, end } => (*start, *end - Duration::days(1)),
        Span::Timed { start, end } => (local_date(*start, tz), local_date((*end - 1).max(*start), tz)),
    };
    (first, last.max(first))
}

/// The days that the week view opens with: from today, or if they have no classes, from the first day that has.
pub fn next_schedule(sources: &[Source], all: bool, now: DateTime<Utc>, tz: Tz, count: i64) -> Schedule {
    let s = build_schedule(sources, all, now, tz, 0, count);
    match &s.later {
        Some(l) if s.days.iter().all(|d| d.items.is_empty()) => build_schedule(sources, all, now, tz, l.days_away, count),
        _ => s,
    }
}

/// The `count` days that begin `from` days from today, for the week view. With `all`, hidden classes too.
pub fn build_schedule(sources: &[Source], all: bool, now: DateTime<Utc>, tz: Tz, from: i64, count: i64) -> Schedule {
    let here = now.with_timezone(&tz);
    let today = here.date_naive();
    let first = today + Duration::days(from);
    let after = first + Duration::days(count);
    let mut by_day: BTreeMap<NaiveDate, Vec<Item>> = first.iter_days().take(count as usize).map(|d| (d, Vec::new())).collect();
    let (mut next, mut later): (Option<NaiveDate>, Option<NaiveDate>) = (None, None);
    let first_of = |found: Option<NaiveDate>, d: NaiveDate| Some(found.map_or(d, |f| f.min(d)));

    for source in sources {
        for o in source.occurrences.iter().filter(|o| all || !source.hides(o, tz)) {
            let (start, end) = dates(o, tz);
            if end >= today && !o.cancelled {
                next = first_of(next, start.max(today));
            }
            if start >= after {
                if o.cancelled {
                    continue;
                }
                later = first_of(later, start);
            } else if end >= first {
                let item = item_of(source, o, now.timestamp(), tz);
                for (_, items) in by_day.range_mut(start.max(first)..=end) {
                    put(items, item.clone());
                }
            }
        }
    }

    let minute = |ts: i64, date: NaiveDate| {
        let t = at(ts, tz);
        match t.date_naive().cmp(&date) {
            Ordering::Less => 0,
            Ordering::Equal => t.hour() * 60 + t.minute(),
            Ordering::Greater => 1440,
        }
    };
    let short = short_names(sources);
    let days = by_day.into_iter().map(|(date, mut items)| {
        sort(&mut items);
        ScheduleDay {
            date: date.format("%Y-%m-%d").to_string(),
            weekday: weekday(date),
            label: label(date, today),
            days_away: (date - today).num_days(),
            weekend: matches!(date.weekday(), Weekday::Sat | Weekday::Sun),
            items: items.into_iter().map(|i| Slot { name: short[i.title.as_str()].clone(), from_min: minute(i.start_ts, date), to_min: minute(i.end_ts, date), item: i }).collect(),
        }
    });
    let day = |d: NaiveDate| Later { date: d.format("%Y-%m-%d").to_string(), weekday: weekday(d), days_away: (d - today).num_days() };
    Schedule {
        today: today.format("%Y-%m-%d").to_string(),
        from,
        now_min: here.hour() * 60 + here.minute(),
        days: days.collect(),
        next: next.map(day),
        later: later.map(day),
    }
}

/// A hidden course or a single hidden class that the user could bring back.
#[derive(Debug, Serialize)]
pub struct HiddenEntry {
    pub title: String,
    /// The whole course, and not only the class that begins at `start_ts`.
    pub course: bool,
    /// The calendars where the course is hidden.
    pub calendar_ids: Vec<String>,
    /// Classes left.
    pub sessions: usize,
    /// The class, or the next one of the course.
    pub start_ts: i64,
    pub date: String,
    pub weekday: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub room: String,
}

/// Everything hidden that is not over yet: the courses by name, then the single classes by time.
pub fn hidden_list(sources: &[Source], now: DateTime<Utc>, tz: Tz) -> Vec<HiddenEntry> {
    let mut courses: BTreeMap<String, HiddenEntry> = BTreeMap::new();
    let mut classes: BTreeMap<(i64, String), HiddenEntry> = BTreeMap::new();
    for source in sources {
        for o in &source.occurrences {
            let (s, e) = o.bounds(tz);
            let (whole, single) = (source.hidden.contains(&o.title), source.hides_class(o, s));
            if e <= now.timestamp() || !(whole || single) {
                continue;
            }
            let item = item_of(source, o, now.timestamp(), tz);
            let day = at(s, tz).date_naive();
            let entry = |course| HiddenEntry {
                title: o.title.clone(),
                course,
                calendar_ids: vec![source.id.clone()],
                sessions: 1,
                start_ts: s,
                date: day.format("%Y-%m-%d").to_string(),
                weekday: weekday(day),
                start: item.start.clone(),
                end: item.end.clone(),
                all_day: item.all_day,
                room: item.room.clone(),
            };
            if single {
                classes.entry((s, o.title.clone())).or_insert_with(|| entry(false));
            }
            if !whole {
                continue;
            }
            match courses.get_mut(&o.title) {
                None => drop(courses.insert(o.title.clone(), entry(true))),
                Some(c) => {
                    let mut new = entry(true);
                    new.calendar_ids = std::mem::take(&mut c.calendar_ids);
                    // The same course in another calendar has the same classes, so only one calendar counts.
                    new.sessions = c.sessions + usize::from(new.calendar_ids[0] == source.id);
                    if !new.calendar_ids.contains(&source.id) {
                        new.calendar_ids.push(source.id.clone());
                    }
                    if s < c.start_ts {
                        *c = new;
                    } else {
                        (c.calendar_ids, c.sessions) = (new.calendar_ids, new.sessions);
                    }
                }
            }
        }
    }
    let mut out: Vec<HiddenEntry> = courses.into_values().collect();
    out.sort_by_key(|c| c.title.to_lowercase());
    out.extend(classes.into_values());
    out
}

/// Every course title with unfinished sessions, hidden or not, calendar by calendar.
pub fn courses(sources: &[Source], now: DateTime<Utc>, tz: Tz) -> Vec<Course> {
    let now_ts = now.timestamp();
    let mut all = Vec::new();
    for source in sources {
        let mut map: HashMap<&str, (usize, i64)> = HashMap::new();
        for o in &source.occurrences {
            let (s, e) = o.bounds(tz);
            if e <= now_ts || o.cancelled {
                continue;
            }
            let entry = map.entry(&o.title).or_insert((0, s));
            entry.0 += 1;
            entry.1 = entry.1.min(s);
        }
        let mut out: Vec<Course> = map
            .into_iter()
            .map(|(t, (n, next))| Course {
                title: t.to_string(),
                calendar: source.id.clone(),
                calendar_name: source.name.clone(),
                hidden: source.hidden.contains(t),
                sessions: n,
                next_ts: next,
                origin: "subscription".into(),
                added_id: None,
                check_error: None,
            })
            .collect();
        out.sort_by_key(|c| c.title.to_lowercase());
        all.extend(out);
    }
    all
}

/// The user's own ongoing session, or the next one to start (cancelled and all-day ones excluded).
pub fn next_item(days: &[Day]) -> Option<&Item> {
    days.iter().flat_map(|d| &d.items).filter(|i| i.mine && !i.cancelled && !i.all_day).min_by_key(|i| (!i.ongoing, i.start_ts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn timed(title: &str, s: &str, e: &str) -> Occurrence {
        let p = |x: &str| {
            let n = chrono::NaiveDateTime::parse_from_str(x, "%Y-%m-%d %H:%M").unwrap();
            chrono_tz::Europe::Helsinki.from_local_datetime(&n).unwrap().timestamp()
        };
        Occurrence { title: title.into(), location: "R1".into(), description: String::new(), cancelled: false, uid: String::new(), span: Span::Timed { start: p(s), end: p(e) } }
    }

    fn source(id: &str, mine: bool, colour: &str, occurrences: Vec<Occurrence>) -> Source {
        Source { id: id.into(), name: format!("Calendar {id}"), colour: colour.into(), mine, occurrences, ..Source::default() }
    }

    #[test]
    fn hides_finished_and_empty_days() {
        let tz = chrono_tz::Europe::Helsinki;
        let now = tz.with_ymd_and_hms(2026, 12, 15, 12, 0, 0).unwrap().with_timezone(&Utc);
        let occs = vec![
            timed("Done", "2026-12-15 08:00", "2026-12-15 10:00"),
            timed("Now", "2026-12-15 11:00", "2026-12-15 13:00"),
            timed("Later", "2026-12-18 09:00", "2026-12-18 10:00"),
        ];
        let days = build_days(&[source("1", true, "", occs.clone())], false, false, now, tz, 5);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].heading, "Today · 15.12.");
        assert_eq!(days[0].items.len(), 1);
        assert!(days[0].items[0].ongoing);
        assert_eq!(days[1].label, "Friday");
        assert_eq!(next_item(&days).unwrap().title, "Now");
        let hidden: BTreeSet<String> = ["Now".to_string()].into();
        let days = build_days(&[Source { hidden, ..source("1", true, "", occs) }], false, false, now, tz, 1);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].items[0].title, "Later");
    }

    #[test]
    fn far_days_say_how_far() {
        let tz = chrono_tz::Europe::Helsinki;
        // Late on a Friday: the next Thursday is near, the next Friday is not "Friday" any more.
        let now = tz.with_ymd_and_hms(2026, 12, 18, 23, 30, 0).unwrap().with_timezone(&Utc);
        let occs = vec![
            timed("Near", "2026-12-24 08:00", "2026-12-24 10:00"),
            timed("Week", "2026-12-25 08:00", "2026-12-25 10:00"),
            timed("Far", "2027-01-15 10:15", "2027-01-15 12:00"),
        ];
        let days = build_days(&[source("1", true, "", occs)], false, false, now, tz, 5);
        assert_eq!((days[0].far, days[0].heading.as_str()), (false, "Thursday · 24.12."));
        assert_eq!((days[1].far, days[1].heading.as_str()), (true, "Friday · 25.12. · in 7 days"));
        assert_eq!((days[2].days_away, days[2].heading.as_str()), (28, "Friday · 15.1.2027 · in 28 days"));
        assert_eq!(days[2].label, "Friday"); // the Stream Deck key adds the date itself
    }

    #[test]
    fn other_peoples_classes_are_only_shown() {
        let tz = chrono_tz::Europe::Helsinki;
        let now = tz.with_ymd_and_hms(2026, 12, 15, 9, 0, 0).unwrap().with_timezone(&Utc);
        let both = || timed("Both", "2026-12-16 12:00", "2026-12-16 14:00");
        let mut mine = source("1", true, "", vec![both(), timed("Chemistry", "2026-12-18 09:00", "2026-12-18 10:00"), timed("Chemistry", "2026-12-16 08:00", "2026-12-16 10:00")]);
        let partner = source("2", false, "violet", vec![timed("Chemistry", "2026-12-15 10:00", "2026-12-15 12:00"), both(), timed("Physics", "2026-12-16 08:00", "2026-12-16 10:00")]);
        // Hiding a course hides it only in its own calendar.
        mine.hidden = ["Physics".to_string()].into();
        let sources = [mine, partner];
        let days = build_days(&sources, false, false, now, tz, 5);
        let seen: Vec<_> = days.iter().flat_map(|d| &d.items).map(|i| (i.title.as_str(), i.mine, i.colours.join("+"), i.calendars.len())).collect();
        assert_eq!(seen, [
            ("Chemistry", false, "violet".to_string(), 1),
            ("Chemistry", true, String::new(), 1), // own classes first
            ("Physics", false, "violet".into(), 1),
            ("Both", true, "violet".into(), 2),
            ("Chemistry", true, String::new(), 1),
        ]);
        assert_eq!(next_item(&days).unwrap().start, "08:00");
        let own = build_days(&sources, true, false, now, tz, 5);
        assert_eq!(own.iter().map(|d| (d.label.as_str(), d.items.len())).collect::<Vec<_>>(), [("Tomorrow", 2), ("Friday", 1)]);
        let list: Vec<_> = courses(&sources, now, tz).into_iter().map(|c| (c.calendar, c.title, c.sessions)).collect();
        assert_eq!(list.len(), 5);
        assert_eq!(list[1], ("1".to_string(), "Chemistry".to_string(), 2));
    }

    #[test]
    fn an_exam_week_does_not_hide_the_next_class() {
        let tz = chrono_tz::Europe::Helsinki;
        let now = tz.with_ymd_and_hms(2027, 1, 2, 14, 0, 0).unwrap().with_timezone(&Utc);
        let date = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        let exams = Occurrence { span: Span::AllDay { start: date(4), end: date(9) }, ..timed("Exam week", "2027-01-04 00:00", "2027-01-09 00:00") };
        let cancelled = (4..9).map(|d| Occurrence { cancelled: true, ..timed("Databases", &format!("2027-01-0{d} 10:15"), &format!("2027-01-0{d} 12:00")) });
        for before in [vec![exams], cancelled.collect()] {
            let sources = [source("1", true, "", [before, vec![timed("Algebra", "2027-01-11 10:15", "2027-01-11 12:00")]].concat())];
            assert_eq!(next_item(&build_days(&sources, true, false, now, tz, MAX_DAYS)).unwrap().title, "Algebra");
            // The list still has them.
            assert_eq!(build_days(&sources, false, false, now, tz, MAX_DAYS).len(), 5);
        }
    }

    #[test]
    fn the_week_view_has_every_day() {
        let tz = chrono_tz::Europe::Helsinki;
        // A Wednesday afternoon.
        let now = tz.with_ymd_and_hms(2026, 12, 16, 12, 30, 0).unwrap().with_timezone(&Utc);
        let date = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let mut fair = timed("Fair", "2026-12-18 08:00", "2026-12-18 09:00");
        fair.span = Span::AllDay { start: date(18), end: date(20) };
        let occs = vec![
            timed("Yesterday", "2026-12-15 08:00", "2026-12-15 10:00"),
            timed("Done", "2026-12-16 08:15", "2026-12-16 10:00"),
            timed("Night", "2026-12-17 22:00", "2026-12-18 02:00"),
            timed("Until midnight", "2026-12-20 20:00", "2026-12-21 00:00"),
            timed("Hidden", "2026-12-23 08:00", "2026-12-23 10:00"),
            Occurrence { cancelled: true, ..timed("Cancelled", "2026-12-28 08:00", "2026-12-28 10:00") },
            timed("Far FARR1234-3001", "2027-01-15 10:15", "2027-01-15 12:00"),
            fair,
        ];
        let sources = [Source { hidden: ["Hidden".to_string()].into(), ..source("1", true, "", occs) }];
        let s = build_schedule(&sources, false, now, tz, 0, 7);
        assert_eq!((s.today.as_str(), s.from, s.now_min), ("2026-12-16", 0, 750));
        assert_eq!(s.days.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(), ["Today", "Tomorrow", "Friday", "Saturday", "Sunday", "Monday", "Tuesday"]);
        assert_eq!(s.days.iter().map(|d| d.weekend).collect::<Vec<_>>(), [false, false, false, true, true, false, false]);
        let seen = |s: &Schedule| s.days.iter().map(|d| d.items.iter().map(|i| (i.item.title.clone(), i.from_min, i.to_min)).collect::<Vec<_>>()).collect::<Vec<_>>();
        let t = |title: &str, from, to| (title.to_string(), from, to);
        assert_eq!(seen(&s), [
            vec![t("Done", 495, 600)], // finished, but still shown
            vec![t("Night", 1320, 1440)],
            vec![t("Fair", 0, 1440), t("Night", 0, 120)],
            vec![t("Fair", 0, 1440)],
            vec![t("Until midnight", 1200, 1440)],
            vec![],
            vec![],
        ]);
        let later = s.later.unwrap(); // neither the hidden one nor the cancelled one
        assert_eq!((later.date.as_str(), later.weekday.as_str(), later.days_away), ("2027-01-15", "Friday", 30));

        // When hidden ones are asked for, they are there and say so. The user's own agenda never has them.
        let all = build_schedule(&sources, true, now, tz, 7, 7);
        assert_eq!(seen(&all)[0], [t("Hidden", 480, 600)]);
        assert!(all.days[0].items[0].item.hidden);
        let days = |all| build_days(&sources, false, all, now, tz, 9).iter().flat_map(|d| &d.items).filter(|i| i.hidden).count();
        assert_eq!((days(false), days(true)), (0, 1));
        assert_eq!(hidden_list(&sources, now, tz).iter().map(|h| (h.title.as_str(), h.course)).collect::<Vec<_>>(), [("Hidden", true)]);

        let s = build_schedule(&sources, false, now, tz, 30, 1);
        assert_eq!((s.days.len(), s.days[0].date.as_str(), s.days[0].items.len(), s.later.is_none()), (1, "2027-01-15", 1, true));
        assert_eq!(serde_json::to_value(&s).unwrap()["days"][0]["items"][0]["title"], "Far FARR1234-3001");
        assert_eq!(s.days[0].items[0].name, "Far");
    }

    #[test]
    fn the_week_opens_on_the_next_classes() {
        let tz = chrono_tz::Europe::Helsinki;
        let on = |month, day| tz.with_ymd_and_hms(2026, month, day, 18, 0, 0).unwrap().with_timezone(&Utc);
        let sources = [source("1", true, "", vec![
            timed("Last", "2026-12-16 08:15", "2026-12-16 10:00"),
            Occurrence { cancelled: true, ..timed("Cancelled", "2027-01-04 08:00", "2027-01-04 10:00") },
            timed("First", "2027-01-11 10:15", "2027-01-11 12:00"),
        ])];
        let opens = |now, count| {
            let s = next_schedule(&sources, false, now, tz, count);
            (s.from, s.next.map(|d| d.days_away), s.later.map(|d| d.days_away), s.days.len() as i64)
        };
        // Today's class is over, but it was today.
        assert_eq!(opens(on(12, 16), 7), (0, Some(0), Some(26), 7));
        assert_eq!(opens(on(12, 17), 7), (25, Some(25), None, 7));
        assert_eq!(opens(on(12, 31), 1), (11, Some(11), None, 1));
        // Days that are asked for stay, also without classes.
        let s = build_schedule(&sources, false, on(12, 31), tz, 0, 7);
        assert_eq!((s.from, s.next.unwrap().days_away, s.later.unwrap().days_away), (0, 11, 11));
        let nothing = next_schedule(&[], false, on(12, 31), tz, 7);
        assert!(nothing.from == 0 && nothing.next.is_none() && nothing.later.is_none());
    }

    #[test]
    fn one_class_can_be_hidden() {
        let tz = chrono_tz::Europe::Helsinki;
        let now = Utc.with_ymd_and_hms(2027, 1, 11, 8, 0, 0).unwrap();
        let class = |day| timed("Algebra", &format!("2027-01-{day} 10:00"), &format!("2027-01-{day} 12:00"));
        let start = |day| tz.with_ymd_and_hms(2027, 1, day, 10, 0, 0).unwrap().timestamp();
        let mut s = source("1", true, "", vec![class(12), class(13)]);
        assert!(hidden_list(std::slice::from_ref(&s), now, tz).is_empty());
        s.hidden_classes = Rc::new([Mark { title: "Algebra".into(), start: start(12) }].into());
        let sources = [s];
        let seen = |all| build_days(&sources, true, all, now, tz, 9).into_iter().flat_map(|d| d.items).map(|i| (i.start_ts, i.hidden, i.class_hidden, i.course_hidden)).collect::<Vec<_>>();
        assert_eq!(seen(false), [(start(13), false, false, false)]);
        assert_eq!(seen(true), [(start(12), true, true, false), (start(13), false, false, false)]);
        let week = |all| build_schedule(&sources, all, now, tz, 0, 7).days.iter().map(|d| d.items.len()).sum::<usize>();
        assert_eq!((week(false), week(true)), (1, 2));
        // The course itself is not hidden, and there is something to bring back until the class has passed.
        assert!(!courses(&sources, now, tz)[0].hidden);
        let list = hidden_list(&sources, now, tz);
        assert_eq!((list.len(), list[0].course, list[0].start_ts, list[0].date.as_str()), (1, false, start(12), "2027-01-12"));
        assert!(hidden_list(&sources, now + chrono::Duration::hours(30), tz).is_empty());
    }

    #[test]
    fn lists_what_is_hidden() {
        let tz = chrono_tz::Europe::Helsinki;
        let now = tz.with_ymd_and_hms(2027, 1, 11, 8, 0, 0).unwrap().with_timezone(&Utc);
        let class = |t, day| timed(t, &format!("2027-01-{day} 10:00"), &format!("2027-01-{day} 12:00"));
        let start = |day| tz.with_ymd_and_hms(2027, 1, day, 10, 0, 0).unwrap().timestamp();
        let mut a = source("1", true, "", vec![class("Physics", 20), class("Physics", 14), class("Algebra", 15), class("Algebra", 13), class("Old", 10)]);
        a.hidden = ["Physics".to_string(), "Old".to_string()].into();
        a.hidden_classes = Rc::new([15, 13, 14].map(|d| Mark { title: if d == 14 { "Physics" } else { "Algebra" }.into(), start: start(d) }).into());
        // The same classes in another calendar are listed once.
        let mut b = source("2", false, "", vec![class("Physics", 14), class("Physics", 20), class("Algebra", 13)]);
        (b.hidden, b.hidden_classes) = (a.hidden.clone(), a.hidden_classes.clone());
        let list: Vec<_> = hidden_list(&[a, b], now, tz).into_iter().map(|h| (h.title, h.course, h.calendar_ids.len(), h.sessions, h.start_ts)).collect();
        let t = |title: &str, course, ids, sessions, day| (title.to_string(), course, ids, sessions, start(day));
        assert_eq!(list, [t("Physics", true, 2, 2, 14), t("Algebra", false, 1, 1, 13), t("Physics", false, 1, 1, 14), t("Algebra", false, 1, 1, 15)]);
    }
}
