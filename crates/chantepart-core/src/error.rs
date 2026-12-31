use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

/// Erreurs du moteur. Les messages sont affichés tels quels à l'utilisateur.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Impossible de lire ou d'écrire « {} » : {source}", path.display())]
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "Ce fichier audio n'a pas pu être lu ({0}). Formats acceptés : MP3, WAV, FLAC, OGG, M4A, AIFF."
    )]
    Audio(String),
    #[error("Ce morceau dépasse la durée maximale de {0} minutes.")]
    TooLong(u32),
    #[error("Ce fichier ne contient pas de son exploitable.")]
    Silent,
    #[error("Aucun chant n'a été reconnu dans ce morceau.")]
    NoVoice,
    #[error(
        "Aucune mélodie d'instrument n'a été reconnue. Si ce projet est ancien, réimportez le morceau."
    )]
    NoLead,
    #[error("Toute la voix est parlée ou rappée : il ne resterait que des silences.")]
    OnlySpoken,
    #[error("Le moteur d'analyse n'a pas pu démarrer : {0}")]
    Runtime(String),
    #[error("L'analyse a échoué : {0}")]
    Inference(String),
    #[error("Un modèle d'analyse est absent : {0}")]
    ModelMissing(String),
    #[error("Téléchargement impossible : {0}")]
    Download(String),
    #[error("Le fichier « {0} » est altéré ou n'est pas la version attendue.")]
    Checksum(String),
    #[error("Projet illisible : {0}")]
    Project(String),
    #[error("Réglage invalide : {0}")]
    Invalid(String),
    #[error("Export impossible : {0}")]
    Export(String),
    /// Lecture d'une partition : le message est complet.
    #[error("{0}")]
    Sheet(String),
    #[error("Opération annulée.")]
    Cancelled,
}

impl Error {
    pub fn file(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::File {
            path: path.into(),
            source,
        }
    }
}

impl<T> From<ort::Error<T>> for Error {
    fn from(e: ort::Error<T>) -> Self {
        Self::Inference(e.to_string())
    }
}
