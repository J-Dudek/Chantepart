//! Commandes des partitions importées : lecture, correction, écoute et export.

use chantepart_core::instrument::{self, Instrument};
use chantepart_core::models::ModelInfo;
use chantepart_core::pdf::{self, Paper};
use chantepart_core::project::write_atomic;
use chantepart_core::{Error, audio as sound, perform};
use chantepart_sheets::check::Issue;
use chantepart_sheets::play::{self, Performance};
use chantepart_sheets::sheet::{self, Part};
use chantepart_sheets::simplify::{self, Wish};
use chantepart_sheets::xml;
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};

use crate::commands::{Answer, blocking, choose_folder, choose_path, heavy, pcm, safe_name, text};
use crate::recovery::Parts;
use crate::state::{AppState, PROJECT_EXTENSION, ScoreSession};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreView {
    parts: Vec<Part>,
    /// Nombre de pages de l'original.
    pages: usize,
    notices: Vec<String>,
    saved: bool,
    dirty: bool,
    settings: serde_json::Value,
    perform_rate: u32,
}

impl ScoreView {
    pub fn new(score: &ScoreSession) -> Self {
        let sheet = &score.sheet;
        Self {
            parts: sheet.parts.clone(),
            pages: sheet.pages.len(),
            notices: sheet.notices.clone(),
            saved: score.path.is_some(),
            dirty: score.dirty,
            settings: sheet.settings.clone(),
            perform_rate: perform::RATE,
        }
    }
}

/// Installe le moteur de lecture. Rend ce qui manque encore.
#[tauri::command]
pub async fn install_engine(app: AppHandle) -> Answer<Vec<ModelInfo>> {
    heavy(app, |_, state, job| {
        state.engine.install(job)?;
        Ok(state.engine.missing())
    })
    .await
}

/// Page de l'original, en JPEG.
#[tauri::command]
pub async fn original_page(state: State<'_, AppState>, page: usize) -> Answer<Response> {
    let inner = state.lock();
    let pages = inner.score.as_ref().map(|s| &s.sheet.pages);
    let data = pages
        .and_then(|p| p.get(page))
        .ok_or("Cette page n'existe pas.")?;
    Ok(Response::new(data.clone()))
}

/// Retient les parties corrigées, pour les retrouver après un arrêt.
#[tauri::command]
pub async fn remember_parts(
    state: State<'_, AppState>,
    parts: Vec<Part>,
    settings: serde_json::Value,
) -> Answer<()> {
    let draft = {
        let mut inner = state.lock();
        let Some(score) = &mut inner.score else {
            return Ok(());
        };
        let project = score.path.clone();
        let draft = Parts {
            parts,
            settings,
            project,
        };
        draft.apply(score);
        Parts::of(score)
    };
    state.recovery.note_parts(&draft).map_err(text)
}

/// Enregistre la partition. Rend `false` si l'utilisateur a renoncé.
#[tauri::command]
pub async fn save_parts(
    app: AppHandle,
    parts: Vec<Part>,
    settings: serde_json::Value,
    choose: bool,
) -> Answer<bool> {
    let title = parts.first().ok_or("Il n'y a rien à enregistrer.")?;
    let name = format!("{}.{PROJECT_EXTENSION}", safe_name(&title.title));
    let known = {
        let state = app.state::<AppState>();
        let inner = state.lock();
        let score = inner.score.as_ref().ok_or("Aucune partition ouverte.")?;
        score.path.clone()
    };
    let path = match known.filter(|_| !choose) {
        Some(path) => path,
        None => match choose_path(&app, name, "Projet Chantepart", PROJECT_EXTENSION).await? {
            Some(path) => path,
            None => return Ok(false),
        },
    };
    blocking(move || {
        let state = app.state::<AppState>();
        let mut inner = state.lock();
        let score = inner.score.as_mut().ok_or("Aucune partition ouverte.")?;
        score.sheet.parts = parts;
        score.sheet.settings = settings;
        score.sheet.save(&path).map_err(text)?;
        score.path = Some(path);
        score.dirty = false;
        state.recovery.forget();
        Ok(true)
    })
    .await?
}

/// Réécrit une partie pour un autre instrument ou un autre niveau.
#[tauri::command]
pub async fn version(part: Part, wish: Wish) -> Answer<Part> {
    blocking(move || simplify::version(&part, &wish))
        .await?
        .map_err(text)
}

/// Contrôle une partie corrigée.
#[tauri::command]
pub async fn inspect(xml: String) -> Answer<Vec<Issue>> {
    blocking(move || sheet::inspect(&xml)).await?.map_err(text)
}

/// Façon de jouer une partie.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    xml: String,
    instrument: Option<String>,
    /// Remplace le tempo écrit.
    tempo: Option<f64>,
    speed: f64,
}

impl Playing {
    fn interpret(&self) -> Result<(Performance, &'static Instrument), Error> {
        // Une partie dont l'instrument est inconnu s'entend comme elle est écrite.
        let id = match self.instrument.as_deref() {
            Some(id) => id,
            None if self.xml.contains("<sign>F</sign>") => "trombone",
            None => "flute",
        };
        let instrument = instrument::find(id)?;
        let score = xml::parse(&self.xml)?;
        let performance =
            play::interpret(&score, instrument.transposition, self.tempo, self.speed)?;
        Ok((performance, instrument))
    }
}

/// Instants des notes et des mesures, reprises déroulées.
#[tauri::command]
pub async fn follow_part(playing: Playing) -> Answer<Performance> {
    blocking(move || Ok(playing.interpret()?.0))
        .await?
        .map_err(text)
}

/// La partie jouée par l'instrument : PCM 16 bits, stéréo.
#[tauri::command]
pub async fn perform_part(playing: Playing) -> Answer<Response> {
    blocking(move || {
        let (performance, instrument) = playing.interpret()?;
        let samples: Vec<i16> = performance
            .sound(instrument)?
            .iter()
            .map(|s| (s * 32_767.0) as i16)
            .collect();
        Ok::<_, Error>(pcm(&samples))
    })
    .await?
    .map_err(text)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Pdf,
    MusicXml,
    Midi,
    Wav,
}

impl Format {
    fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Pdf => ("PDF", "pdf"),
            Self::MusicXml => ("MusicXML", "musicxml"),
            Self::Midi => ("MIDI", "mid"),
            Self::Wav => ("Son", "wav"),
        }
    }
}

/// Partie à exporter, avec ses pages gravées pour un PDF.
#[derive(Deserialize)]
pub struct Output {
    part: Part,
    #[serde(default)]
    pages: Vec<String>,
}

impl Output {
    fn name(&self) -> String {
        let Part { title, label, .. } = &self.part;
        let title = if title.is_empty() { "Partition" } else { title };
        safe_name(&format!("{title} - {label}"))
    }

    fn data(&self, format: Format, paper: Paper) -> Result<Vec<u8>, Error> {
        let playing = || Playing {
            xml: self.part.xml.clone(),
            instrument: self.part.instrument.clone(),
            tempo: None,
            speed: 1.0,
        };
        match format {
            Format::Pdf => pdf::export(&self.pages, paper, &self.part.title),
            Format::MusicXml => sheet::export(&self.part).map(String::into_bytes),
            Format::Midi => {
                let playing = playing();
                let (performance, instrument) = playing.interpret()?;
                performance.midi(instrument)
            }
            Format::Wav => {
                let playing = playing();
                let (performance, instrument) = playing.interpret()?;
                let samples = performance.sound(instrument)?;
                Ok(sound::wav(perform::RATE, 2, &samples))
            }
        }
    }
}

/// Exporte une partie, ou plusieurs dans un dossier. Rend le nom du fichier ou du dossier.
#[tauri::command]
pub async fn export_scores(
    app: AppHandle,
    outputs: Vec<Output>,
    format: Format,
    paper: Paper,
) -> Answer<Option<String>> {
    let (label, extension) = format.file();
    let target = if let [only] = outputs.as_slice() {
        let name = format!("{}.{extension}", only.name());
        choose_path(&app, name, label, extension).await?
    } else {
        blocking(move || choose_folder(&app)).await?
    };
    let Some(target) = target else {
        return Ok(None);
    };
    blocking(move || {
        if let [only] = outputs.as_slice() {
            write_atomic(&target, &only.data(format, paper)?)?;
        } else {
            let names = distinct(outputs.iter().map(Output::name).collect());
            for (output, name) in outputs.iter().zip(names) {
                let data = output.data(format, paper)?;
                write_atomic(&target.join(format!("{name}.{extension}")), &data)?;
            }
        }
        let name = target.file_name().unwrap_or(target.as_os_str());
        Ok(Some(name.to_string_lossy().into_owned()))
    })
    .await?
    .map_err(text)
}

/// Numérote les noms qui se répètent : aucun fichier n'en remplace un autre.
fn distinct(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let taken = |n: &str| out.iter().any(|o| o.to_lowercase() == n.to_lowercase());
        let free = (1..)
            .map(|i| match i {
                1 => name.clone(),
                _ => format!("{name} ({i})"),
            })
            .find(|n| !taken(n))
            .unwrap_or_default();
        out.push(free);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_distincts() {
        let names = ["Marche", "marche", "Valse", "Marche"].map(str::to_owned);
        assert_eq!(
            distinct(names.to_vec()),
            ["Marche", "marche (2)", "Valse", "Marche (3)"]
        );
    }

    #[test]
    fn exporte_sous_toutes_les_formes() {
        const SCORE: &str = "<score-partwise version=\"4.0\"><part-list><score-part id=\"P1\">\
            <part-name>Trompette</part-name></score-part></part-list><part id=\"P1\">\
            <measure number=\"1\"><attributes><divisions>1</divisions></attributes>\
            <note><pitch><step>C</step><octave>5</octave></pitch>\
            <duration>4</duration><voice>1</voice><type>whole</type></note></measure></part></score-partwise>";
        let part = sheet::import(SCORE.as_bytes(), "a.xml")
            .unwrap()
            .parts
            .remove(0);
        let output = Output {
            part,
            pages: vec![
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"148\" height=\"210\"/>".into(),
            ],
        };
        assert_eq!(output.name(), "A - Trompette");
        for (name, start) in [
            ("pdf", b"%PDF".as_slice()),
            ("musicXml", b"<?xml"),
            ("midi", b"MThd"),
            ("wav", b"RIFF"),
        ] {
            let format: Format = serde_json::from_str(&format!("\"{name}\"")).unwrap();
            assert!(output.data(format, Paper::A5).unwrap().starts_with(start));
        }
    }
}
