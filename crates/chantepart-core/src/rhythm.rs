//! Pulsation, tempo et mesures.

use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;
use crate::dsp::Stft;

/// Trames d'analyse par seconde.
const RATE: f32 = 100.0;
const HOP: usize = SAMPLE_RATE as usize / RATE as usize;
pub const MIN_TEMPO: f32 = 40.0;
pub const MAX_TEMPO: f32 = 240.0;

/// Courbes rythmiques du morceau, conservées pour pouvoir changer de tempo
/// ou de mesure sans relancer l'analyse.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Envelopes {
    /// Attaques, toutes fréquences.
    pub onset: Vec<u8>,
    /// Attaques graves (basse, grosse caisse).
    pub bass: Vec<u8>,
    /// Changements d'harmonie.
    pub harmony: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RhythmOptions {
    /// Tempo imposé, en battements par minute.
    pub tempo: Option<f32>,
    /// Temps par mesure imposés (2, 3 ou 4).
    pub meter: Option<u8>,
    /// Décalage du premier temps, en temps.
    pub downbeat_shift: i8,
    /// Temps divisés en trois (6/8, 9/8, 12/8) ; déterminé par la mélodie si absent.
    pub compound: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rhythm {
    pub tempo: f32,
    pub meter: u8,
    /// Instant de chaque temps, en secondes. Le premier ouvre toujours une mesure
    /// et peut précéder le début du fichier.
    pub beats: Vec<f32>,
}

/// Mesure les courbes rythmiques et la répartition des notes (chroma) du morceau.
pub fn envelopes(mono: &[f32]) -> (Envelopes, [f32; 12]) {
    let frames = mono.len() / HOP + 1;
    let fine = Stft::new(2048, HOP);
    let bands = log_bands(fine.bins(), fine.size);
    let bass_bands = bands
        .iter()
        .take_while(|b| hz(b.1, fine.size) < 180.0)
        .count();
    let mut previous: Vec<f32> = Vec::new();
    let (mut onset, mut bass) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    for t in 0..frames {
        let spectrum = fine.frame(mono, (t * HOP) as isize - 1024);
        let energy: Vec<f32> = bands
            .iter()
            .map(|&(a, b)| {
                let power: f32 = spectrum[a..b].iter().map(|c| c.norm_sqr()).sum();
                (1.0 + 10.0 * power.sqrt()).ln()
            })
            .collect();
        let flux = |range: std::ops::Range<usize>| -> f32 {
            if previous.is_empty() {
                return 0.0;
            }
            range.map(|b| (energy[b] - previous[b]).max(0.0)).sum()
        };
        onset.push(flux(0..bands.len()));
        bass.push(flux(0..bass_bands));
        previous = energy;
    }

    // Harmonie : on compare le chroma moyen avant et après chaque instant.
    const STRIDE: usize = 5;
    let coarse = Stft::new(8192, HOP * STRIDE);
    let chroma: Vec<[f32; 12]> = (0..frames.div_ceil(STRIDE))
        .map(|t| chroma_frame(&coarse, mono, t))
        .collect();
    let mut total = [0.0; 12];
    for frame in &chroma {
        for (sum, v) in total.iter_mut().zip(frame) {
            *sum += v;
        }
    }
    let span = 10; // une demi-seconde
    let novelty: Vec<f32> = (0..chroma.len())
        .map(|t| {
            let before = mean_chroma(&chroma[t.saturating_sub(span)..t]);
            let after = mean_chroma(&chroma[t..(t + span).min(chroma.len())]);
            1.0 - cosine(&before, &after)
        })
        .collect();
    let harmony: Vec<f32> = (0..frames).map(|t| novelty[t / STRIDE]).collect();
    (
        Envelopes {
            onset: pack(&detrend(&onset)),
            bass: pack(&bass),
            harmony: pack(&harmony),
        },
        total,
    )
}

fn hz(bin: usize, size: usize) -> f32 {
    bin as f32 * SAMPLE_RATE as f32 / size as f32
}

fn log_bands(bins: usize, size: usize) -> Vec<(usize, usize)> {
    let edge = |i: usize| {
        let f = 40.0 * 2f32.powf(i as f32 / 4.0);
        ((f * size as f32 / SAMPLE_RATE as f32) as usize).min(bins)
    };
    (0..34)
        .map(|i| (edge(i).max(1), edge(i + 1).max(edge(i).max(1) + 1)))
        .take_while(|b| b.1 <= bins)
        .collect()
}

fn chroma_frame(stft: &Stft, mono: &[f32], t: usize) -> [f32; 12] {
    let spectrum = stft.frame(mono, (t * stft.hop) as isize - (stft.size / 2) as isize);
    let mut chroma = [0.0; 12];
    for (bin, value) in spectrum.iter().enumerate() {
        let f = hz(bin, stft.size);
        if (80.0..2_000.0).contains(&f) {
            let pitch = 69.0 + 12.0 * (f / 440.0).log2();
            chroma[(pitch.round() as i32).rem_euclid(12) as usize] += value.norm().sqrt();
        }
    }
    let peak = chroma.iter().copied().fold(1e-6, f32::max);
    chroma.map(|c| c / peak)
}

fn mean_chroma(frames: &[[f32; 12]]) -> [f32; 12] {
    let mut out = [0.0; 12];
    for f in frames {
        for (o, v) in out.iter_mut().zip(f) {
            *o += v;
        }
    }
    let mean = out.iter().sum::<f32>() / 12.0;
    out.map(|v| v - mean)
}

fn cosine(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32; 12]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let scale = norm(a) * norm(b);
    if scale < 1e-6 { 1.0 } else { dot / scale }
}

/// Retire la moyenne locale (une seconde) pour ne garder que les pics.
fn detrend(values: &[f32]) -> Vec<f32> {
    let half = RATE as usize / 2;
    let mut sums = vec![0.0f64];
    for v in values {
        sums.push(sums[sums.len() - 1] + f64::from(*v));
    }
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let (a, b) = (i.saturating_sub(half), (i + half).min(values.len()));
            (v - ((sums[b] - sums[a]) / (b - a).max(1) as f64) as f32).max(0.0)
        })
        .collect()
}

fn pack(values: &[f32]) -> Vec<u8> {
    let top = crate::dsp::quantile(values, 0.995).max(1e-6);
    values
        .iter()
        .map(|v| (v / top * 255.0).clamp(0.0, 255.0) as u8)
        .collect()
}

/// Retrouve la pulsation, en respectant les réglages imposés par l'utilisateur.
pub fn track(env: &Envelopes, options: &RhythmOptions) -> Rhythm {
    let onset = normalise(&env.onset);
    let tempo = options
        .tempo
        .filter(|t| t.is_finite())
        .map_or_else(|| estimate_tempo(&onset), |t| t.clamp(MIN_TEMPO, MAX_TEMPO));
    let frames = follow(&onset, 60.0 * RATE / tempo);
    let mut beats: Vec<f32> = frames.iter().map(|f| *f as f32 / RATE).collect();
    let period = straighten(&mut beats, 60.0 / tempo);

    // On couvre tout le morceau, y compris une introduction ou une fin libres.
    let end = env.onset.len() as f32 / RATE;
    while beats[0] > period * 0.5 {
        beats.insert(0, beats[0] - period);
    }
    while beats[beats.len() - 1] < end + period {
        beats.push(beats[beats.len() - 1] + period);
    }

    let (meter, phase) = bars(env, &beats, options.meter);
    let first = (i32::from(phase) + i32::from(options.downbeat_shift)).rem_euclid(i32::from(meter));
    if first > 0 {
        for _ in 0..(i32::from(meter) - first) {
            beats.insert(0, beats[0] - period);
        }
    }
    Rhythm {
        tempo: (600.0 / period).round() / 10.0,
        meter,
        beats,
    }
}

fn normalise(values: &[u8]) -> Vec<f32> {
    let n = values.len().max(1) as f32;
    let mean = values.iter().map(|v| f32::from(*v)).sum::<f32>() / n;
    let var = values
        .iter()
        .map(|v| (f32::from(*v) - mean).powi(2))
        .sum::<f32>()
        / n;
    let sd = var.sqrt().max(1.0);
    values.iter().map(|v| (f32::from(*v) - mean) / sd).collect()
}

fn estimate_tempo(onset: &[f32]) -> f32 {
    let max_lag = (60.0 * RATE / 50.0) as usize;
    let smooth = blur(onset, 1.5);
    let correlation: Vec<f32> = (0..=max_lag * 4 + 1)
        .map(|lag| {
            if lag >= smooth.len() {
                return 0.0;
            }
            let sum: f32 = smooth.iter().zip(&smooth[lag..]).map(|(a, b)| a * b).sum();
            sum / (smooth.len() - lag) as f32
        })
        .collect();
    let at = |lag: f32| {
        let i = lag.floor() as usize;
        match (correlation.get(i), correlation.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * lag.fract(),
            _ => 0.0,
        }
    };
    let mut best = (f32::MIN, 110.0);
    let mut bpm = 50.0;
    while bpm <= 210.0 {
        let lag = 60.0 * RATE / bpm;
        // Un vrai tempo revient aussi deux, trois et quatre temps plus loin.
        let support = at(lag) + 0.7 * at(2.0 * lag) + 0.4 * at(3.0 * lag) + 0.5 * at(4.0 * lag);
        // On préfère les tempos auxquels on bat naturellement du pied.
        let prior = (-0.5 * ((bpm / 105.0).log2() / 0.7).powi(2)).exp();
        let score = support.max(0.0) * prior;
        if score > best.0 {
            best = (score, bpm);
        }
        bpm += 0.25;
    }
    best.1
}

fn blur(values: &[f32], sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as isize;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|k| (-0.5 * (k as f32 / sigma).powi(2)).exp())
        .collect();
    let total: f32 = kernel.iter().sum();
    (0..values.len() as isize)
        .map(|i| {
            kernel
                .iter()
                .enumerate()
                .filter_map(|(k, w)| {
                    let p = usize::try_from(i + k as isize - radius).ok()?;
                    values.get(p).map(|v| v * w)
                })
                .sum::<f32>()
                / total
        })
        .collect()
}

/// Suivi de pulsation par programmation dynamique (Ellis, 2007).
fn follow(onset: &[f32], period: f32) -> Vec<usize> {
    const TIGHTNESS: f32 = 100.0;
    if onset.len() < (period * 2.0) as usize {
        return vec![0];
    }
    let local = blur(onset, (period / 32.0).max(1.0));
    let mut score = local.clone();
    let mut origin: Vec<Option<usize>> = vec![None; local.len()];
    let (near, far) = ((period * 0.5) as usize, (period * 2.0) as usize);
    for t in near..local.len() {
        let best = (t.saturating_sub(far)..=t - near.max(1))
            .map(|p| {
                let stretch = ((t - p) as f32 / period).ln();
                (score[p] - TIGHTNESS * stretch * stretch, p)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((value, p)) = best
            && value > 0.0
        {
            score[t] += value;
            origin[t] = Some(p);
        }
    }
    let tail = local.len() - (period as usize).min(local.len());
    let mut at = (tail..local.len()).max_by(|a, b| score[*a].total_cmp(&score[*b]));
    let mut beats = Vec::new();
    while let Some(t) = at {
        beats.push(t);
        at = origin[t];
    }
    beats.reverse();
    beats
}

/// Si le morceau est joué au métronome, remplace les temps par une grille parfaite.
/// Rend la durée d'un temps.
fn straighten(beats: &mut [f32], expected: f32) -> f32 {
    if beats.len() < 4 {
        return expected;
    }
    let mut gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f32::total_cmp);
    let median = gaps[gaps.len() / 2];
    // Moyenne des écarts proches de la médiane, plus fine que le pas de 10 ms.
    let close: Vec<f32> = gaps
        .into_iter()
        .filter(|g| (g / median - 1.0).abs() < 0.08)
        .collect();
    let period = close.iter().sum::<f32>() / close.len().max(1) as f32;

    let n = beats.len() as f64;
    let mean_i = (n - 1.0) / 2.0;
    let mean_t = beats.iter().map(|b| f64::from(*b)).sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for (i, b) in beats.iter().enumerate() {
        num += (i as f64 - mean_i) * (f64::from(*b) - mean_t);
        den += (i as f64 - mean_i).powi(2);
    }
    let slope = num / den;
    let line = |i: usize| (mean_t + slope * (i as f64 - mean_i)) as f32;
    let off = beats
        .iter()
        .enumerate()
        .filter(|(i, b)| (line(*i) - **b).abs() > 0.04)
        .count();
    if off * 20 <= beats.len() {
        for (i, b) in beats.iter_mut().enumerate() {
            *b = line(i);
        }
        return slope as f32;
    }
    period
}

/// Choisit le nombre de temps par mesure et la position du premier temps.
fn bars(env: &Envelopes, beats: &[f32], forced: Option<u8>) -> (u8, u8) {
    let peak = |curve: &[u8], time: f32, radius: isize| -> f32 {
        let centre = (time * RATE).round() as isize;
        (centre - radius..=centre + radius)
            .filter_map(|p| curve.get(usize::try_from(p).ok()?))
            .map(|v| f32::from(*v) / 255.0)
            .fold(0.0, f32::max)
    };
    let accents: Vec<f32> = beats
        .iter()
        .map(|b| peak(&env.harmony, *b, 8) + 0.6 * peak(&env.bass, *b, 4))
        .collect();
    let mean = accents.iter().sum::<f32>() / accents.len().max(1) as f32;
    let contrast = |meter: u8| -> (f32, u8) {
        (0..meter)
            .map(|phase| {
                let picked: Vec<f32> = accents
                    .iter()
                    .skip(phase as usize)
                    .step_by(meter as usize)
                    .copied()
                    .collect();
                let value = picked.iter().sum::<f32>() / picked.len().max(1) as f32 - mean;
                (value, phase)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0))
    };
    match forced {
        Some(m @ 2..=4) => (m, contrast(m).1),
        _ => {
            let (three, four) = (contrast(3), contrast(4));
            // Le quatre temps est de loin le plus courant : le trois doit être net.
            if three.0 > four.0 * 1.5 && three.0 > 0.05 {
                (3, three.1)
            } else {
                (4, four.1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clics réguliers, plus graves et plus forts sur les premiers temps.
    fn clicks(bpm: f32, meter: usize, first: usize, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0; (seconds * SAMPLE_RATE as f32) as usize];
        let period = 60.0 / bpm * SAMPLE_RATE as f32;
        let mut beat = 0;
        loop {
            let start = (0.2 * SAMPLE_RATE as f32 + beat as f32 * period) as usize;
            if start >= out.len() {
                break;
            }
            let strong = beat % meter == first;
            let (hz, gain) = if strong { (70.0, 0.9) } else { (1_500.0, 0.3) };
            for i in 0..4_000.min(out.len() - start) {
                let t = i as f32 / SAMPLE_RATE as f32;
                out[start + i] += (t * hz * std::f32::consts::TAU).sin() * gain * (-t * 40.0).exp();
            }
            beat += 1;
        }
        out
    }

    #[test]
    fn retrouve_le_tempo() {
        for bpm in [72.0, 96.0, 120.0, 138.0] {
            let (env, _) = envelopes(&clicks(bpm, 4, 0, 24.0));
            let found = track(&env, &RhythmOptions::default());
            assert!((found.tempo - bpm).abs() < 1.0, "{bpm} → {}", found.tempo);
        }
    }

    #[test]
    fn place_les_temps_au_bon_endroit() {
        let (env, _) = envelopes(&clicks(100.0, 4, 0, 20.0));
        let found = track(&env, &RhythmOptions::default());
        for beat in found.beats.iter().filter(|b| **b > 0.0 && **b < 19.0) {
            let phase = ((beat - 0.2) / 0.6).fract();
            let error = phase.min(1.0 - phase).abs() * 0.6;
            assert!(error < 0.03, "temps à {beat}, erreur {error}");
        }
    }

    #[test]
    fn trouve_la_mesure_et_le_premier_temps() {
        for (meter, first) in [(3usize, 1usize), (4, 2)] {
            let (env, _) = envelopes(&clicks(110.0, meter, first, 30.0));
            let found = track(&env, &RhythmOptions::default());
            assert_eq!(found.meter as usize, meter);
            let downbeat = 0.2 + first as f32 * 60.0 / 110.0;
            let near = found
                .beats
                .iter()
                .step_by(meter)
                .any(|b| (b - downbeat).abs() < 0.04);
            assert!(near, "{:?}", &found.beats[..8]);
        }
    }

    #[test]
    fn respecte_les_reglages_imposes() {
        let (env, _) = envelopes(&clicks(120.0, 4, 0, 20.0));
        let options = RhythmOptions {
            tempo: Some(60.0),
            meter: Some(2),
            downbeat_shift: 0,
            compound: None,
        };
        let found = track(&env, &options);
        assert!((found.tempo - 60.0).abs() < 1.0);
        assert_eq!(found.meter, 2);
        let shifted = track(
            &env,
            &RhythmOptions {
                downbeat_shift: 1,
                ..options
            },
        );
        assert!((shifted.beats[0] - found.beats[0]).abs() > 0.5);
    }

    #[test]
    fn supporte_un_signal_vide_ou_minuscule() {
        for n in [0, 10, 5_000] {
            let (env, _) = envelopes(&vec![0.0; n]);
            let found = track(&env, &RhythmOptions::default());
            assert!(!found.beats.is_empty());
            assert!(found.beats.iter().all(|b| b.is_finite()));
        }
    }
}
