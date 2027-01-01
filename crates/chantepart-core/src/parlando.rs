//! Donne une mélodie aux passages parlés ou rappés.
//!
//! Un arrangeur ne laisse pas un trou dans la mélodie : il suit l'intonation de la voix et
//! la pose sur les notes de la gamme et des accords. Quand un chanteur « dit » sa phrase au
//! lieu de la tenir, l'air est encore là et on le retrouve ; dans un rap, la ligne obtenue
//! est une proposition qui respecte l'harmonie.

use crate::chords::Chord;
use crate::key::Key;
use crate::transcription::RawNote;

/// Coût d'une note étrangère à la tonalité et à l'accord, en demi-tons d'écart acceptés.
const FOREIGN: f32 = 0.9;
/// Coût, sur une note qui compte, d'une note de la gamme absente de l'accord.
const PASSING: f32 = 0.35;
/// Coût d'un saut, par demi-ton qui dépasse celui de la voix.
const LEAP: f32 = 0.15;
/// Écart étudié autour de la note entendue.
const REACH: i32 = 3;
/// Silence qui sépare deux phrases, en secondes.
const PHRASE: f64 = 0.8;

/// Remplace la hauteur des notes parlées. `chord` donne l'accord joué à un instant.
pub(crate) fn sing<'a>(
    notes: &mut [RawNote],
    key: Key,
    tuning: f32,
    chord: impl Fn(f64) -> Option<&'a Chord>,
) {
    let mut start = 0;
    while start < notes.len() {
        let mut end = start + 1;
        while end < notes.len()
            && notes[end].spoken == notes[start].spoken
            && notes[end].onset - notes[end - 1].offset < PHRASE
        {
            end += 1;
        }
        if notes[start].spoken {
            phrase(&mut notes[start..end], key, tuning, &chord);
        }
        start = end;
    }
}

fn phrase<'a>(
    notes: &mut [RawNote],
    key: Key,
    tuning: f32,
    chord: &impl Fn(f64) -> Option<&'a Chord>,
) {
    let heard = steady(notes, tuning);
    let count = (2 * REACH + 1) as usize;
    let candidate = |i: usize, k: usize| heard[i].round() as i32 + k as i32 - REACH;
    let mut cost = vec![0.0f32; count];
    let mut origin = vec![vec![0usize; count]; notes.len()];
    for i in 0..notes.len() {
        let harmony = chord((notes[i].onset + notes[i].offset) / 2.0);
        // Une note tenue doit sonner avec l'accord ; une syllabe brève peut passer.
        let weight = (notes[i].duration() as f32 / 0.4).clamp(0.3, 1.5);
        let before = std::mem::replace(&mut cost, vec![0.0; count]);
        for k in 0..count {
            let pitch = candidate(i, k);
            let class = (pitch - key.tonic()).rem_euclid(12);
            let scale: &[i32] = if key.minor {
                &[0, 2, 3, 5, 7, 8, 10, 11]
            } else {
                &[0, 2, 4, 5, 7, 9, 11]
            };
            let in_chord = harmony.is_some_and(|c| {
                let step = (pitch - i32::from(c.root)).rem_euclid(12);
                step == 0 || step == 7 || step == if c.minor { 3 } else { 4 }
            });
            let mut own = (pitch as f32 - heard[i]).abs();
            if !in_chord {
                own += if scale.contains(&class) {
                    PASSING * weight * f32::from(u8::from(harmony.is_some()))
                } else {
                    FOREIGN * weight.max(1.0)
                };
            }
            if i == 0 {
                cost[k] = own;
                continue;
            }
            let spoken = heard[i] - heard[i - 1];
            let (from, best) = before
                .iter()
                .enumerate()
                .map(|(j, c)| {
                    let step = (pitch - candidate(i - 1, j)) as f32;
                    // La courbe de la voix compte autant que ses hauteurs.
                    let bend = (step - spoken).abs() * 0.3;
                    (j, c + bend + LEAP * (step.abs() - spoken.abs()).max(0.0))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, 0.0));
            origin[i][k] = from;
            cost[k] = own + best;
        }
    }
    let mut k = (0..count)
        .min_by(|a, b| cost[*a].total_cmp(&cost[*b]))
        .unwrap_or(REACH as usize);
    for i in (0..notes.len()).rev() {
        notes[i].pitch = candidate(i, k) as f32 + tuning;
        k = origin[i][k];
    }
}

/// Hauteurs entendues, sans les erreurs d'octave fréquentes dans la parole.
fn steady(notes: &[RawNote], tuning: f32) -> Vec<f32> {
    (0..notes.len())
        .map(|i| {
            let near = &notes[i.saturating_sub(4)..(i + 5).min(notes.len())];
            let mut around: Vec<f32> = near.iter().map(|n| n.pitch).collect();
            around.sort_by(f32::total_cmp);
            let centre = around[around.len() / 2];
            let mut pitch = notes[i].pitch;
            while pitch - centre > 9.0 {
                pitch -= 12.0;
            }
            while centre - pitch > 9.0 {
                pitch += 12.0;
            }
            pitch - tuning
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Key = Key {
        fifths: 0,
        minor: false,
    };

    fn said(pitches: &[f32], length: f64) -> Vec<RawNote> {
        pitches
            .iter()
            .enumerate()
            .map(|(i, p)| RawNote {
                onset: i as f64 * length,
                offset: (i as f64 + 0.9) * length,
                pitch: *p,
                spoken: true,
            })
            .collect()
    }

    fn sung(pitches: &[f32], length: f64, chord: Option<Chord>) -> Vec<i32> {
        let mut notes = said(pitches, length);
        sing(&mut notes, C, 0.0, |_| chord.as_ref());
        notes.iter().map(|n| n.pitch.round() as i32).collect()
    }

    #[test]
    fn retrouve_un_air_dit_plus_que_chante() {
        // « Au clair de la lune », avec des hauteurs approximatives.
        let heard = [
            60.3, 59.8, 60.4, 62.2, 63.7, 62.4, 60.2, 64.3, 61.7, 62.3, 59.7,
        ];
        assert_eq!(
            sung(&heard, 0.4, None),
            [60, 60, 60, 62, 64, 62, 60, 64, 62, 62, 60]
        );
    }

    #[test]
    fn se_pose_sur_les_accords() {
        let f = Chord {
            start: 0,
            root: 5,
            minor: false,
        };
        // Entre deux notes de la gamme, l'accord décide ; une note tenue s'y plie.
        assert_eq!(sung(&[64.5], 0.8, Some(f)), [65]);
        assert_eq!(sung(&[70.6], 0.8, Some(f)), [71]);
        assert_eq!(sung(&[58.2], 0.8, Some(f)), [57]);
    }

    #[test]
    fn corrige_les_erreurs_d_octave_et_laisse_le_chant() {
        let line = sung(&[60.0, 62.0, 72.1, 60.2, 74.0, 62.0], 0.2, None);
        assert!(
            line.windows(2).all(|w| (w[0] - w[1]).abs() <= 4),
            "{line:?}"
        );
        let mut notes = said(&[60.4, 61.4], 0.4);
        notes.iter_mut().for_each(|n| n.spoken = false);
        let before = notes.clone();
        sing(&mut notes, C, 0.0, |_| None);
        assert_eq!(notes, before);
        sing(&mut [], C, 0.0, |_| None);
    }
}
