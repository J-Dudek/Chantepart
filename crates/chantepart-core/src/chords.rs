//! Grille d'accords, d'après les notes entendues dans tout le morceau.

use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;
use crate::dsp::Stft;
use crate::notation::Meter;
use crate::rhythm::Rhythm;

/// Trames par seconde.
const RATE: usize = 4;
/// Force de chaque note dans l'aigu et le médium (12), puis dans la basse (12).
pub type Frame = [u8; 24];

/// Relève les notes qui sonnent dans l'accompagnement.
pub fn listen(mono: &[f32]) -> Vec<Frame> {
    let stft = Stft::new(16_384, SAMPLE_RATE as usize / RATE);
    let hz = |bin: f32| bin * SAMPLE_RATE as f32 / stft.size as f32;
    let raw: Vec<[f32; 24]> = (0..mono.len().div_ceil(stft.hop))
        .map(|t| {
            let start = (t * stft.hop) as isize - (stft.size - stft.hop) as isize / 2;
            let spectrum: Vec<f32> = stft.frame(mono, start).iter().map(|c| c.norm()).collect();
            let mut out = [0.0; 24];
            // Seuls les pics comptent : les percussions n'en font pas de nets.
            for (bin, w) in spectrum.windows(5).enumerate() {
                let peak = w[2];
                if peak < w[1] || peak < w[3] || peak < 2.0 * w[0].min(w[4]) || peak < 1e-3 {
                    continue;
                }
                let lean = (w[3] - w[1]) / (w[1] + peak + w[3]);
                let f = hz(bin as f32 + 2.0 + lean);
                let class = (69.0 + 12.0 * (f / 440.0).log2()).round() as i32;
                let class = class.rem_euclid(12) as usize;
                if (130.0..1_400.0).contains(&f) {
                    out[class] += peak.sqrt();
                }
                if (40.0..190.0).contains(&f) {
                    out[12 + class] += peak;
                }
            }
            out
        })
        .collect();
    let level = |range: std::ops::Range<usize>| {
        let tops: Vec<f32> = raw
            .iter()
            .map(|f| f[range.clone()].iter().copied().fold(0.0, f32::max))
            .collect();
        crate::dsp::quantile(&tops, 0.9).max(1e-6)
    };
    let (high, low) = (level(0..12), level(12..24));
    raw.iter()
        .map(|f| {
            std::array::from_fn(|k| {
                (f[k] / if k < 12 { high } else { low } * 200.0).min(255.0) as u8
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chord {
    /// Position dans la partition.
    pub start: u32,
    /// Fondamentale (0 = do).
    pub root: u8,
    pub minor: bool,
}

/// Suit l'accord le plus probable temps par temps, en évitant les changements gratuits.
///
/// `turn` : longueur en temps de la boucle du morceau, dont les tours s'éclairent entre eux.
pub fn detect(
    chromas: &[Frame],
    rhythm: &Rhythm,
    meter: Meter,
    shift: i32,
    turn: Option<usize>,
) -> Vec<Chord> {
    const STATES: usize = 24;
    /// Coût d'un changement d'accord sur un premier temps, au milieu de la mesure, ailleurs.
    const CHANGE: [f32; 3] = [0.10, 0.16, 0.35];
    let mut beats: Vec<[f32; 24]> = rhythm
        .beats
        .windows(2)
        .map(|w| average(chromas, w[0], w[1]))
        .collect();
    if chromas.is_empty() || beats.is_empty() {
        return Vec::new();
    }
    if let Some(turn) = turn.filter(|t| *t > 0) {
        fold(&mut beats, turn);
    }
    let mut score = vec![0.0f32; STATES];
    let mut origin = vec![[0u8; STATES]; beats.len()];
    for (t, beat) in beats.iter().enumerate() {
        let place = t % meter.beats as usize;
        let change = if place == 0 {
            CHANGE[0]
        } else if meter.beats == 4 && place == 2 {
            CHANGE[1]
        } else {
            CHANGE[2]
        };
        let (leader, top) = best(&score);
        let previous = score.clone();
        for state in 0..STATES {
            let (from, value) = if top - change > previous[state] {
                (leader, top - change)
            } else {
                (state, previous[state])
            };
            origin[t][state] = from as u8;
            score[state] = value + likeness(beat, state);
        }
    }
    let mut state = best(&score).0;
    let mut path = vec![0; beats.len()];
    for t in (0..beats.len()).rev() {
        path[t] = state;
        state = usize::from(origin[t][state]);
    }
    let mut out: Vec<Chord> = Vec::new();
    let mut current = None;
    for (t, state) in path.into_iter().enumerate() {
        // Rien à accompagner pendant un silence.
        if beats[t].iter().sum::<f32>() < 1e-3 {
            continue;
        }
        if current != Some(state) {
            current = Some(state);
            out.push(Chord {
                start: t as u32 * meter.beat(),
                root: ((state % 12) as i32 + shift).rem_euclid(12) as u8,
                minor: state >= 12,
            });
        }
    }
    out
}

fn best(score: &[f32]) -> (usize, f32) {
    score
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 0.0))
}

/// Régularité des changements d'harmonie tous les trois et tous les quatre temps.
///
/// Les accords changent sur les barres de mesure bien plus sûrement que n'y tombent les
/// accents : c'est souvent le seul indice d'une valse jouée par des cordes.
pub fn pulse(chromas: &[Frame], rhythm: &Rhythm) -> Option<(f32, f32)> {
    let beats: Vec<[f32; 24]> = rhythm
        .beats
        .windows(2)
        .map(|w| average(chromas, w[0], w[1]))
        .collect();
    if chromas.is_empty() || beats.len() < 24 {
        return None;
    }
    let norm = |v: &[f32; 24]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let change: Vec<f32> = beats
        .windows(2)
        .map(|w| {
            let size = norm(&w[0]) * norm(&w[1]);
            let dot: f32 = w[0].iter().zip(&w[1]).map(|(a, b)| a * b).sum();
            if size > 1e-6 { 1.0 - dot / size } else { 0.0 }
        })
        .collect();
    let mean = change.iter().sum::<f32>() / change.len() as f32;
    let power: f32 = change.iter().map(|c| (c - mean).powi(2)).sum();
    if power < 1e-6 {
        return None;
    }
    let echo = |lag: usize| -> f32 {
        let pairs = change.iter().zip(&change[lag..]);
        pairs.map(|(a, b)| (a - mean) * (b - mean)).sum::<f32>() / power
    };
    let every = |beats: usize| (echo(beats) + echo(2 * beats)) / 2.0;
    Some((every(3), every(4)))
}

/// Mêle à chaque temps la moyenne des temps placés au même endroit de la boucle.
fn fold(beats: &mut [[f32; 24]], turn: usize) {
    for place in 0..turn.min(beats.len()) {
        let mut mean = [0.0; 24];
        let mut count = 0.0;
        for beat in beats[place..].iter().step_by(turn) {
            count += 1.0;
            mean.iter_mut().zip(beat).for_each(|(m, v)| *m += v);
        }
        for beat in beats[place..].iter_mut().step_by(turn) {
            if beat.iter().sum::<f32>() > 1e-3 {
                beat.iter_mut()
                    .zip(&mean)
                    .for_each(|(v, m)| *v += 2.0 * m / count);
            }
        }
    }
}

fn average(chromas: &[Frame], from: f32, to: f32) -> [f32; 24] {
    let index = |t: f32| ((t.max(0.0) * RATE as f32).round() as usize).min(chromas.len());
    let (a, b) = (index(from), index(to));
    let b = b.max(a + 1).min(chromas.len());
    let mut out = [0.0; 24];
    for frame in chromas.get(a..b).unwrap_or_default() {
        for (o, v) in out.iter_mut().zip(frame) {
            *o += f32::from(*v) / 255.0;
        }
    }
    out
}

const BASS: f32 = 0.5;

/// Ressemblance (corrélation) entre un temps et un accord parfait.
fn likeness(beat: &[f32; 24], state: usize) -> f32 {
    let (beat, bass) = beat.split_at(12);
    let third = if state >= 12 { 3 } else { 4 };
    let mean = beat.iter().sum::<f32>() / 12.0;
    let (mut dot, mut energy) = (0.0, 0.0);
    // Fondamentale et tierce pèsent plus : elles distinguent les accords voisins.
    let weights = [(0, 1.0f32), (third, 0.9), (7, 0.8)];
    let bias = 2.7 / 12.0;
    let norm = weights.iter().map(|w| w.1 * w.1).sum::<f32>() - 12.0 * bias * bias;
    for k in 0..12 {
        let value = beat[(state + k) % 12] - mean;
        let weight = weights.iter().find(|w| w.0 == k).map_or(0.0, |w| w.1) - bias;
        dot += value * weight;
        energy += value * value;
    }
    let harmony = if energy < 1e-6 {
        0.0
    } else {
        dot / (energy * norm).sqrt()
    };
    // La basse joue surtout la fondamentale, parfois la quinte.
    let total = bass.iter().sum::<f32>().max(1e-3);
    harmony + (bass[state % 12] + 0.3 * bass[(state + 7) % 12]) / total * BASS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Accords (fondamentale, mineur, temps) joués à 120, avec un peu de bruit.
    fn play(chords: &[(usize, bool, usize)]) -> (Vec<Frame>, Rhythm) {
        let mut chromas = Vec::new();
        let mut beats = 0;
        for &(root, minor, length) in chords {
            let mut frame = [40u8; 24];
            for step in [0, if minor { 3 } else { 4 }, 7] {
                frame[(root + step) % 12] = 210;
            }
            frame[12 + root] = 250;
            chromas.extend(std::iter::repeat_n(frame, length * 2));
            beats += length;
        }
        let rhythm = Rhythm {
            tempo: 120.0,
            meter: 4,
            beats: (0..=beats).map(|b| b as f32 * 0.5).collect(),
        };
        (chromas, rhythm)
    }

    #[test]
    fn retrouve_une_grille() {
        let song = [(9, true, 4), (5, false, 4), (0, false, 2), (7, false, 6)];
        let (chromas, rhythm) = play(&song);
        let found = detect(&chromas, &rhythm, 4.into(), 0, None);
        let expected: Vec<Chord> = [
            (0, 9, true),
            (48, 5, false),
            (96, 0, false),
            (120, 7, false),
        ]
        .map(|(start, root, minor)| Chord { start, root, minor })
        .into();
        assert_eq!(found, expected);
        // Transposée avec la partition.
        assert_eq!(detect(&chromas, &rhythm, 4.into(), -3, None)[0].root, 6);
    }

    #[test]
    fn ignore_un_accident_passager() {
        let (mut chromas, rhythm) = play(&[(0, false, 16)]);
        chromas[10] = [0; 24];
        chromas[10][1] = 200;
        chromas[10][4] = 200;
        assert_eq!(detect(&chromas, &rhythm, 4.into(), 0, None).len(), 1);
    }

    #[test]
    fn projet_ancien_ou_silence() {
        let (chromas, rhythm) = play(&[(0, false, 4)]);
        assert!(detect(&[], &rhythm, 4.into(), 0, None).is_empty());
        assert!(detect(&vec![[0; 24]; chromas.len()], &rhythm, 4.into(), 0, None).is_empty());
    }

    #[test]
    fn les_tours_de_boucle_s_eclairent() {
        let tour = [(0, false, 4), (7, false, 4)];
        let (mut chromas, rhythm) = play(&[tour, tour, tour, tour].concat());
        // Au deuxième tour, une mesure est couverte par des notes étrangères.
        for frame in &mut chromas[16..24] {
            *frame = [90; 24];
            (frame[6], frame[10], frame[18]) = (150, 150, 250);
        }
        let third = |turn| detect(&chromas, &rhythm, 4.into(), 0, turn)[2].root;
        assert_eq!((third(None), third(Some(8))), (6, 0));
    }

    #[test]
    fn entend_un_accord_joue() {
        let tone = |f: f32, t: f32| (f * t * std::f32::consts::TAU).sin();
        let sound: Vec<f32> = (0..SAMPLE_RATE * 3)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                // la mineur, avec un la à la basse
                let notes = [55.0, 220.0, 261.6, 329.6];
                notes.iter().map(|f| tone(*f, t)).sum::<f32>() * 0.2
            })
            .collect();
        let frames = listen(&sound);
        assert_eq!(frames.len(), 12);
        let f = frames[5];
        assert!(
            f[9] > 100 && f[0] > 100 && f[4] > 100 && f[21] > 100,
            "{f:?}"
        );
        assert!(f[2] < 20 && f[7] < 20 && f[12] < 20, "{f:?}");
    }
}
