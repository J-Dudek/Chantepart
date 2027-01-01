use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::session::{
    Session,
    builder::{GraphOptimizationLevel, SessionBuilder},
};

use crate::{Error, Result, Text, text};

static STATE: OnceLock<std::result::Result<Environment, Text>> = OnceLock::new();

/// Charge ONNX Runtime depuis `library`. Sans effet après le premier appel réussi.
pub fn init(library: &Path) -> Result<()> {
    STATE
        .get_or_init(|| {
            if !library.is_file() {
                let library = library.display();
                return Err(text!(
                    "{library} est introuvable",
                    "{library} was not found"
                ));
            }
            ort::init_from(library)
                .map_err(Text::raw)?
                .with_name("chantepart")
                .with_telemetry(false)
                .build()
                .map_err(Text::raw)
        })
        .as_ref()
        .map(|_| ())
        .map_err(|e| Error::Runtime(e.clone()))
}

pub(crate) fn session(model: &Path) -> Result<Session> {
    Ok(builder()?.commit_from_file(model)?)
}

/// Session à partir d'un modèle livré dans l'exécutable.
pub(crate) fn session_from(model: &[u8]) -> Result<Session> {
    Ok(builder()?.commit_from_memory(model)?)
}

fn builder() -> Result<SessionBuilder> {
    let Some(Ok(environment)) = STATE.get() else {
        return Err(Error::Runtime(text!(
            "moteur non initialisé",
            "engine not initialized"
        )));
    };
    // Tous les cœurs, en en gardant un peu pour l'interface sur les machines qui en ont assez.
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    Ok(Session::builder(environment)?
        .with_optimization_level(GraphOptimizationLevel::All)?
        // Le plan mémoire double l'occupation pour aucun gain de vitesse mesurable.
        .with_memory_pattern(false)?
        .with_intra_threads(cores - cores / 8)?)
}
