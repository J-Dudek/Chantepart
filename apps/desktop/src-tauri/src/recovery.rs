//! Copie de secours du travail en cours, pour le retrouver si l'application s'arrête.
//!
//! Le morceau analysé, ou les pages d'une partition, sont écrits une fois ; les corrections et
//! les réglages, bien plus légers, le sont à chaque changement.

use std::path::PathBuf;

use chantepart_core::patch::Patch;
use chantepart_core::project::{Project, write_atomic};
use chantepart_core::{Error, Result, Text, text};
use chantepart_sheets::sheet::{Part, Sheet};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::state::{ScoreSession, Session};

const SONG: &str = "morceau.chantepart";
const DRAFT: &str = "reglages.json";
const PAGES: &str = "partition.chantepart";
const PARTS: &str = "parties.json";

/// Ce que l'utilisateur a changé depuis l'ouverture ou l'enregistrement.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    pub title: String,
    pub artist: String,
    pub patches: Vec<Patch>,
    pub settings: serde_json::Value,
    /// Projet déjà enregistré ; ce travail en part s'il n'existe pas de copie du morceau.
    pub project: Option<PathBuf>,
}

/// Parties d'une partition, telles que l'utilisateur les a corrigées.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Parts {
    pub parts: Vec<Part>,
    pub settings: serde_json::Value,
    pub project: Option<PathBuf>,
}

/// Travail en cours.
pub enum Work {
    Song(Box<Session>),
    Score(ScoreSession),
}

pub struct Recovery {
    folder: PathBuf,
}

impl Recovery {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Copie le morceau qui vient d'être analysé.
    pub fn keep(&self, session: &Session) -> Result<()> {
        self.forget();
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::file(&self.folder, e))?;
        session
            .project
            .save(&self.folder.join(SONG), session.audio.as_ref())?;
        self.note(&Draft::of(session))
    }

    pub fn note(&self, draft: &Draft) -> Result<()> {
        self.write(DRAFT, draft)
    }

    /// Copie la partition qui vient d'être lue.
    pub fn keep_score(&self, score: &ScoreSession) -> Result<()> {
        self.forget();
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::file(&self.folder, e))?;
        score.sheet.save(&self.folder.join(PAGES))?;
        self.note_parts(&Parts::of(score))
    }

    pub fn note_parts(&self, parts: &Parts) -> Result<()> {
        self.write(PARTS, parts)
    }

    fn write(&self, name: &str, value: &impl Serialize) -> Result<()> {
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::file(&self.folder, e))?;
        let data = serde_json::to_vec(value).map_err(|e| Error::Project(Text::raw(e)))?;
        write_atomic(&self.folder.join(name), &data)
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.folder.join(name)).ok()?).ok()
    }

    /// Corrections d'un morceau à reprendre, s'il y en a un.
    fn draft(&self) -> Option<Draft> {
        let draft: Draft = self.read(DRAFT)?;
        self.source(SONG, &draft.project).is_file().then_some(draft)
    }

    fn parts(&self) -> Option<Parts> {
        let parts: Parts = self.read(PARTS)?;
        let known = self.source(PAGES, &parts.project).is_file();
        (known && !parts.parts.is_empty()).then_some(parts)
    }

    /// Titre du travail à reprendre, s'il y en a un.
    pub fn title(&self) -> Option<String> {
        let song = self.draft().map(|d| d.title);
        song.or_else(|| Some(self.parts()?.parts.swap_remove(0).title))
    }

    pub fn load(&self) -> Result<Work> {
        if let Some(parts) = self.parts() {
            let sheet = Sheet::load(&self.source(PAGES, &parts.project))?.ok_or_else(|| {
                Error::Project(text!("ce n'est pas une partition", "it is not a score"))
            })?;
            let mut score = ScoreSession {
                sheet,
                path: None,
                dirty: true,
            };
            parts.apply(&mut score);
            return Ok(Work::Score(score));
        }
        let draft = self.draft().ok_or_else(|| {
            Error::Invalid(text!("il n'y a rien à reprendre", "nothing to resume"))
        })?;
        let (project, audio) = Project::load(&self.source(SONG, &draft.project))?;
        let mut session = Session {
            project,
            path: None,
            audio,
            dirty: true,
        };
        draft.apply(&mut session);
        Ok(Work::Song(Box::new(session)))
    }

    pub fn forget(&self) {
        for name in [DRAFT, SONG, PARTS, PAGES] {
            let _ = std::fs::remove_file(self.folder.join(name));
        }
    }

    /// Copie de secours, ou projet déjà enregistré.
    fn source(&self, copy: &str, project: &Option<PathBuf>) -> PathBuf {
        let copy = self.folder.join(copy);
        match project {
            Some(project) if !copy.is_file() => project.clone(),
            _ => copy,
        }
    }
}

impl Parts {
    pub fn of(score: &ScoreSession) -> Self {
        Self {
            parts: score.sheet.parts.clone(),
            settings: score.sheet.settings.clone(),
            project: score.path.clone(),
        }
    }

    pub fn apply(self, score: &mut ScoreSession) {
        score.sheet.parts = self.parts;
        score.sheet.settings = self.settings;
        score.path = self.project;
        score.dirty = true;
    }
}

impl Draft {
    pub fn of(session: &Session) -> Self {
        let project = &session.project;
        Self {
            title: project.analysis.title.clone(),
            artist: project.analysis.artist.clone(),
            patches: project.patches.clone(),
            settings: project.settings.clone(),
            project: session.path.clone(),
        }
    }

    pub fn apply(self, session: &mut Session) {
        let project = &mut session.project;
        project.analysis.title = self.title;
        project.analysis.artist = self.artist;
        project.patches = self.patches;
        project.settings = self.settings;
        session.path = self.project;
        session.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chantepart_core::analysis::Analysis;
    use chantepart_core::project::Sounds;

    fn session(title: &str) -> Session {
        let analysis = Analysis {
            title: title.into(),
            ..Analysis::default()
        };
        Session {
            project: Project::new(analysis),
            path: None,
            audio: Some(Sounds {
                mix: vec![1000; 400],
                voice: vec![0; 400],
            }),
            dirty: true,
        }
    }

    #[test]
    fn retrouve_le_morceau_et_les_changements() {
        let dir = tempfile::tempdir().unwrap();
        let recovery = Recovery::new(dir.path().join("reprise"));
        assert!(recovery.title().is_none() && recovery.load().is_err());

        let mut song = session("Hier encore");
        recovery.keep(&song).unwrap();
        let draft = Draft {
            title: "Hier encore (live)".into(),
            settings: serde_json::json!({ "instrument": "flute" }),
            ..Draft::default()
        };
        draft.apply(&mut song);
        recovery.note(&Draft::of(&song)).unwrap();

        // Une autre exécution de l'application.
        let recovery = Recovery::new(dir.path().join("reprise"));
        assert_eq!(recovery.title().unwrap(), "Hier encore (live)");
        let Work::Song(back) = recovery.load().unwrap() else {
            panic!("un morceau était attendu");
        };
        assert_eq!(back.project.analysis.title, "Hier encore (live)");
        assert_eq!(back.project.settings["instrument"], "flute");
        assert!(back.dirty && back.audio.is_some());

        recovery.forget();
        assert!(recovery.title().is_none());
    }

    #[test]
    fn repart_du_projet_enregistre() {
        let dir = tempfile::tempdir().unwrap();
        let recovery = Recovery::new(dir.path().join("reprise"));
        let path = dir.path().join("a.chantepart");
        let mut song = session("A");
        song.project.save(&path, None).unwrap();
        song.path = Some(path.clone());
        recovery.note(&Draft::of(&song)).unwrap();
        assert!(matches!(recovery.load(), Ok(Work::Song(s)) if s.path == Some(path.clone())));
        // Un projet déplacé entre-temps ne peut plus être repris.
        std::fs::remove_file(path).unwrap();
        assert!(recovery.title().is_none());
    }

    #[test]
    fn retrouve_une_partition() {
        const NOTE: &str = "<score-partwise version=\"4.0\"><part-list><score-part id=\"P1\">\
            <part-name>Flûte</part-name></score-part></part-list><part id=\"P1\">\
            <measure number=\"1\"><note><pitch><step>C</step><octave>5</octave></pitch>\
            <duration>4</duration></note></measure></part></score-partwise>";
        let dir = tempfile::tempdir().unwrap();
        let recovery = Recovery::new(dir.path().join("reprise"));
        recovery.keep(&session("Morceau")).unwrap();
        let mut sheet = chantepart_sheets::sheet::import(NOTE.as_bytes(), "marche.xml").unwrap();
        sheet.pages = vec![vec![1, 2, 3]];
        let mut score = ScoreSession {
            sheet,
            path: None,
            dirty: true,
        };
        recovery.keep_score(&score).unwrap();
        score.sheet.parts[0].title = "Marche des étoiles".into();
        recovery.note_parts(&Parts::of(&score)).unwrap();

        // La partition a pris la place du morceau.
        assert_eq!(recovery.title().unwrap(), "Marche des étoiles");
        let Work::Score(back) = recovery.load().unwrap() else {
            panic!("une partition était attendue");
        };
        assert_eq!(back.sheet.pages, [[1, 2, 3]]);
        assert_eq!(back.sheet.parts[0].title, "Marche des étoiles");
    }
}
