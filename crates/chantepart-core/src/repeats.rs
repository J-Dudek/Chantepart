//! Recherche des passages joués plusieurs fois de suite, pour les écrire avec des reprises.

use std::collections::BTreeMap;

use crate::notation::{Figure, Note};

/// Suite de mesures écrite une fois et jouée `times` fois.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Section {
    pub first: usize,
    pub length: usize,
    pub times: usize,
}

const LONGEST: usize = 32;

/// Découpe la partition au plus court. `extra` décrit ce qui doit aussi concorder
/// (les accords, par exemple).
pub(crate) fn sections(bars: &[Vec<Figure>], notes: &[Note], extra: &[String]) -> Vec<Section> {
    type Print = Vec<(u32, u32, Option<(i32, bool, bool)>, bool, bool)>;
    let prints: Vec<(Print, &str)> = bars
        .iter()
        .enumerate()
        .map(|(i, bar)| {
            let print = bar
                .iter()
                .map(|f| {
                    let note = f
                        .note
                        .map(|n| (notes[n].pitch, notes[n].spoken, notes[n].slur));
                    (f.at, f.ticks, note, f.tie_in, f.tie_out)
                })
                .collect();
            (print, extra.get(i).map_or("", String::as_str))
        })
        .collect();
    let count = bars.len();
    // repeated[len] : pour chaque mesure, nombre de mesures identiques à `len` d'écart.
    let mut best: Vec<(usize, Section)> = vec![
        (
            0,
            Section {
                first: count,
                length: 0,
                times: 1
            }
        );
        count + 1
    ];
    let mut runs = vec![vec![0usize; count + 1]; LONGEST + 1];
    for (gap, run) in runs.iter_mut().enumerate().skip(1) {
        for i in (0..count.saturating_sub(gap)).rev() {
            run[i] = if prints[i] == prints[i + gap] {
                run[i + 1] + 1
            } else {
                0
            };
        }
    }
    for i in (0..count).rev() {
        let mut choice = (
            best[i + 1].0 + 1,
            Section {
                first: i,
                length: 1,
                times: 1,
            },
        );
        for length in 1..=LONGEST.min((count - i) / 2) {
            let block = &bars[i..i + length];
            let sounding = block.iter().flatten().any(|f| f.note.is_some());
            let open = block[0].first().is_some_and(|f| f.tie_in)
                || block[length - 1].last().is_some_and(|f| f.tie_out);
            if !sounding || open {
                continue;
            }
            for times in 2..=runs[length][i] / length + 1 {
                // Une reprise doit épargner au moins deux mesures.
                let cost = length + 1 + best[i + length * times].0;
                if cost < choice.0 {
                    choice = (
                        cost,
                        Section {
                            first: i,
                            length,
                            times,
                        },
                    );
                }
            }
        }
        best[i] = choice;
    }
    let mut out: Vec<Section> = Vec::new();
    let mut i = 0;
    while i < count {
        let section = best[i].1;
        i += section.length * section.times;
        match out.last_mut() {
            Some(last) if last.times == 1 && section.times == 1 => last.length += 1,
            _ => out.push(section),
        }
    }
    out
}

/// Pour chaque note écrite une seule fois, celles des passages suivants qu'elle représente.
pub(crate) fn passes(
    bars: &[Vec<Figure>],
    notes: &[Note],
    sections: &[Section],
) -> BTreeMap<u32, u32> {
    let mut out = BTreeMap::new();
    for s in sections {
        for pass in 1..s.times {
            for bar in s.first..s.first + s.length {
                for (a, b) in bars[bar].iter().zip(&bars[bar + pass * s.length]) {
                    if let (Some(a), Some(b)) = (a.note, b.note) {
                        out.insert(notes[b].id, notes[a].id);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::measures;

    /// Une mesure par lettre ; « - » est un silence.
    fn song(plan: &str) -> (Vec<Note>, Vec<Vec<Figure>>) {
        let mut notes = Vec::new();
        for (bar, letter) in plan.chars().enumerate() {
            for beat in 0..4 {
                if letter != '-' {
                    notes.push(Note {
                        id: notes.len() as u32 + 1,
                        start: (bar as u32 * 4 + beat) * 12,
                        duration: 12,
                        pitch: 40 + letter as i32 % 32 + beat as i32,
                        ..Note::default()
                    });
                }
            }
        }
        let bars = measures(&notes, 4);
        (notes, bars)
    }

    fn found(plan: &str) -> Vec<(usize, usize, usize)> {
        let (notes, bars) = song(plan);
        sections(&bars, &notes, &[])
            .iter()
            .map(|s| (s.first, s.length, s.times))
            .collect()
    }

    #[test]
    fn trouve_les_reprises_utiles() {
        assert_eq!(found("abcd"), [(0, 4, 1)]);
        assert_eq!(found("abcabcd"), [(0, 3, 2), (6, 1, 1)]);
        assert_eq!(found("xabababy"), [(0, 1, 1), (1, 2, 3), (7, 1, 1)]);
        // Une seule mesure épargnée ne vaut pas deux barres de reprise.
        assert_eq!(found("aab"), [(0, 3, 1)]);
        // Le grand passage l'emporte sur les petits qu'il contient.
        assert_eq!(found("aaabcaaabc"), [(0, 5, 2)]);
        assert_eq!(found("a------b"), [(0, 8, 1)]);
    }

    #[test]
    fn toutes_les_mesures_sont_jouees_une_fois() {
        let mut seed = 1u32;
        for _ in 0..200 {
            let plan: String = (0..24)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ['a', 'b', '-'][(seed >> 16) as usize % 3]
                })
                .collect();
            let plan = plan.trim_end_matches('-').to_owned();
            let mut next = 0;
            for (first, length, times) in found(&plan) {
                assert_eq!(first, next);
                next += length * times;
                for pass in 1..times {
                    let at = first + pass * length;
                    assert_eq!(plan[first..first + length], plan[at..at + length]);
                }
            }
            assert_eq!(next, plan.len());
        }
    }

    #[test]
    fn relie_les_notes_des_passages() {
        let (notes, bars) = song("ababab");
        let s = sections(&bars, &notes, &[]);
        let passes = passes(&bars, &notes, &s);
        assert_eq!(passes.len(), 16);
        assert_eq!((passes[&9], passes[&17], passes[&24]), (1, 1, 8));
    }
}
