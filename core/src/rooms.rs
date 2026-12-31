//! Short room names, for where a full one doesn't fit.

/// The short form of a room, which the schools write first. University of Turku: "AGO sh250,
/// Agora seminaarihuone 250", in its calendars also "QUA XVII - Quantum luentosali XVII - Quantum". Turku AMK: "EDU_K1022 - Uuden energian laboratorio - EduCity".
/// Of several rooms the first and the number of others: "MED C202 +1".
pub fn short(room: &str) -> String {
    let rooms: Vec<String> = room.split(';').map(one).filter(|r| !r.is_empty()).collect();
    match rooms.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first, others @ ..] => format!("{first} +{}", others.len()),
    }
}

fn one(room: &str) -> String {
    let digit = |s: &str| s.contains(|c: char| c.is_ascii_digit());
    let room = room.split(" | ").next().unwrap_or("").trim();
    if let Some((code, _)) = room.split_once(" - ")
        && digit(code) && !code.contains(char::is_whitespace) {
            return code.to_string();
        }
    // A building's letters, the name and the building. Not "Main building - room 12".
    if let [code, _, _, ..] = room.split(" - ").collect::<Vec<_>>()[..]
        && code.chars().count() <= 14 && code.split(' ').next().is_some_and(|w| w.len() >= 2 && w.chars().all(|c| c.is_ascii_uppercase())) {
            return code.to_string();
        }
    match room.split_once(',') {
        Some((first, rest)) if rest.contains("://") => first.trim().to_string(),
        // Not "School, Classroom A1051": there the number is only in the long part.
        Some((first, rest)) if first.chars().count() <= 14 && (digit(first) || !digit(rest)) => first.trim().to_string(),
        _ => room.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_can_be_shorter() {
        for (room, want) in [
            // As the University of Turku writes them.
            ("Edu2, Luentosali Edu2", "Edu2"),
            ("AGO sh250, Agora seminaarihuone 250", "AGO sh250"),
            ("QUA XVII, Quantum luentosali XVII", "QUA XVII"),
            ("AUR-C104, Aurum Rhodium", "AUR-C104"),
            ("DEN Aud, Arje Scheinin -sali", "DEN Aud"),
            ("MED C202, Ryhmäopetustila AR1 C202; MED C208, Ryhmäopetustila AR2 C208", "MED C202 +1"),
            ("Etäopetus | Online", "Etäopetus"),
            ("Etäopetus, https://example.zoom.us/j/123", "Etäopetus"),
            ("QUA XVII - Quantum luentosali XVII - Quantum", "QUA XVII"),
            ("PUB A - Publicum luentosali A - Publicum", "PUB A"),
            // Turku AMK.
            ("EDU_K1022 - Uuden energian laboratorio - EduCity", "EDU_K1022"),
            ("ICT_C1039_Sigma - SIGMA - ICT-City", "ICT_C1039_Sigma"),
            ("LEM_A313 - Oppimistila, byod - Lemppari", "LEM_A313"),
            ("EDU_K1022 - Uuden energian laboratorio - EduCity; EDU_K1037_TYO - Sähkötekniikan laboratorio - työpöydät - EduCity", "EDU_K1022 +1"),
            // Without a short form they stay whole.
            ("Kaskenlinna", "Kaskenlinna"),
            ("Agora, room 250", "Agora, room 250"),
            ("Main building - room 12", "Main building - room 12"),
            ("Main building - room 12 - Turku", "Main building - room 12 - Turku"),
            ("The Teacher Training School in Turku, Classroom A1051", "The Teacher Training School in Turku, Classroom A1051"),
            ("", ""),
            (" ; ", ""),
        ] {
            assert_eq!(short(room), want);
        }
    }
}
