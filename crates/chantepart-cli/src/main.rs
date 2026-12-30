//! Chantepart en ligne de commande : du fichier audio à la partition.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use chantepart_core::arrange::{Follow, Options, Spoken, arrange};
use chantepart_core::instrument::{self, Level};
use chantepart_core::models::Models;
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::{Project, write_atomic};
use chantepart_core::rhythm::RhythmOptions;
use chantepart_core::{Error, Result, analysis, audio, init_runtime, midi, musicxml};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(version, about = "Du chant enregistré à la partition")]
struct Cli {
    /// Dossier des modèles d'analyse.
    #[arg(
        long,
        env = "CHANTEPART_MODELS",
        default_value = "models",
        global = true
    )]
    models: PathBuf,
    /// Bibliothèque ONNX Runtime (.so ou .dll).
    #[arg(long, env = "ORT_DYLIB_PATH", default_value = default_library(), global = true)]
    onnxruntime: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les instruments disponibles.
    Instruments,
    /// Télécharge les modèles d'analyse.
    Install,
    /// Analyse un morceau, ou reprend un projet, et écrit ses partitions.
    Convert {
        /// Fichier audio ou projet .chantepart.
        input: PathBuf,
        /// Dossier de sortie.
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        #[arg(short, long, default_value = "clarinette-sib")]
        instrument: String,
        /// Niveau voulu ; les trois par défaut.
        #[arg(short, long)]
        level: Option<LevelArg>,
        /// Garde la tonalité de l'enregistrement.
        #[arg(long)]
        keep_key: bool,
        /// Le fichier ne contient qu'une voix : pas de séparation.
        #[arg(long)]
        solo: bool,
        /// Écrit aussi la voix isolée en WAV.
        #[arg(long)]
        voice: bool,
        /// Écrit la mélodie des instruments plutôt que celle de la voix.
        #[arg(long)]
        instruments: bool,
        /// Écriture des passages parlés ou rappés.
        #[arg(long, default_value = "rythme")]
        parle: SpokenArg,
        /// Impose le tempo.
        #[arg(long)]
        tempo: Option<f32>,
        /// Impose le nombre de temps par mesure.
        #[arg(long, value_parser = clap::value_parser!(u8).range(2..=4))]
        meter: Option<u8>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum LevelArg {
    Debutant,
    Intermediaire,
    Expert,
}

#[derive(Clone, Copy, ValueEnum)]
enum SpokenArg {
    Rythme,
    Silence,
    Intonation,
}

fn default_library() -> &'static str {
    if cfg!(windows) {
        "onnxruntime.dll"
    } else {
        "libonnxruntime.so"
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erreur : {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let cancel = AtomicBool::new(false);
    let report = |stage: Stage, ratio: f32| {
        let name = match stage {
            Stage::Download => "Téléchargement",
            Stage::Decode => "Lecture",
            Stage::Separate => "Isolation de la voix",
            Stage::Transcribe => "Transcription",
            Stage::Instruments => "Écoute des instruments",
            Stage::Rhythm => "Rythme",
        };
        eprint!("\r{name:<22}{:>4.0} %", ratio * 100.0);
        if ratio >= 1.0 {
            eprintln!();
        }
    };
    let job = Job::new(&report, &cancel);
    let models = Models::new(&cli.models);

    match cli.command {
        Command::Instruments => {
            for i in instrument::all() {
                println!("{:<22}{}", i.id, i.name);
            }
            Ok(())
        }
        Command::Install => models.install(&job),
        Command::Convert {
            input,
            output,
            instrument,
            level,
            keep_key,
            solo,
            voice,
            parle,
            instruments,
            tempo,
            meter,
        } => {
            instrument::find(&instrument)?;
            std::fs::create_dir_all(&output).map_err(|e| Error::file(&output, e))?;
            let stem = input
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let project = if input.extension().is_some_and(|e| e == "chantepart") {
                Project::load(&input)?
            } else {
                if let Some(model) = models.missing().first() {
                    return Err(Error::ModelMissing(format!(
                        "{} (lancez « chantepart-cli install »)",
                        model.name
                    )));
                }
                init_runtime(&cli.onnxruntime)?;
                let outcome = analysis::analyse(&input, &models, solo, &job)?;
                if voice {
                    let wav = audio::wav(audio::SAMPLE_RATE, 1, &outcome.voice);
                    write_atomic(&output.join(format!("{stem}-voix.wav")), &wav)?;
                }
                let project = Project::new(outcome.analysis);
                project.save(&output.join(format!("{stem}.chantepart")))?;
                project
            };
            let levels = match level {
                None => Level::ALL.to_vec(),
                Some(LevelArg::Debutant) => vec![Level::Beginner],
                Some(LevelArg::Intermediaire) => vec![Level::Intermediate],
                Some(LevelArg::Expert) => vec![Level::Expert],
            };
            for level in levels {
                let score = arrange(
                    &project.analysis,
                    &Options {
                        instrument: instrument.clone(),
                        level,
                        keep_key,
                        octave: 0,
                        rhythm: RhythmOptions {
                            tempo,
                            meter,
                            downbeat_shift: 0,
                        },
                        spoken: match parle {
                            SpokenArg::Rythme => Spoken::Rhythm,
                            SpokenArg::Silence => Spoken::Rest,
                            SpokenArg::Intonation => Spoken::Pitch,
                        },
                        follow: if instruments {
                            Follow::Instruments
                        } else {
                            Follow::Voice
                        },
                    },
                )?;
                println!(
                    "{} : {}, {}/4, {} à la noire, {} notes",
                    level.name(),
                    score.key_name,
                    score.meter,
                    score.tempo,
                    score.notes.len()
                );
                for notice in &score.notices {
                    println!("  {notice}");
                }
                let suffix = level.name().to_lowercase().replace('é', "e");
                let base = output.join(format!("{stem}-{instrument}-{suffix}"));
                write_atomic(
                    &base.with_extension("musicxml"),
                    musicxml::export(&score)?.as_bytes(),
                )?;
                write_atomic(&base.with_extension("mid"), &midi::export(&score)?)?;
            }
            Ok(())
        }
    }
}
