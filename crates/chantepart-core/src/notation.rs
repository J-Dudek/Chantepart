//! Notes en mesure et découpage en figures (rondes, noires, triolets, liaisons…).

use serde::{Deserialize, Serialize};

/// Durées exprimées en douzièmes de temps : doubles croches (3) et triolets (4).
pub const BEAT: u32 = 12;

/// Mesure : nombre de temps, divisés en deux (2/4, 3/4, 4/4) ou en trois (6/8, 9/8, 12/8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meter {
    pub beats: u8,
    pub compound: bool,
}

impl Meter {
    /// Durée d'un temps : une noire, ou une noire pointée.
    pub fn beat(self) -> u32 {
        if self.compound { BEAT * 3 / 2 } else { BEAT }
    }

    pub fn bar(self) -> u32 {
        u32::from(self.beats) * self.beat()
    }

    /// Chiffrage écrit sur la portée.
    pub fn signature(self) -> (u8, u8) {
        if self.compound {
            (self.beats * 3, 8)
        } else {
            (self.beats, 4)
        }
    }
}

impl From<u8> for Meter {
    fn from(beats: u8) -> Self {
        Self {
            beats,
            compound: false,
        }
    }
}

/// Note de la partition, telle que l'utilisateur la modifie.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: u32,
    pub start: u32,
    pub duration: u32,
    /// Hauteur écrite (MIDI).
    pub pitch: i32,
    /// Liaison d'expression vers la note suivante.
    #[serde(default)]
    pub slur: bool,
    /// Respiration après la note.
    #[serde(default)]
    pub breath: bool,
    /// Voix parlée : seul le rythme compte (tête de note en croix).
    #[serde(default)]
    pub spoken: bool,
    /// Syllabe chantée. Un tiret final annonce la suite du mot.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lyric: String,
}

impl Note {
    pub fn end(&self) -> u32 {
        self.start + self.duration
    }
}

/// Figure élémentaire à l'intérieur d'une mesure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    /// Position dans la mesure.
    pub at: u32,
    pub ticks: u32,
    /// Indice de la note dans la liste, ou `None` pour un silence.
    pub note: Option<usize>,
    pub tie_in: bool,
    pub tie_out: bool,
    pub triplet: bool,
}

impl Figure {
    /// Type MusicXML et présence d'un point.
    pub fn value(&self) -> (&'static str, bool) {
        if self.triplet {
            return if self.ticks == 8 {
                ("quarter", false)
            } else {
                ("eighth", false)
            };
        }
        match self.ticks {
            72 => ("whole", true),
            48 => ("whole", false),
            36 => ("half", true),
            24 => ("half", false),
            18 => ("quarter", true),
            12 => ("quarter", false),
            9 => ("eighth", true),
            6 => ("eighth", false),
            _ => ("16th", false),
        }
    }

    pub fn beams(&self) -> u8 {
        match self.value().0 {
            "eighth" => 1,
            "16th" => 2,
            _ => 0,
        }
    }
}

/// Remet une liste de notes en état d'être gravée : ordre, chevauchements,
/// positions impossibles à écrire.
pub fn normalise(notes: &mut Vec<Note>) {
    normalise_as(notes, false);
}

/// Comme [`normalise`] ; en mesure ternaire, tout tombe sur la grille des doubles croches.
pub fn normalise_as(notes: &mut Vec<Note>, compound: bool) {
    notes.retain(|n| n.duration > 0 && (0..=127).contains(&n.pitch));
    notes.sort_by_key(|n| (n.start, n.id));
    notes.dedup_by_key(|n| n.start);
    // Un temps est soit binaire, soit ternaire ; en cas de mélange, le binaire l'emporte.
    let mut binary = std::collections::HashSet::new();
    let mut ternary = std::collections::HashSet::new();
    for tick in notes.iter().flat_map(|n| [n.start, n.end()]) {
        let (beat, rest) = (tick / BEAT, tick % BEAT);
        if rest == 0 {
            continue;
        }
        if rest % 4 == 0 {
            ternary.insert(beat);
        } else {
            binary.insert(beat);
        }
    }
    let snap = |tick: u32| {
        if compound {
            return (tick + 1) / 3 * 3;
        }
        let (beat, rest) = (tick / BEAT, tick % BEAT);
        if rest == 0 || (rest % 4 == 0 && !binary.contains(&beat)) {
            tick
        } else {
            beat * BEAT + (rest + 1) / 3 * 3
        }
    };
    for note in notes.iter_mut() {
        let (start, end) = (snap(note.start), snap(note.end()));
        note.start = start;
        note.duration = end.max(start + 3) - start;
    }
    notes.dedup_by_key(|n| n.start);
    for i in 1..notes.len() {
        let limit = notes[i].start - notes[i - 1].start;
        let previous = &mut notes[i - 1];
        previous.duration = previous.duration.min(limit);
    }
}

/// Répartit les notes en mesures de `meter` temps.
pub fn measures(notes: &[Note], meter: impl Into<Meter>) -> Vec<Vec<Figure>> {
    let meter = meter.into();
    let bar = meter.bar();
    let count = notes.last().map_or(1, |n| n.end().div_ceil(bar).max(1));
    let mut out = vec![Vec::new(); count as usize];
    let mut triplets = std::collections::HashSet::new();
    for tick in notes.iter().flat_map(|n| [n.start, n.end()]) {
        if matches!(tick % BEAT, 4 | 8) {
            triplets.insert(tick / BEAT);
        }
    }
    let mut clock = 0;
    let mut place = |note: Option<usize>, start: u32, end: u32| {
        let mut at = start;
        while at < end {
            let measure = at / bar;
            let origin = measure * bar;
            let stop = end.min(origin + bar);
            let is_triplet = triplets.contains(&(at / BEAT));
            let room = (stop - at).min(until_mode_change(&triplets, at, stop));
            let ticks = if meter.compound {
                longest_compound(at - origin, stop - at, bar, note.is_none())
            } else {
                longest(at - origin, room, bar, is_triplet, note.is_none())
            };
            out[measure as usize].push(Figure {
                at: at - origin,
                ticks,
                note,
                tie_in: note.is_some() && at > start,
                tie_out: note.is_some() && at + ticks < end,
                triplet: is_triplet,
            });
            at += ticks;
        }
    };
    for (i, note) in notes.iter().enumerate() {
        place(None, clock, note.start);
        place(Some(i), note.start, note.end());
        clock = note.end();
    }
    place(None, clock, count * bar);
    out
}

/// Distance jusqu'au prochain temps ternaire (ou jusqu'à la fin du temps ternaire courant).
fn until_mode_change(triplets: &std::collections::HashSet<u32>, at: u32, stop: u32) -> u32 {
    let beat = at / BEAT;
    if triplets.contains(&beat) {
        return (beat + 1) * BEAT - at;
    }
    let mut next = beat + 1;
    while next * BEAT < stop && !triplets.contains(&next) {
        next += 1;
    }
    next * BEAT - at
}

/// Plus longue figure lisible à cette position : les temps forts restent visibles.
fn longest(at: u32, room: u32, bar: u32, triplet: bool, rest: bool) -> u32 {
    let inside = at % BEAT;
    if triplet {
        // Trois tiers : un temps entier se note comme une noire ordinaire, liée au besoin.
        return if inside <= 4 && room >= 8 { 8 } else { 4 };
    }
    let fits = |ticks: u32| ticks <= room;
    if inside != 0 {
        // Contretemps : noire syncopée tolérée au milieu d'une demi-mesure.
        if inside == 6 && at % (2 * BEAT) == 6 && fits(12) && !rest {
            return 12;
        }
        let left = BEAT - inside;
        return [9, 6, 3]
            .into_iter()
            .find(|t| *t <= left && fits(*t) && !(rest && inside == 3 && *t == 6))
            .unwrap_or(3);
    }
    let strong = at.is_multiple_of(2 * BEAT);
    let allowed = |ticks: u32| match ticks {
        48 => at == 0 && bar == 48,
        36 => at == 0 && (!rest || bar == 36),
        24 => (strong && at + 24 <= bar) || (!rest && at + 24 <= bar),
        18 => !rest && at + 24 <= bar,
        9 => !rest,
        _ => true,
    };
    [48, 36, 24, 18, 12, 9, 6, 3]
        .into_iter()
        .find(|t| fits(*t) && allowed(*t))
        .unwrap_or(3)
}

/// Équivalent de [`longest`] quand le temps est une noire pointée.
fn longest_compound(at: u32, room: u32, bar: u32, rest: bool) -> u32 {
    const DOTTED: u32 = 18;
    let inside = at % DOTTED;
    let choices: &[u32] = match inside {
        0 if at == 0 && bar == 72 => &[72, 36, 18, 12, 9, 6, 3],
        0 if at.is_multiple_of(2 * DOTTED) => &[36, 18, 12, 9, 6, 3],
        0 => &[18, 12, 9, 6, 3],
        i if i % 6 == 0 => &[12, 9, 6, 3],
        _ => &[3],
    };
    let left = if inside == 0 {
        bar - at
    } else {
        DOTTED - inside
    };
    choices
        .iter()
        .copied()
        .find(|t| *t <= room.min(left) && !(rest && (*t == 9 || (*t == 12 && inside != 0))))
        .unwrap_or(3)
}

/// Groupes de figures reliées par une même ligature (indices dans la mesure).
pub fn beam_groups(figures: &[Figure], meter: impl Into<Meter>) -> Vec<Vec<usize>> {
    let meter = meter.into();
    let half = 2 * BEAT;
    // En 4/4, quatre croches d'une même demi-mesure se lisent mieux ensemble.
    let wide = |start: u32| {
        meter == Meter::from(4)
            && figures
                .iter()
                .filter(|f| f.at / half == start / half)
                .all(|f| f.ticks == 6 && !f.triplet && f.note.is_some())
    };
    let mut groups: Vec<(u32, Vec<usize>)> = Vec::new();
    let mut open = false;
    for (i, figure) in figures.iter().enumerate() {
        if figure.note.is_none() || figure.beams() == 0 {
            open = false;
            continue;
        }
        let slot = if wide(figure.at) {
            figure.at / half * 2
        } else {
            figure.at / meter.beat()
        };
        match groups.last_mut() {
            Some((s, members)) if open && *s == slot => members.push(i),
            _ => groups.push((slot, vec![i])),
        }
        open = true;
    }
    groups
        .into_iter()
        .map(|g| g.1)
        .filter(|g| g.len() > 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn note(id: u32, start: u32, duration: u32) -> Note {
        Note {
            id,
            start,
            duration,
            pitch: 72,
            slur: false,
            breath: false,
            ..Note::default()
        }
    }

    fn ticks(notes: &[Note], meter: u8) -> Vec<Vec<u32>> {
        measures(notes, meter)
            .iter()
            .map(|m| m.iter().map(|f| f.ticks).collect())
            .collect()
    }

    #[test]
    fn chaque_mesure_est_pleine() {
        // Toutes les positions et durées possibles, dans chaque mesure.
        for meter in 2..=4u8 {
            for grid in [3u32, 4] {
                for start in (0..48).step_by(grid as usize) {
                    for length in (grid..=60).step_by(grid as usize) {
                        let mut notes = vec![note(1, start, length)];
                        normalise(&mut notes);
                        for m in measures(&notes, meter) {
                            let sum: u32 = m.iter().map(|f| f.ticks).sum();
                            assert_eq!(sum, u32::from(meter) * BEAT, "{start}+{length}");
                            let mut at = 0;
                            for f in &m {
                                assert_eq!(f.at, at);
                                at += f.ticks;
                                let allowed: &[u32] = if f.triplet {
                                    &[4, 8]
                                } else {
                                    &[3, 6, 9, 12, 18, 24, 36, 48]
                                };
                                assert!(allowed.contains(&f.ticks), "{f:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn figures_usuelles() {
        assert_eq!(ticks(&[note(1, 0, 48)], 4), [[48]]);
        assert_eq!(
            ticks(&[note(1, 0, 18), note(2, 18, 6), note(3, 24, 24)], 4),
            [[18, 6, 24]]
        );
        assert_eq!(
            ticks(&[note(1, 0, 6), note(2, 6, 12), note(3, 18, 6)], 2),
            [[6, 12, 6]]
        );
        assert_eq!(ticks(&[note(1, 0, 36)], 3), [[36]]);
    }

    #[test]
    fn liaison_par_dessus_la_barre() {
        let m = measures(&[note(1, 36, 24)], 4);
        let (a, b) = (m[0].last().unwrap(), &m[1][0]);
        assert!(a.tie_out && !a.tie_in && b.tie_in && !b.tie_out);
        assert_eq!((a.ticks, b.ticks), (12, 12));
    }

    #[test]
    fn triolets() {
        let m = measures(
            &[note(1, 0, 4), note(2, 4, 4), note(3, 8, 4), note(4, 12, 12)],
            4,
        );
        assert!(
            m[0][..3]
                .iter()
                .all(|f| f.triplet && f.value().0 == "eighth")
        );
        assert_eq!(m[0][3].value().0, "quarter");
        assert_eq!(beam_groups(&m[0], 4), [[0, 1, 2]]);
    }

    #[test]
    fn normalise_les_notes_incoherentes() {
        let mut notes = vec![
            note(3, 10, 30),
            note(1, 0, 20),
            note(2, 4, 0),
            note(4, 10, 6),
            note(5, 28, 3),
        ];
        normalise(&mut notes);
        assert!(
            notes
                .windows(2)
                .all(|w| w[0].end() <= w[1].start && w[0].start < w[1].start)
        );
        for m in measures(&notes, 4) {
            assert_eq!(m.iter().map(|f| f.ticks).sum::<u32>(), 48);
        }
    }

    #[test]
    fn ligatures_par_demi_mesure() {
        let eighths: Vec<Note> = (0..8).map(|i| note(i, i * 6, 6)).collect();
        let m = measures(&eighths, 4);
        assert_eq!(beam_groups(&m[0], 4), [[0, 1, 2, 3], [4, 5, 6, 7]]);
        assert_eq!(beam_groups(&measures(&eighths[..6], 3)[0], 3).len(), 3);
    }

    #[test]
    fn mesures_ternaires_pleines_et_lisibles() {
        for beats in 2..=4u8 {
            let meter = Meter {
                beats,
                compound: true,
            };
            for start in (0..72).step_by(3) {
                for length in (3..=90).step_by(3) {
                    let mut notes = vec![note(1, start, length)];
                    normalise_as(&mut notes, true);
                    for m in measures(&notes, meter) {
                        assert_eq!(m.iter().map(|f| f.ticks).sum::<u32>(), meter.bar());
                        assert!(m.iter().all(|f| !f.triplet));
                        let allowed = [3, 6, 9, 12, 18, 36, 72];
                        assert!(m.iter().all(|f| allowed.contains(&f.ticks)), "{m:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn six_huit_usuel() {
        let meter = Meter {
            beats: 2,
            compound: true,
        };
        let notes = [
            note(1, 0, 12),
            note(2, 12, 6),
            note(3, 18, 6),
            note(4, 24, 6),
            note(5, 30, 6),
        ];
        let m = measures(&notes, meter);
        let ticks: Vec<u32> = m[0].iter().map(|f| f.ticks).collect();
        assert_eq!(ticks, [12, 6, 6, 6, 6]);
        assert_eq!(beam_groups(&m[0], meter), [[2, 3, 4]]);
        assert_eq!(meter.signature(), (6, 8));
    }
}
