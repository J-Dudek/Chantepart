//! Copie de secours du travail en cours, pour le retrouver si l'application s'arrête.
//!
//! Le morceau analysé est écrit une fois ; les corrections et les réglages, bien plus légers,
//! le sont à chaque changement.

use std::path::PathBuf;

use chantepart_core::patch::Patch;
use chantepart_core::project::{Project, write_atomic};
use chantepart_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::state::Session;

const SONG: &str = "morceau.chantepart";
const DRAFT: &str = "reglages.json";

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

pub struct Recovery {
    folder: PathBuf,
}

impl Recovery {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Copie le morceau qui vient d'être analysé.
    pub fn keep(&self, session: &Session) -> Result<()> {
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::file(&self.folder, e))?;
        session
            .project
            .save(&self.folder.join(SONG), session.audio.as_ref())?;
        self.note(&Draft::of(session))
    }

    pub fn note(&self, draft: &Draft) -> Result<()> {
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::file(&self.folder, e))?;
        let data = serde_json::to_vec(draft).map_err(|e| Error::Project(e.to_string()))?;
        write_atomic(&self.folder.join(DRAFT), &data)
    }

    /// Travail à reprendre, s'il y en a un.
    pub fn draft(&self) -> Option<Draft> {
        let draft: Draft =
            serde_json::from_slice(&std::fs::read(self.folder.join(DRAFT)).ok()?).ok()?;
        self.source(&draft).is_file().then_some(draft)
    }

    pub fn load(&self) -> Result<Session> {
        let draft = self
            .draft()
            .ok_or_else(|| Error::Invalid("il n'y a rien à reprendre".into()))?;
        let (project, audio) = Project::load(&self.source(&draft))?;
        let mut session = Session {
            project,
            path: None,
            audio,
            dirty: true,
        };
        draft.apply(&mut session);
        Ok(session)
    }

    pub fn forget(&self) {
        for name in [DRAFT, SONG] {
            let _ = std::fs::remove_file(self.folder.join(name));
        }
    }

    fn source(&self, draft: &Draft) -> PathBuf {
        let copy = self.folder.join(SONG);
        match &draft.project {
            Some(project) if !copy.is_file() => project.clone(),
            _ => copy,
        }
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
        assert!(recovery.draft().is_none() && recovery.load().is_err());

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
        assert_eq!(recovery.draft().unwrap().title, "Hier encore (live)");
        let back = recovery.load().unwrap();
        assert_eq!(back.project.analysis.title, "Hier encore (live)");
        assert_eq!(back.project.settings["instrument"], "flute");
        assert!(back.dirty && back.audio.is_some());

        recovery.forget();
        assert!(recovery.draft().is_none());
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
        assert_eq!(recovery.load().unwrap().path, Some(path.clone()));
        // Un projet déplacé entre-temps ne peut plus être repris.
        std::fs::remove_file(path).unwrap();
        assert!(recovery.draft().is_none());
    }
}
