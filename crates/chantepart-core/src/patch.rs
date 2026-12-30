//! Corrections de l'utilisateur, indépendantes de l'instrument, du niveau et du tempo.
//!
//! Une correction remplace un passage du morceau (en secondes) par des notes (en sons
//! réels). Elle peut donc être rejouée sur n'importe quelle version de la partition.

use serde::{Deserialize, Serialize};

use crate::arrange::{Arrangement, Follow, position};
use crate::audio::MAX_MINUTES;
use crate::instrument::Level;
use crate::notation::Note;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    pub follow: Follow,
    /// Partition d'où vient la correction : elle y est restituée à l'identique.
    pub origin: String,
    pub from: f64,
    pub to: f64,
    pub notes: Vec<PatchNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchNote {
    pub start: f64,
    pub end: f64,
    /// Hauteur réelle (MIDI).
    pub pitch: i32,
    #[serde(default)]
    pub slur: bool,
    #[serde(default)]
    pub breath: bool,
    #[serde(default)]
    pub spoken: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lyric: String,
}

impl Patch {
    /// Vérifie une correction venue d'un fichier ou de l'interface.
    pub fn sane(&self) -> bool {
        let max = f64::from(MAX_MINUTES) * 120.0;
        let time = |t: f64| (-1.0..=max).contains(&t);
        time(self.from)
            && time(self.to)
            && self.notes.len() < 100_000
            && self.notes.iter().all(|n| {
                time(n.start) && time(n.end) && (0..=127).contains(&n.pitch) && n.lyric.len() < 200
            })
    }
}

/// Partition sur laquelle les corrections sont rejouées.
pub(crate) struct Frame<'a> {
    pub beats: &'a [f32],
    pub beat: u32,
    pub offset: i32,
    pub origin: String,
    pub range: [i32; 2],
    /// Pas de la grille du niveau, en douzièmes de noire.
    pub grid: u32,
    /// Note écrite pour la parole.
    pub spoken: i32,
}

pub fn origin(instrument: &str, level: Level) -> String {
    let level = match level {
        Level::Beginner => "beginner",
        Level::Intermediate => "intermediate",
        Level::Expert => "expert",
    };
    format!("{instrument}/{level}")
}

/// Instant d'une position de la partition, en secondes.
pub(crate) fn seconds(beats: &[f32], beat: u32, tick: u32) -> f64 {
    let Some(last) = beats.len().checked_sub(1).filter(|l| *l > 0) else {
        return 0.0;
    };
    let index = ((tick / beat) as usize).min(last - 1);
    let (a, b) = (f64::from(beats[index]), f64::from(beats[index + 1]));
    a + (b - a) * (f64::from(tick) / f64::from(beat) - index as f64)
}

/// Corrections qui mènent de la partition `before` aux notes `after`.
pub fn diff(before: &Arrangement, after: &[Note], follow: Follow) -> Vec<Patch> {
    let same = |a: &Note, b: &Note| Note { id: 0, ..a.clone() } == Note { id: 0, ..b.clone() };
    let missing = |from: &[Note], to: &[Note]| -> Vec<(u32, u32)> {
        from.iter()
            .filter(|n| {
                let first = to.partition_point(|m| m.start < n.start);
                !to[first..]
                    .iter()
                    .take_while(|m| m.start == n.start)
                    .any(|m| same(m, n))
            })
            .map(|n| (n.start, n.end()))
            .collect()
    };
    let mut after = after.to_vec();
    after.sort_by_key(|n| n.start);
    let mut spans = missing(&before.notes, &after);
    spans.extend(missing(&after, &before.notes));
    spans.sort_unstable();
    let mut regions: Vec<(u32, u32)> = Vec::new();
    for (start, end) in spans {
        match regions.last_mut() {
            Some(last) if start < last.1 => last.1 = last.1.max(end),
            _ => regions.push((start, end)),
        }
    }
    let beat = before.time().beat();
    let at = |tick: u32| seconds(&before.beats, beat, tick);
    regions
        .into_iter()
        .map(|(from, to)| Patch {
            follow,
            origin: origin(&before.instrument, before.level),
            from: at(from),
            to: at(to),
            notes: after
                .iter()
                .filter(|n| (from..to).contains(&n.start))
                .map(|n| PatchNote {
                    start: at(n.start),
                    end: at(n.end()),
                    pitch: n.pitch - before.offset,
                    slur: n.slur,
                    breath: n.breath,
                    spoken: n.spoken,
                    lyric: n.lyric.clone(),
                })
                .collect(),
        })
        .collect()
}

/// Ajoute des corrections, en oubliant celles qu'elles recouvrent entièrement.
pub fn append(patches: &mut Vec<Patch>, new: Vec<Patch>) {
    const SLACK: f64 = 1e-3;
    for patch in new {
        patches.retain(|p| {
            p.follow != patch.follow || p.from < patch.from - SLACK || p.to > patch.to + SLACK
        });
        patches.push(patch);
    }
}

pub(crate) fn apply(notes: &mut Vec<Note>, patches: &[Patch], follow: Follow, frame: &Frame) {
    if frame.beats.len() < 2 {
        return;
    }
    for patch in patches.iter().filter(|p| p.follow == follow) {
        let exact = patch.origin == frame.origin;
        let tick = |time: f64| -> u32 {
            let raw = (position(frame.beats, time) * f64::from(frame.beat)).max(0.0);
            let near = raw.round();
            // Une position déjà juste est gardée telle quelle.
            if (raw - near).abs() < 0.05 && (exact || (near as u32).is_multiple_of(frame.grid)) {
                return near as u32;
            }
            let grid = f64::from(frame.grid);
            ((raw / grid).round() * grid) as u32
        };
        let (from, to) = (tick(patch.from), tick(patch.to));
        notes.retain(|n| !(from..to).contains(&n.start));
        for note in notes
            .iter_mut()
            .filter(|n| n.start < from && n.end() > from)
        {
            note.duration = from - note.start;
            note.slur = false;
        }
        for source in &patch.notes {
            let start = tick(source.start);
            let end = tick(source.end).max(start + if exact { 1 } else { frame.grid });
            let mut pitch = source.pitch + frame.offset;
            if !exact {
                if source.spoken {
                    pitch = frame.spoken;
                }
                while pitch < frame.range[0] {
                    pitch += 12;
                }
                while pitch > frame.range[1] {
                    pitch -= 12;
                }
            }
            notes.push(Note {
                id: 0,
                start,
                duration: end - start,
                pitch,
                slur: source.slur,
                breath: source.breath,
                spoken: source.spoken,
                lyric: source.lyric.clone(),
            });
        }
        notes.sort_by_key(|n| n.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::tests::{analysis, clair, options};
    use crate::arrange::{Options, arrange};
    use crate::instrument;

    fn plain(notes: &[Note]) -> Vec<Note> {
        notes.iter().map(|n| Note { id: 0, ..n.clone() }).collect()
    }

    /// Suite d'éditions pseudo-aléatoires, comme le ferait un utilisateur.
    fn edit(notes: &mut Vec<Note>, seed: &mut u32) {
        let mut next = |n: u32| {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (*seed >> 8) % n
        };
        let i = next(notes.len() as u32) as usize;
        match next(4) {
            0 => notes[i].pitch += next(5) as i32 - 2,
            1 if notes.len() > 3 => {
                notes.remove(i);
            }
            2 => {
                let half = notes[i].duration / 6 * 3;
                if half >= 3 {
                    notes[i].duration = half;
                }
            }
            _ => notes[i].breath = !notes[i].breath,
        }
    }

    #[test]
    fn restitue_les_corrections_a_l_identique() {
        let song = analysis(&clair());
        let mut seed = 7;
        for level in Level::ALL {
            let opts = options("clarinette-sib", level);
            let mut score = arrange(&song, &opts, &[]).unwrap();
            let mut patches = Vec::new();
            for _ in 0..60 {
                let mut after = score.notes.clone();
                edit(&mut after, &mut seed);
                append(&mut patches, diff(&score, &after, Follow::Voice));
                score = arrange(&song, &opts, &patches).unwrap();
                assert_eq!(plain(&score.notes), plain(&after), "{level:?}");
            }
        }
    }

    #[test]
    fn suivent_l_instrument_le_niveau_et_le_tempo() {
        let song = analysis(&clair());
        let mut keep = options("clarinette-sib", Level::Expert);
        keep.keep_key = true;
        let score = arrange(&song, &keep, &[]).unwrap();
        // Deuxième note montée d'une tierce, quatrième effacée.
        let mut after = score.notes.clone();
        after[1].pitch += 4;
        after.remove(3);
        let patches = diff(&score, &after, Follow::Voice);
        assert_eq!(patches.len(), 2);
        for instrument in instrument::all() {
            for level in Level::ALL {
                let opts = Options {
                    instrument: instrument.id.clone(),
                    level,
                    ..keep.clone()
                };
                let a = arrange(&song, &opts, &patches).unwrap();
                assert_eq!(a.notes.len(), 10, "{} {level:?}", instrument.id);
                let step = (a.notes[1].pitch - a.notes[0].pitch).rem_euclid(12);
                assert_eq!(step, 4, "{} {level:?}", instrument.id);
                assert_eq!(a.notes[3].start, 48);
            }
        }
        let mut slow = keep.clone();
        slow.rhythm.tempo = Some(60.0);
        let a = arrange(&song, &slow, &patches).unwrap();
        assert_eq!(a.notes.len(), 10);
        assert_eq!((a.notes[1].pitch - a.notes[0].pitch).rem_euclid(12), 4);
    }

    #[test]
    fn chaque_melodie_a_ses_corrections() {
        let mut song = analysis(&clair());
        song.lead = song.notes.clone();
        let mut opts = options("flute", Level::Expert);
        let score = arrange(&song, &opts, &[]).unwrap();
        let patches = diff(&score, &score.notes[1..], Follow::Voice);
        assert_eq!(arrange(&song, &opts, &patches).unwrap().notes.len(), 10);
        opts.follow = Follow::Instruments;
        assert_eq!(arrange(&song, &opts, &patches).unwrap().notes.len(), 11);
    }

    #[test]
    fn oublie_les_corrections_recouvertes() {
        let song = analysis(&clair());
        let opts = options("flute", Level::Expert);
        let mut patches = Vec::new();
        for _ in 0..5 {
            let score = arrange(&song, &opts, &patches).unwrap();
            let mut after = score.notes.clone();
            after[2].pitch += 1;
            append(&mut patches, diff(&score, &after, Follow::Voice));
        }
        assert_eq!(patches.len(), 1);
        assert!(
            diff(
                &arrange(&song, &opts, &patches).unwrap(),
                &arrange(&song, &opts, &patches).unwrap().notes,
                Follow::Voice
            )
            .is_empty()
        );
    }
}
