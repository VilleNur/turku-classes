//! Turns cached sessions into the day-by-day agenda the widget and terminal show.

use crate::ics::{Occurrence, Span};
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::rooms;

pub const MAX_DAYS: usize = 5;

/// From this many days ahead a bare weekday name would sound like the coming week.
pub const FAR_DAYS: i64 = 7;

/// One calendar, or the courses added by hand.
#[derive(Debug, Default)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub colour: String,
    pub mine: bool,
    pub hidden: BTreeSet<String>,
    pub occurrences: Vec<Occurrence>,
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
}

#[derive(Debug, Serialize)]
pub struct Day {
    pub date: String,
    pub weekday: String,
    /// "Today", "Tomorrow" or the weekday name.
    pub label: String,
    /// "Today · 15.12.2026"; from a week ahead "Friday · 15.01.2027 · in 19 days"
    pub heading: String,
    /// Calendar days from today.
    pub days_away: i64,
    /// A week or more ahead: shown with its date and in another color.
    pub far: bool,
    pub items: Vec<Item>,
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
}

fn hm(ts: i64, tz: Tz) -> String {
    tz.timestamp_opt(ts, 0).unwrap().format("%H:%M").to_string()
}

fn local_date(ts: i64, tz: Tz) -> NaiveDate {
    tz.timestamp_opt(ts, 0).unwrap().date_naive()
}

/// Adds a class to a day. The same class from another calendar becomes one with both colours.
fn put(day: &mut Vec<Item>, item: Item) {
    let same = |i: &Item| {
        (i.start_ts, i.end_ts, i.all_day, i.cancelled) == (item.start_ts, item.end_ts, item.all_day, item.cancelled)
            && i.title == item.title
            && i.location == item.location
            && !i.calendars.contains(&item.calendars[0])
    };
    match day.iter_mut().find(|i| same(i)) {
        Some(i) => {
            i.mine |= item.mine;
            i.calendars.extend(item.calendars);
            i.colours.extend(item.colours);
        }
        None => day.push(item),
    }
}

/// Up to `max_days` days that still have unfinished, visible sessions.
/// With `only_mine`, just the user's own classes.
pub fn build_days(sources: &[Source], only_mine: bool, now: DateTime<Utc>, tz: Tz, max_days: usize) -> Vec<Day> {
    let now_ts = now.timestamp();
    let today = now.with_timezone(&tz).date_naive();
    let mut by_day: BTreeMap<NaiveDate, Vec<Item>> = BTreeMap::new();

    let all = sources.iter().filter(|s| s.mine || !only_mine).flat_map(|s| s.occurrences.iter().map(move |o| (s, o)));
    for (source, o) in all {
        if source.hidden.contains(&o.title) {
            continue;
        }
        let (s, e) = o.bounds(tz);
        if e <= now_ts {
            continue;
        }
        let all_day = matches!(o.span, Span::AllDay { .. });
        let item = Item {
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
        };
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
            items.sort_by(|a, b| (!a.all_day, a.start_ts, !a.mine, &a.title).cmp(&(!b.all_day, b.start_ts, !b.mine, &b.title)));
            let weekday = date.format("%A").to_string();
            let days_away = (date - today).num_days();
            let far = days_away >= FAR_DAYS;
            let label = match days_away {
                0 => "Today".to_string(),
                1 => "Tomorrow".to_string(),
                _ => weekday.clone(),
            };
            Day {
                date: date.format("%Y-%m-%d").to_string(),
                heading: format!("{label} · {}{}", date.format("%d.%m.%Y"), if far { format!(" · in {days_away} days") } else { String::new() }),
                days_away,
                far,
                weekday,
                label,
                items,
            }
        })
        .collect()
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

    fn timed(title: &str, s: &str, e: &str) -> Occurrence {
        let p = |x: &str| {
            let n = chrono::NaiveDateTime::parse_from_str(x, "%Y-%m-%d %H:%M").unwrap();
            chrono_tz::Europe::Helsinki.from_local_datetime(&n).unwrap().timestamp()
        };
        Occurrence { title: title.into(), location: "R1".into(), description: String::new(), cancelled: false, span: Span::Timed { start: p(s), end: p(e) } }
    }

    fn source(id: &str, mine: bool, colour: &str, occurrences: Vec<Occurrence>) -> Source {
        Source { id: id.into(), name: format!("Calendar {id}"), colour: colour.into(), mine, hidden: BTreeSet::new(), occurrences }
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
        let days = build_days(&[source("1", true, "", occs.clone())], false, now, tz, 5);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].heading, "Today · 15.12.2026");
        assert_eq!(days[0].items.len(), 1);
        assert!(days[0].items[0].ongoing);
        assert_eq!(days[1].label, "Friday");
        assert_eq!(next_item(&days).unwrap().title, "Now");
        let hidden: BTreeSet<String> = ["Now".to_string()].into();
        let days = build_days(&[Source { hidden, ..source("1", true, "", occs) }], false, now, tz, 1);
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
        let days = build_days(&[source("1", true, "", occs)], false, now, tz, 5);
        assert_eq!((days[0].far, days[0].heading.as_str()), (false, "Thursday · 24.12.2026"));
        assert_eq!((days[1].far, days[1].heading.as_str()), (true, "Friday · 25.12.2026 · in 7 days"));
        assert_eq!((days[2].days_away, days[2].heading.as_str()), (28, "Friday · 15.01.2027 · in 28 days"));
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
        let days = build_days(&sources, false, now, tz, 5);
        let seen: Vec<_> = days.iter().flat_map(|d| &d.items).map(|i| (i.title.as_str(), i.mine, i.colours.join("+"), i.calendars.len())).collect();
        assert_eq!(seen, [
            ("Chemistry", false, "violet".to_string(), 1),
            ("Chemistry", true, String::new(), 1), // own classes first
            ("Physics", false, "violet".into(), 1),
            ("Both", true, "violet".into(), 2),
            ("Chemistry", true, String::new(), 1),
        ]);
        assert_eq!(next_item(&days).unwrap().start, "08:00");
        let own = build_days(&sources, true, now, tz, 5);
        assert_eq!(own.iter().map(|d| (d.label.as_str(), d.items.len())).collect::<Vec<_>>(), [("Tomorrow", 2), ("Friday", 1)]);
        let list: Vec<_> = courses(&sources, now, tz).into_iter().map(|c| (c.calendar, c.title, c.sessions)).collect();
        assert_eq!(list.len(), 5);
        assert_eq!(list[1], ("1".to_string(), "Chemistry".to_string(), 2));
    }
}
