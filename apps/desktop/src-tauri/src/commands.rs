//! Commandes offertes à l'interface. Aucune ne reçoit de chemin de fichier : les
//! fichiers sont toujours désignés par l'utilisateur dans une fenêtre du système.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chantepart_core::arrange::{self, Arrangement, Options};
use chantepart_core::instrument::{self, Instrument};
use chantepart_core::models::ModelInfo;
use chantepart_core::pdf::{self, Paper};
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::{Project, write_atomic};
use chantepart_core::{Error, analysis, audio as sound, init_runtime, midi, musicxml};
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::paths;
use crate::state::{AUDIO_EXTENSIONS, AppState, Audio, Kind, PROJECT_EXTENSION, Picked, Session};

type Answer<T> = Result<T, String>;

/// Fréquence des sons envoyés à l'interface.
const LISTEN_RATE: u32 = 32_000;

fn text(e: Error) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    version: &'static str,
    instruments: &'static [Instrument],
    missing: Vec<ModelInfo>,
    picked: Option<Picked>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    title: String,
    artist: String,
    duration: f32,
    has_audio: bool,
    /// Part de la voix parlée ou rappée (0 à 1).
    spoken: f32,
    has_voice: bool,
    has_lead: bool,
    saved: bool,
    scores: BTreeMap<String, Arrangement>,
    settings: serde_json::Value,
    listen_rate: u32,
}

impl SessionView {
    fn new(session: &Session) -> Self {
        let project = &session.project;
        Self {
            title: project.analysis.title.clone(),
            artist: project.analysis.artist.clone(),
            duration: project.analysis.duration,
            has_audio: session.audio.is_some(),
            spoken: project.analysis.spoken_share(),
            has_voice: !project.analysis.notes.is_empty(),
            has_lead: !project.analysis.lead.is_empty(),
            saved: session.path.is_some(),
            scores: project.scores.clone(),
            settings: project.settings.clone(),
            listen_rate: LISTEN_RATE,
        }
    }
}

#[derive(Clone, Serialize)]
struct Progress {
    stage: Stage,
    ratio: f32,
}

/// Envoie la progression à l'interface, au plus vingt fois par seconde.
fn reporter(app: &AppHandle) -> impl Fn(Stage, f32) + Sync + use<> {
    let app = app.clone();
    let last = Mutex::new((Stage::Decode, Instant::now() - Duration::from_secs(1)));
    move |stage, ratio| {
        let Ok(mut last) = last.lock() else { return };
        if last.0 == stage && ratio < 1.0 && last.1.elapsed() < Duration::from_millis(50) {
            return;
        }
        *last = (stage, Instant::now());
        let _ = app.emit("progress", Progress { stage, ratio });
    }
}

/// Exécute un traitement long hors du fil de l'interface.
async fn heavy<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &AppState, &Job) -> Result<T, Error> + Send + 'static,
) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _busy = state.start()?;
        let report = reporter(&app);
        let job = Job::new(&report, &state.cancel);
        work(&app, &state, &job).map_err(text)
    })
    .await
    // Un décodeur qui échoue brutalement ne doit pas fermer l'application.
    .map_err(|_| "Le traitement s'est arrêté de façon inattendue.".to_owned())?
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> Bootstrap {
    Bootstrap {
        version: env!("CARGO_PKG_VERSION"),
        instruments: instrument::all(),
        missing: state.models.missing(),
        picked: state.lock().at_start.take(),
    }
}

#[tauri::command]
pub async fn install_models(app: AppHandle) -> Answer<Vec<ModelInfo>> {
    heavy(app, |_, state, job| {
        state.models.install(job)?;
        Ok(state.models.missing())
    })
    .await
}

/// Installe un modèle téléchargé à la main. Rend les modèles encore absents.
#[tauri::command]
pub async fn import_model(app: AppHandle) -> Answer<Option<Vec<ModelInfo>>> {
    let picker = app.clone();
    let choice = blocking(move || {
        picker
            .dialog()
            .file()
            .set_title("Choisir un modèle téléchargé")
            .add_filter("Modèles", &["onnx", "zip"])
            .blocking_pick_file()
    })
    .await?;
    let Some(path) = local(choice) else {
        return Ok(None);
    };
    heavy(app, move |_, state, _| {
        state.models.import(&path)?;
        Ok(Some(state.models.missing()))
    })
    .await
}

#[tauri::command]
pub async fn pick_file(app: AppHandle) -> Answer<Option<Picked>> {
    let picker = app.clone();
    let choice = blocking(move || {
        let mut all = AUDIO_EXTENSIONS.to_vec();
        all.push(PROJECT_EXTENSION);
        picker
            .dialog()
            .file()
            .set_title("Ouvrir un morceau ou un projet")
            .add_filter("Morceaux et projets", &all)
            .blocking_pick_file()
    })
    .await?;
    Ok(local(choice).map(|path| app.state::<AppState>().pick(path)))
}

/// Ouvre le fichier choisi : analyse un morceau ou recharge un projet.
#[tauri::command]
pub async fn open_picked(app: AppHandle, solo: bool) -> Answer<SessionView> {
    heavy(app, move |app, state, job| {
        let path = state
            .lock()
            .picked
            .clone()
            .ok_or_else(|| Error::Invalid("aucun fichier choisi".into()))?;
        let session = if crate::state::kind(&path) == Kind::Project {
            Session {
                project: Project::load(&path)?,
                path: Some(path),
                audio: None,
            }
        } else {
            if let Some(model) = state.models.missing().first() {
                return Err(Error::ModelMissing(model.name.into()));
            }
            let library = paths::runtime_library(app)
                .ok_or_else(|| Error::Runtime("ONNX Runtime est introuvable".into()))?;
            init_runtime(&library)?;
            let outcome = analysis::analyse(&path, &state.models, solo, job)?;
            Session {
                project: Project::new(outcome.analysis),
                path: None,
                audio: Some(Audio {
                    mix: sound::to_pcm16(&outcome.mix, LISTEN_RATE)?,
                    voice: sound::to_pcm16(&outcome.voice, LISTEN_RATE)?,
                }),
            }
        };
        let view = SessionView::new(&session);
        state.lock().session = Some(session);
        Ok(view)
    })
    .await
}

#[tauri::command]
pub fn cancel(state: State<AppState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn arrange(state: State<'_, AppState>, options: Options) -> Answer<Arrangement> {
    let inner = state.lock();
    let session = inner.session.as_ref().ok_or("Aucun morceau ouvert.")?;
    arrange::arrange(&session.project.analysis, &options).map_err(text)
}

#[tauri::command]
pub async fn engrave(score: Arrangement) -> Answer<String> {
    musicxml::export(&score).map_err(text)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    Mix,
    Voice,
}

/// Son brut (PCM 16 bits, petit-boutiste).
#[tauri::command]
pub async fn audio(state: State<'_, AppState>, track: Track) -> Answer<Response> {
    let inner = state.lock();
    let sounds = inner
        .session
        .as_ref()
        .and_then(|s| s.audio.as_ref())
        .ok_or("L'enregistrement n'est pas disponible.")?;
    let samples = match track {
        Track::Mix => &sounds.mix,
        Track::Voice => &sounds.voice,
    };
    Ok(Response::new(
        samples
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>(),
    ))
}

/// Enregistre le projet. Rend `false` si l'utilisateur a renoncé.
#[tauri::command]
pub async fn save_project(
    app: AppHandle,
    title: String,
    artist: String,
    scores: BTreeMap<String, Arrangement>,
    settings: serde_json::Value,
    choose: bool,
) -> Answer<bool> {
    let known = {
        let state = app.state::<AppState>();
        let inner = state.lock();
        inner
            .session
            .as_ref()
            .ok_or("Aucun morceau ouvert.")?
            .path
            .clone()
    };
    let path = match known.filter(|_| !choose) {
        Some(path) => path,
        None => {
            let name = format!("{}.{PROJECT_EXTENSION}", safe_name(&title));
            match save_dialog(&app, name, "Projet Chantepart", PROJECT_EXTENSION).await? {
                Some(path) => path,
                None => return Ok(false),
            }
        }
    };
    let state = app.state::<AppState>();
    let mut inner = state.lock();
    let session = inner.session.as_mut().ok_or("Aucun morceau ouvert.")?;
    session.project.analysis.title = title;
    session.project.analysis.artist = artist;
    session.project.scores = scores;
    session.project.settings = settings;
    session.project.save(&path).map_err(text)?;
    session.path = Some(path);
    Ok(true)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    PdfA4,
    PdfA5,
    MusicXml,
    Midi,
}

/// Exporte une partition. Rend le nom du fichier écrit.
#[tauri::command]
pub async fn export_score(
    app: AppHandle,
    score: Arrangement,
    format: Format,
    pages: Vec<String>,
) -> Answer<Option<String>> {
    let (label, extension) = match format {
        Format::PdfA4 | Format::PdfA5 => ("PDF", "pdf"),
        Format::MusicXml => ("MusicXML", "musicxml"),
        Format::Midi => ("MIDI", "mid"),
    };
    let instrument = instrument::find(&score.instrument).map_err(text)?;
    let name = safe_name(&format!(
        "{} - {} - {}",
        score.title,
        instrument.name,
        score.level.name()
    ));
    let Some(path) = save_dialog(&app, format!("{name}.{extension}"), label, extension).await?
    else {
        return Ok(None);
    };
    blocking(move || {
        let data = match format {
            Format::PdfA4 => pdf::export(&pages, Paper::A4, &score.title),
            Format::PdfA5 => pdf::export(&pages, Paper::A5, &score.title),
            Format::MusicXml => musicxml::export(&score).map(String::into_bytes),
            Format::Midi => midi::export(&score),
        }?;
        write_atomic(&path, &data)?;
        Ok(Some(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ))
    })
    .await?
    .map_err(text)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| "L'opération s'est arrêtée de façon inattendue.".to_owned())
}

async fn save_dialog(
    app: &AppHandle,
    name: String,
    label: &'static str,
    extension: &'static str,
) -> Answer<Option<PathBuf>> {
    let app = app.clone();
    let choice = blocking(move || {
        app.dialog()
            .file()
            .set_file_name(name)
            .add_filter(label, &[extension])
            .blocking_save_file()
    })
    .await?;
    Ok(local(choice).map(|path| match path.extension() {
        Some(_) => path,
        None => path.with_extension(extension),
    }))
}

fn local(choice: Option<FilePath>) -> Option<PathBuf> {
    choice.and_then(|p| p.into_path().ok())
}

/// Nom de fichier accepté par Windows comme par Linux.
fn safe_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(120)
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches(|c| c == '.' || c == ' ' || c == '-');
    if clean.is_empty() {
        "Partition".into()
    } else {
        clean.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_fichiers_surs() {
        assert_eq!(safe_name("AC/DC: Live?"), "AC DC Live");
        assert_eq!(safe_name("../../etc/passwd"), "etc passwd");
        assert_eq!(safe_name("  \u{0}..  "), "Partition");
        assert_eq!(safe_name("Là-bas - Flûte"), "Là-bas - Flûte");
    }

    #[test]
    fn formats_et_pistes_lisibles_par_l_interface() {
        for f in ["pdfA4", "pdfA5", "musicXml", "midi"] {
            serde_json::from_str::<Format>(&format!("\"{f}\"")).unwrap();
        }
        for t in ["mix", "voice"] {
            serde_json::from_str::<Track>(&format!("\"{t}\"")).unwrap();
        }
    }
}
