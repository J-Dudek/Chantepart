use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Download,
    Decode,
    Separate,
    Transcribe,
    Instruments,
    Rhythm,
    Lyrics,
}

/// Suivi d'un traitement long : progression et annulation.
pub struct Job<'a> {
    report: &'a (dyn Fn(Stage, f32) + Sync),
    cancel: &'a AtomicBool,
}

impl<'a> Job<'a> {
    pub fn new(report: &'a (dyn Fn(Stage, f32) + Sync), cancel: &'a AtomicBool) -> Self {
        Self { report, cancel }
    }

    /// Signale l'avancement (0 à 1) et échoue si l'utilisateur a annulé.
    pub fn step(&self, stage: Stage, ratio: f32) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        (self.report)(stage, ratio.clamp(0.0, 1.0));
        Ok(())
    }
}
