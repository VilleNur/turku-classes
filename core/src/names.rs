//! Course names for where a full one doesn't fit.

use std::collections::{BTreeSet, HashMap};

/// Whether a word is a course or group code, such as "MATH1234-3001", "TKO_2100" or Turku AMK's "TE00AB12-3001".
/// The Stream Deck key has the same rule.
fn is_code(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    let letters = w.chars().take_while(char::is_ascii_uppercase).count();
    let rest = w[letters..].trim_start_matches(['_', '-']);
    let shape: String = w.chars().take(9).map(|c| if c.is_ascii_uppercase() { 'A' } else if c.is_ascii_digit() { '0' } else { c }).collect();
    if shape == "AA00AA00" || shape == "AA00AA00-" {
        return true;
    }
    letters >= 2 && rest.chars().take_while(char::is_ascii_digit).count() >= 3 && !rest.contains(char::is_lowercase)
}

/// The name without course codes. One that is nothing else stays as it is.
fn without_code(title: &str) -> String {
    let name = title.split_whitespace().filter(|w| !is_code(w)).collect::<Vec<_>>().join(" ");
    let name = name.trim_matches([' ', ',', ';', ':', '-', '–', '/']);
    if name.is_empty() { title.to_string() } else { name.to_string() }
}

/// Each title without its code, except where two courses would then look the same.
pub fn short<'a>(titles: &BTreeSet<&'a str>) -> HashMap<&'a str, String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    titles.iter().for_each(|t| *seen.entry(without_code(t)).or_default() += 1);
    titles.iter().map(|t| (*t, Some(without_code(t)).filter(|n| seen[n] == 1).unwrap_or_else(|| t.to_string()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_left_out() {
        let titles = [
            "Linear Algebra, lecture MATH1234-3001", "TKO_2100 Databases", "TE00AB12-3001 Physics", "MATH1234-3001", "Covid 19 and COVID2019x", "Chemistry 2",
            "Statistics STAT1000-3001", "Statistics STAT2000-3001", // would look the same
        ];
        let short = short(&titles.into());
        assert_eq!(titles.map(|t| short[t].as_str()), [
            "Linear Algebra, lecture", "Databases", "Physics", "MATH1234-3001", "Covid 19 and COVID2019x", "Chemistry 2",
            "Statistics STAT1000-3001", "Statistics STAT2000-3001",
        ]);
    }
}
