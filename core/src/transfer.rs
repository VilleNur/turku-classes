//! A code that carries hidden and added courses to another device. The calendar link is never in it.

use crate::added::{self, AddedCourse};
use crate::calendars::{self, Calendar};
use crate::ics::printable;
use crate::store::{self, Config, Paths};
use crate::studyguide;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

type Titles = BTreeSet<String>;

// Far more than anyone studies; a longer code is a mistake.
const MAX_CODE: usize = 8 * 1024 * 1024;
const MAX_COURSES: usize = 200;
const MAX_SESSIONS: usize = 2000;
const MAX_HIDDEN: usize = 2000;
const MAX_TEXT: usize = 1000;

#[derive(Serialize, Deserialize)]
struct Code {
    /// Version of this format. Version 3.1 added `calendars` and `hidden_added`, which older ones skip.
    todayclasses: u32,
    /// Every hidden course, for versions before 3.1.
    hidden: Titles,
    added: Vec<AddedCourse>,
    /// What is hidden in each calendar. Missing in codes from versions before 3.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calendars: Option<Vec<HiddenIn>>,
    #[serde(default)]
    hidden_added: Titles,
}

/// A calendar is recognised by its name and server. Its id may differ, and its link stays secret.
#[derive(Serialize, Deserialize)]
struct HiddenIn {
    name: String,
    host: String,
    hidden: Titles,
}

#[derive(Debug, PartialEq)]
pub struct Imported {
    pub added: usize,
    pub hidden: usize,
    /// Calendars with hidden courses that this device doesn't have.
    pub unknown: Vec<String>,
}

impl Imported {
    pub fn text(&self) -> String {
        let n = |n: usize| if n == 1 { "1 course".to_string() } else { format!("{n} courses") };
        let mut out = format!("{} added or updated, {} hidden, as on the other device.", n(self.added), n(self.hidden));
        if !self.unknown.is_empty() {
            out += &format!(" Not found here: {}. To hide the same courses there, add the calendar with the same name and import the code again.", self.unknown.join(", "));
        }
        out
    }
}

/// Whose hidden courses travel: the user's own calendars. Those that are only shown, such as
/// a partner's, stay as they are on each device.
fn own(cfg: &Config) -> Vec<&Calendar> {
    cfg.calendars.iter().filter(|c| c.mine).collect()
}

pub fn export(p: &Paths, now: i64) -> Result<String, String> {
    let mut added = added::prune(p, now);
    added.iter_mut().for_each(|c| c.check_error = None);
    let cfg = Config::load(p)?;
    let hidden = store::load_hidden(p);
    let of = |id: &str| hidden.get(id).cloned().unwrap_or_default();
    let calendars: Vec<HiddenIn> = own(&cfg).into_iter().map(|c| HiddenIn { name: c.name.clone(), host: store::url_host(&c.url), hidden: of(&c.id) }).collect();
    let hidden_added = of(calendars::ADDED);
    let all = calendars.iter().flat_map(|c| &c.hidden).chain(&hidden_added).cloned().collect();
    serde_json::to_string(&Code { todayclasses: 1, hidden: all, added, calendars: Some(calendars), hidden_added }).map_err(|e| e.to_string())
}

/// For each calendar in the code, which of `here` it is: the one with the same name and server,
/// otherwise the only one left from that server. Never a guess between two.
fn matches(there: &[HiddenIn], here: &[&Calendar]) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = vec![None; there.len()];
    let hosts: Vec<String> = here.iter().map(|c| store::url_host(&c.url)).collect();
    for by_name in [true, false] {
        let same = |a: &HiddenIn, j: usize| a.host == hosts[j] && (!by_name || a.name == here[j].name);
        let free = |out: &[Option<String>], j: usize| !out.iter().flatten().any(|id| *id == here[j].id);
        let before = out.clone();
        for i in (0..there.len()).filter(|i| before[*i].is_none()) {
            let fits: Vec<usize> = (0..here.len()).filter(|j| free(&before, *j) && same(&there[i], *j)).collect();
            if let [j] = fits[..] && (0..there.len()).filter(|k| before[*k].is_none() && same(&there[*k], j)).count() == 1 {
                out[i] = Some(here[j].id.clone());
            }
        }
    }
    out
}

/// Adds or updates the courses in the code and takes over what is hidden in the same calendars.
/// Courses that only this device has are kept.
pub fn import(p: &Paths, text: &str, now: i64) -> Result<Imported, String> {
    let bad = "this is not a Turku Classes course code; copy the whole code from the other device";
    if text.len() > MAX_CODE {
        return Err(bad.into());
    }
    let mut code: Code = serde_json::from_str(text.trim()).map_err(|_| bad)?;
    if code.todayclasses != 1 {
        return Err("this code is from a newer Turku Classes; update this device first".into());
    }
    let short = |s: &str| s.len() <= MAX_TEXT;
    let valid = |c: &AddedCourse| {
        let source = match c.source.as_str() {
            "pasted" => c.link.is_none(),
            "link" => c.realisation_id.as_deref().is_some_and(short) && c.link.as_deref().is_some_and(|l| short(l) && l.starts_with("https://") && studyguide::parse_link(l).is_ok()),
            _ => false,
        };
        source
            && [&c.id, &c.title].iter().all(|s| !printable(s).trim().is_empty())
            && [&c.id, &c.title, &c.offering, &c.university].iter().all(|s| short(s))
            && c.sessions.len() <= MAX_SESSIONS
            && c.sessions.iter().all(|s| added::plausible(s.start, s.end) && short(&s.location))
    };
    let lists = || code.calendars.iter().flatten().map(|c| &c.hidden).chain([&code.hidden, &code.hidden_added]);
    let few = lists().all(|l| l.len() <= MAX_HIDDEN && l.iter().all(|t| short(t)));
    let calendars = code.calendars.iter().flatten();
    if code.added.len() > MAX_COURSES || !code.added.iter().all(valid) || !few || calendars.clone().count() > calendars::MAX || !calendars.clone().all(|c| short(&c.name) && short(&c.host)) {
        return Err(bad.into());
    }
    for c in &mut code.added {
        for s in [&mut c.id, &mut c.title, &mut c.offering, &mut c.university].into_iter().chain(c.sessions.iter_mut().map(|s| &mut s.location)) {
            *s = printable(s);
        }
        c.check_error = None;
        // The clock of the other device may be ahead, and then it would not be checked for long.
        c.checked = c.checked.min(now);
    }
    let coming: Vec<AddedCourse> = code.added.into_iter().filter(|c| c.remaining(now) > 0).collect();
    let mut done = Imported { added: coming.len(), hidden: 0, unknown: Vec::new() };
    let cfg = Config::load(p)?;
    let here = own(&cfg);
    let mut lists: Vec<(String, Titles)> = Vec::new();
    match code.calendars {
        // Before version 3.1 a code had one list for everything.
        None => {
            lists.extend(here.iter().map(|c| c.id.clone()).chain([calendars::ADDED.into()]).map(|id| (id, code.hidden.clone())));
            if cfg.calendars.is_empty() {
                lists.push((calendars::FIRST.into(), code.hidden)); // for the calendar that comes later
            }
        }
        Some(there) => {
            let ids = match (&there[..], cfg.calendars.is_empty()) {
                ([_], true) => vec![Some(calendars::FIRST.to_string())], // likewise
                _ => matches(&there, &here),
            };
            for (c, id) in there.into_iter().zip(ids) {
                match id {
                    Some(id) => lists.push((id, c.hidden)),
                    None if !c.hidden.is_empty() => done.unknown.push(printable(&c.name)),
                    None => {}
                }
            }
            lists.push((calendars::ADDED.into(), code.hidden_added));
        }
    }
    done.hidden = lists.iter().flat_map(|(_, titles)| titles).collect::<BTreeSet<_>>().len();
    added::modify(p, now, |list| {
        list.retain(|c| !coming.iter().any(|n| n.id == c.id));
        list.extend(coming);
        Ok(())
    })?;
    store::change_hidden(p, |hidden| hidden.extend(lists))?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::added::Session;

    #[test]
    fn courses_travel_between_devices() {
        let dir = std::env::temp_dir().join(format!("todayclasses-transfer-{}", std::process::id()));
        let paths = |n: &str| Paths { config: dir.join(n), data: dir.join(n), cache: dir.join(n) };
        let (a, b) = (paths("a"), paths("b"));
        let course = |id: &str, end| AddedCourse {
            id: id.into(), title: format!("Kurssi & \"{id}\" 'ä'"), source: "pasted".into(), link: None, realisation_id: None, offering: String::new(),
            university: String::new(), sessions: vec![Session { start: end - 60, end, location: "R1".into() }], added: 1, checked: 1, check_error: None,
        };
        added::save(&a, &[course("p-1", 2000), course("p-2", 2000), course("over", 500)]).unwrap();
        added::save(&b, &[course("p-2", 1500), course("p-3", 2000)]).unwrap();
        let hide = |id: &str, title: &str| (id.to_string(), std::collections::BTreeSet::from([title.to_string()]));
        let link = |mine| calendars::Calendar { id: if mine { "1" } else { "2" }.into(), name: "N".into(), colour: String::new(), mine, url: "https://example.org/secret".into() };
        let mut cfg = Config::default();
        cfg.calendars = vec![link(true), link(false)];
        cfg.save(&a).unwrap();
        cfg.save(&b).unwrap();
        store::save_hidden(&a, &[hide("1", "X"), hide("2", "Partner's")].into()).unwrap();
        store::save_hidden(&b, &[hide("1", "Y"), hide("2", "Z")].into()).unwrap();
        let code = export(&a, 1000).unwrap();
        assert!(!code.contains("secret") && !code.contains("Partner"));
        assert_eq!(import(&b, &format!("  {code}\n"), 1000), Ok(Imported { added: 2, hidden: 1, unknown: vec![] }));
        let mut ids: Vec<_> = added::load(&b).into_iter().map(|c| (c.id.clone(), c.last_end())).collect();
        ids.sort();
        assert_eq!(ids, [("p-1".to_string(), 2000), ("p-2".into(), 2000), ("p-3".into(), 2000)]);
        assert_eq!(store::load_hidden(&b), [hide("1", "X"), hide("2", "Z"), ("added".to_string(), Titles::new())].into());
        // A code from version 3.0.
        let v = serde_json::json!({"todayclasses": 1, "hidden": ["Old"], "added": []}).to_string();
        assert_eq!(import(&b, &v, 1000), Ok(Imported { added: 0, hidden: 1, unknown: vec![] }));
        assert_eq!(store::load_hidden(&b), [hide("1", "Old"), hide("2", "Z"), hide("added", "Old")].into());
        for wrong in ["", "hello", &code[..code.len() - 5], &code.replace("pasted", "other"), &code.replace("\"todayclasses\":1", "\"todayclasses\":2")] {
            assert!(import(&b, wrong, 1000).is_err());
        }
        assert_eq!(added::load(&b).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_calendar_keeps_its_own_hidden_courses() {
        let dir = std::env::temp_dir().join(format!("todayclasses-transfer-own-{}", std::process::id()));
        let device = |n: &str, list: &[(&str, &str, &str, bool)], hidden: &[(&str, &str)]| {
            let p = Paths { config: dir.join(n), data: dir.join(n), cache: dir.join(n) };
            let calendars = list.iter().map(|(id, name, host, mine)| Calendar { id: id.to_string(), name: name.to_string(), colour: String::new(), mine: *mine, url: format!("https://{host}/{n}/secret{id}") }).collect();
            let mut cfg = Config::default();
            cfg.calendars = calendars;
            cfg.save(&p).unwrap();
            store::save_hidden(&p, &hidden.iter().map(|(id, t)| (id.to_string(), [t.to_string()].into())).collect()).unwrap();
            p
        };
        let there = device("a", &[("1", "UTU", "u.fi", true), ("2", "AMK", "t.fi", true), ("3", "AMK 2", "t.fi", true)], &[("1", "Seminar"), ("3", "Lab"), ("added", "Extra")]);
        let code = export(&there, 1).unwrap();
        assert!(!code.contains("secret") && !code.contains("https:"));
        let hidden = |p: &Paths| store::load_hidden(p).into_iter().filter(|(_, t)| !t.is_empty()).map(|(id, t)| format!("{id}:{}", t.into_iter().collect::<String>())).collect::<Vec<_>>().join(" ");
        // The same calendars in another order: "Seminar" stays visible in the others.
        let b = device("b", &[("1", "AMK 2", "t.fi", true), ("2", "UTU", "u.fi", true), ("5", "AMK", "t.fi", true)], &[("5", "Before")]);
        assert_eq!(import(&b, &code, 1).unwrap(), Imported { added: 0, hidden: 3, unknown: vec![] });
        assert_eq!(hidden(&b), "1:Lab 2:Seminar added:Extra");
        // Renamed: the only one from its server is known, but not which of two.
        let c = device("c", &[("1", "Mine", "u.fi", true), ("2", "X", "t.fi", true), ("3", "Y", "t.fi", true), ("4", "Partner", "u.fi", false)], &[("2", "Keep"), ("4", "Theirs")]);
        let done = import(&c, &code, 1).unwrap();
        assert_eq!((done.unknown.as_slice(), hidden(&c).as_str()), (&["AMK 2".to_string()][..], "1:Seminar 2:Keep 4:Theirs added:Extra"));
        assert!(done.text().contains("Not found here: AMK 2."));
        // No calendar yet: one can only be the first, several can't be told apart.
        assert_eq!(import(&device("d", &[], &[]), &code, 1).unwrap().unknown.len(), 2);
        let one = export(&device("e", &[("7", "UTU", "u.fi", true)], &[("7", "Seminar")]), 1).unwrap();
        let f = device("f", &[], &[]);
        import(&f, &one, 1).unwrap();
        assert_eq!(hidden(&f), "1:Seminar");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn odd_codes_are_refused() {
        let dir = std::env::temp_dir().join(format!("todayclasses-transfer-odd-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        let guide = "https://opas.peppi.utu.fi/en/course/KIEN2318/100113";
        let code = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut c = serde_json::json!({"id": "l-1", "title": "A", "source": "link", "link": guide, "realisation_id": "9", "sessions": [{"start": 2000, "end": 3000}], "added": 1, "checked": 1});
            change(&mut c);
            import(&p, &serde_json::json!({"todayclasses": 1, "hidden": [], "added": [c]}).to_string(), 1000)
        };
        assert_eq!(code(&|_| ()).unwrap().added, 1);
        for (key, value) in [
            ("link", serde_json::json!("https://example.org/en/course/KIEN2318/100113")),
            ("link", serde_json::json!("https://opas.peppi.utu.fi/")),
            ("title", serde_json::json!("x".repeat(MAX_TEXT + 1))),
            ("title", serde_json::json!("\u{1b}")),
            ("sessions", serde_json::json!([{"start": 2000, "end": i64::MAX}])),
            ("sessions", serde_json::json!(vec![serde_json::json!({"start": 2000, "end": 3000}); MAX_SESSIONS + 1])),
        ] {
            assert!(code(&|c| c[key] = value.clone()).is_err(), "{key}");
        }
        code(&|c| c["title"] = "B\u{1b}[2J".into()).unwrap();
        assert_eq!(added::load(&p)[0].title, "B[2J");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
