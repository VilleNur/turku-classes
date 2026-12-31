//! A code that carries added courses and what is hidden or marked as important to another device.
//! The calendar link is never in it.

use crate::added::{self, AddedCourse, Session};
use crate::calendars::{self, Calendar};
use crate::ics::printable;
use crate::marks::{self, Marks};
use crate::store::{self, Config, Paths};
use crate::studyguide;
use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD as BASE64};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Write};

type Titles = BTreeSet<String>;

// Far more than anyone studies; a longer code is a mistake.
const MAX_CODE: usize = 8 * 1024 * 1024;
const MAX_COURSES: usize = 200;
const MAX_SESSIONS: usize = 2000;
const MAX_HIDDEN: usize = 2000;
const MAX_TEXT: usize = 1000;

/// Begins a code, with the version of its format. The rest is base64 of the zlib-compressed JSON of `Code`.
/// Before version 3.4 a code was plain JSON, which is no longer read.
const PACKED: &str = "TC2:";

#[derive(Serialize, Deserialize)]
struct Code {
    /// Their classes are in `times`, and the lists here are empty.
    added: Vec<AddedCourse>,
    times: Vec<Times>,
    /// What is hidden in each calendar.
    calendars: Vec<HiddenIn>,
    hidden_added: Titles,
    /// Single classes.
    important: Marks,
    hidden_classes: Marks,
}

/// The classes of a course in few characters: weekly ones repeat the same numbers, which compress well.
#[derive(Serialize, Deserialize)]
struct Times {
    rooms: Vec<String>,
    /// Seconds from the start of the class before, length in seconds, and which of `rooms`.
    at: Vec<(i64, i64, usize)>,
}

impl Times {
    fn pack(sessions: &[Session]) -> Times {
        let (mut rooms, mut before) = (Vec::<String>::new(), 0);
        let at = sessions.iter().map(|s| {
            let room = rooms.iter().position(|r| *r == s.location).unwrap_or_else(|| {
                rooms.push(s.location.clone());
                rooms.len() - 1
            });
            let step = s.start - before;
            before = s.start;
            (step, s.end - s.start, room)
        }).collect();
        Times { rooms, at }
    }

    /// None if the numbers make no sense.
    fn unpack(&self) -> Option<Vec<Session>> {
        // Checked before the rooms are copied, so that a small code can't fill the memory.
        if self.at.len() > MAX_SESSIONS || self.rooms.iter().any(|r| r.len() > MAX_TEXT) {
            return None;
        }
        let mut start = 0i64;
        self.at.iter().map(|&(step, length, room)| {
            start = start.checked_add(step)?;
            Some(Session { start, end: start.checked_add(length)?, location: self.rooms.get(room)?.clone() })
        }).collect()
    }
}

impl Code {
    fn write(mut self) -> Result<String, String> {
        self.times = self.added.iter_mut().map(|c| Times::pack(&std::mem::take(&mut c.sessions))).collect();
        let json = serde_json::to_vec(&self).map_err(|e| e.to_string())?;
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
        let packed = zlib.write_all(&json).and_then(|()| zlib.finish()).map_err(|e| e.to_string())?;
        Ok(format!("{PACKED}{}", BASE64.encode(packed)))
    }

    fn read(text: &str) -> Option<Code> {
        let packed = text.trim().strip_prefix(PACKED)?;
        // A mail or chat program may have divided the code into lines.
        let packed = BASE64.decode(packed.split_whitespace().collect::<String>()).ok()?;
        let mut json = Vec::new();
        ZlibDecoder::new(&packed[..]).take(MAX_CODE as u64 + 1).read_to_end(&mut json).ok()?;
        if json.len() > MAX_CODE {
            return None;
        }
        let mut code: Code = serde_json::from_slice(&json).ok()?;
        if code.added.len() > MAX_COURSES || code.times.len() != code.added.len() {
            return None;
        }
        for (c, times) in code.added.iter_mut().zip(std::mem::take(&mut code.times)) {
            c.sessions = times.unpack()?;
        }
        Some(code)
    }
}

/// A calendar is recognised by its name and server. Its id may differ, and its link stays secret.
#[derive(Serialize, Deserialize)]
struct HiddenIn {
    name: String,
    host: String,
    hidden: Titles,
}

#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    pub added: usize,
    /// Hidden courses that have classes to come here. The others are only remembered, and would be looked for in vain.
    pub hidden: usize,
    /// Single classes.
    pub hidden_classes: usize,
    pub important: usize,
    /// Calendars with hidden courses that this device doesn't have.
    pub unknown: Vec<String>,
}

impl Imported {
    pub fn text(&self) -> String {
        let n = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut out = format!("{} added or updated", n(self.added, "course", "courses"));
        if self.hidden > 0 {
            out += &format!(", {} hidden", n(self.hidden, "course", "courses"));
        }
        for (count, what) in [(self.hidden_classes, "hidden"), (self.important, "marked as important")].into_iter().filter(|(n, _)| *n > 0) {
            out += &format!(", {} {what}", n(count, "class", "classes"));
        }
        out += ", as on the other device.";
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

/// The courses in the saved timetables of these calendars.
fn titles_in(p: &Paths, cfg: &Config, which: impl Fn(&Calendar) -> bool) -> Titles {
    let all = cfg.calendars.iter().zip(store::load_all(p, cfg));
    all.filter(|(c, _)| which(c)).flat_map(|(_, k)| k.occurrences).map(|o| o.title).collect()
}

pub fn export(p: &Paths, now: i64) -> Result<String, String> {
    let mut added = added::prune(p, now);
    added.iter_mut().for_each(|c| c.check_error = None);
    let cfg = Config::load(p)?;
    let hidden = store::load_hidden(p);
    let of = |id: &str| hidden.get(id).cloned().unwrap_or_default();
    let calendars: Vec<HiddenIn> = own(&cfg).into_iter().map(|c| HiddenIn { name: c.name.clone(), host: store::url_host(&c.url), hidden: of(&c.id) }).collect();
    let hidden_added = of(calendars::ADDED);
    let mut own_titles = titles_in(p, &cfg, |c| c.mine);
    own_titles.extend(added.iter().map(|c| c.title.clone()));
    let [important, hidden_classes] = [marks::IMPORTANT, marks::HIDDEN].map(|f| marks::load(p, f).into_iter().filter(|m| own_titles.contains(&m.title)).collect());
    Code { added, times: Vec::new(), calendars, hidden_added, important, hidden_classes }.write()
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
    let text = text.trim();
    if !text.starts_with(PACKED) && (text.starts_with("TC") || text.starts_with("{\"todayclasses\"")) {
        return Err("this code is from another version of Turku Classes; update both devices and copy the code again".into());
    }
    let mut code = Code::read(text).ok_or(bad)?;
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
    let lists = || code.calendars.iter().map(|c| &c.hidden).chain([&code.hidden_added]);
    let few = lists().all(|l| l.len() <= MAX_HIDDEN && l.iter().all(|t| short(t)));
    let few = few && [&code.important, &code.hidden_classes].into_iter().all(|l| l.len() <= MAX_HIDDEN && l.iter().all(|m| short(&m.title)));
    if code.added.len() > MAX_COURSES || !code.added.iter().all(valid) || !few || code.calendars.len() > calendars::MAX || !code.calendars.iter().all(|c| short(&c.name) && short(&c.host)) {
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
    let mut done = Imported { added: coming.len(), ..Imported::default() };
    let cfg = Config::load(p)?;
    let here = own(&cfg);
    let mut lists: Vec<(String, Titles)> = Vec::new();
    let ids = match (&code.calendars[..], cfg.calendars.is_empty()) {
        ([_], true) => vec![Some(calendars::FIRST.to_string())], // for the calendar that comes later
        _ => matches(&code.calendars, &here),
    };
    for (c, id) in code.calendars.into_iter().zip(ids) {
        match id {
            Some(id) => lists.push((id, c.hidden)),
            None if !c.hidden.is_empty() => done.unknown.push(printable(&c.name)),
            None => {}
        }
    }
    lists.push((calendars::ADDED.into(), code.hidden_added));
    let tz = store::pick_tz(None, &cfg)?;
    let caches = store::load_all(p, &cfg);
    let ahead = |id: &str, title: &str| {
        let calendar = cfg.calendars.iter().zip(&caches).filter(|(c, _)| c.id == id).flat_map(|(_, k)| &k.occurrences);
        calendar.into_iter().any(|o| o.title == title && o.bounds(tz).1 > now)
            || id == calendars::ADDED && coming.iter().chain(&added::load(p)).any(|c| c.title == title && c.remaining(now) > 0)
    };
    done.hidden = lists.iter().flat_map(|(id, titles)| titles.iter().filter(|t| ahead(id, t))).collect::<BTreeSet<_>>().len();
    // Marks have no calendar: those of the courses taken over here are replaced, and those of
    // calendars that are only shown stay as they are, like the marks of courses only this device has.
    let mut taken = titles_in(p, &cfg, |c| lists.iter().any(|(id, _)| *id == c.id));
    taken.extend(coming.iter().map(|c| c.title.clone()));
    let shown = titles_in(p, &cfg, |c| !c.mine);
    let mut classes = Vec::new();
    for (file, new, count) in [(marks::HIDDEN, code.hidden_classes, &mut done.hidden_classes), (marks::IMPORTANT, code.important, &mut done.important)] {
        let new: Marks = new.into_iter().filter(|m| m.start > now - marks::KEEP && (taken.contains(&m.title) || !shown.contains(&m.title))).collect();
        *count = new.iter().filter(|m| m.start > now).count();
        classes.push((file, new));
    }
    added::modify(p, now, |list| {
        list.retain(|c| !coming.iter().any(|n| n.id == c.id));
        list.extend(coming);
        Ok(())
    })?;
    store::change_hidden(p, |hidden| hidden.extend(lists))?;
    for (file, new) in classes {
        marks::take_over(p, file, new, |title| !taken.contains(title), now)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON in a packed code.
    fn json(code: &str) -> String {
        let mut out = String::new();
        ZlibDecoder::new(&BASE64.decode(code.strip_prefix(PACKED).unwrap()).unwrap()[..]).read_to_string(&mut out).unwrap();
        out
    }

    fn packed(json: &str) -> String {
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
        zlib.write_all(json.as_bytes()).unwrap();
        format!("{PACKED}{}", BASE64.encode(zlib.finish().unwrap()))
    }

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
        assert!(!json(&code).contains("secret") && !json(&code).contains("Partner"));
        let (start, end) = code.split_at(30);
        assert_eq!(import(&b, &format!("  {start}\n{end}\n"), 1000), Ok(Imported { added: 2, ..Imported::default() }));
        let mut ids: Vec<_> = added::load(&b).into_iter().map(|c| (c.id.clone(), c.last_end())).collect();
        ids.sort();
        assert_eq!(ids, [("p-1".to_string(), 2000), ("p-2".into(), 2000), ("p-3".into(), 2000)]);
        assert_eq!(store::load_hidden(&b), [hide("1", "X"), hide("2", "Z"), ("added".to_string(), Titles::new())].into());
        for other in ["{\"todayclasses\":1,\"hidden\":[],\"added\":[]}", &code.replace(PACKED, "TC3:")] {
            assert!(import(&b, other, 1000).unwrap_err().contains("another version"));
        }
        for wrong in ["", "hello", &code[..code.len() - 5], &packed(&json(&code).replace("pasted", "other"))] {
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
        assert!(!json(&code).contains("secret") && !json(&code).contains("https:"));
        let hidden = |p: &Paths| store::load_hidden(p).into_iter().filter(|(_, t)| !t.is_empty()).map(|(id, t)| format!("{id}:{}", t.into_iter().collect::<String>())).collect::<Vec<_>>().join(" ");
        // The same calendars in another order: "Seminar" stays visible in the others.
        let b = device("b", &[("1", "AMK 2", "t.fi", true), ("2", "UTU", "u.fi", true), ("5", "AMK", "t.fi", true)], &[("5", "Before")]);
        assert_eq!(import(&b, &code, 1).unwrap(), Imported::default());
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
    fn marks_travel_with_their_courses() {
        let dir = std::env::temp_dir().join(format!("todayclasses-transfer-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = 1_800_000_000;
        let ics = |name: &str, titles: &[&str]| {
            let events: String = titles.iter().map(|t| format!("BEGIN:VEVENT\r\nUID:{t}\r\nSUMMARY:{t}\r\nDTSTART:20270201T080000Z\r\nDTEND:20270201T100000Z\r\nEND:VEVENT\r\n")).collect();
            let file = dir.join(name);
            std::fs::write(&file, format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n")).unwrap();
            format!("file://{}", file.display())
        };
        let (own, partner) = (ics("own.ics", &["Algebra", "Physics"]), ics("partner.ics", &["Dance", "Physics 2"]));
        let device = |n: &str| {
            let p = Paths { config: dir.join(n), data: dir.join(n), cache: dir.join(n) };
            let mut cfg = Config::default();
            cfg.calendars = [("1", "Own", &own, true), ("2", "Partner", &partner, false)].map(|(id, name, url, mine)| Calendar { id: id.into(), name: name.into(), colour: String::new(), mine, url: url.clone() }).into();
            cfg.save(&p).unwrap();
            let caches = store::refresh(&p, &cfg, chrono_tz::Europe::Helsinki, store::Why::ByHand);
            assert!(caches.iter().all(|c| c.occurrences.len() == 2));
            p
        };
        let set = |p: &Paths, file: &str, title: &str, start: i64| marks::set(p, file, title, start, true, now).unwrap();
        let seen = |p: &Paths, file: &str| marks::load(p, file).into_iter().map(|m| format!("{}+{}", m.title, m.start - now)).collect::<Vec<_>>().join(" ");
        let (a, b) = (device("a"), device("b"));
        for (file, title, start) in [(marks::IMPORTANT, "Algebra", 100), (marks::IMPORTANT, "Dance", 100), (marks::HIDDEN, "Physics", 200), (marks::HIDDEN, "Dance", 200)] {
            set(&a, file, title, now + start);
        }
        for (file, title) in [(marks::IMPORTANT, "Physics"), (marks::IMPORTANT, "Physics 2"), (marks::HIDDEN, "Algebra"), (marks::HIDDEN, "Only here")] {
            set(&b, file, title, now + 300);
        }
        let code = export(&a, now).unwrap();
        assert!(!json(&code).contains("Dance") && !json(&code).contains("own.ics"));
        let mut other: serde_json::Value = serde_json::from_str(&json(&code)).unwrap();
        let done = import(&b, &code, now).unwrap();
        assert_eq!((done.important, done.hidden_classes), (1, 1));
        assert_eq!(done.text(), "0 courses added or updated, 1 class hidden, 1 class marked as important, as on the other device.");
        assert_eq!((seen(&b, marks::IMPORTANT), seen(&b, marks::HIDDEN)), ("Algebra+100 Physics 2+300".into(), "Only here+300 Physics+200".into()));
        // A course without classes to come stays hidden, but isn't counted: there is nothing to see of it.
        store::save_hidden(&a, &[("1".to_string(), Titles::from(["Physics".into(), "Long gone".into()])), ("added".into(), Titles::from(["Long gone".into()]))].into()).unwrap();
        let hiding = import(&b, &export(&a, now).unwrap(), now).unwrap();
        assert!(hiding.hidden == 1 && hiding.text().starts_with("0 courses added or updated, 1 course hidden, "));
        assert!(store::load_hidden(&b)["1"].contains("Long gone"));
        // A code can't mark what this device only shows, or bring old marks back.
        for (title, start) in [("Dance", now + 1), ("Algebra", now - marks::KEEP)] {
            other["important"] = serde_json::json!([{ "title": title, "start": start }]);
            assert_eq!(import(&b, &packed(&other.to_string()), now).unwrap().important, 0);
            assert_eq!(seen(&b, marks::IMPORTANT), "Physics 2+300");
        }
        other["important"] = serde_json::json!([{ "title": "x".repeat(MAX_TEXT + 1), "start": now }]);
        assert!(import(&b, &packed(&other.to_string()), now).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_term_of_classes_makes_a_short_code() {
        let dir = std::env::temp_dir().join(format!("todayclasses-transfer-short-{}", std::process::id()));
        let paths = |n: &str| Paths { config: dir.join(n), data: dir.join(n), cache: dir.join(n) };
        let (a, b, now) = (paths("a"), paths("b"), 1_800_000_000);
        let rooms = ["R101, First Building", "R202, Second Building", ""];
        // Not in order, and one with odd seconds.
        let mut sessions: Vec<Session> = (0..30).map(|i| Session { start: now + 200_000 * (i + 1), end: now + 200_000 * (i + 1) + 5400, location: rooms[i as usize % 3].into() }).collect();
        sessions.swap(3, 20);
        sessions[5].end += 7;
        let course = AddedCourse {
            id: "p-1".into(), title: "Example Course".into(), source: "pasted".into(), link: None, realisation_id: None, offering: "EX1000-3001".into(),
            university: "Example Univérsity".into(), sessions, added: now, checked: now, check_error: None,
        };
        added::save(&a, std::slice::from_ref(&course)).unwrap();
        let code = export(&a, now).unwrap();
        assert!(code.len() < 700, "{}", code.len());
        import(&b, &code, now).unwrap();
        assert_eq!(serde_json::to_string(&added::load(&b)).unwrap(), serde_json::to_string(&[&course]).unwrap());
        // A wrong character, or numbers that make no sense.
        let middle = code.len() / 2;
        let wrong = if code.as_bytes()[middle] == b'A' { "B" } else { "A" };
        assert!(import(&b, &format!("{}{wrong}{}", &code[..middle], &code[middle + 1..]), now).is_err());
        for at in [serde_json::json!([[now, 60, 9]]), serde_json::json!([[i64::MAX, 60, 0]]), serde_json::json!(vec![(1, 1, 0); MAX_SESSIONS + 1])] {
            let mut v: serde_json::Value = serde_json::from_str(&json(&code)).unwrap();
            v["times"][0]["at"] = at;
            assert!(import(&b, &packed(&v.to_string()), now).is_err());
            v["times"] = serde_json::json!([]);
            assert!(import(&b, &packed(&v.to_string()), now).is_err());
        }
        // Small, but endless when unpacked.
        assert!(import(&b, &packed(&" ".repeat(MAX_CODE + 1)), now).is_err());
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
            let times: Vec<Times> = vec![Times::pack(&serde_json::from_value::<Vec<Session>>(c["sessions"].take()).unwrap())];
            c["sessions"] = serde_json::json!([]);
            import(&p, &packed(&serde_json::json!({"added": [c], "times": times, "calendars": [], "hidden_added": [], "important": [], "hidden_classes": []}).to_string()), 1000)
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
