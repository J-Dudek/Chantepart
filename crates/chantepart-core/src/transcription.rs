//! Transcription du chant en notes avec GAME (Generative Adaptive MIDI Extractor).

use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;
use crate::dsp::{quantile, rms};
use crate::progress::{Job, Stage};
use crate::{Result, runtime};

/// Langue non précisée : le modèle reste polyvalent.
const LANGUAGE: i64 = 0;
const STEPS: usize = 8;
const SEGMENT_THRESHOLD: f32 = 0.2;
const SEGMENT_RADIUS: i64 = 2;
const PRESENCE_THRESHOLD: f32 = 0.2;
/// Longueur maximale d'un extrait donné au modèle, en secondes.
const MAX_CHUNK: f64 = 20.0;

/// Note chantée, avant toute mise en mesure.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RawNote {
    /// Début en secondes.
    pub onset: f64,
    /// Fin en secondes.
    pub offset: f64,
    /// Hauteur MIDI, avec décimales (69 = la 440 Hz).
    pub pitch: f32,
    /// Voix parlée ou rappée : la hauteur n'est pas une note de musique.
    #[serde(default)]
    pub spoken: bool,
}

impl RawNote {
    pub fn duration(&self) -> f64 {
        self.offset - self.onset
    }
}

pub struct Transcriber {
    encoder: Session,
    segmenter: Session,
    estimator: Session,
    bd2dur: Session,
}

impl Transcriber {
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(Self {
            encoder: runtime::session(&dir.join("encoder.onnx"))?,
            segmenter: runtime::session(&dir.join("segmenter.onnx"))?,
            estimator: runtime::session(&dir.join("estimator.onnx"))?,
            bd2dur: runtime::session(&dir.join("bd2dur.onnx"))?,
        })
    }

    /// Transcrit une voix mono à 44,1 kHz.
    pub fn transcribe(&mut self, voice: &[f32], job: &Job) -> Result<Vec<RawNote>> {
        let chunks = phrases(voice);
        let mut notes = Vec::new();
        for (index, &(start, end)) in chunks.iter().enumerate() {
            job.step(Stage::Transcribe, index as f32 / chunks.len() as f32)?;
            let origin = start as f64 / f64::from(SAMPLE_RATE);
            for mut note in self.chunk(&voice[start..end])? {
                note.onset += origin;
                note.offset += origin;
                notes.push(note);
            }
        }
        job.step(Stage::Transcribe, 1.0)?;
        Ok(audible(voice, notes))
    }

    fn chunk(&mut self, wave: &[f32]) -> Result<Vec<RawNote>> {
        let seconds = wave.len() as f32 / SAMPLE_RATE as f32;
        let encoded = self.encoder.run(ort::inputs![
            "waveform" => Tensor::from_array(([1usize, wave.len()], wave.to_vec()))?,
            "duration" => Tensor::from_array(([1usize], vec![seconds]))?,
        ])?;
        let (shape, mask) = encoded["maskT"].try_extract_tensor::<bool>()?;
        let (frames, mask) = (shape[1] as usize, mask.to_vec());

        // Raffinement itératif des frontières entre notes.
        let known = vec![false; frames];
        let mut boundaries = known.clone();
        for step in 0..STEPS {
            let out = self.segmenter.run(ort::inputs![
                "x_seg" => &encoded["x_seg"],
                "language" => Tensor::from_array(([1usize], vec![LANGUAGE]))?,
                "known_boundaries" => Tensor::from_array(([1usize, frames], known.clone()))?,
                "prev_boundaries" => Tensor::from_array(([1usize, frames], boundaries))?,
                "t" => Tensor::from_array(([1usize], vec![step as f32 / STEPS as f32]))?,
                "maskT" => &encoded["maskT"],
                "threshold" => scalar(SEGMENT_THRESHOLD)?,
                "radius" => scalar(SEGMENT_RADIUS)?,
            ])?;
            boundaries = out["boundaries"].try_extract_tensor::<bool>()?.1.to_vec();
        }

        let spans = self.bd2dur.run(ort::inputs![
            "boundaries" => Tensor::from_array(([1usize, frames], boundaries.clone()))?,
            "maskT" => Tensor::from_array(([1usize, frames], mask))?,
        ])?;
        let estimated = self.estimator.run(ort::inputs![
            "x_est" => &encoded["x_est"],
            "boundaries" => Tensor::from_array(([1usize, frames], boundaries))?,
            "maskT" => &encoded["maskT"],
            "maskN" => &spans["maskN"],
            "threshold" => scalar(PRESENCE_THRESHOLD)?,
        ])?;
        let durations = spans["durations"].try_extract_tensor::<f32>()?.1;
        let valid = spans["maskN"].try_extract_tensor::<bool>()?.1;
        let present = estimated["presence"].try_extract_tensor::<bool>()?.1;
        let pitches = estimated["scores"].try_extract_tensor::<f32>()?.1;

        let mut clock = 0.0;
        let mut notes = Vec::new();
        for i in 0..durations.len() {
            let onset = clock;
            clock += f64::from(durations[i]);
            if valid[i] && present[i] && durations[i] > 0.0 && (24.0..=108.0).contains(&pitches[i])
            {
                notes.push(RawNote {
                    onset,
                    offset: clock,
                    pitch: pitches[i],
                    spoken: false,
                });
            }
        }
        Ok(notes)
    }
}

fn scalar<T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static>(
    value: T,
) -> Result<Tensor<T>> {
    Ok(Tensor::from_array((Vec::<i64>::new(), vec![value]))?)
}

const HOP: usize = SAMPLE_RATE as usize / 50;

/// Découpe la voix aux silences. Rend des intervalles en échantillons.
fn phrases(voice: &[f32]) -> Vec<(usize, usize)> {
    const SILENCE: f32 = 0.01; // −40 dB
    const MIN_GAP: usize = 10; // 200 ms
    const MARGIN: usize = 5; // 100 ms
    let level: Vec<f32> = voice.chunks(HOP).map(rms).collect();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for i in (0..level.len()).filter(|&i| level[i] >= SILENCE) {
        match spans.last_mut() {
            Some(last) if i - last.1 < MIN_GAP => last.1 = i + 1,
            _ => spans.push((i, i + 1)),
        }
    }
    let max = (MAX_CHUNK * 50.0) as usize;
    let mut out = Vec::new();
    for (start, end) in spans {
        if end - start < 5 {
            continue;
        }
        let (mut start, end) = (
            start.saturating_sub(MARGIN),
            (end + MARGIN).min(level.len()),
        );
        // Phrase très longue : on coupe à l'endroit le plus calme de la seconde moitié.
        while end - start > max {
            let cut = (start + max / 2..start + max)
                .min_by(|a, b| level[*a].total_cmp(&level[*b]))
                .unwrap_or(start + max);
            out.push((start * HOP, cut * HOP));
            start = cut;
        }
        out.push((start * HOP, (end * HOP).min(voice.len())));
    }
    out
}

/// Écarte les notes nées de résidus d'instruments, bien plus faibles que le chant.
fn audible(voice: &[f32], notes: Vec<RawNote>) -> Vec<RawNote> {
    let level = |n: &RawNote| {
        let at = |t: f64| ((t * f64::from(SAMPLE_RATE)) as usize).min(voice.len());
        rms(&voice[at(n.onset)..at(n.offset)])
    };
    let levels: Vec<f32> = notes.iter().map(level).collect();
    let floor = quantile(&levels, 0.8) * 0.08; // −22 dB sous le chant
    notes
        .into_iter()
        .zip(levels)
        .filter(|(n, l)| *l >= floor && n.duration() >= 0.04)
        .map(|(n, _)| n)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f64, amplitude: f32) -> Vec<f32> {
        (0..(seconds * f64::from(SAMPLE_RATE)) as usize)
            .map(|i| (i as f32 * 0.06).sin() * amplitude)
            .collect()
    }

    #[test]
    fn decoupe_aux_silences() {
        let mut voice = tone(1.0, 0.3);
        voice.extend(tone(1.0, 0.0));
        voice.extend(tone(1.0, 0.3));
        let cuts = phrases(&voice);
        assert_eq!(cuts.len(), 2);
        assert!(cuts[1].0 as f64 / f64::from(SAMPLE_RATE) > 1.8);
        assert!(cuts[1].1 <= voice.len());
    }

    #[test]
    fn coupe_les_phrases_interminables() {
        let voice = tone(55.0, 0.3);
        let cuts = phrases(&voice);
        assert!(cuts.len() >= 3);
        assert!(cuts.windows(2).all(|w| w[0].1 == w[1].0));
        let max = (MAX_CHUNK * f64::from(SAMPLE_RATE)) as usize;
        assert!(cuts.iter().all(|c| c.1 - c.0 <= max));
    }

    #[test]
    fn ecarte_les_residus() {
        let mut voice = tone(1.0, 0.3);
        voice.extend(tone(1.0, 0.005));
        let note = |onset: f64| RawNote {
            onset,
            offset: onset + 1.0,
            pitch: 60.0,
            spoken: false,
        };
        assert_eq!(audible(&voice, vec![note(0.0), note(1.0)]).len(), 1);
    }

    #[test]
    fn silence_total() {
        assert!(phrases(&vec![0.0; 100_000]).is_empty());
    }
}
