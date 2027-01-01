use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use chantepart_core::models::Models;
use chantepart_core::project::{Project, Sounds};
use chantepart_core::{Lang, text};
use chantepart_sheets::engine::Engine;
use chantepart_sheets::sheet::{self, Sheet};
use chantepart_sheets::source;
use serde::Serialize;

use crate::failure::{Answer, Failure};
use crate::preferences::Preferences;
use crate::recorder::Recorder;
use crate::recovery::Recovery;

pub struct AppState {
    pub models: Models,
    /// Lecture des partitions imprimées.
    pub engine: Engine,
    /// Dossier des prises au micro.
    pub takes: PathBuf,
    pub recorder: Mutex<Option<Recorder>>,
    pub cancel: Arc<AtomicBool>,
    pub recovery: Recovery,
    /// Réserve le dossier de travail tant que l'application est ouverte.
    _place: Option<File>,
    /// Rang de cette fenêtre, et dossier où chacune réserve le sien.
    rank: u32,
    locks: PathBuf,
    busy: AtomicBool,
    pub preferences: Preferences,
    lang: Mutex<Lang>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
pub struct Inner {
    /// Fichiers choisis ou déposés, en attente d'ouverture : un seul, ou les pages d'une partition.
    pub picked: Vec<PathBuf>,
    /// Morceau ouvert, ou partition ouverte : jamais les deux.
    pub session: Option<Session>,
    pub score: Option<ScoreSession>,
    /// Fichier à proposer dès l'ouverture de l'application.
    pub at_start: Option<Picked>,
    /// Échec du dernier traitement, pour une interface rechargée entre-temps.
    pub failure: Option<Failure>,
    /// Dernier dossier où l'utilisateur a pris ou rangé un fichier.
    pub folder: Option<PathBuf>,
}

pub struct Session {
    pub project: Project,
    /// Fichier projet, une fois enregistré.
    pub path: Option<PathBuf>,
    pub audio: Option<Sounds>,
    /// Modifié depuis le dernier enregistrement.
    pub dirty: bool,
}

/// Partition importée, avec ses corrections.
pub struct ScoreSession {
    pub sheet: Sheet,
    pub path: Option<PathBuf>,
    pub dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Audio,
    Project,
    /// Pages d'une partition, à lire.
    Pages,
    /// Partition déjà numérique.
    MusicXml,
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
pub struct Picked {
    pub kind: Kind,
    /// Noms des fichiers, dans l'ordre.
    pub names: Vec<String>,
}

pub const AUDIO_EXTENSIONS: [&str; 11] = [
    "mp3", "wav", "flac", "ogg", "oga", "m4a", "mp4", "aac", "aif", "aiff", "mka",
];
pub const PROJECT_EXTENSION: &str = "chantepart";

/// Nombre de fenêtres qui peuvent travailler ensemble, et dossier de leurs réservations.
const WINDOWS: u32 = 9;
const LOCKS: &str = "verrous";

impl AppState {
    pub fn new(data: &Path) -> Self {
        let (rank, place) = reserve(data);
        Self {
            models: Models::new(data.join("modeles")),
            engine: Engine::new(data.join("lecture")).working_in(&own("travail", rank)),
            takes: data.join("enregistrements"),
            recorder: Mutex::default(),
            cancel: Arc::default(),
            recovery: Recovery::new(data.join(own("reprise", rank))),
            _place: place,
            rank,
            locks: data.join(LOCKS),
            busy: AtomicBool::new(false),
            preferences: Preferences::new(data),
            lang: Mutex::default(),
            inner: Mutex::default(),
        }
    }

    /// Langue des fenêtres du système, des fichiers et des partitions.
    pub fn lang(&self) -> Lang {
        *self.lang.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn speak(&self, lang: Lang) {
        *self.lang.lock().unwrap_or_else(PoisonError::into_inner) = lang;
    }

    /// Langue au lancement : celle qui a été choisie, sinon celle du système (`locale`).
    pub fn greet(&self, locale: &str) -> Lang {
        let chosen = self.preferences.read().lang;
        let lang = chosen.unwrap_or_else(|| Lang::of(locale));
        self.speak(lang);
        lang
    }

    /// Change de langue, et la retient pour les prochains lancements.
    pub fn choose(&self, lang: Lang) {
        self.speak(lang);
        self.preferences.change(|c| c.lang = Some(lang));
    }

    /// Vrai si aucune autre fenêtre n'est ouverte sur les mêmes données.
    pub fn is_alone(&self) -> bool {
        (1..=WINDOWS).filter(|rank| *rank != self.rank).all(|rank| {
            File::open(self.locks.join(rank.to_string())).map_or(true, |f| f.try_lock().is_ok())
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Retient les fichiers choisis par l'utilisateur. Les photos d'une même partition
    /// s'ajoutent les unes aux autres ; pour le reste, seul le premier fichier compte.
    pub fn pick(&self, mut paths: Vec<PathBuf>) -> Picked {
        paths.sort_by_cached_key(|p| natural(&file_name(p)));
        let first = paths.first().map_or(Kind::Unsupported, |p| kind(p));
        if first == Kind::Unsupported {
            return Picked {
                kind: first,
                names: paths.iter().map(|p| file_name(p)).take(1).collect(),
            };
        }
        let mut inner = self.lock();
        inner.folder = paths[0].parent().map(Path::to_path_buf);
        if first == Kind::Pages {
            paths.retain(|p| kind(p) == Kind::Pages);
            if !inner.picked.iter().all(|p| kind(p) == Kind::Pages) {
                inner.picked.clear();
            }
            for path in paths {
                if !inner.picked.contains(&path) {
                    inner.picked.push(path);
                }
            }
        } else {
            paths.truncate(1);
            inner.picked = paths;
        }
        Picked {
            kind: first,
            names: inner.picked.iter().map(|p| file_name(p)).collect(),
        }
    }

    pub fn open_at_start(&self, paths: Vec<PathBuf>) {
        let picked = self.pick(paths);
        self.lock().at_start = Some(picked);
    }

    /// Réserve le moteur : un seul traitement long à la fois.
    pub fn start(&self) -> Answer<Busy<'_>> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err(text!(
                "Un traitement est déjà en cours.",
                "Another task is already running."
            )
            .into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        Ok(Busy(&self.busy))
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// Arrête le traitement en cours avant de quitter : le moteur de lecture, un programme à part,
    /// continuerait seul.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        let started = Instant::now();
        while self.is_busy() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Nom d'un dossier propre à une fenêtre. La première garde les noms simples.
fn own(name: &str, rank: u32) -> String {
    match rank {
        1 => name.to_owned(),
        _ => format!("{name}-{rank}"),
    }
}

/// Réserve un dossier de travail : deux fenêtres ouvertes ensemble n'écrivent pas au même endroit.
/// Un travail interrompu passe d'abord.
fn reserve(data: &Path) -> (u32, Option<File>) {
    let locks = data.join(LOCKS);
    let _ = std::fs::create_dir_all(&locks);
    let lock = |rank: u32| {
        let file = File::create(locks.join(rank.to_string())).ok()?;
        file.try_lock().is_ok().then_some((rank, file))
    };
    let pending = |rank: &u32| {
        let folder = data.join(own("reprise", *rank));
        Recovery::new(folder).title().is_some()
    };
    (1..=WINDOWS)
        .filter(pending)
        .find_map(lock)
        .or_else(|| (1..=WINDOWS).find_map(lock))
        .map_or((1, None), |(rank, file)| (rank, Some(file)))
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
    } else if source::EXTENSIONS.contains(&extension.as_str()) {
        Kind::Pages
    } else if sheet::is_musicxml(path) {
        Kind::MusicXml
    } else {
        Kind::Unsupported
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Clé de tri où « page 2 » vient avant « page 10 ».
fn natural(name: &str) -> Vec<(u64, char)> {
    let mut out = Vec::new();
    let mut digits: Option<u64> = None;
    for c in name.to_lowercase().chars().chain(['\0']) {
        if let Some(digit) = c.to_digit(10) {
            let value = digits.unwrap_or(0).saturating_mul(10);
            digits = Some(value.saturating_add(digit.into()));
        } else {
            if let Some(number) = digits.take() {
                out.push((number, '0'));
            }
            out.push((0, c));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_fichiers() {
        assert_eq!(kind(Path::new("a/Chanson.MP3")), Kind::Audio);
        assert_eq!(kind(Path::new("b.chantepart")), Kind::Project);
        assert_eq!(kind(Path::new("c.exe")), Kind::Unsupported);
        assert_eq!(kind(Path::new("Trompette 2.PDF")), Kind::Pages);
        assert_eq!(kind(Path::new("marche.mxl")), Kind::MusicXml);
        assert_eq!(kind(Path::new("sans-extension")), Kind::Unsupported);
    }

    #[test]
    fn un_seul_traitement_a_la_fois() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path());
        let first = state.start().unwrap();
        assert!(state.start().is_err());
        drop(first);
        assert!(state.start().is_ok());
    }

    #[test]
    fn deux_fenetres_ne_se_genent_pas() {
        let dir = tempfile::tempdir().unwrap();
        let first = reserve(dir.path());
        let second = reserve(dir.path());
        assert_eq!((first.0, second.0), (1, 2));
        drop(first);
        assert_eq!(reserve(dir.path()).0, 1);
        // La seconde s'est arrêtée en plein travail : il est proposé au lancement suivant.
        drop(second);
        let folder = dir.path().join(own("reprise", 2));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("morceau.chantepart"), "").unwrap();
        std::fs::write(folder.join("reglages.json"), "{}").unwrap();
        assert_eq!(reserve(dir.path()).0, 2);
    }

    #[test]
    fn quitter_arrete_le_traitement() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path());
        std::thread::scope(|threads| {
            let (ready, started) = std::sync::mpsc::channel();
            let state = &state;
            threads.spawn(move || {
                let _busy = state.start().unwrap();
                ready.send(()).unwrap();
                while !state.cancel.load(Ordering::Relaxed) {
                    std::thread::yield_now();
                }
            });
            started.recv().unwrap();
            state.stop();
            assert!(!state.is_busy());
        });
    }

    #[test]
    fn retient_la_langue_choisie() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path());
        assert_eq!(state.greet("fr-FR"), Lang::Fr);
        // Sans choix, un autre réglage du système change la langue.
        assert_eq!(state.greet("de"), Lang::En);
        state.choose(Lang::Fr);
        let next = AppState::new(dir.path());
        assert_eq!((next.greet("en-US"), next.lang()), (Lang::Fr, Lang::Fr));
    }

    #[test]
    fn ne_retient_pas_un_fichier_refuse() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path());
        state.pick(vec!["a.mp3".into()]);
        assert_eq!(state.pick(vec!["b.exe".into()]).kind, Kind::Unsupported);
        assert_eq!(state.lock().picked, [PathBuf::from("a.mp3")]);
        assert_eq!(state.pick(Vec::new()).kind, Kind::Unsupported);
    }

    #[test]
    fn reunit_les_pages_dans_l_ordre() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path());
        state.pick(vec!["a.mp3".into()]);
        let pages = |list: &[&str]| state.pick(list.iter().map(PathBuf::from).collect());
        let picked = pages(&["IMG_10.jpg", "IMG_9.jpg", "notes.txt"]);
        assert_eq!(picked.names, ["IMG_9.jpg", "IMG_10.jpg"]);
        // Une photo de plus vient à la suite ; la même n'est pas comptée deux fois.
        let picked = pages(&["IMG_2.jpg", "IMG_9.jpg"]);
        assert_eq!(picked.names, ["IMG_9.jpg", "IMG_10.jpg", "IMG_2.jpg"]);
        assert_eq!(pages(&["a.chantepart"]).names, ["a.chantepart"]);
    }
}
