//! Commandes offertes à l'interface. Aucune ne reçoit de chemin de fichier : les
//! fichiers sont toujours désignés par l'utilisateur dans une fenêtre du système.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chantepart_core::arrange::{self, Arrangement, Options};
use chantepart_core::instrument::{self, Instrument};
use chantepart_core::lyrics::Listener;
use chantepart_core::models::{self, ModelInfo};
use chantepart_core::musicxml::{Engraving, View};
use chantepart_core::notation::Note;
use chantepart_core::patch::{self, Patch};
use chantepart_core::pdf::{self, Paper};
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::{Project, Sounds, write_atomic};
use chantepart_core::{Error, analysis, audio as sound, init_runtime, midi, musicxml, perform};
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::paths;
use crate::recorder::Recorder;
use crate::recovery::Draft;
use crate::state::{AUDIO_EXTENSIONS, AppState, Kind, PROJECT_EXTENSION, Picked, Session};
use crate::system;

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
    /// Modèle facultatif des paroles.
    lyrics: ModelInfo,
    has_lyrics: bool,
    /// L'interface vient d'être rechargée : un traitement ou un morceau l'attend.
    pending: bool,
    /// Titre d'un travail interrompu par l'arrêt de l'application.
    interrupted: Option<String>,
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
    dirty: bool,
    /// Nombre de mots reconnus.
    words: usize,
    patches: Vec<Patch>,
    settings: serde_json::Value,
    listen_rate: u32,
    /// Fréquence de la partition jouée.
    perform_rate: u32,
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
            dirty: session.dirty,
            words: project.analysis.words.len(),
            patches: project.patches.clone(),
            settings: project.settings.clone(),
            listen_rate: LISTEN_RATE,
            perform_rate: perform::RATE,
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
    let shared = app.clone();
    let done = blocking(move || {
        // Un fil à part : sa priorité baissée ne se relève plus.
        std::thread::spawn(move || {
            system::work_in_background();
            let state = app.state::<AppState>();
            let _busy = state.start()?;
            let report = reporter(&app);
            let job = Job::new(&report, &state.cancel);
            work(&app, &state, &job).map_err(text)
        })
        .join()
    })
    .await?
    // Un décodeur qui échoue brutalement ne doit pas fermer l'application.
    .unwrap_or_else(|_| Err("Le traitement s'est arrêté de façon inattendue.".into()));
    shared.state::<AppState>().lock().failure = done.as_ref().err().cloned();
    done
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> Bootstrap {
    let pending = state.is_busy() || state.lock().session.is_some();
    let draft = if pending {
        None
    } else {
        state.recovery.draft()
    };
    Bootstrap {
        pending,
        interrupted: draft.map(|d| d.title),
        version: env!("CARGO_PKG_VERSION"),
        instruments: instrument::all(),
        missing: state.models.missing(),
        picked: state.lock().at_start.take(),
        lyrics: models::LYRICS,
        has_lyrics: state.models.has_lyrics(),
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
            let (project, audio) = Project::load(&path)?;
            Session {
                project,
                path: Some(path),
                audio,
                dirty: false,
            }
        } else {
            if let Some(model) = state.models.missing().first() {
                return Err(Error::ModelMissing(model.name.into()));
            }
            start_runtime(app)?;
            let outcome = analysis::analyse(&path, &state.models, solo, job)?;
            Session {
                project: Project::new(outcome.analysis),
                path: None,
                audio: Some(Sounds {
                    mix: sound::to_pcm16(&outcome.mix, LISTEN_RATE)?,
                    voice: sound::to_pcm16(&outcome.voice, LISTEN_RATE)?,
                }),
                dirty: true,
            }
        };
        if session.dirty {
            // Une copie de secours manquée ne prive pas du résultat.
            let _ = state.recovery.keep(&session);
        } else {
            state.recovery.forget();
        }
        let view = SessionView::new(&session);
        state.lock().session = Some(session);
        Ok(view)
    })
    .await
}

/// Rend le morceau ouvert à une interface qui vient d'être rechargée, en attendant la fin
/// du traitement en cours.
#[tauri::command]
pub async fn resume(app: AppHandle) -> Answer<Option<SessionView>> {
    blocking(move || {
        let state = app.state::<AppState>();
        while state.is_busy() {
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut inner = state.lock();
        let failure = inner.failure.take();
        match (&inner.session, failure) {
            (Some(session), _) => Ok(Some(SessionView::new(session))),
            (None, Some(failure)) => Err(failure),
            (None, None) => Ok(None),
        }
    })
    .await?
}

/// Rouvre le travail interrompu par l'arrêt de l'application.
#[tauri::command]
pub async fn recover(app: AppHandle) -> Answer<SessionView> {
    heavy(app, |_, state, _| {
        let session = state.recovery.load()?;
        let view = SessionView::new(&session);
        state.lock().session = Some(session);
        Ok(view)
    })
    .await
}

/// Retient les corrections et les réglages en cours, pour les retrouver après un arrêt.
#[tauri::command]
pub async fn remember(state: State<'_, AppState>, draft: Draft) -> Answer<()> {
    let draft = {
        let mut inner = state.lock();
        let Some(session) = &mut inner.session else {
            return Ok(());
        };
        let project = session.path.clone();
        Draft { project, ..draft }.apply(session);
        Draft::of(session)
    };
    state.recovery.note(&draft).map_err(text)
}

/// Quitte le morceau ouvert, ou renonce au travail interrompu.
#[tauri::command]
pub async fn leave(state: State<'_, AppState>) -> Answer<()> {
    state.lock().session = None;
    state.recovery.forget();
    Ok(())
}

fn start_runtime(app: &AppHandle) -> Result<(), Error> {
    let library = paths::runtime_library(app)
        .ok_or_else(|| Error::Runtime("ONNX Runtime est introuvable".into()))?;
    init_runtime(&library)
}

/// Reconnaît les paroles, en installant d'abord le modèle s'il manque.
/// Rend le nombre de mots trouvés.
#[tauri::command]
pub async fn find_lyrics(app: AppHandle) -> Answer<usize> {
    heavy(app, |app, state, job| {
        let voice = state
            .lock()
            .session
            .as_ref()
            .and_then(|s| s.audio.as_ref())
            .map(|a| a.voice.iter().map(|s| f32::from(*s) / 32_768.0).collect())
            .ok_or_else(|| Error::Invalid("l'enregistrement n'est pas disponible".into()))?;
        let voice: Vec<f32> = voice;
        if !state.models.has_lyrics() {
            state.models.install_lyrics(job)?;
        }
        start_runtime(app)?;
        let words = Listener::load(&state.models.lyrics())?.words(&voice, LISTEN_RATE, job)?;
        let count = words.len();
        if let Some(session) = &mut state.lock().session {
            session.project.analysis.words = words;
            session.dirty = true;
            let _ = state.recovery.keep(session);
        }
        Ok(count)
    })
    .await
}

#[tauri::command]
pub async fn record_start(app: AppHandle) -> Answer<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut recorder = state.recorder.lock().map_err(|e| e.to_string())?;
        if recorder.is_some() {
            return Err("Un enregistrement est déjà en cours.".to_owned());
        }
        let events = app.clone();
        *recorder = Some(Recorder::start(move |level| {
            let _ = events.emit("level", level);
        })?);
        // Le serveur de son a pu rétablir les limites habituelles.
        system::warn_realtime_threads();
        Ok(())
    })
    .await?
}

/// Arrête l'enregistrement. Avec `keep`, la prise devient le fichier à ouvrir.
#[tauri::command]
pub async fn record_stop(app: AppHandle, keep: bool) -> Answer<Option<Picked>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let recorder = state.recorder.lock().map_err(|e| e.to_string())?.take();
        let Some(recorder) = recorder else {
            return Ok(None);
        };
        let take = recorder.finish()?;
        if !keep {
            return Ok(None);
        }
        Ok(Some(state.pick(take.save(&state.takes)?)))
    })
    .await?
}

#[tauri::command]
pub fn cancel(state: State<AppState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn arrange(
    state: State<'_, AppState>,
    options: Options,
    patches: Vec<Patch>,
) -> Answer<Arrangement> {
    let inner = state.lock();
    let session = inner.session.as_ref().ok_or("Aucun morceau ouvert.")?;
    arrange::arrange(&session.project.analysis, &options, &patches).map_err(text)
}

#[tauri::command]
pub async fn engrave(score: Arrangement, view: View) -> Answer<Engraving> {
    musicxml::export(&score, &view).map_err(text)
}

#[derive(Serialize)]
pub struct Amended {
    patches: Vec<Patch>,
    score: Arrangement,
}

/// Retient les corrections qui mènent de la partition actuelle à `notes`, et rend la
/// partition ainsi corrigée.
#[tauri::command]
pub async fn amend(
    state: State<'_, AppState>,
    options: Options,
    mut patches: Vec<Patch>,
    mut notes: Vec<Note>,
) -> Answer<Amended> {
    let inner = state.lock();
    let session = inner.session.as_ref().ok_or("Aucun morceau ouvert.")?;
    let analysis = &session.project.analysis;
    notes.retain(|n| n.duration > 0 && (0..=127).contains(&n.pitch) && n.start < 1 << 24);
    let before = arrange::arrange(analysis, &options, &patches).map_err(text)?;
    patch::append(&mut patches, patch::diff(&before, &notes, options.follow));
    let score = arrange::arrange(analysis, &options, &patches).map_err(text)?;
    Ok(Amended { patches, score })
}

/// Transposition commune à plusieurs pupitres.
#[tauri::command]
pub async fn common_shift(state: State<'_, AppState>, parts: Vec<Options>) -> Answer<i32> {
    let inner = state.lock();
    let session = inner.session.as_ref().ok_or("Aucun morceau ouvert.")?;
    arrange::common_shift(&session.project.analysis, &parts).map_err(text)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    Mix,
    Voice,
    /// Le morceau sans la voix.
    Backing,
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
    let backing: Vec<i16>;
    let samples = match track {
        Track::Mix => &sounds.mix,
        Track::Voice => &sounds.voice,
        Track::Backing => {
            let both = sounds.mix.iter().zip(&sounds.voice);
            backing = both.map(|(m, v)| m.saturating_sub(*v)).collect();
            &backing
        }
    };
    Ok(pcm(samples))
}

fn pcm(samples: &[i16]) -> Response {
    Response::new(
        samples
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
}

/// Joue la partition avec le son de l'instrument : PCM 16 bits, stéréo, à
/// [`perform::RATE`].
#[tauri::command]
pub async fn perform(score: Arrangement, speed: f32) -> Answer<Response> {
    blocking(move || {
        let sound = perform::perform(&score, speed)?;
        let samples: Vec<i16> = sound.iter().map(|s| (s * 32_767.0) as i16).collect();
        Ok::<_, Error>(pcm(&samples))
    })
    .await?
    .map_err(text)
}

/// Enregistre le projet. Rend `false` si l'utilisateur a renoncé.
#[tauri::command]
pub async fn save_project(
    app: AppHandle,
    title: String,
    artist: String,
    patches: Vec<Patch>,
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
    session.project.patches = patches;
    session.project.settings = settings;
    session
        .project
        .save(&path, session.audio.as_ref())
        .map_err(text)?;
    session.path = Some(path);
    session.dirty = false;
    state.recovery.forget();
    Ok(true)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    PdfA4,
    PdfA5,
    PdfLyre,
    MusicXml,
    Midi,
    Wav,
}

/// Exporte une partition. Rend le nom du fichier écrit.
#[tauri::command]
pub async fn export_score(
    app: AppHandle,
    score: Arrangement,
    view: View,
    format: Format,
    pages: Vec<String>,
) -> Answer<Option<String>> {
    let (label, extension) = match format {
        Format::PdfA4 | Format::PdfA5 | Format::PdfLyre => ("PDF", "pdf"),
        Format::MusicXml => ("MusicXML", "musicxml"),
        Format::Midi => ("MIDI", "mid"),
        Format::Wav => ("Son", "wav"),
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
            Format::PdfLyre => pdf::export(&pages, Paper::Lyre, &score.title),
            Format::MusicXml => musicxml::export(&score, &view).map(|e| e.xml.into_bytes()),
            Format::Midi => midi::export(&score),
            Format::Wav => {
                perform::perform(&score, 1.0).map(|samples| sound::wav(perform::RATE, 2, &samples))
            }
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

#[derive(Deserialize)]
pub struct Part {
    score: Arrangement,
    pages: Vec<String>,
}

/// Écrit un PDF par pupitre dans un dossier choisi. Rend le nom de ce dossier.
#[tauri::command]
pub async fn export_parts(
    app: AppHandle,
    parts: Vec<Part>,
    paper: Paper,
) -> Answer<Option<String>> {
    blocking(move || {
        let choice = app
            .dialog()
            .file()
            .set_title("Dossier des partitions")
            .blocking_pick_folder();
        let Some(folder) = local(choice) else {
            return Ok(None);
        };
        for part in &parts {
            let score = &part.score;
            let name = safe_name(&format!(
                "{} - {} - {}",
                score.title,
                instrument::find(&score.instrument)?.name,
                score.level.name()
            ));
            let data = pdf::export(&part.pages, paper, &score.title)?;
            write_atomic(&folder.join(name + ".pdf"), &data)?;
        }
        Ok(Some(
            folder
                .file_name()
                .unwrap_or(folder.as_os_str())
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
        for f in ["pdfA4", "pdfA5", "pdfLyre", "wav", "musicXml", "midi"] {
            serde_json::from_str::<Format>(&format!("\"{f}\"")).unwrap();
        }
        for t in ["mix", "voice", "backing"] {
            serde_json::from_str::<Track>(&format!("\"{t}\"")).unwrap();
        }
    }
}
