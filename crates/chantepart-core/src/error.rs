use std::path::PathBuf;

use crate::lang::{Lang, Text};
use crate::text;

pub type Result<T> = std::result::Result<T, Error>;

/// Erreurs du moteur. [`Error::text`] donne ce qui s'affiche à l'utilisateur.
#[derive(Debug)]
pub enum Error {
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    Audio(Text),
    /// Durée maximale, en minutes.
    TooLong(u32),
    Silent,
    NoVoice,
    NoLead,
    OnlySpoken,
    Runtime(Text),
    Inference(String),
    ModelMissing(String),
    Download(Text),
    Checksum(String),
    Project(Text),
    Invalid(Text),
    Export(Text),
    /// Lecture d'une partition : le message est complet.
    Sheet(Text),
    Cancelled,
}

impl Error {
    pub fn file(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::File {
            path: path.into(),
            source,
        }
    }

    /// Message pour l'utilisateur.
    pub fn text(&self) -> Text {
        /// Phrase suivie d'une précision, elle-même traduite.
        fn about(fr: &str, en: &str, detail: &Text) -> Text {
            Text {
                fr: format!("{fr} : {}", detail.fr),
                en: format!("{en}: {}", detail.en),
            }
        }
        match self {
            Self::File { path, source } => {
                let path = path.display();
                text!(
                    "Impossible de lire ou d'écrire « {path} » : {source}",
                    "Cannot read or write “{path}”: {source}"
                )
            }
            Self::Audio(detail) => Text {
                fr: format!(
                    "Ce fichier audio n'a pas pu être lu ({}). Formats acceptés : MP3, WAV, FLAC, \
                     OGG, M4A, AIFF.",
                    detail.fr
                ),
                en: format!(
                    "This audio file could not be read ({}). Supported formats: MP3, WAV, FLAC, \
                     OGG, M4A, AIFF.",
                    detail.en
                ),
            },
            Self::TooLong(minutes) => text!(
                "Ce morceau dépasse la durée maximale de {minutes} minutes.",
                "This song is longer than the {minutes}-minute limit."
            ),
            Self::Silent => text!(
                "Ce fichier ne contient pas de son exploitable.",
                "This file contains no usable sound."
            ),
            Self::NoVoice => text!(
                "Aucun chant n'a été reconnu dans ce morceau.",
                "No singing was found in this song."
            ),
            Self::NoLead => text!(
                "Aucune mélodie d'instrument n'a été reconnue. Si ce projet est ancien, réimportez \
                 le morceau.",
                "No instrumental melody was found. If this is an old project, import the song again."
            ),
            Self::OnlySpoken => text!(
                "Toute la voix est parlée ou rappée : il ne resterait que des silences.",
                "The whole vocal is spoken or rapped: only rests would be left."
            ),
            Self::Runtime(detail) => about(
                "Le moteur d'analyse n'a pas pu démarrer",
                "The analysis engine could not start",
                detail,
            ),
            Self::Inference(detail) => {
                text!(
                    "L'analyse a échoué : {detail}",
                    "The analysis failed: {detail}"
                )
            }
            Self::ModelMissing(name) => text!(
                "Un modèle d'analyse est absent : {name}",
                "An analysis model is missing: {name}"
            ),
            Self::Download(detail) => about("Téléchargement impossible", "Download failed", detail),
            Self::Checksum(file) => text!(
                "Le fichier « {file} » est altéré ou n'est pas la version attendue.",
                "The file “{file}” is damaged or is not the expected version."
            ),
            Self::Project(detail) => about("Projet illisible", "Unreadable project", detail),
            Self::Invalid(detail) => about("Réglage invalide", "Invalid setting", detail),
            Self::Export(detail) => about("Export impossible", "Export failed", detail),
            Self::Sheet(text) => text.clone(),
            Self::Cancelled => text!("Opération annulée.", "Operation cancelled."),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text().get(Lang::default()))
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl<T> From<ort::Error<T>> for Error {
    fn from(e: ort::Error<T>) -> Self {
        Self::Inference(e.to_string())
    }
}
