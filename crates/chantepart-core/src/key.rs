//! Tonalité et orthographe des notes.

use serde::{Deserialize, Serialize};

use crate::transcription::RawNote;
use crate::{Text, text};

/// Tonalité, décrite par son armure : −7 (sept bémols) à +7 (sept dièses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub fifths: i8,
    pub minor: bool,
}

// Profils de Krumhansl-Kessler.
const MAJOR: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f32; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

impl Key {
    /// Armure la plus simple pour une tonique donnée (0 = do).
    fn from_tonic(tonic: i32, minor: bool) -> Self {
        let major = if minor { tonic + 3 } else { tonic };
        let fifths = (major * 7).rem_euclid(12);
        Self {
            fifths: if fifths > 6 { fifths - 12 } else { fifths } as i8,
            minor,
        }
    }

    /// Tonalité obtenue en montant de `semitones` demi-tons.
    pub fn transpose(self, semitones: i32) -> Self {
        let major = i32::from(self.fifths) * 7;
        let tonic = if self.minor { major - 3 } else { major };
        Self::from_tonic(tonic + semitones, self.minor)
    }

    /// Tonique (0 = do).
    pub fn tonic(self) -> i32 {
        let major = i32::from(self.fifths) * 7;
        (if self.minor { major - 3 } else { major }).rem_euclid(12)
    }

    /// « sol majeur », « si♭ mineur »… ou « G major », « B♭ minor »…
    pub fn name(self) -> Text {
        let position = i32::from(self.fifths) + if self.minor { 3 } else { 0 };
        let (step, alter) = line_of_fifths(position);
        let sign = match alter {
            0 => "",
            1.. => "♯",
            _ => "♭",
        };
        let fr = ["do", "ré", "mi", "fa", "sol", "la", "si"][step];
        let en = ["C", "D", "E", "F", "G", "A", "B"][step];
        if self.minor {
            text!("{fr}{sign} mineur", "{en}{sign} minor")
        } else {
            text!("{fr}{sign} majeur", "{en}{sign} major")
        }
    }

    /// Orthographe d'une hauteur MIDI dans cette tonalité.
    pub fn spell(self, midi: i32) -> Spelling {
        // Fenêtre de douze quintes : notes de la gamme et altérations les plus courantes.
        let low = i32::from(self.fifths) - 3;
        let class = midi.rem_euclid(12);
        let position = (low..low + 12)
            .find(|p| (p * 7).rem_euclid(12) == class)
            .unwrap_or(0);
        let (step, alter) = line_of_fifths(position);
        let natural = [0, 2, 4, 5, 7, 9, 11][step];
        Spelling {
            step: ['C', 'D', 'E', 'F', 'G', 'A', 'B'][step],
            alter: alter as i8,
            octave: ((midi - alter - natural).div_euclid(12) - 1) as i8,
        }
    }
}

/// Position sur la ligne des quintes (do = 0) → degré (do = 0) et altération.
fn line_of_fifths(position: i32) -> (usize, i32) {
    let step = (position * 4).rem_euclid(7) as usize;
    (step, (position + 1).div_euclid(7))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spelling {
    pub step: char,
    pub alter: i8,
    pub octave: i8,
}

/// Estime la tonalité à partir du chant et de l'accompagnement.
pub fn detect(notes: &[RawNote], accompaniment: &[f32; 12], tuning: f32) -> Key {
    let mut melody = [0.0f32; 12];
    for note in notes {
        let class = ((note.pitch - tuning).round() as i32).rem_euclid(12) as usize;
        melody[class] += note.duration().min(2.0) as f32;
    }
    // La dernière note chantée est souvent la tonique.
    if let Some(last) = notes.last() {
        let class = ((last.pitch - tuning).round() as i32).rem_euclid(12) as usize;
        melody[class] += melody.iter().sum::<f32>() * 0.05;
    }
    let mut best = (
        f32::MIN,
        Key {
            fifths: 0,
            minor: false,
        },
    );
    for tonic in 0..12 {
        for (profile, minor) in [(&MAJOR, false), (&MINOR, true)] {
            let score = correlate(&melody, profile, tonic)
                + 0.7 * correlate(accompaniment, profile, tonic)
                - 1.5 * foreign(&melody, tonic, minor);
            if score > best.0 {
                best = (score, Key::from_tonic(tonic as i32, minor));
            }
        }
    }
    best.1
}

/// Part de la mélodie étrangère à la gamme.
fn foreign(melody: &[f32; 12], tonic: usize, minor: bool) -> f32 {
    // En mineur, la sensible (onzième demi-ton) fait partie du jeu.
    let scale: &[usize] = if minor {
        &[0, 2, 3, 5, 7, 8, 10, 11]
    } else {
        &[0, 2, 4, 5, 7, 9, 11]
    };
    let inside: f32 = scale.iter().map(|d| melody[(tonic + d) % 12]).sum();
    let total: f32 = melody.iter().sum();
    if total > 0.0 {
        1.0 - inside / total
    } else {
        0.0
    }
}

fn correlate(values: &[f32; 12], profile: &[f32; 12], tonic: usize) -> f32 {
    let mean = |v: &[f32; 12]| v.iter().sum::<f32>() / 12.0;
    let (mv, mp) = (mean(values), mean(profile));
    let (mut dot, mut vv, mut pp) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        let (v, p) = (values[(i + tonic) % 12] - mv, profile[i] - mp);
        dot += v * p;
        vv += v * v;
        pp += p * p;
    }
    if vv < 1e-9 {
        0.0
    } else {
        dot / (vv * pp).sqrt()
    }
}

/// Écart moyen, en demi-tons, entre le diapason du morceau et le la 440.
pub fn tuning(notes: &[RawNote]) -> f32 {
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for note in notes {
        let angle = note.pitch.fract() * std::f32::consts::TAU;
        let weight = note.duration().min(1.0) as f32;
        x += angle.cos() * weight;
        y += angle.sin() * weight;
    }
    if x.hypot(y) < 1e-6 {
        return 0.0;
    }
    y.atan2(x) / std::f32::consts::TAU
}

#[cfg(test)]
mod tests {
    use super::*;

    fn melody(pitches: &[f32]) -> Vec<RawNote> {
        pitches
            .iter()
            .enumerate()
            .map(|(i, p)| RawNote {
                onset: i as f64 * 0.5,
                offset: i as f64 * 0.5 + 0.5,
                pitch: *p,
                spoken: false,
            })
            .collect()
    }

    #[test]
    fn reconnait_majeur_et_mineur() {
        // Au clair de la lune, en do.
        let clair = [60., 60., 60., 62., 64., 62., 60., 64., 62., 62., 60.];
        let key = detect(&melody(&clair), &[0.0; 12], 0.0);
        assert_eq!(key.name(), text!("do majeur", "C major"));
        let minor = [57., 60., 64., 60., 57., 56., 57., 59., 60., 59., 57.];
        assert_eq!(
            detect(&melody(&minor), &[0.0; 12], 0.0).name().fr,
            "la mineur"
        );
    }

    #[test]
    fn les_notes_etrangeres_comptent_plus_qu_une_note_insistante() {
        // Thème qui insiste sur fa, avec des bémols : surtout pas fa majeur.
        let theme = [58., 68., 65., 65., 53., 66., 58., 53., 53., 63., 65., 53.];
        let key = detect(&melody(&theme), &[0.0; 12], 0.0);
        assert!(
            key.minor && (-5..=-4).contains(&key.fifths),
            "{}",
            key.name().fr
        );
    }

    #[test]
    fn transpose_l_armure() {
        let c = Key {
            fifths: 0,
            minor: false,
        };
        assert_eq!(c.transpose(2).fifths, 2); // clarinette si♭
        assert_eq!(c.transpose(9).fifths, 3); // saxophone alto
        assert_eq!(c.transpose(-2).fifths, -2);
        let am = Key {
            fifths: 0,
            minor: true,
        };
        assert_eq!(am.transpose(2).name().fr, "si mineur");
        for semitones in -24..24 {
            assert!(am.transpose(semitones).fifths.abs() <= 6);
        }
    }

    #[test]
    fn orthographie_selon_la_tonalite() {
        let spell = |fifths, midi| {
            let s = Key {
                fifths,
                minor: false,
            }
            .spell(midi);
            format!("{}{}{}", s.step, s.alter, s.octave)
        };
        assert_eq!(spell(0, 60), "C04");
        assert_eq!(spell(0, 66), "F14");
        assert_eq!(spell(0, 70), "B-14");
        assert_eq!(spell(-3, 63), "E-14");
        assert_eq!(spell(5, 70), "A14");
        assert_eq!(spell(6, 77), "E15");
        assert_eq!(spell(-6, 71), "C-15");
    }

    #[test]
    fn orthographe_toujours_juste() {
        for fifths in -7..=7 {
            for midi in 21..=108 {
                let s = Key {
                    fifths,
                    minor: false,
                }
                .spell(midi);
                let natural = match s.step {
                    'C' => 0,
                    'D' => 2,
                    'E' => 4,
                    'F' => 5,
                    'G' => 7,
                    'A' => 9,
                    _ => 11,
                };
                assert_eq!(
                    (i32::from(s.octave) + 1) * 12 + natural + i32::from(s.alter),
                    midi
                );
            }
        }
    }

    #[test]
    fn mesure_le_diapason() {
        assert!((tuning(&melody(&[60.3, 62.28, 64.32])) - 0.3).abs() < 0.03);
        assert!((tuning(&melody(&[59.8, 61.82])) + 0.19).abs() < 0.03);
        assert_eq!(tuning(&[]), 0.0);
    }
}
