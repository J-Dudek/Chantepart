//! Chantepart en ligne de commande : du fichier audio à la partition.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use chantepart_core::arrange::{Follow, Options, Spoken, arrange};
use chantepart_core::instrument::{self, Level};
use chantepart_core::lyrics::Listener;
use chantepart_core::models::Models;
use chantepart_core::musicxml::{Chords, View};
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::{Project, write_atomic};
use chantepart_core::rhythm::RhythmOptions;
use chantepart_core::{Error, Result, analysis, audio, init_runtime, midi, musicxml, perform};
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
        /// Joue chaque partition avec le son de l'instrument, en WAV.
        #[arg(long)]
        son: bool,
        /// Écrit aussi la voix isolée en WAV.
        #[arg(long)]
        voice: bool,
        /// Écrit la mélodie des instruments plutôt que celle de la voix.
        #[arg(long)]
        instruments: bool,
        /// Écriture des passages parlés ou rappés.
        #[arg(long, default_value = "melodie")]
        parle: SpokenArg,
        /// Impose le tempo.
        #[arg(long)]
        tempo: Option<f32>,
        /// Impose la mesure.
        #[arg(long, value_parser = ["2/4", "3/4", "4/4", "6/8", "9/8", "12/8"])]
        meter: Option<String>,
        /// Écrit les accords au-dessus de la portée.
        #[arg(long, default_value = "aucun")]
        accords: ChordsArg,
        /// Écrit une seule fois les passages répétés, entre barres de reprise.
        #[arg(long)]
        reprises: bool,
        /// Reconnaît les paroles (télécharge un modèle de 490 Mo la première fois).
        #[arg(long)]
        paroles: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum LevelArg {
    Debutant,
    Intermediaire,
    Expert,
}

#[derive(Clone, Copy, ValueEnum)]
enum ChordsArg {
    Aucun,
    /// Dans le ton de l'instrument.
    Instrument,
    /// En sons réels, pour un piano ou une guitare.
    Reels,
}

#[derive(Clone, Copy, ValueEnum)]
enum SpokenArg {
    /// Une mélodie tirée de l'intonation et des accords.
    Melodie,
    Rythme,
    Silence,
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
            Stage::Lyrics => "Paroles",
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
            son,
            voice,
            parle,
            instruments,
            tempo,
            meter,
            accords,
            reprises,
            paroles,
        } => {
            let (meter, compound) = match meter.as_deref().and_then(|m| m.split_once('/')) {
                Some((beats, "8")) => (beats.parse::<u8>().ok().map(|b| b / 3), Some(true)),
                Some((beats, _)) => (beats.parse().ok(), Some(false)),
                None => (None, None),
            };
            let view = View {
                chords: match accords {
                    ChordsArg::Aucun => Chords::None,
                    ChordsArg::Instrument => Chords::Instrument,
                    ChordsArg::Reels => Chords::Concert,
                },
                repeats: reprises,
                lyrics: true,
            };
            instrument::find(&instrument)?;
            std::fs::create_dir_all(&output).map_err(|e| Error::file(&output, e))?;
            let stem = input
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let project = if input.extension().is_some_and(|e| e == "chantepart") {
                Project::load(&input)?.0
            } else {
                if let Some(model) = models.missing().first() {
                    return Err(Error::ModelMissing(format!(
                        "{} (lancez « chantepart-cli install »)",
                        model.name
                    )));
                }
                init_runtime(&cli.onnxruntime)?;
                let mut outcome = analysis::analyse(&input, &models, solo, &job)?;
                if paroles {
                    if !models.has_lyrics() {
                        models.install_lyrics(&job)?;
                    }
                    outcome.analysis.words = Listener::load(&models.lyrics())?.words(
                        &outcome.voice,
                        audio::SAMPLE_RATE,
                        &job,
                    )?;
                }
                if voice {
                    let wav = audio::wav(audio::SAMPLE_RATE, 1, &outcome.voice);
                    write_atomic(&output.join(format!("{stem}-voix.wav")), &wav)?;
                }
                let project = Project::new(outcome.analysis);
                project.save(&output.join(format!("{stem}.chantepart")), None)?;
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
                            compound,
                        },
                        spoken: match parle {
                            SpokenArg::Melodie => Spoken::Melody,
                            SpokenArg::Rythme => Spoken::Rhythm,
                            SpokenArg::Silence => Spoken::Rest,
                        },
                        follow: if instruments {
                            Follow::Instruments
                        } else {
                            Follow::Voice
                        },
                        shift: None,
                    },
                    &project.patches,
                )?;
                println!(
                    "{} : {}, {}/{}, {} à la {}, {} notes",
                    level.name(),
                    score.key_name,
                    score.time().signature().0,
                    score.time().signature().1,
                    score.tempo,
                    if score.compound {
                        "noire pointée"
                    } else {
                        "noire"
                    },
                    score.notes.len()
                );
                for notice in &score.notices {
                    println!("  {notice}");
                }
                let suffix = level.name().to_lowercase().replace('é', "e");
                let base = output.join(format!("{stem}-{instrument}-{suffix}"));
                write_atomic(
                    &base.with_extension("musicxml"),
                    musicxml::export(&score, &view)?.xml.as_bytes(),
                )?;
                write_atomic(&base.with_extension("mid"), &midi::export(&score)?)?;
                if son {
                    let wav = audio::wav(perform::RATE, 2, &perform::perform(&score, 1.0)?);
                    write_atomic(&base.with_extension("wav"), &wav)?;
                }
            }
            Ok(())
        }
    }
}
