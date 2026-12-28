//! A code that carries hidden and added courses to another device. The calendar link is never in it.

use crate::added::{self, AddedCourse};
use crate::calendars;
use crate::store::{self, Config, Hidden, Paths};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
struct Code {
    /// Version of this format.
    todayclasses: u32,
    hidden: BTreeSet<String>,
    added: Vec<AddedCourse>,
}

#[derive(Debug, PartialEq)]
pub struct Imported {
    pub added: usize,
    pub hidden: usize,
}

impl Imported {
    pub fn text(&self) -> String {
        let n = |n: usize| if n == 1 { "1 course".to_string() } else { format!("{n} courses") };
        format!("{} added or updated, {} hidden, as on the other device.", n(self.added), n(self.hidden))
    }
}

/// Whose hidden courses travel: the user's own calendars and the added courses. Calendars
/// that are only shown, such as a partner's, stay as they are on each device.
fn own(p: &Paths) -> Result<Vec<String>, String> {
    let cfg = Config::load(p)?;
    let mut ids: Vec<String> = cfg.calendars.iter().filter(|c| c.mine).map(|c| c.id.clone()).collect();
    if cfg.calendars.is_empty() {
        ids.push(calendars::FIRST.into()); // for the calendar that comes later
    }
    ids.push(calendars::ADDED.into());
    Ok(ids)
}

pub fn export(p: &Paths, now: i64) -> Result<String, String> {
    let mut added = added::prune(p, now);
    added.iter_mut().for_each(|c| c.check_error = None);
    let ids = own(p)?;
    let hidden = store::load_hidden(p).into_iter().filter(|(id, _)| ids.contains(id)).flat_map(|(_, titles)| titles).collect();
    serde_json::to_string(&Code { todayclasses: 1, hidden, added }).map_err(|e| e.to_string())
}

/// Adds or updates the courses in the code and takes over its hidden list.
/// Courses that only this device has are kept.
pub fn import(p: &Paths, text: &str, now: i64) -> Result<Imported, String> {
    let bad = "this is not a Turku Classes course code; copy the whole code from the other device";
    let code: Code = serde_json::from_str(text.trim()).map_err(|_| bad)?;
    if code.todayclasses != 1 {
        return Err("this code is from a newer Turku Classes; update this device first".into());
    }
    let valid = |c: &AddedCourse| {
        let source = match c.source.as_str() {
            "pasted" => true,
            "link" => c.realisation_id.is_some() && c.link.as_deref().is_some_and(|l| l.starts_with("https://")),
            _ => false,
        };
        source && !c.id.trim().is_empty() && !c.title.trim().is_empty() && c.sessions.iter().all(|s| s.start > 0 && s.start < s.end && s.end < 1 << 36)
    };
    if !code.added.iter().all(valid) {
        return Err(bad.into());
    }
    let coming: Vec<AddedCourse> = code.added.into_iter().filter(|c| c.remaining(now) > 0).collect();
    let done = Imported { added: coming.len(), hidden: code.hidden.len() };
    added::modify(p, now, |list| {
        list.retain(|c| !coming.iter().any(|n| n.id == c.id));
        list.extend(coming);
        Ok(())
    })?;
    let mut hidden: Hidden = store::load_hidden(p);
    own(p)?.into_iter().for_each(|id| { hidden.insert(id, code.hidden.clone()); });
    store::save_hidden(p, &hidden)?;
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
        assert_eq!(import(&b, &format!("  {code}\n"), 1000), Ok(Imported { added: 2, hidden: 1 }));
        let mut ids: Vec<_> = added::load(&b).into_iter().map(|c| (c.id.clone(), c.last_end())).collect();
        ids.sort();
        assert_eq!(ids, [("p-1".to_string(), 2000), ("p-2".into(), 2000), ("p-3".into(), 2000)]);
        assert_eq!(store::load_hidden(&b), [hide("1", "X"), hide("2", "Z"), hide("added", "X")].into());
        for wrong in ["", "hello", &code[..code.len() - 5], &code.replace("pasted", "other"), &code.replace("\"todayclasses\":1", "\"todayclasses\":2")] {
            assert!(import(&b, wrong, 1000).is_err());
        }
        assert_eq!(added::load(&b).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
