//! Commandes de la bibliothèque.

use std::path::PathBuf;

use chantepart_core::arrange::Arrangement;
use chantepart_core::musicxml::{self, View};
use chantepart_core::{Error, text};
use chantepart_sheets::library::{Library, Piece};
use chantepart_sheets::sheet::{self, Part, Sheet};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::commands::{Opened, blocking, pick_folder, pick_musicxml, safe_name, show};
use crate::failure::{Answer, Failure, no_score};
use crate::paths;
use crate::preferences::Player;
use crate::recovery::Work;
use crate::state::{AppState, ScoreSession};

/// Ce que contient la bibliothèque.
#[derive(Serialize)]
pub struct Shelf {
    folder: String,
    pieces: Vec<Piece>,
}

fn library(app: &AppHandle) -> Library {
    let chosen = app.state::<AppState>().preferences.read().library;
    Library::new(chosen.unwrap_or_else(|| paths::library_dir(app)))
}

fn shelf(library: &Library) -> Answer<Shelf> {
    Ok(Shelf {
        folder: library.dir().to_string_lossy().into_owned(),
        pieces: library.pieces()?,
    })
}

/// Travaille sur la bibliothèque, puis rend ce qu'elle contient.
async fn with_library(
    app: AppHandle,
    work: impl FnOnce(&AppState, &Library) -> Answer<()> + Send + 'static,
) -> Answer<Shelf> {
    blocking(move || {
        let library = library(&app);
        work(&app.state::<AppState>(), &library)?;
        shelf(&library)
    })
    .await?
}

#[tauri::command]
pub async fn open_library(app: AppHandle) -> Answer<Shelf> {
    with_library(app, |_, _| Ok(())).await
}

/// Change le dossier de la bibliothèque. Rend rien si l'utilisateur a renoncé.
#[tauri::command]
pub async fn choose_library(app: AppHandle) -> Answer<Option<Shelf>> {
    let asker = app.clone();
    let folder = blocking(move || {
        let current = library(&asker).dir().to_path_buf();
        let title = text!("Dossier de la bibliothèque", "Library folder");
        pick_folder(&asker, title, current.is_dir().then_some(current))
    })
    .await?;
    let Some(folder) = folder else {
        return Ok(None);
    };
    app.state::<AppState>()
        .preferences
        .change(|c| c.library = Some(folder));
    open_library(app).await.map(Some)
}

/// Instrument et pupitre du musicien ; rien pour les oublier.
#[tauri::command]
pub async fn set_player(state: State<'_, AppState>, player: Option<Player>) -> Answer<()> {
    state.preferences.change(|c| c.player = player);
    Ok(())
}

fn load(library: &Library, file: &str) -> Answer<(PathBuf, Sheet)> {
    let path = library.path(file)?;
    let sheet = Sheet::load(&path)?.ok_or_else(|| {
        text!(
            "Ce fichier n'est pas une partition.",
            "This file is not a score."
        )
    })?;
    Ok((path, sheet))
}

/// Ouvre un morceau, pour le corriger ou le mettre en page.
#[tauri::command]
pub async fn open_piece(app: AppHandle, file: String) -> Answer<Opened> {
    blocking(move || {
        let (path, sheet) = load(&library(&app), &file)?;
        let state = app.state::<AppState>();
        state.recovery.forget();
        let score = ScoreSession {
            sheet,
            path: Some(path),
            dirty: false,
        };
        Ok(show(&state, Work::Score(score)))
    })
    .await?
}

/// Parties d'un morceau et sa mise en page, pour les graver.
#[derive(Serialize)]
pub struct Contents {
    parts: Vec<Part>,
    settings: serde_json::Value,
}

#[tauri::command]
pub async fn piece_parts(app: AppHandle, file: String) -> Answer<Contents> {
    blocking(move || {
        let (_, sheet) = load(&library(&app), &file)?;
        Ok(Contents {
            parts: sheet.parts,
            settings: sheet.settings,
        })
    })
    .await?
}

/// Range la partition ouverte : dans un nouveau morceau, qui devient son fichier, ou avec les
/// parties d'un morceau déjà présent.
#[tauri::command]
pub async fn shelve_parts(
    app: AppHandle,
    parts: Vec<Part>,
    settings: serde_json::Value,
    into: Option<String>,
) -> Answer<Shelf> {
    with_library(app, move |state, library| {
        let mut inner = state.lock();
        let score = inner.score.as_mut().ok_or_else(no_score)?;
        score.sheet.parts = parts;
        score.sheet.settings = settings;
        let title = score.sheet.parts.first().map(|p| p.title.clone());
        let name = safe_name(&title.unwrap_or_default(), state.lang());
        let file = library.add(&score.sheet, into.as_deref(), &name)?;
        if into.is_none() {
            score.path = Some(library.path(&file)?);
        }
        score.dirty = false;
        state.recovery.forget();
        Ok(())
    })
    .await
}

/// Range la partition tirée d'un morceau enregistré.
#[tauri::command]
pub async fn shelve_song(
    app: AppHandle,
    score: Arrangement,
    view: View,
    into: Option<String>,
) -> Answer<Shelf> {
    with_library(app, move |state, library| {
        let lang = state.lang();
        let written = musicxml::export(&score, &view, lang)?;
        let sheet = sheet::import(written.xml.as_bytes(), &score.title)?;
        library.add(&sheet, into.as_deref(), &safe_name(&score.title, lang))?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn remove_piece(app: AppHandle, file: String) -> Answer<Shelf> {
    with_library(app, move |_, library| Ok(library.remove(&file)?)).await
}

/// Remplace la musique d'une partie par un fichier MusicXML corrigé ailleurs. Rend rien si
/// l'utilisateur a renoncé.
#[tauri::command]
pub async fn replace_part(app: AppHandle, part: Part) -> Answer<Option<Part>> {
    blocking(move || {
        let title = text!("Ouvrir la partie corrigée", "Open the corrected part");
        let Some(path) = pick_musicxml(&app, title) else {
            return Ok(None);
        };
        let data = std::fs::read(&path).map_err(|e| Error::file(&path, e))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        sheet::replace(&part, &data, &name)
            .map(Some)
            .map_err(Failure::from)
    })
    .await?
}
