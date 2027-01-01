//! Interprète une partition écrite : tempo, nuances, liaisons, reprises.

use chantepart_core::instrument::Instrument;
use chantepart_core::midi::{self, Heard};
use chantepart_core::perform::{self, Played};
use chantepart_core::{Error, Result, text};
use serde::Serialize;

use crate::music::{self, QUARTER};
use crate::xml::Element;

const DEFAULT_TEMPO: f64 = 100.0;
/// Une partition de plus de temps que cela est une erreur de lecture.
const MAX_SECONDS: f64 = 3600.0;

/// Moment où une note écrite se fait entendre.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moment {
    /// Identifiant de la note dans la partition.
    pub id: String,
    pub from: f64,
    pub to: f64,
}

/// Début d'une mesure ; une mesure reprise en a plusieurs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BarStart {
    /// Rang de la mesure, à partir de 1.
    pub measure: usize,
    pub from: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Performance {
    pub notes: Vec<Moment>,
    pub bars: Vec<BarStart>,
    pub duration: f64,
    /// Noires par minute au début.
    pub tempo: f64,
    #[serde(skip)]
    played: Vec<Played>,
}

impl Performance {
    /// Son stéréo entrelacé, à la fréquence de [`perform::RATE`].
    pub fn sound(&self, instrument: &Instrument) -> Result<Vec<f32>> {
        perform::play(instrument, &self.played)
    }

    pub fn midi(&self, instrument: &Instrument) -> Result<Vec<u8>> {
        let notes: Vec<Heard> = self
            .played
            .iter()
            .map(|n| Heard {
                from: n.from,
                to: n.to,
                pitch: n.pitch.round() as i32,
                force: n.force,
            })
            .collect();
        midi::heard(&notes, instrument.sound.program, self.tempo)
    }
}

/// Ce qui change la façon de jouer, à un endroit de la mesure.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    /// Noires par minute.
    Tempo(f64),
    Force(f32),
    /// Un seul accent, puis retour à la nuance.
    Jab(f32),
    /// Crescendo (+) ou decrescendo (-), jusqu'à `WedgeEnd`.
    Wedge(f32),
    WedgeEnd,
}

/// Tempo écrit au début d'une partie, ou un tempo courant.
pub fn written_tempo(part: &Element) -> f64 {
    let measures: Vec<&Element> = part.all("measure").take(4).collect();
    start_tempo(&measures_changes(&measures))
}

/// Indications de mouvement écrites dans une mesure : « Allegro », « ♩ = 120 »…
pub fn tempo_marks(measure: &Element) -> impl Iterator<Item = &Element> {
    measure.all("direction").filter(|mark| {
        let mut changes = Vec::new();
        direction(mark, 0, &mut changes);
        changes.iter().any(|(_, c)| matches!(c, Change::Tempo(_)))
    })
}

fn start_tempo(changes: &[Vec<(i64, Change)>]) -> f64 {
    changes
        .iter()
        .take(4)
        .flatten()
        .find_map(|(_, c)| match c {
            Change::Tempo(t) => Some(*t),
            _ => None,
        })
        .unwrap_or(DEFAULT_TEMPO)
}

/// Prépare l'interprétation de la première partie de la partition. `transposition` est celle de
/// l'instrument, `tempo` remplace celui qui est écrit.
pub fn interpret(
    score: &Element,
    transposition: i32,
    tempo: Option<f64>,
    speed: f64,
) -> Result<Performance> {
    let part = score
        .child("part")
        .ok_or_else(|| Error::Sheet(text!("Cette partition est vide.", "This score is empty.")))?;
    let bars = music::bars(part);
    let measures: Vec<&Element> = part.all("measure").collect();
    let changes: Vec<Vec<(i64, Change)>> = measures_changes(&measures);
    let start_tempo = tempo.unwrap_or_else(|| start_tempo(&changes));
    let speed = speed.clamp(0.25, 2.0);
    let mut out = Performance {
        tempo: start_tempo,
        ..Performance::default()
    };
    let mut clock = 0.0;
    let mut pace = start_tempo;
    let mut force = 0.55f32;
    let mut wedge = 0.0f32;
    // Notes prolongées par une liaison : (hauteur, rang dans `played`).
    let mut held: Vec<(i32, usize)> = Vec::new();
    let mut slurs = 0i32;
    let mut previous: Option<usize> = None;
    let mut last_end = -1.0;

    for index in music::order(&bars) {
        let bar = &bars[index];
        let elements: Vec<&Element> = measures[index].elements().collect();
        // Une mesure mal lue garde sa vraie longueur : on entend ce qui est écrit.
        let length = if bar.filled > 0 {
            bar.filled
        } else {
            bar.expected.unwrap_or(4 * QUARTER)
        };
        let mut pending = changes[index].iter().peekable();
        // Repères : (position, secondes) à chaque changement de tempo.
        let mut anchor = (0i64, clock);
        out.bars.push(BarStart {
            measure: index + 1,
            from: clock,
        });
        let mut order: Vec<usize> = (0..bar.notes.len()).collect();
        order.sort_by_key(|i| (bar.notes[*i].start, *i));
        let mut stretch = 0.0;
        let mut jab = 0.0f32;
        let mut graces: Vec<usize> = Vec::new();
        for i in order {
            let note = &bar.notes[i];
            while let Some((at, change)) = pending.next_if(|(at, _)| *at <= note.start) {
                match *change {
                    Change::Tempo(t) => {
                        if tempo.is_none() {
                            anchor = (*at, seconds(anchor, *at, pace, speed));
                            pace = t;
                        }
                    }
                    Change::Force(f) => (force, wedge) = (f, 0.0),
                    Change::Jab(f) => jab = f,
                    Change::Wedge(w) => wedge = w,
                    Change::WedgeEnd => wedge = 0.0,
                }
            }
            let element = elements[note.place];
            if note.grace {
                if note.pitch.is_some() {
                    graces.push(i);
                }
                continue;
            }
            let from = seconds(anchor, note.start, pace, speed) + stretch;
            let mut to = seconds(anchor, note.start + note.duration, pace, speed) + stretch;
            let marks = Marks::read(element);
            if marks.fermata && !note.chord {
                let extra = (to - from) * 0.7;
                stretch += extra;
                to += extra;
            }
            let id = element.attr("id").unwrap_or_default();
            if let (false, id) = (id.is_empty(), id) {
                out.notes.push(Moment {
                    id: id.to_owned(),
                    from,
                    to,
                });
            }
            if note.rest || note.pitch.is_none() {
                if note.rest && !note.chord {
                    previous = None;
                }
                continue;
            }
            let written = note.pitch.unwrap_or(60);
            force = (force + wedge * note.duration as f32 / QUARTER as f32).clamp(0.2, 0.95);

            // Une note liée à la même note se prolonge, sans nouvelle attaque.
            if marks.tie_stop
                && let Some(k) = held.iter().position(|(p, _)| *p == written)
            {
                let (_, rank) = held.remove(k);
                out.played[rank].to = to;
                last_end = to;
                if marks.tie_start {
                    held.push((written, rank));
                }
                slurs = (slurs + marks.slur_starts - marks.slur_stops).max(0);
                continue;
            }
            let from = play_graces(
                &mut out,
                &elements,
                bar,
                &mut graces,
                from,
                to,
                transposition,
                force,
            );
            let accent = match note.start {
                0 => 0.04,
                _ if note.start % QUARTER == 0 => 0.0,
                _ => -0.02,
            };
            let tied_in = !note.chord
                && slurs > 0
                && previous.is_some_and(|p| (out.played[p].to - from).abs() < 0.03);
            if tied_in && let Some(p) = previous {
                out.played[p].tied_out = true;
                out.played[p].to = from;
            }
            slurs = (slurs + marks.slur_starts - marks.slur_stops).max(0);
            let share = match (marks.staccato, slurs > 0) {
                (true, _) => 0.5,
                (_, true) => 1.0,
                _ if marks.tenuto => 0.98,
                _ => 0.93,
            };
            let rank = out.played.len();
            let marks_force = if marks.accent { 0.14 } else { 0.0 } + jab;
            out.played.push(Played {
                from,
                to: if marks.tie_start {
                    to
                } else {
                    (from + (to - from) * share).max(from + 0.05)
                },
                pitch: f64::from(written - transposition),
                force: (force + accent + marks_force).clamp(0.15, 1.0),
                loud: force >= 0.48,
                tied_in,
                tied_out: false,
                closing: marks.breath,
            });
            last_end = to;
            jab = 0.0;
            if marks.tie_start {
                held.push((written, rank));
            }
            if !note.chord {
                previous = Some(rank);
            }
        }
        // Les changements placés après la dernière note valent pour la suite.
        for (at, change) in pending {
            match *change {
                Change::Tempo(t) if tempo.is_none() => {
                    anchor = (*at, seconds(anchor, *at, pace, speed));
                    pace = t;
                }
                Change::Force(f) => (force, wedge) = (f, 0.0),
                Change::Wedge(w) => wedge = w,
                Change::WedgeEnd => wedge = 0.0,
                _ => {}
            }
        }
        clock = seconds(anchor, length, pace, speed) + stretch;
        if clock > MAX_SECONDS {
            return Err(Error::Sheet(text!(
                "Cette partition est trop longue pour être jouée.",
                "This score is too long to be played."
            )));
        }
    }
    // Une note suivie d'un silence finit une phrase.
    for i in 0..out.played.len() {
        let end = out.played[i].to;
        let next = out.played[i + 1..]
            .iter()
            .map(|n| n.from)
            .find(|f| *f > out.played[i].from);
        out.played[i].closing |= !out.played[i].tied_out && next.is_none_or(|n| n > end + 0.25);
    }
    out.duration = clock.max(last_end);
    Ok(out)
}

fn seconds((position, time): (i64, f64), at: i64, pace: f64, speed: f64) -> f64 {
    time + (at - position) as f64 / QUARTER as f64 * 60.0 / (pace * speed)
}

/// Petites notes : elles prennent un peu du temps de la note qui les suit.
#[allow(clippy::too_many_arguments)]
fn play_graces(
    out: &mut Performance,
    elements: &[&Element],
    bar: &music::Bar,
    graces: &mut Vec<usize>,
    from: f64,
    to: f64,
    transposition: i32,
    force: f32,
) -> f64 {
    let count = graces.len();
    if count == 0 {
        return from;
    }
    let each = (0.09f64).min((to - from) * 0.5 / count as f64);
    for (k, i) in graces.drain(..).enumerate() {
        let note = &bar.notes[i];
        let start = from + k as f64 * each;
        if let Some(id) = elements[note.place].attr("id") {
            out.notes.push(Moment {
                id: id.to_owned(),
                from: start,
                to: start + each,
            });
        }
        out.played.push(Played {
            from: start,
            to: start + each,
            pitch: f64::from(note.pitch.unwrap_or(60) - transposition),
            force: (force - 0.05).max(0.15),
            loud: force >= 0.48,
            tied_in: k > 0,
            tied_out: true,
            closing: false,
        });
    }
    from + each * count as f64
}

/// Signes portés par une note.
#[derive(Default)]
struct Marks {
    tie_start: bool,
    tie_stop: bool,
    slur_starts: i32,
    slur_stops: i32,
    staccato: bool,
    tenuto: bool,
    accent: bool,
    fermata: bool,
    breath: bool,
}

impl Marks {
    fn read(note: &Element) -> Self {
        let mut out = Self::default();
        for tie in note.all("tie") {
            match tie.attr("type") {
                Some("start") => out.tie_start = true,
                Some("stop") => out.tie_stop = true,
                _ => {}
            }
        }
        for notations in note.all("notations") {
            for sign in notations.elements() {
                match sign.name.as_str() {
                    "slur" => match sign.attr("type") {
                        Some("start") => out.slur_starts += 1,
                        Some("stop") => out.slur_stops += 1,
                        _ => {}
                    },
                    "fermata" => out.fermata = true,
                    "articulations" => {
                        for mark in sign.elements() {
                            match mark.name.as_str() {
                                "staccato" | "staccatissimo" | "spiccato" => out.staccato = true,
                                "tenuto" => out.tenuto = true,
                                "accent" | "strong-accent" => out.accent = true,
                                "detached-legato" => out.tenuto = true,
                                "breath-mark" | "caesura" => out.breath = true,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

/// Tempos et nuances de chaque mesure, avec leur position.
fn measures_changes(measures: &[&Element]) -> Vec<Vec<(i64, Change)>> {
    let mut divisions = 1i64;
    measures
        .iter()
        .map(|measure| {
            let mut out = Vec::new();
            let mut at = 0i64;
            for element in measure.elements() {
                let length = || element.number::<i64>("duration").unwrap_or(0) * QUARTER;
                match element.name.as_str() {
                    "attributes" => {
                        if let Some(d) = element.number::<i64>("divisions") {
                            divisions = d.clamp(1, 1_000_000);
                        }
                    }
                    "backup" => at = (at - length() / divisions).max(0),
                    "forward" => at += length() / divisions,
                    "note" if !element.has("chord") && !element.has("grace") => {
                        at += length() / divisions;
                    }
                    "sound" => {
                        if let Some(t) = tempo_of(element) {
                            out.push((at, Change::Tempo(t)));
                        }
                    }
                    "direction" => direction(element, at, &mut out),
                    _ => {}
                }
            }
            out.sort_by_key(|(at, _)| *at);
            out
        })
        .collect()
}

fn tempo_of(sound: &Element) -> Option<f64> {
    let tempo: f64 = sound.attr("tempo")?.parse().ok()?;
    (20.0..=400.0).contains(&tempo).then_some(tempo)
}

fn direction(direction: &Element, at: i64, out: &mut Vec<(i64, Change)>) {
    let written = direction.child("sound").and_then(tempo_of);
    if let Some(tempo) = written {
        out.push((at, Change::Tempo(tempo)));
    }
    for kind in direction.all("direction-type") {
        for sign in kind.elements() {
            match sign.name.as_str() {
                "dynamics" => {
                    let name = sign.elements().next().map(|e| e.name.clone());
                    if let Some(change) = name.as_deref().and_then(nuance) {
                        out.push((at, change));
                    }
                }
                "wedge" => out.push((
                    at,
                    match sign.attr("type") {
                        Some("crescendo") => Change::Wedge(0.045),
                        Some("diminuendo") => Change::Wedge(-0.045),
                        _ => Change::WedgeEnd,
                    },
                )),
                "metronome" if written.is_none() => {
                    if let Some(tempo) = metronome(sign) {
                        out.push((at, Change::Tempo(tempo)));
                    }
                }
                "words" if written.is_none() => {
                    if let Some(tempo) = tempo_word(&sign.text()) {
                        out.push((at, Change::Tempo(tempo)));
                    }
                }
                _ => {}
            }
        }
    }
}

fn nuance(name: &str) -> Option<Change> {
    Some(match name {
        "pppp" | "ppp" | "pp" => Change::Force(0.28),
        "p" => Change::Force(0.38),
        "mp" => Change::Force(0.47),
        "mf" => Change::Force(0.57),
        "f" => Change::Force(0.7),
        "ff" | "fff" | "ffff" => Change::Force(0.84),
        "fp" => Change::Force(0.4),
        "sf" | "sfz" | "sffz" | "fz" | "rf" | "rfz" => Change::Jab(0.2),
        _ => return None,
    })
}

/// « ♩. = 72 » → noires par minute.
fn metronome(sign: &Element) -> Option<f64> {
    let unit = match sign.text_of("beat-unit")?.as_str() {
        "whole" => 4.0,
        "half" => 2.0,
        "quarter" => 1.0,
        "eighth" => 0.5,
        "16th" => 0.25,
        _ => return None,
    };
    let digits: String = sign
        .text_of("per-minute")?
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let dotted = if sign.has("beat-unit-dot") { 1.5 } else { 1.0 };
    let tempo = digits.parse::<f64>().ok()? * unit * dotted;
    (20.0..=400.0).contains(&tempo).then_some(tempo)
}

/// Mouvement écrit en toutes lettres : une valeur courante pour chacun.
fn tempo_word(text: &str) -> Option<f64> {
    const WORDS: [(&str, f64); 22] = [
        ("larghetto", 63.0),
        ("largo", 50.0),
        ("lento", 54.0),
        ("lent", 58.0),
        ("grave", 44.0),
        ("adagio", 66.0),
        ("andantino", 88.0),
        ("andante", 80.0),
        ("moderato", 100.0),
        ("modere", 100.0),
        ("allegretto", 112.0),
        ("allegro", 126.0),
        ("vivace", 144.0),
        ("vif", 140.0),
        ("presto", 172.0),
        ("marcia", 112.0),
        ("marche", 112.0),
        ("march", 112.0),
        ("valse", 160.0),
        ("waltz", 160.0),
        ("gai", 126.0),
        ("anime", 126.0),
    ];
    let name = crate::names::normalize(text);
    // « 120 » écrit à la suite l'emporte.
    if let Some((_, value)) = text.rsplit_once('=')
        && let Ok(tempo) = value
            .trim()
            .trim_matches(|c: char| !c.is_ascii_digit())
            .parse::<f64>()
        && (30.0..=300.0).contains(&tempo)
    {
        return Some(tempo);
    }
    name.split(' ')
        .find_map(|word| WORDS.iter().find(|(w, _)| *w == word))
        .map(|(_, tempo)| *tempo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};
    use chantepart_core::instrument::find;

    fn with_ids(mut score: Element) -> Element {
        let mut count = 0;
        score.walk_mut(&mut |e| {
            if e.name == "note" {
                count += 1;
                e.set_attr("id", format!("note-{count}"));
            }
        });
        score
    }

    const TEMPO: &str = "<direction><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>60</per-minute></metronome></direction-type></direction>";

    fn plain(measures: &[&str]) -> Element {
        let mut all: Vec<String> = measures.iter().map(|m| (*m).to_owned()).collect();
        all[0] = format!("{START}{TEMPO}{}", all[0]);
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        with_ids(score(&all))
    }

    #[test]
    fn joue_au_tempo_ecrit() {
        let score = plain(&[
            &(note("C5", 2) + &note("r", 2) + &note("D5", 4)),
            &note("E5", 8),
        ]);
        let p = interpret(&score, 2, None, 1.0).unwrap();
        assert_eq!(p.tempo, 60.0);
        assert!((p.duration - 8.0).abs() < 1e-9);
        assert_eq!(p.notes.len(), 4);
        assert!((p.notes[2].from - 2.0).abs() < 1e-9);
        assert_eq!(
            p.bars[1],
            BarStart {
                measure: 2,
                from: 4.0
            }
        );
        // La trompette sonne un ton plus bas que ce qu'elle lit.
        assert_eq!(p.played[0].pitch, 70.0);
        assert!(p.played[0].closing && !p.played[1].closing);
        let slow = interpret(&score, 2, None, 0.5).unwrap();
        assert!((slow.duration - 16.0).abs() < 1e-9);
        assert!((interpret(&score, 2, Some(120.0), 1.0).unwrap().duration - 4.0).abs() < 1e-9);
    }

    #[test]
    fn reprises_et_prolongations() {
        let tied = |kind: &str| {
            note("C5", 8).replace("<voice>", &format!("<tie type=\"{kind}\"/><voice>"))
        };
        let back = "<barline location=\"right\"><repeat direction=\"backward\"/></barline>";
        let score = plain(&[&tied("start"), &(tied("stop") + back)]);
        let p = interpret(&score, 0, None, 1.0).unwrap();
        assert_eq!(
            p.bars.iter().map(|b| b.measure).collect::<Vec<_>>(),
            [1, 2, 1, 2]
        );
        assert_eq!(p.played.len(), 2);
        assert!((p.played[0].to - 7.44).abs() < 0.6, "{}", p.played[0].to);
        // Les deux notes liées s'allument l'une après l'autre.
        assert_eq!(p.notes.len(), 4);
    }

    #[test]
    fn nuances_et_articulations() {
        let mark =
            |n: &str, m: &str| n.replace("</note>", &format!("<notations>{m}</notations></note>"));
        let forte =
            "<direction><direction-type><dynamics><f/></dynamics></direction-type></direction>";
        let first = mark(&note("C5", 2), "<slur type=\"start\"/>")
            + &mark(&note("D5", 2), "<slur type=\"stop\"/>")
            + forte
            + &mark(&note("E5", 2), "<articulations><staccato/></articulations>")
            + &note("F5", 2);
        let p = interpret(&plain(&[&first]), 0, None, 1.0).unwrap().played;
        assert!(p[0].tied_out && p[1].tied_in && !p[1].tied_out);
        assert!(p[2].force > p[1].force && p[2].to - p[2].from < 0.6);
        assert!(!p[2].tied_in);
    }

    #[test]
    fn petites_notes() {
        let grace =
            "<note><grace/><pitch><step>B</step><octave>4</octave></pitch><voice>1</voice></note>";
        let p = interpret(
            &plain(&[&(grace.to_owned() + &note("C5", 8))]),
            0,
            None,
            1.0,
        )
        .unwrap();
        assert_eq!(p.played.len(), 2);
        assert!(p.played[0].from < 1e-9 && p.played[1].from > 0.05);
        assert_eq!(p.notes.len(), 2);
    }

    #[test]
    fn tempos_en_toutes_lettres() {
        assert_eq!(tempo_word("Allegro ma non troppo"), Some(126.0));
        assert_eq!(tempo_word("♩ = 96"), Some(96.0));
        assert_eq!(tempo_word("Modéré"), Some(100.0));
        assert_eq!(tempo_word("dolce"), None);
    }

    #[test]
    fn fait_entendre_l_instrument() {
        let score = plain(&[&note("C5", 8)]);
        let trumpet = find("trompette-sib").unwrap();
        let p = interpret(&score, trumpet.transposition, None, 1.0).unwrap();
        let sound = p.sound(trumpet).unwrap();
        assert!(sound.iter().any(|s| s.abs() > 0.2));
        assert!(interpret(&Element::new("score-partwise"), 0, None, 1.0).is_err());
    }
}
