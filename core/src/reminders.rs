//! Desktop notifications before a class. The phone app has its own alarms.
//!
//! ~/.cache/todayclasses/notified.json holds which reminders were shown during the last day.

use crate::agenda;
use crate::store::{self, Paths};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};

/// Start of the class, by "start|title".
type Sent = BTreeMap<String, i64>;

fn load(p: &Paths) -> Sent {
    std::fs::read(p.cache.join("notified.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(p: &Paths, sent: &Sent) {
    if let Ok(bytes) = serde_json::to_vec(sent) {
        let _ = store::write_atomic(&p.cache.join("notified.json"), &bytes);
    }
}

/// Leaves out classes that are no longer in any timetable.
pub fn forget(p: &Paths, titles: &BTreeSet<String>) {
    let Some(_guard) = store::lock(p, "notify.lock", true) else { return };
    let mut sent = load(p);
    let before = sent.len();
    sent.retain(|key, _| key.split_once('|').is_some_and(|(_, title)| titles.contains(title)));
    if sent.len() < before {
        save(p, &sent);
    }
}

/// Whether the notification was shown. Plasma reads the body as simple HTML.
pub fn desktop_notification(category: &str, summary: &str, body: &str) -> bool {
    let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    std::process::Command::new("notify-send")
        .args(["--app-name=Vartti", "--icon=todayclasses", category, "--", summary, &body])
        .status()
        .is_ok_and(|s| s.success())
}

/// Sends one notification per class, shortly before it starts. A shared
/// record means the tray icon and a desktop widget never both notify.
/// `names` has the titles that are shown without their course code.
pub fn notify_due(p: &Paths, days: &[agenda::Day], names: &BTreeMap<&str, String>, now: DateTime<Utc>, minutes: i64, show: impl Fn(&str, &str) -> bool) {
    if minutes <= 0 {
        return;
    }
    let now_ts = now.timestamp();
    let due: Vec<&agenda::Item> = days
        .iter()
        .flat_map(|d| &d.items)
        .filter(|i| !i.cancelled && !i.all_day && i.start_ts > now_ts && i.start_ts - now_ts <= minutes * 60)
        .collect();
    if due.is_empty() {
        return;
    }
    let Some(_guard) = store::lock(p, "notify.lock", true) else { return };
    let mut sent = load(p);
    sent.retain(|_, ts| *ts > now_ts - 86400);
    let mut changed = false;
    for i in due {
        let key = format!("{}|{}", i.start_ts, i.title);
        if sent.contains_key(&key) {
            continue;
        }
        let summary = format!("{} {}", names.get(i.title.as_str()).unwrap_or(&i.title), crate::relative(i.start_ts - now_ts));
        let body = format!("{}–{}{}", i.start, i.end, crate::loc(&i.room));
        if show(&summary, &body) {
            sent.insert(key, i.start_ts);
            changed = true;
        } // otherwise the next run, a minute later, tries again
    }
    if changed {
        save(p, &sent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ics::{Occurrence, Span};
    use std::cell::RefCell;

    #[test]
    fn one_reminder_per_class() {
        let dir = std::env::temp_dir().join(format!("todayclasses-reminders-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        let class = |title: &str, start: i64, cancelled| Occurrence { title: title.into(), location: String::new(), description: String::new(), cancelled, uid: String::new(), span: Span::Timed { start, end: start + 3600 } };
        let t = 1_800_000_000;
        let no_names = BTreeMap::new();
        let source = |id: &str, mine, hidden: &str, occurrences| agenda::Source { id: id.into(), name: id.into(), mine, hidden: [hidden.to_string()].into(), occurrences, ..Default::default() };
        // What is shown `before` minutes before t, with a lead time of `lead` minutes.
        let shown = |sources: &[agenda::Source], before: i64, lead| {
            let now = DateTime::from_timestamp(t - before * 60, 0).unwrap();
            let got = RefCell::new(Vec::new());
            notify_due(&p, &agenda::build_days(sources, true, false, now, chrono_tz::Tz::UTC, 5), &no_names, now, lead, |s, _| { got.borrow_mut().push(s.to_string()); true });
            got.into_inner()
        };
        let all = [
            source("1", true, "Hidden", vec![class("A", t, false), class("Off", t, true), class("Hidden", t, false)]),
            source("2", true, "", vec![class("A", t, false)]),
            source("3", false, "", vec![class("Partner's", t, false)]),
        ];
        assert!(shown(&all, 20, 15).is_empty());
        assert_eq!(shown(&all, 15, 15), ["A in 15 min"]); // once, though two calendars have it
        assert!(shown(&all, 14, 15).is_empty() && shown(&all, 10, 30).is_empty());
        // Moved: another time is another reminder. Woken up after it began: too late.
        let moved = [source("1", true, "", vec![class("A", t + 600, false)])];
        assert_eq!(shown(&moved, 0, 15), ["A in 10 min"]);
        assert!(shown(&[source("1", true, "", vec![class("B", t, false)])], -5, 15).is_empty());
        // A failed one is tried again.
        let now = DateTime::from_timestamp(t - 60, 0).unwrap();
        let days = agenda::build_days(&[source("1", true, "", vec![class("C", t, false)])], true, false, now, chrono_tz::Tz::UTC, 5);
        notify_due(&p, &days, &no_names, now, 15, |_, _| false);
        let tried = RefCell::new(0);
        notify_due(&p, &days, &no_names, now, 15, |_, _| { *tried.borrow_mut() += 1; true });
        assert_eq!(tried.into_inner(), 1);
        // The room in short, as on the phone.
        let at = Occurrence { location: "Edu2, Luentosali Edu2".into(), ..class("D", t, false) };
        let body = RefCell::new(String::new());
        notify_due(&p, &agenda::build_days(&[source("1", true, "", vec![at])], true, false, now, chrono_tz::Tz::UTC, 5), &no_names, now, 15, |_, b| { *body.borrow_mut() = b.into(); true });
        assert!(body.into_inner().ends_with(" · Edu2"));
        // Without the course code, also as on the phone.
        let coded = [source("1", true, "", vec![class("Databases DTEK2042-3001", t, false)])];
        let said = RefCell::new(String::new());
        notify_due(&p, &agenda::build_days(&coded, true, false, now, chrono_tz::Tz::UTC, 5), &agenda::names(&coded), now, 15, |s, _| { *said.borrow_mut() = s.into(); true });
        assert_eq!(said.into_inner(), "Databases in 1 min");
        forget(&p, &["C".to_string()].into());
        assert_eq!(load(&p).into_keys().collect::<Vec<_>>(), [format!("{t}|C")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
