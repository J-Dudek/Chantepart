//! Fichiers projet `.chantepart` : une archive ZIP avec l'analyse, les corrections et le
//! son. Les projets de la première version (JSON seul) restent lisibles.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::adpcm;
use crate::analysis::Analysis;
use crate::arrange::{Arrangement, Options, arrange};
use crate::patch::{self, Patch};
use crate::{Error, Result, Text, text};

const VERSION: u32 = 2;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const DATA: &str = "projet.json";
const MIX: &str = "morceau.adpcm";
const VOICE: &str = "voix.adpcm";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub analysis: Analysis,
    /// Corrections de l'utilisateur.
    #[serde(default)]
    pub patches: Vec<Patch>,
    /// Partitions corrigées, telles que la première version les enregistrait.
    #[serde(default, skip_serializing)]
    scores: BTreeMap<String, Arrangement>,
    /// Réglages de l'écran.
    #[serde(default)]
    pub settings: serde_json::Value,
}

/// Sons à écouter, en PCM 16 bits mono.
#[derive(Debug, Clone, PartialEq)]
pub struct Sounds {
    pub mix: Vec<i16>,
    pub voice: Vec<i16>,
}

impl Project {
    pub fn new(analysis: Analysis) -> Self {
        Self {
            version: VERSION,
            analysis,
            patches: Vec::new(),
            scores: BTreeMap::new(),
            settings: serde_json::Value::Null,
        }
    }

    pub fn load(path: &Path) -> Result<(Self, Option<Sounds>)> {
        let mut file = std::fs::File::open(path).map_err(|e| Error::file(path, e))?;
        let mut magic = [0; 2];
        let zipped = file.read_exact(&mut magic).is_ok() && magic == *b"PK";
        file.seek(SeekFrom::Start(0))
            .map_err(|e| Error::file(path, e))?;
        let (text, sounds) = if zipped {
            let mut archive = ZipArchive::new(file).map_err(unreadable)?;
            let text = entry(&mut archive, DATA)?;
            let sounds = match (entry(&mut archive, MIX), entry(&mut archive, VOICE)) {
                (Ok(mix), Ok(voice)) => adpcm::decode(&mix)
                    .zip(adpcm::decode(&voice))
                    .map(|(mix, voice)| Sounds { mix, voice }),
                _ => None,
            };
            (text, sounds)
        } else {
            (read(file)?, None)
        };
        let mut project: Self = serde_json::from_slice(&text).map_err(unreadable)?;
        if project.version > VERSION {
            return Err(Error::Project(text!(
                "il a été créé avec une version plus récente de Chantepart",
                "it was created with a newer version of Chantepart"
            )));
        }
        project.analysis.check()?;
        if project.patches.len() > 100_000 || !project.patches.iter().all(Patch::sane) {
            return Err(Error::Project(text!(
                "les corrections sont incohérentes",
                "its corrections do not make sense"
            )));
        }
        project.migrate();
        Ok((project, sounds))
    }

    /// Transforme les partitions corrigées de la première version en corrections.
    fn migrate(&mut self) {
        self.version = VERSION;
        let scores = std::mem::take(&mut self.scores);
        let Ok(settings) = serde_json::from_value::<Options>(self.settings.clone()) else {
            return;
        };
        for score in scores.into_values() {
            let options = Options {
                instrument: score.instrument,
                level: score.level,
                ..settings.clone()
            };
            if let Ok(before) = arrange(&self.analysis, &options, &[]) {
                let new = patch::diff(&before, &score.notes, options.follow);
                self.patches.extend(new);
            }
        }
    }

    pub fn save(&self, path: &Path, sounds: Option<&Sounds>) -> Result<()> {
        let data = serde_json::to_vec(self).map_err(unreadable)?;
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, data: &[u8], method| -> Result<()> {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )
            .map_err(unreadable)?;
            zip.write_all(data).map_err(unreadable)
        };
        add(DATA, &data, CompressionMethod::Deflated)?;
        if let Some(sounds) = sounds {
            add(MIX, &adpcm::encode(&sounds.mix), CompressionMethod::Stored)?;
            add(
                VOICE,
                &adpcm::encode(&sounds.voice),
                CompressionMethod::Stored,
            )?;
        }
        let bytes = zip.finish().map_err(unreadable)?.into_inner();
        write_atomic(path, &bytes)
    }
}

fn unreadable(e: impl std::fmt::Display) -> Error {
    Error::Project(Text::raw(e))
}

fn entry<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str) -> Result<Vec<u8>> {
    read(archive.by_name(name).map_err(unreadable)?)
}

fn read(source: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    source
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(unreadable)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(Error::Project(text!(
            "fichier trop volumineux",
            "file too large"
        )));
    }
    Ok(data)
}

/// Écrit à côté puis renomme : un fichier existant n'est jamais laissé à moitié écrit.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let result = std::fs::File::create(&temporary)
        .and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|e| Error::file(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::tests::{analysis, clair, options};
    use crate::instrument::Level;

    #[test]
    fn aller_retour() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chanson.chantepart");
        let project = Project::new(analysis(&clair()));
        project.save(&path, None).unwrap();
        assert_eq!(Project::load(&path).unwrap().1, None);
        let sounds = Sounds {
            mix: vec![100; 500],
            voice: vec![-100; 500],
        };
        project.save(&path, Some(&sounds)).unwrap();
        let (back, heard) = Project::load(&path).unwrap();
        assert_eq!(back.analysis.notes, project.analysis.notes);
        let heard = heard.unwrap();
        assert_eq!(heard.mix.len(), 500);
        assert!((heard.voice[499] + 100).abs() < 20);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn refuse_les_projets_corrompus() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.chantepart");
        std::fs::write(&path, "{\"version\":1").unwrap();
        assert!(matches!(Project::load(&path), Err(Error::Project(_))));

        let mut future = Project::new(analysis(&clair()));
        future.version = 99;
        future.save(&path, None).unwrap();
        assert!(Project::load(&path).is_err());

        let mut broken = Project::new(analysis(&clair()));
        broken.analysis.notes[0].onset = 1e300;
        broken.save(&path, None).unwrap();
        assert!(Project::load(&path).is_err());
    }

    #[test]
    fn reprend_les_corrections_de_la_premiere_version() {
        let song = analysis(&clair());
        let opts = options("clarinette-sib", Level::Beginner);
        let mut score = arrange(&song, &opts, &[]).unwrap();
        score.notes.remove(2);
        score.notes[0].pitch += 2;
        let notes = score.notes.clone();
        let old = serde_json::json!({
            "version": 1,
            "analysis": song,
            "scores": { "clarinette-sib/beginner": score },
            "settings": opts,
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ancien.chantepart");
        std::fs::write(&path, old.to_string()).unwrap();
        let (project, _) = Project::load(&path).unwrap();
        let again = arrange(&project.analysis, &opts, &project.patches).unwrap();
        assert_eq!(again.notes.len(), notes.len());
        assert_eq!(again.notes[0].pitch, notes[0].pitch);
        // Et la correction vaut désormais pour les autres instruments.
        let flute = arrange(
            &project.analysis,
            &options("flute", Level::Expert),
            &project.patches,
        );
        assert_eq!(flute.unwrap().notes.len(), notes.len());
    }
}
