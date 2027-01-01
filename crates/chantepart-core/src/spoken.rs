//! Distingue le chant de la voix parlée ou rappée.
//!
//! Une voix qui chante tient ses notes et reste dans une gamme ; une voix qui
//! parle glisse sans cesse. Écrire une mélodie à partir de la parole n'a pas de
//! sens : seul son rythme peut se jouer.

use crate::audio::{SAMPLE_RATE, resample};
use crate::transcription::RawNote;
use crate::{Result, dsp::quantile};

const RATE: u32 = 11_025;
const HOP: usize = RATE as usize / 100;
const WINDOW: usize = 512;
/// Décalages étudiés : de 1 000 Hz à 65 Hz.
const LAGS: std::ops::Range<usize> = 11..170;
/// Demi-largeur du voisinage qui décide pour chaque note, en secondes.
const NEIGHBOURHOOD: f64 = 5.0;
/// En dessous, il n'y a pas assez de notes pour conclure : on suppose du chant.
const MIN_NOTES: usize = 5;

/// Renseigne [`RawNote::spoken`] d'après la voix isolée (mono, 44,1 kHz).
pub fn mark(voice: &[f32], notes: &mut [RawNote]) -> Result<()> {
    let low = resample(vec![voice.to_vec()], SAMPLE_RATE, RATE)?
        .pop()
        .unwrap_or_default();
    let slopes: Vec<Option<f32>> = notes.iter().map(|n| slope(&low, n)).collect();
    let mut spoken: Vec<bool> = (0..notes.len())
        .map(|i| is_spoken(notes, &slopes, i))
        .collect();
    smooth(notes, &mut spoken);
    for (note, spoken) in notes.iter_mut().zip(spoken) {
        note.spoken = spoken;
    }
    Ok(())
}

/// Un passage de moins de quatre secondes suit ce qui l'entoure : on ne change pas de
/// registre pour quelques notes.
fn smooth(notes: &[RawNote], spoken: &mut [bool]) {
    const SHORTEST: f64 = 4.0;
    // La parole isolée d'abord : prendre un chant pour de la parole est la pire erreur.
    for target in [true, false] {
        let mut start = 0;
        while start < spoken.len() {
            let mut end = start + 1;
            while end < spoken.len() && spoken[end] == spoken[start] {
                end += 1;
            }
            let whole = end - start == spoken.len();
            let brief = notes[end - 1].offset - notes[start].onset < SHORTEST;
            if spoken[start] == target && brief && !whole {
                spoken[start..end].fill(!target);
            }
            start = end;
        }
    }
}

fn is_spoken(notes: &[RawNote], slopes: &[Option<f32>], index: usize) -> bool {
    let centre = notes[index].onset;
    let start = notes.partition_point(|n| n.onset < centre - NEIGHBOURHOOD);
    let end = notes.partition_point(|n| n.onset <= centre + NEIGHBOURHOOD);
    let near = &notes[start..end];
    let glides: Vec<f32> = slopes[start..end].iter().flatten().copied().collect();
    if glides.len() < MIN_NOTES {
        return false;
    }
    score(quantile(&glides, 0.5), in_tune(near), held(near)) > 0.0
}

/// Positif pour la parole. Réglé sur des chants a cappella, une chanson folk, du rap
/// et des lectures à voix haute.
fn score(glide: f32, in_tune: f32, held: f32) -> f32 {
    (glide.max(0.1) / 8.0).ln() + (0.4 - in_tune) + 0.7 * (0.4 - held)
}

/// De 0 (hauteurs quelconques) à 1 (toutes sur les demi-tons d'une même gamme).
fn in_tune(notes: &[RawNote]) -> f32 {
    let (mut x, mut y, mut total) = (0.0, 0.0, 0.0);
    for n in notes {
        let (angle, weight) = (n.pitch * std::f32::consts::TAU, n.duration() as f32);
        x += angle.cos() * weight;
        y += angle.sin() * weight;
        total += weight;
    }
    x.hypot(y) / total.max(1e-6)
}

/// Part du temps occupée par des notes de plus de 0,3 seconde.
fn held(notes: &[RawNote]) -> f32 {
    let total: f64 = notes.iter().map(RawNote::duration).sum();
    let long: f64 = notes
        .iter()
        .map(RawNote::duration)
        .filter(|d| *d > 0.3)
        .sum();
    (long / total.max(1e-6)) as f32
}

/// Glissement de la hauteur à l'intérieur d'une note, en demi-tons par seconde.
fn slope(signal: &[f32], note: &RawNote) -> Option<f32> {
    let (first, last) = (
        (note.onset * 100.0) as usize,
        (note.offset * 100.0) as usize,
    );
    let margin = last.saturating_sub(first) * 3 / 20;
    let pitches: Vec<f32> = (first + margin..last.saturating_sub(margin))
        .filter_map(|frame| pitch(signal, frame * HOP))
        .collect();
    if pitches.len() < 4 {
        return None;
    }
    // Les erreurs d'octave du détecteur ne doivent pas passer pour un glissement.
    let median = quantile(&pitches, 0.5);
    let n = pitches.len() as f32;
    let middle = (n - 1.0) / 2.0;
    let (mut num, mut den) = (0.0, 0.0);
    for (i, p) in pitches.iter().enumerate() {
        let x = i as f32 - middle;
        num += x * (p - median).clamp(-3.0, 3.0);
        den += x * x;
    }
    Some((num / den * 100.0).abs())
}

/// Hauteur MIDI par la méthode YIN (de Cheveigné et Kawahara, 2002).
fn pitch(signal: &[f32], centre: usize) -> Option<f32> {
    let start = centre.checked_sub(WINDOW / 2)?;
    let frame = signal.get(start..start + WINDOW + LAGS.end + 1)?;
    let mut sum = 0.0;
    let mut curve = [1.0f32; 171];
    for lag in 1..=LAGS.end {
        let difference: f32 = frame[..WINDOW]
            .iter()
            .zip(&frame[lag..])
            .map(|(a, b)| (a - b) * (a - b))
            .sum();
        sum += difference;
        curve[lag] = if sum > 0.0 {
            difference * lag as f32 / sum
        } else {
            1.0
        };
    }
    let mut best = LAGS
        .clone()
        .find(|&l| curve[l] < 0.15 && curve[l] <= curve[l + 1])
        .or_else(|| LAGS.clone().min_by(|a, b| curve[*a].total_cmp(&curve[*b])))?
        as f32;
    let (a, b, c) = {
        let i = best as usize;
        (curve[i - 1], curve[i], curve[i + 1])
    };
    let bend = a - 2.0 * b + c;
    if bend > 1e-9 {
        best += ((a - c) / (2.0 * bend)).clamp(-0.5, 0.5);
    }
    Some(69.0 + 12.0 * (RATE as f32 / best / 440.0).log2())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Voix riche en harmoniques ; `glide` en demi-tons par seconde.
    fn voice(notes: &[RawNote], glide: f32) -> Vec<f32> {
        let end = notes.last().unwrap().offset + 0.5;
        let mut out = vec![0.0; (end * f64::from(SAMPLE_RATE)) as usize];
        for (k, n) in notes.iter().enumerate() {
            let mut phase = 0.0f32;
            let from = (n.onset * f64::from(SAMPLE_RATE)) as usize;
            let count = (n.duration() * f64::from(SAMPLE_RATE)) as usize;
            for i in 0..count {
                let t = (i as f32 - count as f32 / 2.0) / SAMPLE_RATE as f32;
                let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                let hz = 440.0 * 2f32.powf((n.pitch + sign * glide * t - 69.0) / 12.0);
                phase += hz / SAMPLE_RATE as f32 * std::f32::consts::TAU;
                out[from + i] =
                    0.3 * phase.sin() + 0.2 * (2.0 * phase).sin() + 0.1 * (3.0 * phase).sin();
            }
        }
        out
    }

    fn line(step: f64, length: f64, detune: f32) -> Vec<RawNote> {
        (0..30)
            .map(|i| RawNote {
                onset: 0.5 + f64::from(i) * step,
                offset: 0.5 + f64::from(i) * step + length,
                pitch: 52.0 + (i % 5) as f32 + detune * i as f32,
                spoken: false,
            })
            .collect()
    }

    #[test]
    fn mesure_la_hauteur() {
        for midi in [41.0f32, 52.0, 69.0, 81.0] {
            let hz = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
            let signal: Vec<f32> = (0..2_000)
                .map(|i| (i as f32 * hz / RATE as f32 * std::f32::consts::TAU).sin())
                .collect();
            let found = pitch(&signal, 800).unwrap();
            assert!((found - midi).abs() < 0.2, "{midi} → {found}");
        }
    }

    #[test]
    fn notes_tenues_et_justes_chantees() {
        let mut notes = line(0.5, 0.45, 0.0);
        mark(&voice(&notes, 1.0), &mut notes).unwrap();
        assert!(notes.iter().all(|n| !n.spoken));
    }

    #[test]
    fn syllabes_breves_et_glissantes_parlees() {
        let mut notes = line(0.2, 0.17, 0.37);
        mark(&voice(&notes, 20.0), &mut notes).unwrap();
        assert!(notes.iter().all(|n| n.spoken));
    }

    #[test]
    fn mesures_faites_sur_de_vrais_enregistrements() {
        // (glissement, justesse, tenue) relevés sur des extraits de dix secondes.
        let sung = [
            (3.7, 0.26, 0.73),
            (5.5, 0.44, 0.51),
            (6.3, 0.67, 0.53),
            (8.6, 0.77, 0.72),
        ];
        let speech = [
            (9.7, 0.03, 0.65),
            (12.3, 0.05, 0.04),
            (9.4, 0.12, 0.32),
            (10.5, 0.09, 0.12),
        ];
        assert!(sung.iter().all(|s| score(s.0, s.1, s.2) < -0.2));
        assert!(speech.iter().all(|s| score(s.0, s.1, s.2) > 0.2));
    }

    #[test]
    fn ignore_les_passages_trop_courts() {
        let notes = line(0.5, 0.45, 0.0);
        let mut spoken = vec![false; 30];
        spoken[10..14].fill(true);
        smooth(&notes, &mut spoken);
        assert!(spoken.iter().all(|s| !s));
        spoken[10..20].fill(true);
        smooth(&notes, &mut spoken);
        assert_eq!(spoken.iter().filter(|s| **s).count(), 10);
    }

    #[test]
    fn supporte_les_cas_limites() {
        mark(&[], &mut []).unwrap();
        let mut notes = line(0.5, 0.4, 0.0);
        mark(&[0.0; 1_000], &mut notes).unwrap();
        assert!(notes.iter().all(|n| !n.spoken));
    }
}
