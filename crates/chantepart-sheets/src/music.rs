//! Lit la musique d'une partie : ses mesures, ses notes, et l'ordre dans lequel on les joue.

use crate::xml::Element;

/// Subdivisions d'une noire. Divisible par 2, 3, 5 et 7 : aucun rythme courant n'est arrondi.
pub const QUARTER: i64 = 10_080;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub beats: i64,
    pub unit: i64,
}

impl Time {
    pub fn length(self) -> i64 {
        self.beats * 4 * QUARTER / self.unit
    }
}

/// Note ou silence d'une mesure.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Rang de l'élément parmi ceux de la mesure.
    pub place: usize,
    /// Depuis le début de la mesure.
    pub start: i64,
    pub duration: i64,
    /// Hauteur écrite (MIDI) ; rien pour un silence ou une percussion.
    pub pitch: Option<i32>,
    pub rest: bool,
    pub grace: bool,
    /// Jouée avec la note précédente.
    pub chord: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Bar {
    pub notes: Vec<Note>,
    /// Durée remplie par la voix la plus longue.
    pub filled: i64,
    /// Durée attendue, si l'on connaît le chiffrage.
    pub expected: Option<i64>,
    pub time: Option<(i64, i64)>,
    /// Mesure volontairement incomplète (levée).
    pub partial: bool,
    pub signs: Signs,
}

/// Signes qui changent l'ordre des mesures.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Signs {
    pub forward: bool,
    /// Nombre de passages d'une reprise qui finit ici.
    pub backward: Option<u32>,
    /// Passages pour lesquels cette fin (« volta ») se joue.
    pub ending: Option<Vec<u32>>,
    pub ending_stops: bool,
    pub segno: bool,
    pub coda: bool,
    pub to_coda: bool,
    pub fine: bool,
    pub jump: Option<Jump>,
    /// Double barre : une levée peut suivre.
    pub double: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    DaCapo,
    DalSegno,
}

/// Mesures d'une partie.
pub fn bars(part: &Element) -> Vec<Bar> {
    let mut divisions = 1i64;
    let mut time: Option<Time> = None;
    let mut out: Vec<Bar> = Vec::new();
    for measure in part.all("measure") {
        let mut bar = Bar {
            partial: measure.attr("implicit") == Some("yes"),
            ..Bar::default()
        };
        let mut at = 0i64;
        let mut last = 0i64;
        let scale = |value: i64, divisions: i64| value * QUARTER / divisions.max(1);
        for (place, element) in measure.elements().enumerate() {
            match element.name.as_str() {
                "attributes" => {
                    if let Some(d) = element.number::<i64>("divisions") {
                        divisions = d.clamp(1, 1_000_000);
                    }
                    if let Some(t) = element.child("time") {
                        time = read_time(t);
                    }
                }
                "backup" => {
                    at -= scale(element.number("duration").unwrap_or(0), divisions);
                    at = at.max(0);
                }
                "forward" => {
                    at += scale(element.number("duration").unwrap_or(0), divisions);
                    bar.filled = bar.filled.max(at);
                }
                "note" => {
                    let grace = element.has("grace");
                    let chord = element.has("chord");
                    let duration = if grace {
                        0
                    } else {
                        scale(element.number("duration").unwrap_or(0), divisions)
                            .clamp(0, 64 * QUARTER)
                    };
                    let start = if chord { last } else { at };
                    bar.notes.push(Note {
                        place,
                        start,
                        duration,
                        pitch: element.child("pitch").and_then(pitch),
                        rest: element.has("rest"),
                        grace,
                        chord,
                    });
                    if !chord {
                        last = at;
                        at += duration;
                    }
                    bar.filled = bar.filled.max(at);
                }
                "barline" => barline(element, &mut bar.signs),
                "direction" => direction(element, &mut bar.signs),
                "sound" => sound(element, &mut bar.signs),
                _ => {}
            }
        }
        bar.expected = time.map(Time::length);
        bar.time = time.map(|t| (t.beats, t.unit));
        out.push(bar);
    }
    out
}

fn read_time(time: &Element) -> Option<Time> {
    // « 3+2 / 8 » : les parties s'ajoutent.
    let beats: i64 = time
        .text_of("beats")?
        .split('+')
        .map(|p| p.trim().parse::<i64>().ok())
        .sum::<Option<i64>>()?;
    let unit: i64 = time.number("beat-type")?;
    ((1..=64).contains(&beats) && [1, 2, 4, 8, 16, 32].contains(&unit))
        .then_some(Time { beats, unit })
}

/// Hauteur MIDI d'un élément `<pitch>`.
pub fn pitch(pitch: &Element) -> Option<i32> {
    let step = match pitch.text_of("step")?.as_str() {
        "C" => 0,
        "D" => 2,
        "E" => 4,
        "F" => 5,
        "G" => 7,
        "A" => 9,
        "B" => 11,
        _ => return None,
    };
    let alter = pitch
        .text_of("alter")
        .and_then(|a| a.parse::<f32>().ok())
        .unwrap_or(0.0)
        .round() as i32;
    let octave: i32 = pitch.number("octave")?;
    Some((octave.clamp(-1, 10) + 1) * 12 + step + alter)
}

fn barline(line: &Element, signs: &mut Signs) {
    let style = line.text_of("bar-style").unwrap_or_default();
    signs.double |= style.starts_with("light-") || style == "heavy-light";
    signs.segno |= line.has("segno");
    signs.coda |= line.has("coda");
    if let Some(repeat) = line.child("repeat") {
        match repeat.attr("direction") {
            Some("forward") => signs.forward = true,
            Some("backward") => {
                let times = repeat.attr("times").and_then(|t| t.parse().ok());
                signs.backward = Some(times.unwrap_or(2).clamp(2, 8));
            }
            _ => {}
        }
    }
    if let Some(ending) = line.child("ending") {
        let kind = ending.attr("type");
        if kind == Some("start") {
            let numbers = ending
                .attr("number")
                .unwrap_or("1")
                .split([',', ' '])
                .filter_map(|n| n.trim_end_matches('.').parse().ok())
                .collect::<Vec<u32>>();
            signs.ending = Some(if numbers.is_empty() { vec![1] } else { numbers });
        }
        signs.ending_stops |= matches!(kind, Some("stop" | "discontinue"));
    }
}

fn direction(direction: &Element, signs: &mut Signs) {
    if let Some(s) = direction.child("sound") {
        sound(s, signs);
    }
    for kind in direction.all("direction-type") {
        signs.segno |= kind.has("segno");
        let coda = kind.has("coda");
        let mut words = String::new();
        for w in kind.all("words") {
            words.push(' ');
            words.push_str(&w.text().to_lowercase());
        }
        let words: String = words
            .chars()
            .filter(|c| !matches!(c, '.' | ',' | ' '))
            .collect();
        if words.starts_with("dc") || words.contains("dacapo") {
            signs.jump = Some(Jump::DaCapo);
        } else if words.starts_with("ds") || words.contains("dalsegno") {
            signs.jump = Some(Jump::DalSegno);
        } else if words == "fine" || words == "fin" {
            signs.fine = true;
        } else if words.contains("tocoda") || words == "allacoda" {
            signs.to_coda = true;
        } else if words == "coda" || coda {
            signs.coda = true;
        }
    }
}

fn sound(sound: &Element, signs: &mut Signs) {
    if sound.attr("dacapo") == Some("yes") {
        signs.jump = Some(Jump::DaCapo);
    }
    if sound.attr("dalsegno").is_some() {
        signs.jump = Some(Jump::DalSegno);
    }
    signs.fine |= sound.attr("fine").is_some();
    signs.to_coda |= sound.attr("tocoda").is_some();
    signs.segno |= sound.attr("segno").is_some();
    signs.coda |= sound.attr("coda").is_some();
}

/// Ordre dans lequel les mesures se jouent, reprises, fins et renvois compris.
pub fn order(bars: &[Bar]) -> Vec<usize> {
    let limit = bars.len() * 8 + 16;
    let codas: Vec<usize> = (0..bars.len()).filter(|i| bars[*i].signs.coda).collect();
    // Deux signes de coda : le premier dit d'où partir, le second où arriver.
    let leave = bars
        .iter()
        .position(|b| b.signs.to_coda)
        .or_else(|| (codas.len() >= 2).then(|| codas[0]));
    let land = codas.last().copied().filter(|c| Some(*c) != leave);
    let mut out = Vec::new();
    let (mut at, mut start, mut pass) = (0, 0, 1u32);
    let mut returned = false;
    while at < bars.len() && out.len() < limit {
        let signs = &bars[at].signs;
        if signs.forward && at != start {
            (start, pass) = (at, 1);
        }
        if let Some(numbers) = &signs.ending {
            let end = (at..bars.len())
                .find(|i| bars[*i].signs.ending_stops)
                .unwrap_or(at);
            // Après un renvoi, seule la dernière fin se joue.
            let another = bars.get(end + 1).is_some_and(|b| b.signs.ending.is_some());
            let skip = if returned {
                another
            } else {
                !numbers.contains(&pass) && another
            };
            if skip {
                at = end + 1;
                continue;
            }
        }
        out.push(at);
        if returned && signs.fine {
            break;
        }
        if returned
            && Some(at) == leave
            && let Some(land) = land.filter(|l| *l > at)
        {
            at = land;
            continue;
        }
        if let Some(times) = signs.backward.filter(|_| !returned) {
            // Une fin numérotée vaut autant de passages que la suivante l'annonce.
            let wanted = bars[at + 1..]
                .first()
                .and_then(|b| b.signs.ending.as_ref())
                .and_then(|n| n.iter().max())
                .map_or(times, |n| times.max(*n));
            if pass < wanted {
                pass += 1;
                at = start;
                continue;
            }
            (start, pass) = (at + 1, 1);
        }
        if let Some(jump) = signs.jump.filter(|_| !returned) {
            returned = true;
            at = match jump {
                Jump::DaCapo => 0,
                Jump::DalSegno => bars.iter().position(|b| b.signs.segno).unwrap_or(0),
            };
            continue;
        }
        at += 1;
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xml::parse;

    /// Partition d'une partie. Chaque mesure est donnée en MusicXML.
    pub fn score(measures: &[&str]) -> Element {
        let body: String = measures
            .iter()
            .enumerate()
            .map(|(i, m)| format!("<measure number=\"{}\">{m}</measure>", i + 1))
            .collect();
        parse(&format!(
            "<score-partwise><part-list><score-part id=\"P1\"><part-name>Trompette</part-name></score-part></part-list><part id=\"P1\">{body}</part></score-partwise>"
        ))
        .unwrap()
    }

    pub const START: &str = "<attributes><divisions>2</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>";

    /// « C5 2 » → une note de deux divisions ; « r 4 » → un silence.
    pub fn note(name: &str, duration: i64) -> String {
        let kind = match duration {
            1 => "eighth",
            2 => "quarter",
            4 => "half",
            _ => "whole",
        };
        if name == "r" {
            return format!(
                "<note><rest/><duration>{duration}</duration><voice>1</voice><type>{kind}</type></note>"
            );
        }
        let (step, rest) = name.split_at(1);
        let (alter, octave) = match rest.as_bytes()[0] {
            b'#' => ("<alter>1</alter>", &rest[1..]),
            b'b' => ("<alter>-1</alter>", &rest[1..]),
            _ => ("", rest),
        };
        format!(
            "<note><pitch><step>{step}</step>{alter}<octave>{octave}</octave></pitch><duration>{duration}</duration><voice>1</voice><type>{kind}</type></note>"
        )
    }

    #[test]
    fn mesure_a_deux_voix() {
        let first = format!(
            "{START}{}{}<backup><duration>8</duration></backup>{}",
            note("C5", 4),
            note("E5", 2),
            note("A#4", 8)
        );
        let part = score(&[&first]);
        let bar = &bars(part.child("part").unwrap())[0];
        assert_eq!(bar.expected, Some(4 * QUARTER));
        assert_eq!(bar.filled, 4 * QUARTER);
        let seen: Vec<_> = bar
            .notes
            .iter()
            .map(|n| (n.start / QUARTER, n.duration / QUARTER, n.pitch.unwrap()))
            .collect();
        assert_eq!(seen, [(0, 2, 72), (2, 1, 76), (0, 4, 70)]);
    }

    fn played(signs: &[(usize, Signs)], count: usize) -> Vec<usize> {
        let mut bars = vec![Bar::default(); count];
        for (i, s) in signs {
            bars[*i].signs = s.clone();
        }
        order(&bars).iter().map(|i| i + 1).collect()
    }

    #[test]
    fn reprises_et_fins() {
        let end = |n: u32, back: bool| Signs {
            ending: Some(vec![n]),
            ending_stops: true,
            backward: back.then_some(2),
            ..Signs::default()
        };
        let back = Signs {
            backward: Some(2),
            ..Signs::default()
        };
        assert_eq!(played(&[(1, back)], 3), [1, 2, 1, 2, 3]);
        let forward = Signs {
            forward: true,
            ..Signs::default()
        };
        let signs = [(1, forward), (2, end(1, true)), (3, end(2, false))];
        assert_eq!(played(&signs, 5), [1, 2, 3, 2, 4, 5]);
    }

    #[test]
    fn da_capo_al_fine_et_coda() {
        let jump = |jump| Signs {
            jump: Some(jump),
            ..Signs::default()
        };
        let fine = Signs {
            fine: true,
            ..Signs::default()
        };
        assert_eq!(
            played(&[(1, fine), (3, jump(Jump::DaCapo))], 4),
            [1, 2, 3, 4, 1, 2]
        );
        let segno = Signs {
            segno: true,
            ..Signs::default()
        };
        let coda = Signs {
            coda: true,
            ..Signs::default()
        };
        let signs = [
            (1, segno),
            (2, coda.clone()),
            (3, jump(Jump::DalSegno)),
            (4, coda),
        ];
        assert_eq!(played(&signs, 5), [1, 2, 3, 4, 2, 3, 5]);
        // Un renvoi sans fin ne boucle jamais.
        assert!(played(&[(0, jump(Jump::DaCapo))], 1).len() < 30);
    }
}
