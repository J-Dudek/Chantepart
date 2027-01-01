//! Décodage des fichiers audio vers du 44,1 kHz stéréo.

use std::fs::File;
use std::path::Path;

use audioadapter_buffers::direct::SequentialSliceOfVecs;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataOptions, StandardTag};

use crate::{Error, Result, Text, text};

/// Fréquence de travail de tous les modèles.
pub const SAMPLE_RATE: u32 = 44_100;
/// Durée maximale acceptée, pour borner la mémoire utilisée.
pub const MAX_MINUTES: u32 = 15;
/// Fréquences admises. Convertir un fichier annoncé à 1 Hz épuiserait la mémoire.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

#[derive(Debug, Clone, Default)]
pub struct Audio {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

impl Audio {
    pub fn len(&self) -> usize {
        self.left.len()
    }

    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    pub fn seconds(&self) -> f64 {
        self.len() as f64 / f64::from(SAMPLE_RATE)
    }

    pub fn mono(&self) -> Vec<f32> {
        self.left
            .iter()
            .zip(&self.right)
            .map(|(l, r)| (l + r) * 0.5)
            .collect()
    }
}

/// Décode `path`, quel que soit son format, en stéréo 44,1 kHz.
pub fn decode(path: &Path) -> Result<Audio> {
    let file = File::open(path).map_err(|e| Error::file(path, e))?;
    decode_from(Box::new(file), path.extension().and_then(|e| e.to_str()))
}

pub(crate) fn decode_from(source: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Audio> {
    let bad = |e: &dyn std::fmt::Display| Error::Audio(Text::raw(e));
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| bad(&e))?;

    let (mut title, mut artist) = (None, None);
    if let Some(revision) = format.metadata().skip_to_latest() {
        for tag in &revision.media.tags {
            match &tag.std {
                Some(StandardTag::TrackTitle(t)) => title = clean_tag(t),
                Some(StandardTag::Artist(a)) => artist = clean_tag(a),
                _ => {}
            }
        }
    }

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Error::Audio(text!("aucune piste audio", "no audio track")))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| Error::Audio(text!("codec inconnu", "unknown codec")))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| bad(&e))?;

    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut rate = 0u32;
    let mut planes: Vec<Vec<f32>> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // Fichier tronqué : on garde ce qui a pu être lu.
            Err(SymphoniaError::IoError(_)) if !left.is_empty() => break,
            Err(e) => return Err(bad(&e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(bad(&e)),
        };
        if rate == 0 {
            rate = buffer.spec().rate();
            if !RATES.contains(&rate) {
                return Err(Error::Audio(text!(
                    "fréquence de {rate} Hz",
                    "sample rate of {rate} Hz"
                )));
            }
        } else if rate != buffer.spec().rate() {
            return Err(Error::Audio(text!(
                "fréquence d'échantillonnage variable",
                "changing sample rate"
            )));
        }
        buffer.copy_to_vecs_planar(&mut planes);
        let Some(first) = planes.first() else {
            continue;
        };
        left.extend_from_slice(first);
        right.extend_from_slice(planes.get(1).unwrap_or(first));
        if left.len() as u64 > u64::from(rate) * 60 * u64::from(MAX_MINUTES) {
            return Err(Error::TooLong(MAX_MINUTES));
        }
    }
    if rate == 0 || left.is_empty() {
        return Err(Error::Silent);
    }
    for s in left.iter_mut().chain(right.iter_mut()) {
        *s = if s.is_finite() {
            s.clamp(-4.0, 4.0)
        } else {
            0.0
        };
    }
    let mut planes = resample(vec![left, right], rate, SAMPLE_RATE)?;
    let right = planes.pop().unwrap_or_default();
    let left = planes.pop().unwrap_or_default();
    if left.iter().chain(&right).all(|s| s.abs() < 1e-4) {
        return Err(Error::Silent);
    }
    Ok(Audio {
        left,
        right,
        title,
        artist,
    })
}

fn clean_tag(raw: &str) -> Option<String> {
    let text: String = raw.chars().filter(|c| !c.is_control()).take(200).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Convertit des canaux de `from` Hz vers `to` Hz.
pub fn resample(planes: Vec<Vec<f32>>, from: u32, to: u32) -> Result<Vec<Vec<f32>>> {
    if from == to {
        return Ok(planes);
    }
    let bad = |e: &dyn std::fmt::Display| Error::Audio(Text::raw(e));
    let (channels, frames) = (planes.len(), planes.first().map_or(0, Vec::len));
    let mut resampler =
        Fft::<f32>::new(from as usize, to as usize, 4096, channels, FixedSync::Both)
            .map_err(|e| bad(&e))?;
    let input = SequentialSliceOfVecs::new(&planes, channels, frames).map_err(|e| bad(&e))?;
    let capacity = resampler.process_all_needed_output_len(frames);
    let mut out = vec![vec![0.0; capacity]; channels];
    let written = {
        let mut adapter =
            SequentialSliceOfVecs::new_mut(&mut out, channels, capacity).map_err(|e| bad(&e))?;
        resampler
            .process_all_into_buffer(&input, &mut adapter, frames, None)
            .map_err(|e| bad(&e))?
            .1
    };
    for plane in &mut out {
        plane.truncate(written);
    }
    Ok(out)
}

/// PCM 16 bits mono, prêt à être lu par l'interface.
pub fn to_pcm16(samples: &[f32], rate: u32) -> Result<Vec<i16>> {
    let mono = resample(vec![samples.to_vec()], SAMPLE_RATE, rate)?
        .pop()
        .unwrap_or_default();
    Ok(mono
        .into_iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16)
        .collect())
}

/// WAV PCM 16 bits. `samples` contient les canaux entrelacés.
pub fn wav(rate: u32, channels: u16, samples: &[f32]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(channels) * 2).to_le_bytes());
    out.extend((channels * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 0.5)
            .collect()
    }

    #[test]
    fn mono_48k_devient_stereo_44k() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, wav(48_000, 1, &sine(48_000, 440.0, 2.0))).unwrap();
        let audio = decode(&path).unwrap();
        assert!((audio.seconds() - 2.0).abs() < 0.01, "{}", audio.seconds());
        assert_eq!(audio.left, audio.right);
        // La hauteur est conservée : 440 Hz = 880 passages par zéro par seconde.
        let crossings = audio.left[4_410..48_510]
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        assert!((crossings as i32 - 880).abs() <= 2, "{crossings}");
    }

    #[test]
    fn refuse_un_fichier_qui_n_est_pas_du_son() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faux.mp3");
        std::fs::write(&path, b"<html>pas du son</html>".repeat(200)).unwrap();
        assert!(decode(&path).is_err());
    }

    #[test]
    fn refuse_une_frequence_absurde() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        for rate in [1, 1_000_000] {
            std::fs::write(&path, wav(rate, 1, &sine(8_000, 440.0, 1.0))).unwrap();
            assert!(matches!(decode(&path), Err(Error::Audio(_))), "{rate}");
        }
    }

    #[test]
    fn refuse_le_silence_et_l_absence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vide.wav");
        std::fs::write(&path, wav(44_100, 2, &vec![0.0; 88_200])).unwrap();
        assert!(matches!(decode(&path), Err(Error::Silent)));
        assert!(matches!(
            decode(&dir.path().join("absent.wav")),
            Err(Error::File { .. })
        ));
    }

    #[test]
    fn lit_le_titre_et_l_artiste() {
        for file in ["etiquettes.mp3", "etiquettes.m4a"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/sons")
                .join(file);
            let audio = decode(&path).unwrap();
            assert_eq!(audio.title.as_deref(), Some("Chanson d'été"), "{file}");
            assert_eq!(audio.artist.as_deref(), Some("Zoé & Co"), "{file}");
        }
    }

    #[test]
    fn nettoie_les_etiquettes() {
        assert_eq!(clean_tag("  Ma\u{0} chanson\n "), Some("Ma chanson".into()));
        assert_eq!(clean_tag(" \u{7} "), None);
    }
}
