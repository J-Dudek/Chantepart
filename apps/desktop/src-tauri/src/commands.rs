//! Commandes communes et commandes des morceaux. Aucune ne reçoit de chemin de fichier : les
//! fichiers sont toujours désignés par l'utilisateur dans une fenêtre du système.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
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
use chantepart_core::{
    Error, Lang, Text, analysis, audio as sound, init_runtime, midi, musicxml, perform, text,
};
use chantepart_sheets::engine::Engine;
use chantepart_sheets::sheet::{self, Sheet};
use chantepart_sheets::source;
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State, UserAttentionType, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::failure::{Answer, Failure, no_song};
use crate::paths;
use crate::preferences::Player;
use crate::recorder::Recorder;
use crate::recovery::{Draft, Work};
use crate::scores::ScoreView;
use crate::state::{
    AUDIO_EXTENSIONS, AppState, Kind, PROJECT_EXTENSION, Picked, ScoreSession, Session,
};
use crate::system;

/// Fréquence des sons envoyés à l'interface.
const LISTEN_RATE: u32 = 32_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    lang: Lang,
    version: &'static str,
    instruments: &'static [Instrument],
    missing: Vec<ModelInfo>,
    picked: Option<Picked>,
    /// Modèle facultatif des paroles.
    lyrics: ModelInfo,
    has_lyrics: bool,
    /// Ce qui manque au moteur de lecture des partitions.
    engine: Vec<ModelInfo>,
    /// Ce moteur existe pour cet ordinateur.
    reads_scores: bool,
    /// L'interface vient d'être rechargée : un traitement ou un morceau l'attend.
    pending: bool,
    /// Titre d'un travail interrompu par l'arrêt de l'application.
    interrupted: Option<String>,
    /// Chercher une mise à jour à chaque lancement.
    updates: bool,
    player: Option<Player>,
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

/// Ce qui vient de s'ouvrir.
#[derive(Serialize)]
#[serde(tag = "kind", content = "view", rename_all = "camelCase")]
pub enum Opened {
    Song(SessionView),
    Score(ScoreView),
}

/// Affiche un travail, à la place du précédent.
pub fn show(state: &AppState, work: Work) -> Opened {
    let mut inner = state.lock();
    (inner.session, inner.score) = (None, None);
    inner.picked.clear();
    match work {
        Work::Song(session) => Opened::Song(SessionView::new(inner.session.insert(*session))),
        Work::Score(score) => Opened::Score(ScoreView::new(inner.score.insert(score))),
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
    let last = Mutex::new((Stage::Decode, Instant::now()));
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
pub async fn heavy<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &AppState, &Job) -> Answer<T> + Send + 'static,
) -> Answer<T> {
    let shared = app.clone();
    let started = Instant::now();
    let done = blocking(move || {
        // Un fil à part : sa priorité baissée ne se relève plus.
        std::thread::spawn(move || {
            system::work_in_background();
            let state = app.state::<AppState>();
            let _busy = state.start()?;
            let report = reporter(&app);
            let job = Job::new(&report, &state.cancel);
            work(&app, &state, &job)
        })
        .join()
    })
    .await?
    // Un décodeur qui échoue brutalement ne doit pas fermer l'application.
    .unwrap_or_else(|_| {
        Err(text!(
            "Le traitement s'est arrêté de façon inattendue.",
            "The task stopped unexpectedly."
        )
        .into())
    });
    shared.state::<AppState>().lock().failure = done.as_ref().err().cloned();
    if started.elapsed() > LONG {
        call_back(&shared);
    }
    done
}

/// Durée au-delà de laquelle l'utilisateur est sans doute passé à autre chose.
const LONG: Duration = Duration::from_secs(10);

/// Signale dans la barre des tâches qu'un long traitement est fini, si la fenêtre n'est pas devant.
fn call_back(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main")
        && !window.is_focused().unwrap_or(true)
    {
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
    }
}

/// État de l'application au lancement. `locale` est la langue du système.
#[tauri::command]
pub fn bootstrap(state: State<AppState>, locale: String) -> Bootstrap {
    let open = |state: &AppState| {
        let inner = state.lock();
        inner.session.is_some() || inner.score.is_some()
    };
    let pending = state.is_busy() || open(&state);
    let choices = state.preferences.read();
    Bootstrap {
        lang: state.greet(&locale),
        pending,
        interrupted: (!pending).then(|| state.recovery.title()).flatten(),
        engine: state.engine.missing(),
        reads_scores: Engine::supported(),
        version: env!("CARGO_PKG_VERSION"),
        instruments: instrument::all(),
        missing: state.models.missing(),
        picked: state.lock().at_start.take(),
        lyrics: models::LYRICS,
        has_lyrics: state.models.has_lyrics(),
        updates: choices.updates,
        player: choices.player,
    }
}

/// Change la langue de l'application, et la retient.
#[tauri::command]
pub async fn set_language(state: State<'_, AppState>, lang: Lang) -> Answer<()> {
    state.choose(lang);
    Ok(())
}

#[tauri::command]
pub async fn install_models(app: AppHandle) -> Answer<Vec<ModelInfo>> {
    heavy(app, |_, state, job| {
        state.models.install(job)?;
        Ok(state.models.missing())
    })
    .await
}

/// Ce qu'il reste à télécharger.
#[derive(Serialize)]
pub struct Missing {
    models: Vec<ModelInfo>,
    engine: Vec<ModelInfo>,
}

/// Installe un fichier téléchargé à la main. Rend ceux qui manquent encore.
#[tauri::command]
pub async fn import_model(app: AppHandle) -> Answer<Option<Missing>> {
    let picker = app.clone();
    let choice = blocking(move || {
        let lang = picker.state::<AppState>().lang();
        dialog(&picker)
            .set_title(text!("Choisir un fichier téléchargé", "Choose a downloaded file").get(lang))
            .add_filter(
                text!("Fichiers de Chantepart", "Chantepart files").get(lang),
                &["onnx", "zip", "deb", "msi", "traineddata"],
            )
            .blocking_pick_file()
    })
    .await?;
    let Some(path) = local(choice) else {
        return Ok(None);
    };
    heavy(app, move |_, state, _| {
        if !state.engine.import(&path)? {
            state.models.import(&path)?;
        }
        Ok(Some(Missing {
            models: state.models.missing(),
            engine: state.engine.missing(),
        }))
    })
    .await
}

/// Ce que l'utilisateur cherche.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Wanted {
    Song,
    Score,
    Project,
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, wanted: Wanted) -> Answer<Option<Picked>> {
    let picker = app.clone();
    let choice = blocking(move || {
        let lang = picker.state::<AppState>().lang();
        let dialog = dialog(&picker);
        match wanted {
            Wanted::Song => dialog
                .set_title(text!("Ouvrir un morceau", "Open a song").get(lang))
                .add_filter(text!("Morceaux", "Songs").get(lang), &AUDIO_EXTENSIONS)
                .blocking_pick_file()
                .map(|f| vec![f]),
            // Les photos d'une même partition se choisissent ensemble.
            Wanted::Score => dialog
                .set_title(text!("Ouvrir une partition", "Open a score").get(lang))
                .add_filter(
                    text!("Partitions", "Scores").get(lang),
                    &[&source::EXTENSIONS[..], &sheet::MUSICXML[..]].concat(),
                )
                .blocking_pick_files(),
            Wanted::Project => dialog
                .set_title(text!("Ouvrir un projet", "Open a project").get(lang))
                .add_filter(
                    text!("Projets Chantepart", "Chantepart projects").get(lang),
                    &[PROJECT_EXTENSION],
                )
                .blocking_pick_file()
                .map(|f| vec![f]),
        }
    })
    .await?;
    let paths: Vec<PathBuf> = choice
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect();
    Ok((!paths.is_empty()).then(|| app.state::<AppState>().pick(paths)))
}

/// Renonce aux fichiers choisis.
#[tauri::command]
pub fn unpick(state: State<AppState>) {
    state.lock().picked.clear();
}

/// Ouvre les fichiers choisis : analyse un morceau, lit une partition ou recharge un projet.
/// `order` range les pages, par leur rang dans la liste des fichiers choisis.
#[tauri::command]
pub async fn open_picked(app: AppHandle, solo: bool, order: Vec<usize>) -> Answer<Opened> {
    heavy(app, move |app, state, job| {
        let picked = state.lock().picked.clone();
        let path = picked
            .first()
            .cloned()
            .ok_or_else(|| Error::Invalid(text!("aucun fichier choisi", "no file chosen")))?;
        let kind = crate::state::kind(&path);
        if matches!(kind, Kind::Pages | Kind::MusicXml) {
            if kind == Kind::Pages
                && let Some(file) = state.engine.missing().first()
            {
                return Err(Error::ModelMissing(file.name.into()).into());
            }
            let files: Vec<PathBuf> = match kind {
                Kind::Pages => order
                    .iter()
                    .filter_map(|i| picked.get(*i))
                    .cloned()
                    .collect(),
                _ => vec![path],
            };
            let score = ScoreSession {
                sheet: sheet::open(&files, &state.engine, job)?,
                path: None,
                dirty: true,
            };
            let _ = state.recovery.keep_score(&score);
            return Ok(show(state, Work::Score(score)));
        }
        if kind == Kind::Project
            && let Some(sheet) = Sheet::load(&path)?
        {
            state.recovery.forget();
            let score = ScoreSession {
                sheet,
                path: Some(path),
                dirty: false,
            };
            return Ok(show(state, Work::Score(score)));
        }
        let session = if kind == Kind::Project {
            let (project, audio) = Project::load(&path)?;
            Session {
                project,
                path: Some(path),
                audio,
                dirty: false,
            }
        } else {
            if let Some(model) = state.models.missing().first() {
                return Err(Error::ModelMissing(model.name.into()).into());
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
        Ok(show(state, Work::Song(Box::new(session))))
    })
    .await
}

/// Rend le travail ouvert à une interface qui vient d'être rechargée, en attendant la fin
/// du traitement en cours.
#[tauri::command]
pub async fn resume(app: AppHandle) -> Answer<Option<Opened>> {
    blocking(move || {
        let state = app.state::<AppState>();
        while state.is_busy() {
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut inner = state.lock();
        let failure = inner.failure.take();
        if let Some(session) = &inner.session {
            return Ok(Some(Opened::Song(SessionView::new(session))));
        }
        if let Some(score) = &inner.score {
            return Ok(Some(Opened::Score(ScoreView::new(score))));
        }
        failure.map_or(Ok(None), Err)
    })
    .await?
}

/// Rouvre le travail interrompu par l'arrêt de l'application.
#[tauri::command]
pub async fn recover(app: AppHandle) -> Answer<Opened> {
    heavy(app, |_, state, _| Ok(show(state, state.recovery.load()?))).await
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
    state.recovery.note(&draft).map_err(Failure::from)
}

/// Quitte le travail ouvert, ou renonce au travail interrompu.
#[tauri::command]
pub async fn leave(state: State<'_, AppState>) -> Answer<()> {
    {
        let mut inner = state.lock();
        (inner.session, inner.score) = (None, None);
    }
    state.recovery.forget();
    Ok(())
}

fn start_runtime(app: &AppHandle) -> Result<(), Error> {
    let library = paths::runtime_library(app).ok_or_else(|| {
        Error::Runtime(text!(
            "ONNX Runtime est introuvable",
            "ONNX Runtime was not found"
        ))
    })?;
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
            .ok_or_else(|| {
                Error::Invalid(text!(
                    "l'enregistrement n'est pas disponible",
                    "the recording is not available"
                ))
            })?;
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
        let mut recorder = state
            .recorder
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if recorder.is_some() {
            return Err(text!(
                "Un enregistrement est déjà en cours.",
                "A recording is already in progress."
            )
            .into());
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
        let recorder = state
            .recorder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(recorder) = recorder else {
            return Ok(None);
        };
        let take = recorder.finish()?;
        if !keep {
            return Ok(None);
        }
        Ok(Some(
            state.pick(vec![take.save(&state.takes, state.lang())?]),
        ))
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
    let session = inner.session.as_ref().ok_or_else(no_song)?;
    arrange::arrange(&session.project.analysis, &options, &patches).map_err(Failure::from)
}

#[tauri::command]
pub async fn engrave(
    state: State<'_, AppState>,
    score: Arrangement,
    view: View,
) -> Answer<Engraving> {
    musicxml::export(&score, &view, state.lang()).map_err(Failure::from)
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
    let session = inner.session.as_ref().ok_or_else(no_song)?;
    let analysis = &session.project.analysis;
    notes.retain(|n| n.duration > 0 && (0..=127).contains(&n.pitch) && n.start < 1 << 24);
    let before = arrange::arrange(analysis, &options, &patches)?;
    patch::append(&mut patches, patch::diff(&before, &notes, options.follow));
    let score = arrange::arrange(analysis, &options, &patches)?;
    Ok(Amended { patches, score })
}

/// Transposition commune à plusieurs pupitres.
#[tauri::command]
pub async fn common_shift(state: State<'_, AppState>, parts: Vec<Options>) -> Answer<i32> {
    let inner = state.lock();
    let session = inner.session.as_ref().ok_or_else(no_song)?;
    arrange::common_shift(&session.project.analysis, &parts).map_err(Failure::from)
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
        .ok_or_else(|| {
            text!(
                "L'enregistrement n'est pas disponible.",
                "The recording is not available."
            )
        })?;
    Ok(match track {
        Track::Mix => pcm(sounds.mix.iter().copied()),
        Track::Voice => pcm(sounds.voice.iter().copied()),
        Track::Backing => {
            let both = sounds.mix.iter().zip(&sounds.voice);
            pcm(both.map(|(m, v)| m.saturating_sub(*v)))
        }
    })
}

/// Écrit directement les octets : plusieurs minutes de son ne passent pas deux fois en mémoire.
fn pcm(samples: impl ExactSizeIterator<Item = i16>) -> Response {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    Response::new(out)
}

/// Son joué, entre -1 et 1.
pub fn played(samples: &[f32]) -> Response {
    pcm(samples.iter().map(|s| (s * 32_767.0) as i16))
}

/// Joue la partition avec le son de l'instrument : PCM 16 bits, stéréo, à
/// [`perform::RATE`].
#[tauri::command]
pub async fn perform(score: Arrangement, speed: f32) -> Answer<Response> {
    blocking(move || Ok(played(&perform::perform(&score, speed)?))).await?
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
        inner.session.as_ref().ok_or_else(no_song)?.path.clone()
    };
    let path = match known.filter(|_| !choose) {
        Some(path) => path,
        None => {
            let name = format!(
                "{}.{PROJECT_EXTENSION}",
                safe_name(&title, app.state::<AppState>().lang())
            );
            match choose_path(&app, name, project(), PROJECT_EXTENSION).await? {
                Some(path) => path,
                None => return Ok(false),
            }
        }
    };
    let state = app.state::<AppState>();
    let mut inner = state.lock();
    let session = inner.session.as_mut().ok_or_else(no_song)?;
    session.project.analysis.title = title;
    session.project.analysis.artist = artist;
    session.project.patches = patches;
    session.project.settings = settings;
    session.project.save(&path, session.audio.as_ref())?;
    session.path = Some(path);
    session.dirty = false;
    state.recovery.forget();
    Ok(true)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    PdfA4,
    PdfLetter,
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
        Format::PdfA4 | Format::PdfLetter | Format::PdfA5 | Format::PdfLyre => {
            (Text::raw("PDF"), "pdf")
        }
        Format::MusicXml => (Text::raw("MusicXML"), "musicxml"),
        Format::Midi => (Text::raw("MIDI"), "mid"),
        Format::Wav => (text!("Son", "Audio"), "wav"),
    };
    let lang = app.state::<AppState>().lang();
    let name = score_name(&score, lang)?;
    let Some(path) = choose_path(&app, format!("{name}.{extension}"), label, extension).await?
    else {
        return Ok(None);
    };
    blocking(move || {
        let data = match format {
            Format::PdfA4 => pdf::export(&pages, Paper::A4, &score.title),
            Format::PdfLetter => pdf::export(&pages, Paper::Letter, &score.title),
            Format::PdfA5 => pdf::export(&pages, Paper::A5, &score.title),
            Format::PdfLyre => pdf::export(&pages, Paper::Lyre, &score.title),
            Format::MusicXml => musicxml::export(&score, &view, lang).map(|e| e.xml.into_bytes()),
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
        let Some(folder) = choose_folder(&app) else {
            return Ok(None);
        };
        let lang = app.state::<AppState>().lang();
        for part in &parts {
            let score = &part.score;
            let name = score_name(score, lang)?;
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
}

pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| {
            text!(
                "L'opération s'est arrêtée de façon inattendue.",
                "The operation stopped unexpectedly."
            )
            .into()
        })
}

/// Fenêtre de choix, ouverte là où l'utilisateur en était, sinon dans ses documents. Sans cela, une
/// AppImage proposerait son propre dossier, qui disparaît avec elle.
fn dialog(app: &AppHandle) -> FileDialogBuilder<Wry> {
    let paths = app.path();
    let last = app.state::<AppState>().lock().folder.clone();
    let folder = [last, paths.document_dir().ok(), paths.home_dir().ok()]
        .into_iter()
        .flatten()
        .find(|f| f.is_dir());
    let dialog = app.dialog().file();
    match folder {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    }
}

/// Nom des fichiers enregistrés par l'application.
pub fn project() -> Text {
    text!("Projet Chantepart", "Chantepart project")
}

/// Dossier où écrire plusieurs partitions.
pub fn choose_folder(app: &AppHandle) -> Option<PathBuf> {
    let title = text!("Dossier des partitions", "Folder for the scores");
    let folder = pick_folder(app, title, None)?;
    app.state::<AppState>().lock().folder = Some(folder.clone());
    Some(folder)
}

/// Fait choisir un dossier, à partir de `start` s'il est donné.
pub fn pick_folder(app: &AppHandle, title: Text, start: Option<PathBuf>) -> Option<PathBuf> {
    let lang = app.state::<AppState>().lang();
    let mut dialog = dialog(app).set_title(title.get(lang));
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    local(dialog.blocking_pick_folder())
}

/// Fait choisir un fichier MusicXML.
pub fn pick_musicxml(app: &AppHandle, title: Text) -> Option<PathBuf> {
    let lang = app.state::<AppState>().lang();
    let choice = dialog(app)
        .set_title(title.get(lang))
        .add_filter("MusicXML", &sheet::MUSICXML)
        .blocking_pick_file();
    let path = local(choice)?;
    app.state::<AppState>().lock().folder = path.parent().map(Path::to_path_buf);
    Some(path)
}

pub async fn choose_path(
    app: &AppHandle,
    name: String,
    label: Text,
    extension: &'static str,
) -> Answer<Option<PathBuf>> {
    let asker = app.clone();
    let choice = blocking(move || {
        let lang = asker.state::<AppState>().lang();
        dialog(&asker)
            .set_file_name(name)
            .add_filter(label.get(lang), &[extension])
            .blocking_save_file()
    })
    .await?;
    let Some(path) = local(choice) else {
        return Ok(None);
    };
    app.state::<AppState>().lock().folder = path.parent().map(Path::to_path_buf);
    Ok(Some(match path.extension() {
        Some(_) => path,
        None => path.with_extension(extension),
    }))
}

pub fn local(choice: Option<FilePath>) -> Option<PathBuf> {
    choice.and_then(|p| p.into_path().ok())
}

/// « Titre - Instrument - Niveau », pour un fichier.
fn score_name(score: &Arrangement, lang: Lang) -> Result<String, Error> {
    let instrument = instrument::find(&score.instrument)?.name.get(lang);
    let level = score.level.name();
    let name = format!("{} - {instrument} - {}", score.title, level.get(lang));
    Ok(safe_name(&name, lang))
}

/// Nom de fichier accepté par Windows comme par Linux.
pub fn safe_name(title: &str, lang: Lang) -> String {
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
        text!("Partition", "Score").get(lang).into()
    } else {
        clean.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_fichiers_surs() {
        assert_eq!(safe_name("AC/DC: Live?", Lang::Fr), "AC DC Live");
        assert_eq!(safe_name("../../etc/passwd", Lang::Fr), "etc passwd");
        assert_eq!(safe_name("  \u{0}..  ", Lang::Fr), "Partition");
        assert_eq!(safe_name("?", Lang::En), "Score");
        assert_eq!(safe_name("Là-bas - Flûte", Lang::Fr), "Là-bas - Flûte");
    }

    #[test]
    fn formats_et_pistes_lisibles_par_l_interface() {
        for f in [
            "pdfA4",
            "pdfLetter",
            "pdfA5",
            "pdfLyre",
            "wav",
            "musicXml",
            "midi",
        ] {
            serde_json::from_str::<Format>(&format!("\"{f}\"")).unwrap();
        }
        for t in ["mix", "voice", "backing"] {
            serde_json::from_str::<Track>(&format!("\"{t}\"")).unwrap();
        }
    }
}
