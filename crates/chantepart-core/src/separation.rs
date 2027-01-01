//! Isolation de la voix avec un réseau MDX-Net (modèle « Kim Vocal 2 »).

use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;

use crate::audio::Audio;
use crate::dsp::{C32, Stft, hann, rms};
use crate::progress::{Job, Stage};
use crate::{Result, runtime};

const FFT: usize = 7680;
const HOP: usize = 1024;
/// Bandes de fréquence vues par le réseau (0 à 17,6 kHz).
const BANDS: usize = 3072;
const FRAMES: usize = 256;
const CHUNK: usize = HOP * (FRAMES - 1);
/// Recouvrement entre deux blocs, pour éviter les raccords audibles.
const STEP: usize = CHUNK * 3 / 4;
/// Compense la légère perte de niveau du modèle.
const GAIN: f32 = 1.009;

pub struct Separator {
    session: Session,
    stft: Stft,
}

impl Separator {
    pub fn load(model: &Path) -> Result<Self> {
        Ok(Self {
            session: runtime::session(model)?,
            stft: Stft::new(FFT, HOP),
        })
    }

    /// Rend la voix seule, en mono, de même longueur que `mix`.
    pub fn vocals(&mut self, mix: &Audio, job: &Job) -> Result<Vec<f32>> {
        let len = mix.len();
        let mut out = vec![0.0f32; len];
        let mut weight = vec![0.0f32; len];
        // Le bord d'un bloc est peu fiable : on commence avant le début du morceau.
        let lead = (CHUNK - STEP) as isize;
        let window: Vec<f32> = hann(CHUNK).into_iter().map(|w| w + 1e-3).collect();
        let total = (len + lead as usize).div_ceil(STEP);
        for index in 0..total {
            job.step(Stage::Separate, index as f32 / total as f32)?;
            let start = (index * STEP) as isize - lead;
            let left = slice(&mix.left, start);
            let right = slice(&mix.right, start);
            let voice = if rms(&left).max(rms(&right)) < 1e-4 {
                vec![0.0; CHUNK]
            } else {
                self.chunk(&left, &right)?
            };
            for (i, (v, w)) in voice.iter().zip(&window).enumerate() {
                if let Ok(p) = usize::try_from(start + i as isize)
                    && p < len
                {
                    out[p] += v * w;
                    weight[p] += w;
                }
            }
        }
        job.step(Stage::Separate, 1.0)?;
        for (o, w) in out.iter_mut().zip(&weight) {
            *o *= GAIN / w.max(1e-3);
        }
        Ok(out)
    }

    fn chunk(&mut self, left: &[f32], right: &[f32]) -> Result<Vec<f32>> {
        let mut input = vec![0.0f32; 4 * BANDS * FRAMES];
        for (channel, signal) in [left, right].into_iter().enumerate() {
            for (t, frame) in self.stft.forward_centered(signal).iter().enumerate() {
                // Les trois premières bandes sont mises à zéro, comme à l'entraînement.
                for (band, value) in frame.iter().enumerate().take(BANDS).skip(3) {
                    let at = |part: usize| ((channel * 2 + part) * BANDS + band) * FRAMES + t;
                    input[at(0)] = value.re;
                    input[at(1)] = value.im;
                }
            }
        }
        let tensor = Tensor::from_array(([1usize, 4, BANDS, FRAMES], input))?;
        let outputs = self.session.run(ort::inputs!["input" => tensor])?;
        let (_, data) = outputs["output"].try_extract_tensor::<f32>()?;
        // La moyenne des deux canaux suffit pour transcrire une mélodie.
        let frames: Vec<Vec<C32>> = (0..FRAMES)
            .map(|t| {
                let mut spectrum = vec![C32::default(); self.stft.bins()];
                for (band, value) in spectrum.iter_mut().enumerate().take(BANDS) {
                    let at = |part: usize| data[(part * BANDS + band) * FRAMES + t];
                    *value = C32::new((at(0) + at(2)) * 0.5, (at(1) + at(3)) * 0.5);
                }
                spectrum
            })
            .collect();
        Ok(self.stft.inverse_centered(&frames, CHUNK))
    }
}

fn slice(signal: &[f32], start: isize) -> Vec<f32> {
    (0..CHUNK as isize)
        .map(|i| {
            usize::try_from(start + i)
                .ok()
                .and_then(|p| signal.get(p).copied())
                .unwrap_or(0.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoupe_avec_silence_aux_bords() {
        let signal = vec![1.0; 100];
        let block = slice(&signal, -10);
        assert_eq!(block.len(), CHUNK);
        assert_eq!(
            (block[9], block[10], block[109], block[110]),
            (0.0, 1.0, 1.0, 0.0)
        );
    }

    #[test]
    fn dimensions_coherentes() {
        // Un bloc doit donner exactement le nombre de trames attendu par le réseau.
        assert_eq!(CHUNK / HOP + 1, FRAMES);
        const { assert!(BANDS <= FFT / 2 + 1) };
    }
}
