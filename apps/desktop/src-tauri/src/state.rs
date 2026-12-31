use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chantepart_core::models::Models;
use chantepart_core::project::{Project, Sounds};
use serde::Serialize;

use crate::recorder::Recorder;
use crate::recovery::Recovery;

pub struct AppState {
    pub models: Models,
    /// Dossier des prises au micro.
    pub takes: PathBuf,
    pub recorder: Mutex<Option<Recorder>>,
    pub cancel: Arc<AtomicBool>,
    pub recovery: Recovery,
    busy: AtomicBool,
    inner: Mutex<Inner>,
}

#[derive(Default)]
pub struct Inner {
    /// Dernier fichier choisi ou déposé, en attente d'ouverture.
    pub picked: Option<PathBuf>,
    pub session: Option<Session>,
    /// Fichier à proposer dès l'ouverture de l'application.
    pub at_start: Option<Picked>,
    /// Échec du dernier traitement, pour une interface rechargée entre-temps.
    pub failure: Option<String>,
}

pub struct Session {
    pub project: Project,
    /// Fichier projet, une fois enregistré.
    pub path: Option<PathBuf>,
    pub audio: Option<Sounds>,
    /// Modifié depuis le dernier enregistrement.
    pub dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Audio,
    Project,
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
pub struct Picked {
    pub name: String,
    pub kind: Kind,
}

pub const AUDIO_EXTENSIONS: [&str; 11] = [
    "mp3", "wav", "flac", "ogg", "oga", "m4a", "mp4", "aac", "aif", "aiff", "mka",
];
pub const PROJECT_EXTENSION: &str = "chantepart";

impl AppState {
    pub fn new(data: &Path) -> Self {
        Self {
            models: Models::new(data.join("modeles")),
            takes: data.join("enregistrements"),
            recorder: Mutex::default(),
            cancel: Arc::default(),
            recovery: Recovery::new(data.join("reprise")),
            busy: AtomicBool::new(false),
            inner: Mutex::default(),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Retient un fichier choisi par l'utilisateur.
    pub fn pick(&self, path: PathBuf) -> Picked {
        let picked = Picked {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind: kind(&path),
        };
        if picked.kind != Kind::Unsupported {
            self.lock().picked = Some(path);
        }
        picked
    }

    pub fn open_at_start(&self, path: PathBuf) {
        let picked = self.pick(path);
        self.lock().at_start = Some(picked);
    }

    /// Réserve le moteur : un seul traitement long à la fois.
    pub fn start(&self) -> Result<Busy<'_>, String> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err("Un traitement est déjà en cours.".into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        Ok(Busy(&self.busy))
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }
}

pub struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub fn kind(path: &Path) -> Kind {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extension == PROJECT_EXTENSION {
        Kind::Project
    } else if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        Kind::Audio
    } else {
        Kind::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_fichiers() {
        assert_eq!(kind(Path::new("a/Chanson.MP3")), Kind::Audio);
        assert_eq!(kind(Path::new("b.chantepart")), Kind::Project);
        assert_eq!(kind(Path::new("c.exe")), Kind::Unsupported);
        assert_eq!(kind(Path::new("sans-extension")), Kind::Unsupported);
    }

    #[test]
    fn un_seul_traitement_a_la_fois() {
        let state = AppState::new(Path::new("x"));
        let first = state.start().unwrap();
        assert!(state.start().is_err());
        drop(first);
        assert!(state.start().is_ok());
    }

    #[test]
    fn ne_retient_pas_un_fichier_refuse() {
        let state = AppState::new(Path::new("x"));
        state.pick("a.mp3".into());
        assert_eq!(state.pick("b.exe".into()).kind, Kind::Unsupported);
        assert_eq!(state.lock().picked, Some("a.mp3".into()));
    }
}
