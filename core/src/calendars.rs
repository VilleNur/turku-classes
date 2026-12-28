//! The saved calendar links: up to five, each with a name, a colour and whether
//! its classes are the user's own.

use crate::store;
use serde::{Deserialize, Serialize};

pub const MAX: usize = 5;
/// The widgets choose a light and a dark shade for each. Amber is not one: it means "a week or more ahead".
pub const COLOURS: [&str; 5] = ["blue", "violet", "green", "rose", "teal"];
/// In place of a calendar's id: the courses added by hand.
pub const ADDED: &str = "added";
/// The id that the first calendar gets.
pub const FIRST: &str = "1";

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    /// One of [`COLOURS`], or empty for none.
    #[serde(default)]
    pub colour: String,
    /// The user's own classes. Others are only shown: no reminders, change notices or countdown.
    #[serde(default = "yes")]
    pub mine: bool,
    pub url: String,
}

/// How the courses added by hand are shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default)]
    pub colour: String,
    #[serde(default = "yes")]
    pub mine: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { colour: String::new(), mine: true }
    }
}

/// A name for a new calendar, from its address.
fn name_for(url: &str) -> String {
    let host = store::url_host(url);
    let at = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    match () {
        _ if at("utu.fi") => "University of Turku".into(),
        _ if at("turkuamk.fi") => "Turku AMK".into(),
        _ if at("abo.fi") => "Åbo Akademi".into(),
        _ => host,
    }
}

/// `name`, with a number if another calendar already has it.
fn free_name(list: &[Calendar], name: &str) -> String {
    let taken = |n: &str| list.iter().any(|c| c.name.eq_ignore_ascii_case(n));
    if !taken(name) {
        return name.into();
    }
    (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n)).unwrap()
}

/// A new calendar for `url`. The first has no colour, the others get one that is free.
pub fn new(list: &[Calendar], added: &Look, url: &str) -> Calendar {
    let id = (1..).map(|n: usize| n.to_string()).find(|id| list.iter().all(|c| c.id != *id)).unwrap();
    let used = |c: &str| added.colour == c || list.iter().any(|x| x.colour == c);
    let colour = if list.is_empty() { "" } else { COLOURS.into_iter().find(|c| !used(c)).unwrap_or(COLOURS[0]) };
    Calendar { id, name: free_name(list, &name_for(url)), colour: colour.into(), mine: true, url: url.into() }
}

pub fn check_colour(colour: &str) -> Result<String, String> {
    match colour.trim().to_lowercase().as_str() {
        "" | "none" => Ok(String::new()),
        c if COLOURS.contains(&c) => Ok(c.into()),
        _ => Err(format!("the colour must be none, {}", COLOURS.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_calendars_get_a_name_and_a_free_colour() {
        let added = Look { colour: "violet".into(), mine: false };
        let mut list = Vec::new();
        for url in ["https://lukkarit.utu.fi/x.ics", "https://lukkari.turkuamk.fi/ical.php?hash=1", "https://lukkari.turkuamk.fi/ical.php?hash=2", "https://notutu.fi/a.ics"] {
            let c = new(&list, &added, url);
            list.push(c);
        }
        let got: Vec<_> = list.iter().map(|c| (c.id.as_str(), c.name.as_str(), c.colour.as_str(), c.mine)).collect();
        assert_eq!(got, [("1", "University of Turku", "", true), ("2", "Turku AMK", "blue", true), ("3", "Turku AMK 2", "green", true), ("4", "notutu.fi", "rose", true)]);
        list.remove(1);
        let again = new(&list, &added, "https://lukkari.turkuamk.fi/");
        assert_eq!((again.id.as_str(), again.name.as_str(), again.colour.as_str()), ("2", "Turku AMK", "blue"));
        assert_eq!((check_colour("None"), check_colour(" Blue ")), (Ok(String::new()), Ok("blue".into())));
        assert!(check_colour("amber").is_err());
    }
}
