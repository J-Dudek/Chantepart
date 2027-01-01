//! Moteur de Chantepart : du chant enregistré à la partition.
//!
//! Chaîne de traitement :
//! 1. [`audio`] décode le fichier et le ramène à 44,1 kHz stéréo ;
//! 2. [`separation`] isole la voix ;
//! 3. [`transcription`] transforme la voix en notes ;
//!    et [`spoken`] repère les passages parlés ou rappés ;
//!    [`lead`] relève aussi la mélodie des instruments ;
//! 4. [`rhythm`] retrouve la pulsation et les mesures ;
//! 5. [`arrange`] adapte la mélodie à un instrument et à un niveau ;
//! 6. [`musicxml`], [`midi`] et [`pdf`] exportent le résultat.

mod adpcm;
pub mod analysis;
pub mod arrange;
pub mod audio;
pub mod chords;
mod dsp;
pub mod error;
pub mod instrument;
pub mod key;
pub mod lang;
pub mod lead;
pub mod lyrics;
pub mod midi;
pub mod models;
pub mod musicxml;
pub mod notation;
mod parlando;
pub mod patch;
pub mod pdf;
pub mod perform;
pub mod progress;
pub mod project;
mod repeats;
pub mod rhythm;
mod runtime;
pub mod separation;
pub mod spoken;
pub mod transcription;

pub use error::{Error, Result};
pub use lang::{Lang, Text};
pub use runtime::init as init_runtime;
