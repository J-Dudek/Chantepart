//! Réécrit une partie pour un autre instrument : notes, altérations, armures, accords et clés.

use chantepart_core::instrument::{Clef, Instrument};
use chantepart_core::{Error, Result, text};

use crate::xml::Element;

const STEPS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
const SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
/// Au-delà de six altérations, on réécrit dans la tonalité voisine, qui sonne pareil.
const MAX_FIFTHS: i32 = 6;

/// Intervalle : degrés et demi-tons, vers l'aigu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    pub steps: i32,
    pub semitones: i32,
}

impl Interval {
    /// Intervalle le plus simple à écrire pour ce nombre de demi-tons.
    pub fn of(semitones: i32) -> Self {
        // Degrés d'une seconde mineure, majeure, tierce mineure…
        const STEPS: [i32; 12] = [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6];
        let octaves = semitones.div_euclid(12);
        let rest = semitones.rem_euclid(12);
        Self {
            steps: octaves * 7 + STEPS[rest as usize],
            semitones,
        }
    }

    /// Déplacement sur le cycle des quintes.
    pub fn fifths(self) -> i32 {
        // Une quinte juste : 4 degrés, 7 demi-tons.
        let natural = self.steps * 12 - self.semitones * 7;
        -natural
    }

    fn then(self, other: Self) -> Self {
        Self {
            steps: self.steps + other.steps,
            semitones: self.semitones + other.semitones,
        }
    }
}

/// Passe une partie écrite pour `from` à `to`, `octaves` plus haut.
pub fn between(
    score: &mut Element,
    from: &Instrument,
    to: &Instrument,
    octaves: i32,
) -> Result<()> {
    if !(-3..=3).contains(&octaves) {
        return Err(Error::Invalid(text!("décalage d'octave", "octave shift")));
    }
    let shift = to.transposition - from.transposition + 12 * octaves;
    transpose(score, Interval::of(shift));
    if from.clef != to.clef {
        set_clef(score, to.clef);
    }
    Ok(())
}

/// Transpose toute la partition.
pub fn transpose(score: &mut Element, interval: Interval) {
    let interval = interval.then(respelling(score, interval));
    if interval.steps == 0 && interval.semitones == 0 {
        return;
    }
    let fifths = interval.fifths();
    for part in score.all_mut("part") {
        let mut keys = [0i32; 8];
        for measure in part.all_mut("measure") {
            // Altérations déjà écrites dans la mesure : (portée, hauteur) → altération.
            let mut shown: Vec<((usize, i32), i32)> = Vec::new();
            for element in measure.elements_mut() {
                match element.name.as_str() {
                    "attributes" => {
                        for key in element.all_mut("key") {
                            let moved = key.number::<i32>("fifths").unwrap_or(0) + fifths;
                            key.set_text_of("fifths", moved.to_string());
                            match key.attr("number").and_then(|n| n.parse::<usize>().ok()) {
                                Some(staff) if (1..=8).contains(&staff) => keys[staff - 1] = moved,
                                _ => keys = [moved; 8],
                            }
                            shown.clear();
                        }
                    }
                    "note" => note(element, interval, &keys, &mut shown),
                    "harmony" => harmony(element, interval),
                    _ => {}
                }
            }
        }
    }
}

/// Changement de nom des notes qui évite une armure de sept altérations ou plus.
fn respelling(score: &Element, interval: Interval) -> Interval {
    let mut first = None;
    score.walk(&mut |e| {
        if e.name == "key" && first.is_none() {
            first = e.number::<i32>("fifths");
        }
    });
    let fifths = first.unwrap_or(0) + interval.fifths();
    if fifths > MAX_FIFTHS {
        // do♯ → ré♭
        Interval {
            steps: 1,
            semitones: 0,
        }
    } else if fifths < -MAX_FIFTHS {
        Interval {
            steps: -1,
            semitones: 0,
        }
    } else {
        Interval {
            steps: 0,
            semitones: 0,
        }
    }
}

/// Altération que l'armure donne à un degré.
fn in_key(fifths: i32, step: usize) -> i32 {
    // Ordre des dièses : fa do sol ré la mi si.
    const SHARPS: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
    let place = SHARPS.iter().position(|s| *s == step).unwrap_or(0) as i32;
    if fifths > 0 {
        i32::from(place < fifths) + i32::from(place + 7 < fifths)
    } else {
        -i32::from(6 - place < -fifths) - i32::from(13 - place < -fifths)
    }
}

/// Déplace un nom de note. Rend le degré, l'altération et l'octave.
fn moved(step: usize, alter: i32, octave: i32, by: Interval) -> (usize, i32, i32) {
    let degree = octave * 7 + step as i32 + by.steps;
    let sound = octave * 12 + SEMITONES[step] + alter + by.semitones;
    let mut degree = degree;
    loop {
        let (octave, step) = (degree.div_euclid(7), degree.rem_euclid(7) as usize);
        let alter = sound - (octave * 12 + SEMITONES[step]);
        // Jamais plus d'une double altération.
        match alter {
            3.. => degree += 1,
            ..=-3 => degree -= 1,
            _ => return (step, alter, octave),
        }
    }
}

fn read_step(element: &Element, name: &str) -> Option<usize> {
    let text = element.text_of(name)?;
    STEPS.iter().position(|s| *s == text)
}

fn read_alter(element: &Element, name: &str) -> i32 {
    element
        .text_of(name)
        .and_then(|a| a.parse::<f32>().ok())
        .unwrap_or(0.0)
        .round() as i32
}

/// Écrit une altération : absente si la note est naturelle.
fn write_alter(element: &mut Element, name: &str, alter: i32, before: &[&str]) {
    element.remove(name);
    if alter != 0 {
        element.insert_before(before, Element::with_text(name, alter.to_string()));
    }
}

fn note(note: &mut Element, by: Interval, keys: &[i32; 8], shown: &mut Vec<((usize, i32), i32)>) {
    let staff = note.number::<usize>("staff").unwrap_or(1).clamp(1, 8);
    let tied = note.all("tie").any(|t| t.attr("type") == Some("stop"));
    // Un silence placé à une hauteur précise suit le mouvement.
    if let Some(rest) = note.child_mut("rest") {
        if let (Some(step), Some(octave)) = (
            read_step(rest, "display-step"),
            rest.number::<i32>("display-octave"),
        ) {
            let degree = octave * 7 + step as i32 + by.steps;
            rest.set_text_of("display-step", STEPS[degree.rem_euclid(7) as usize]);
            rest.set_text_of("display-octave", degree.div_euclid(7).to_string());
        }
        return;
    }
    let Some(pitch) = note.child_mut("pitch") else {
        return;
    };
    let (Some(step), Some(octave)) = (read_step(pitch, "step"), pitch.number::<i32>("octave"))
    else {
        return;
    };
    let alter = read_alter(pitch, "alter");
    let (step, alter, octave) = moved(step, alter, octave, by);
    pitch.set_text_of("step", STEPS[step]);
    pitch.set_text_of("octave", octave.to_string());
    write_alter(pitch, "alter", alter, &["octave"]);

    let place = (staff, octave * 7 + step as i32);
    let current = shown
        .iter()
        .find(|(p, _)| *p == place)
        .map_or_else(|| in_key(keys[staff - 1], step), |(_, a)| *a);
    // Une altération de précaution reste, sous sa nouvelle forme.
    let kept = note
        .child("accidental")
        .filter(|a| {
            ["cautionary", "editorial", "parentheses"]
                .iter()
                .any(|n| a.attr(n) == Some("yes"))
        })
        .cloned();
    note.remove("accidental");
    if (alter != current && !tied) || kept.is_some() {
        let name = match alter {
            -2 => "flat-flat",
            -1 => "flat",
            1 => "sharp",
            2 => "double-sharp",
            _ => "natural",
        };
        let mut sign = kept.unwrap_or_else(|| Element::new("accidental"));
        sign.set_text(name);
        let after = [
            "time-modification",
            "stem",
            "notehead",
            "notehead-text",
            "staff",
            "beam",
            "notations",
            "lyric",
            "play",
            "listen",
        ];
        note.insert_before(&after, sign);
    }
    if alter != current {
        shown.retain(|(p, _)| *p != place);
        shown.push((place, alter));
    }
}

fn harmony(harmony: &mut Element, by: Interval) {
    for (part, step, alter) in [
        ("root", "root-step", "root-alter"),
        ("bass", "bass-step", "bass-alter"),
    ] {
        for element in harmony.all_mut(part) {
            let Some(from) = read_step(element, step) else {
                continue;
            };
            let (to, sign, _) = moved(from, read_alter(element, alter), 4, by);
            element.set_text_of(step, STEPS[to]);
            write_alter(element, alter, sign, &[]);
        }
    }
}

fn set_clef(score: &mut Element, clef: Clef) {
    let (sign, line) = match clef {
        Clef::G2 => ("G", "2"),
        Clef::C3 => ("C", "3"),
        Clef::F4 => ("F", "4"),
    };
    score.walk_mut(&mut |e| {
        if e.name == "clef" && e.text_of("sign").is_some_and(|s| s != "percussion") {
            e.set_text_of("sign", sign);
            e.set_text_of("line", line);
            e.remove("clef-octave-change");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music;
    use crate::music::tests::{START, note, score};
    use chantepart_core::instrument::find;

    fn pitches(score: &Element) -> Vec<i32> {
        music::bars(score.child("part").unwrap())
            .iter()
            .flat_map(|b| b.notes.iter().filter_map(|n| n.pitch))
            .collect()
    }

    fn fifths(score: &Element) -> i32 {
        score
            .find(&["part", "measure", "attributes", "key"])
            .unwrap()
            .number("fifths")
            .unwrap()
    }

    fn names(score: &Element) -> Vec<String> {
        let mut out = Vec::new();
        score.walk(&mut |e| {
            if e.name == "note" {
                let p = e.child("pitch").unwrap();
                let sign = e.text_of("accidental").unwrap_or_default();
                out.push(format!(
                    "{}{}{}",
                    p.text_of("step").unwrap(),
                    p.text_of("octave").unwrap(),
                    sign
                ));
            }
        });
        out
    }

    #[test]
    fn intervalles_et_quintes() {
        assert_eq!(
            Interval::of(2),
            Interval {
                steps: 1,
                semitones: 2
            }
        );
        assert_eq!(
            Interval::of(-3),
            Interval {
                steps: -2,
                semitones: -3
            }
        );
        assert_eq!(Interval::of(14).steps, 8);
        for (semitones, wanted) in [
            (0, 0),
            (2, 2),
            (7, 1),
            (5, -1),
            (9, 3),
            (-3, 3),
            (3, -3),
            (-12, 0),
        ] {
            assert_eq!(Interval::of(semitones).fifths(), wanted, "{semitones}");
        }
    }

    #[test]
    fn altere_selon_l_armure() {
        // Trois bémols : si, mi, la.
        assert_eq!(
            (0..7).map(|s| in_key(-3, s)).collect::<Vec<_>>(),
            [0, 0, -1, 0, 0, -1, -1]
        );
        assert_eq!(
            (0..7).map(|s| in_key(2, s)).collect::<Vec<_>>(),
            [1, 0, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn de_la_trompette_au_saxophone_alto() {
        let first = format!(
            "{START}{}{}{}{}",
            note("C5", 2),
            note("F#5", 2),
            note("F#5", 2),
            note("F5", 2)
        );
        let mut score = score(&[&first, &note("E5", 8)]);
        let (from, to) = (
            find("trompette-sib").unwrap(),
            find("saxophone-alto").unwrap(),
        );
        let before = pitches(&score);
        between(&mut score, from, to, 0).unwrap();
        // Une quinte juste au-dessus, avec un dièse à la clé.
        assert_eq!(fifths(&score), 1);
        let after = pitches(&score);
        assert!(before.iter().zip(&after).all(|(a, b)| a + 7 == *b));
        assert_eq!(names(&score), ["G5", "C6sharp", "C6", "C6natural", "B5"]);
        // Aller-retour.
        between(&mut score, to, from, 0).unwrap();
        assert_eq!(pitches(&score), before);
        assert_eq!(names(&score), ["C5", "F5sharp", "F5", "F5natural", "E5"]);
    }

    #[test]
    fn change_de_cle() {
        let mut score = score(&[&(START.to_owned() + &note("C5", 8))]);
        between(
            &mut score,
            find("trompette-sib").unwrap(),
            find("trombone").unwrap(),
            -1,
        )
        .unwrap();
        assert_eq!(pitches(&score), [58]);
        let clef = score
            .find(&["part", "measure", "attributes", "clef"])
            .unwrap();
        assert_eq!(clef.text_of("sign").as_deref(), Some("F"));
        assert_eq!(fifths(&score), -2);
    }

    #[test]
    fn evite_les_armures_extremes() {
        let start = START.replace("<fifths>0", "<fifths>5");
        let mut score = score(&[&(start + &note("B4", 8))]);
        // Cinq dièses, trois de plus : on passe en bémols.
        transpose(&mut score, Interval::of(9));
        assert_eq!(fifths(&score), -4);
        assert_eq!(pitches(&score), [80]);
        assert_eq!(names(&score), ["A5"]);
    }

    #[test]
    fn transpose_accords_et_silences() {
        let harmony = "<harmony><root><root-step>B</root-step><root-alter>-1</root-alter></root><kind>major</kind></harmony>";
        let rest = "<note><rest><display-step>B</display-step><display-octave>4</display-octave></rest><duration>8</duration></note>";
        let mut score = score(&[&format!("{START}{harmony}{rest}")]);
        transpose(&mut score, Interval::of(2));
        let text = score.to_document();
        assert!(text.contains("<root-step>C</root-step>") && !text.contains("root-alter"));
        assert!(text.contains("<display-step>C</display-step><display-octave>5</display-octave>"));
    }
}
