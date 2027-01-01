//! Analyse complète d'un fichier audio.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audio::{self, MAX_MINUTES};
use crate::chords;
use crate::lead;
use crate::lyrics::Word;
use crate::models::Models;
use crate::progress::{Job, Stage};
use crate::rhythm::{self, Envelopes};
use crate::separation::Separator;
use crate::spoken;
use crate::transcription::{RawNote, Transcriber};
use crate::{Error, Result, text};

/// Tout ce que l'on retient d'un morceau pour écrire ses partitions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub title: String,
    pub artist: String,
    pub duration: f32,
    /// Notes de la voix.
    pub notes: Vec<RawNote>,
    /// Mélodie des instruments.
    #[serde(default)]
    pub lead: Vec<RawNote>,
    pub envelopes: Envelopes,
    pub chroma: [f32; 12],
    /// Notes entendues au fil du morceau, pour les accords (voir `chords::listen`).
    #[serde(default)]
    pub chromas: Vec<chords::Frame>,
    /// Durée de la boucle instrumentale, en secondes.
    #[serde(default)]
    pub loop_period: Option<f32>,
    /// Paroles reconnues.
    #[serde(default)]
    pub words: Vec<Word>,
    /// Temps et mesures déjà connus : la mélodie vient d'une partition, pas d'un enregistrement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<Written>,
}

/// Rythme lu sur une partition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    /// Instant de chaque temps, en secondes ; le premier ouvre une mesure.
    pub beats: Vec<f32>,
    pub meter: u8,
    pub compound: bool,
}

impl Analysis {
    /// Part du chant (de 0 à 1, en durée) parlée ou rappée.
    pub fn spoken_share(&self) -> f32 {
        let time = |spoken: bool| -> f64 {
            self.notes
                .iter()
                .filter(|n| n.spoken || !spoken)
                .map(RawNote::duration)
                .sum()
        };
        (time(true) / time(false).max(1e-6)) as f32
    }

    /// Vérifie une analyse venue d'un fichier.
    pub fn check(&self) -> Result<()> {
        let max = f64::from(MAX_MINUTES) * 60.0 + 60.0;
        let frames = (max * 100.0) as usize;
        let env = &self.envelopes;
        let sane = self.notes.len().max(self.lead.len()) < 100_000
            && self.notes.iter().chain(&self.lead).all(|n| {
                (0.0..=max).contains(&n.onset)
                    && (n.onset..=max).contains(&n.offset)
                    && (0.0..=127.0).contains(&n.pitch)
            })
            && env.onset.len() <= frames
            && env.bass.len() == env.onset.len()
            && env.harmony.len() == env.onset.len()
            && self.chroma.iter().all(|c| c.is_finite())
            && self.chromas.len() <= frames
            && self.words.len() < 50_000
            && self
                .words
                .iter()
                .all(|w| (0.0..=max as f32).contains(&w.start) && w.text.len() < 200)
            && self.loop_period.is_none_or(|p| (1.0..=60.0).contains(&p))
            && self.written.as_ref().is_none_or(|w| {
                (1..=12).contains(&w.meter)
                    && (2..100_000).contains(&w.beats.len())
                    && w.beats.iter().all(|b| b.is_finite())
                    && w.beats.is_sorted_by(|a, b| a < b)
            });
        if sane {
            Ok(())
        } else {
            Err(Error::Project(text!(
                "les données d'analyse sont incohérentes",
                "its analysis data does not make sense"
            )))
        }
    }
}

/// Débarrasse un titre des mentions de vidéo : « Artiste - Titre (Clip officiel) [HD] » → « Titre ».
fn clean_title(title: &str, artist: &str) -> (String, String) {
    const NOISE: [&str; 10] = [
        "clip", "officiel", "official", "video", "vidéo", "audio", "lyric", "paroles", "hd", "4k",
    ];
    let mut text = title.replace(['[', ']'], "|").replace(['(', ')'], "|");
    // Les parties entre parenthèses alternent avec le reste.
    let parts: Vec<&str> = text.split('|').collect();
    if parts.len() > 1 {
        let kept: Vec<String> = parts
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                let lower = p.to_lowercase();
                i % 2 == 0
                    || !lower
                        .split_whitespace()
                        .any(|w| NOISE.iter().any(|n| w.starts_with(n)))
            })
            .map(|(i, p)| {
                if i % 2 == 0 {
                    p.trim().to_owned()
                } else {
                    format!("({})", p.trim())
                }
            })
            .filter(|p| !p.is_empty())
            .collect();
        text = kept.join(" ");
    }
    let mut name = text.trim().trim_end_matches(['-', ' ']).to_owned();
    let mut artist = artist.trim().to_owned();
    if let Some((before, after)) = name.split_once(" - ") {
        let known = before.trim().to_lowercase() == artist.to_lowercase();
        if (known || artist.is_empty()) && !after.trim().is_empty() {
            artist = before.trim().to_owned();
            name = after.trim().to_owned();
        }
    }
    if name.is_empty() {
        name = title.trim().to_owned();
    }
    (name, artist)
}

pub struct Outcome {
    pub analysis: Analysis,
    /// Morceau d'origine, mono à 44,1 kHz.
    pub mix: Vec<f32>,
    /// Voix isolée, mono à 44,1 kHz.
    pub voice: Vec<f32>,
}

/// Analyse `path`. Avec `solo`, le fichier ne contient qu'une voix et la
/// séparation est inutile.
pub fn analyse(path: &Path, models: &Models, solo: bool, job: &Job) -> Result<Outcome> {
    job.step(Stage::Decode, 0.0)?;
    let mut audio = audio::decode(path)?;
    job.step(Stage::Decode, 1.0)?;
    let title = audio.title.take().unwrap_or_else(|| {
        path.file_stem()
            .map(|s| s.to_string_lossy().replace('_', " "))
            .unwrap_or_default()
    });
    let (title, artist) = clean_title(&title, &audio.artist.take().unwrap_or_default());
    let mix = audio.mono();
    let voice = if solo {
        mix.clone()
    } else {
        Separator::load(&models.separator())?.vocals(&audio, job)?
    };
    let duration = audio.seconds() as f32;
    drop(audio);

    let mut notes = Transcriber::load(&models.transcriber())?.transcribe(&voice, job)?;
    let (lead, loop_period, chromas) = if solo {
        (Vec::new(), None, Vec::new())
    } else {
        let accompaniment: Vec<f32> = mix.iter().zip(&voice).map(|(m, v)| m - v).collect();
        let (lead, period) = lead::melody(&accompaniment, job)?;
        (lead, period, chords::listen(&accompaniment))
    };
    if notes.is_empty() && lead.is_empty() {
        return Err(Error::NoVoice);
    }
    job.step(Stage::Rhythm, 0.0)?;
    spoken::mark(&voice, &mut notes)?;
    let (envelopes, chroma) = rhythm::envelopes(&mix);
    job.step(Stage::Rhythm, 1.0)?;
    Ok(Outcome {
        analysis: Analysis {
            title,
            artist,
            duration,
            notes,
            lead,
            envelopes,
            chroma,
            chromas,
            loop_period,
            words: Vec::new(),
            written: None,
        },
        mix,
        voice,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nettoie_les_titres_de_clips() {
        let clean = |t: &str, a: &str| {
            let (t, a) = clean_title(t, a);
            format!("{t}/{a}")
        };
        assert_eq!(
            clean("Zoé - L'air (Clip officiel) [HD]", "Zoé"),
            "L'air/Zoé"
        );
        assert_eq!(clean("Zoé - Été", ""), "Été/Zoé");
        assert_eq!(clean("Été (live à Lyon)", "Zoé"), "Été (live à Lyon)/Zoé");
        assert_eq!(clean("Aller - retour", "Zoé"), "Aller - retour/Zoé");
        assert_eq!(clean("(Official Video)", ""), "(Official Video)/");
    }

    #[test]
    fn part_de_voix_parlee() {
        let note = |onset: f64, spoken| RawNote {
            onset,
            offset: onset + 1.0,
            pitch: 60.0,
            spoken,
        };
        let mut a = Analysis::default();
        assert_eq!(a.spoken_share(), 0.0);
        a.notes = vec![
            note(0.0, true),
            note(1.0, false),
            note(2.0, false),
            note(3.0, false),
        ];
        assert_eq!(a.spoken_share(), 0.25);
    }
}
