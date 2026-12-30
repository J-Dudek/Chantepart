//! Analyse complète d'un fichier audio.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audio::{self, MAX_MINUTES};
use crate::models::Models;
use crate::progress::{Job, Stage};
use crate::rhythm::{self, Envelopes};
use crate::separation::Separator;
use crate::transcription::{RawNote, Transcriber};
use crate::{Error, Result};

/// Tout ce que l'on retient d'un morceau pour écrire ses partitions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub title: String,
    pub artist: String,
    pub duration: f32,
    pub notes: Vec<RawNote>,
    pub envelopes: Envelopes,
    pub chroma: [f32; 12],
}

impl Analysis {
    /// Vérifie une analyse venue d'un fichier.
    pub fn check(&self) -> Result<()> {
        let max = f64::from(MAX_MINUTES) * 60.0 + 60.0;
        let frames = (max * 100.0) as usize;
        let env = &self.envelopes;
        let sane = self.notes.len() < 100_000
            && self.notes.iter().all(|n| {
                (0.0..=max).contains(&n.onset)
                    && (n.onset..=max).contains(&n.offset)
                    && (0.0..=127.0).contains(&n.pitch)
            })
            && env.onset.len() <= frames
            && env.bass.len() == env.onset.len()
            && env.harmony.len() == env.onset.len()
            && self.chroma.iter().all(|c| c.is_finite());
        if sane {
            Ok(())
        } else {
            Err(Error::Project(
                "les données d'analyse sont incohérentes".into(),
            ))
        }
    }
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
    let artist = audio.artist.take().unwrap_or_default();
    let mix = audio.mono();
    let voice = if solo {
        mix.clone()
    } else {
        Separator::load(&models.separator())?.vocals(&audio, job)?
    };
    let duration = audio.seconds() as f32;
    drop(audio);

    let notes = Transcriber::load(&models.transcriber())?.transcribe(&voice, job)?;
    if notes.is_empty() {
        return Err(Error::NoVoice);
    }
    job.step(Stage::Rhythm, 0.0)?;
    let (envelopes, chroma) = rhythm::envelopes(&mix);
    job.step(Stage::Rhythm, 1.0)?;
    Ok(Outcome {
        analysis: Analysis {
            title,
            artist,
            duration,
            notes,
            envelopes,
            chroma,
        },
        mix,
        voice,
    })
}
