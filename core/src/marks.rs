//! Single classes the user marked: the important ones, such as exams, and the hidden ones.
//!
//! A mark belongs to one class: its course and when it begins. It follows a class that is moved.

use crate::changes::Change;
use crate::store::{self, Paths};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The file of each kind of mark.
pub const IMPORTANT: &str = "important.json";
pub const HIDDEN: &str = "hidden-classes.json";
const ALL: [&str; 2] = [IMPORTANT, HIDDEN];

/// Marks of classes that began longer ago than this are thrown away.
pub const KEEP: i64 = 30 * 86400;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Mark {
    pub title: String,
    pub start: i64,
}

pub type Marks = BTreeSet<Mark>;

pub fn load(p: &Paths, file: &str) -> Marks {
    std::fs::read(p.data.join(file)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn change(p: &Paths, file: &str, change: impl FnOnce(&mut Marks)) -> Result<(), String> {
    let _guard = store::lock(p, "config.lock", true).ok_or("could not lock the settings")?;
    let before = load(p, file);
    let mut marks = before.clone();
    change(&mut marks);
    if marks == before {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&marks).map_err(|e| e.to_string())?;
    store::write_atomic(&p.data.join(file), &bytes).map_err(|e| format!("could not save the mark: {e}"))
}

pub fn set(p: &Paths, file: &str, title: &str, start: i64, on: bool, now: i64) -> Result<(), String> {
    change(p, file, |marks| {
        marks.retain(|m| m.start > now - KEEP);
        let mark = Mark { title: title.into(), start };
        if on { marks.insert(mark) } else { marks.remove(&mark) };
    })
}

/// Takes over the marks of another device: `keep` tells whose marks here stay as they are.
pub fn take_over(p: &Paths, file: &str, new: Marks, keep: impl Fn(&str) -> bool, now: i64) -> Result<(), String> {
    change(p, file, |marks| {
        marks.retain(|m| keep(&m.title));
        marks.extend(new);
        marks.retain(|m| m.start > now - KEEP);
    })
}

/// Moves the marks along with classes that got another time or name.
pub fn follow(p: &Paths, changes: &[Change]) {
    for file in ALL.into_iter().filter(|f| !changes.is_empty() && !load(p, f).is_empty()) {
        let _ = change(p, file, |marks| {
            for c in changes {
                if let Some(old) = &c.renamed_from {
                    *marks = std::mem::take(marks).into_iter().map(|m| if m.title == *old { Mark { title: c.course.clone(), ..m } } else { m }).collect();
                }
                // All at once, as one class may take the time of another.
                let was = |m: &Mark| c.classes.iter().find(|x| m.title == c.course && x.was == Some(m.start));
                *marks = std::mem::take(marks).into_iter().map(|m| was(&m).map_or(m.clone(), |x| Mark { start: x.start, ..m })).collect();
            }
        });
    }
}

/// Keeps only the marks of these courses, after a calendar or an added course was removed.
pub fn keep_only(p: &Paths, titles: &BTreeSet<String>) {
    for file in ALL {
        let _ = change(p, file, |marks| marks.retain(|m| titles.contains(&m.title)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::ClassChange;

    #[test]
    fn marks_follow_their_class() {
        let dir = std::env::temp_dir().join(format!("todayclasses-important-{}", std::process::id()));
        let p = Paths { config: dir.clone(), data: dir.clone(), cache: dir.clone() };
        let now = 1_000_000_000;
        let seen = || load(&p, IMPORTANT).into_iter().map(|m| (m.title, m.start - now)).collect::<Vec<_>>();
        let t = |title: &str, start: i64| (title.to_string(), start);
        set(&p, IMPORTANT, "Old", now - KEEP - 1, true, now - KEEP - 1).unwrap();
        for (title, start) in [("Algebra", 100), ("Algebra", 200), ("Physics", 100)] {
            set(&p, IMPORTANT, title, now + start, true, now).unwrap();
        }
        assert_eq!(seen(), [t("Algebra", 100), t("Algebra", 200), t("Physics", 100)]);

        let moved = |was: i64, start: i64| ClassChange { start: now + start, was: Some(now + was), line: String::new() };
        let change = |course: &str, classes, from: Option<&str>| Change { at: now, calendar: "1".into(), course: course.into(), summary: String::new(), lines: vec![], classes, renamed_from: from.map(Into::into), announced: false };
        set(&p, HIDDEN, "Physics", now + 100, true, now).unwrap();
        // The first class takes the place of the second.
        follow(&p, &[change("Algebra", vec![moved(100, 200), moved(200, 300)], None), change("Physics 1", vec![], Some("Physics"))]);
        assert_eq!(seen(), [t("Algebra", 200), t("Algebra", 300), t("Physics 1", 100)]);

        assert_eq!(load(&p, HIDDEN), [Mark { title: "Physics 1".into(), start: now + 100 }].into());
        set(&p, IMPORTANT, "Algebra", now + 200, false, now).unwrap();
        keep_only(&p, &["Algebra".to_string()].into());
        assert_eq!(seen(), [t("Algebra", 300)]);
        assert!(load(&p, HIDDEN).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
