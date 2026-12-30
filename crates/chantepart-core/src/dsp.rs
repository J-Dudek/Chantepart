use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

pub(crate) type C32 = Complex<f32>;

/// Transformée de Fourier à court terme (fenêtre de Hann périodique).
pub(crate) struct Stft {
    pub size: usize,
    pub hop: usize,
    window: Vec<f32>,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
}

impl Stft {
    pub fn new(size: usize, hop: usize) -> Self {
        let mut planner = RealFftPlanner::new();
        Self {
            size,
            hop,
            window: hann(size),
            forward: planner.plan_fft_forward(size),
            inverse: planner.plan_fft_inverse(size),
        }
    }

    /// Remplace la fenêtre d'analyse.
    pub fn set_window(&mut self, window: Vec<f32>) {
        assert_eq!(window.len(), self.size);
        self.window = window;
    }

    pub fn bins(&self) -> usize {
        self.size / 2 + 1
    }

    /// Spectre de la trame qui commence à `start` ; hors limites, le signal vaut 0.
    pub fn frame(&self, signal: &[f32], start: isize) -> Vec<C32> {
        let mut buffer: Vec<f32> = (0..self.size)
            .map(|i| {
                usize::try_from(start + i as isize)
                    .ok()
                    .and_then(|p| signal.get(p))
                    .map_or(0.0, |s| s * self.window[i])
            })
            .collect();
        self.transform(&mut buffer)
    }

    fn transform(&self, buffer: &mut [f32]) -> Vec<C32> {
        let mut spectrum = self.forward.make_output_vec();
        self.forward
            .process(buffer, &mut spectrum)
            .expect("tailles fixées à la construction");
        spectrum
    }

    /// STFT centrée avec bords en miroir, comme `torch.stft(center=True)`.
    pub fn forward_centered(&self, signal: &[f32]) -> Vec<Vec<C32>> {
        let half = (self.size / 2) as isize;
        let last = signal.len() as isize - 1;
        (0..=signal.len() / self.hop)
            .map(|t| {
                let start = (t * self.hop) as isize - half;
                let mut buffer: Vec<f32> = (0..self.size as isize)
                    .map(|i| {
                        let mut p = start + i;
                        if p < 0 {
                            p = -p;
                        }
                        if p > last {
                            p = 2 * last - p;
                        }
                        signal[p.clamp(0, last) as usize] * self.window[i as usize]
                    })
                    .collect();
                self.transform(&mut buffer)
            })
            .collect()
    }

    /// Inverse de [`Self::forward_centered`] ; rend `len` échantillons.
    pub fn inverse_centered(&self, frames: &[Vec<C32>], len: usize) -> Vec<f32> {
        let half = self.size / 2;
        let mut out = vec![0.0f32; len + self.size];
        let mut norm = vec![0.0f32; len + self.size];
        let mut buffer = self.inverse.make_output_vec();
        for (t, frame) in frames.iter().enumerate() {
            let mut spectrum = frame.clone();
            // Un signal réel impose une partie imaginaire nulle aux extrêmes.
            spectrum[0].im = 0.0;
            spectrum[half].im = 0.0;
            self.inverse
                .process(&mut spectrum, &mut buffer)
                .expect("tailles fixées à la construction");
            let start = t * self.hop;
            for i in 0..self.size {
                if let Some(o) = out.get_mut(start + i) {
                    *o += buffer[i] * self.window[i] / self.size as f32;
                    norm[start + i] += self.window[i] * self.window[i];
                }
            }
        }
        out[half..half + len]
            .iter()
            .zip(&norm[half..half + len])
            .map(|(o, n)| if *n > 1e-8 { o / n } else { 0.0 })
            .collect()
    }
}

pub(crate) fn hann(size: usize) -> Vec<f32> {
    (0..size)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos())
        .collect()
}

pub(crate) fn rms(signal: &[f32]) -> f32 {
    if signal.is_empty() {
        return 0.0;
    }
    (signal.iter().map(|s| s * s).sum::<f32>() / signal.len() as f32).sqrt()
}

/// Valeur au rang `q` (0 à 1).
pub(crate) fn quantile(values: &[f32], q: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[((sorted.len() - 1) as f32 * q).round() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stft_aller_retour() {
        let signal: Vec<f32> = (0..20_000)
            .map(|i| (i as f32 * 0.05).sin() * 0.4 + (i as f32 * 0.31).cos() * 0.2)
            .collect();
        let stft = Stft::new(2048, 512);
        let back = stft.inverse_centered(&stft.forward_centered(&signal), signal.len());
        let worst = signal
            .iter()
            .zip(&back)
            .take(19_400)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-4, "{worst}");
    }

    #[test]
    fn quantiles() {
        assert_eq!(quantile(&[3.0, 1.0, 2.0], 0.5), 2.0);
        assert_eq!(quantile(&[], 0.5), 0.0);
    }
}
