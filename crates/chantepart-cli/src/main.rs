//! Chantepart en ligne de commande : d'un enregistrement ou d'une photo à la partition.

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
use chantepart_core::{
    Error, Lang, Result, Text, analysis, audio, init_runtime, midi, musicxml, perform, text,
};
use chantepart_sheets::engine::Engine;
use chantepart_sheets::sheet;
use chantepart_sheets::simplify::{self, Wish};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(version, about = "D'un morceau ou d'une photo à la partition")]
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
    /// Dossier du moteur de lecture des partitions.
    #[arg(
        long,
        env = "CHANTEPART_LECTURE",
        default_value = "lecture",
        global = true
    )]
    lecture: PathBuf,
    /// Langue des messages et des partitions ; celle du système par défaut.
    #[arg(long, global = true)]
    langue: Option<LangArg>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les instruments disponibles.
    Instruments,
    /// Télécharge les modèles d'analyse.
    Install,
    /// Lit une partition (PDF, photos, scans ou MusicXML) et l'écrit en MusicXML.
    Lire {
        /// Pages de la partition, dans l'ordre.
        #[arg(required = true)]
        pages: Vec<PathBuf>,
        /// Dossier de sortie.
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        /// Transpose chaque partie pour cet instrument.
        #[arg(short, long)]
        instrument: Option<String>,
        /// Simplifie la mélodie pour ce niveau.
        #[arg(short, long)]
        level: Option<LevelArg>,
        /// Écrit aussi les pages remises à plat, en JPEG.
        #[arg(long)]
        originaux: bool,
    },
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
enum LangArg {
    Fr,
    En,
}

impl From<LangArg> for Lang {
    fn from(lang: LangArg) -> Self {
        match lang {
            LangArg::Fr => Self::Fr,
            LangArg::En => Self::En,
        }
    }
}

/// Langue annoncée par le système. Windows n'en dit rien : c'est alors le français.
fn system_language() -> Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .map_or(Lang::default(), |locale| Lang::of(&locale))
}

#[derive(Clone, Copy, ValueEnum)]
enum LevelArg {
    Debutant,
    Intermediaire,
    Expert,
}

impl From<LevelArg> for Level {
    fn from(level: LevelArg) -> Self {
        match level {
            LevelArg::Debutant => Self::Beginner,
            LevelArg::Intermediaire => Self::Intermediate,
            LevelArg::Expert => Self::Expert,
        }
    }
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
    let cli = Cli::parse();
    let lang = cli.langue.map_or_else(system_language, Into::into);
    match run(cli, lang) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let Text { fr, en } = e.text();
            let message = Text {
                fr: format!("Erreur : {fr}"),
                en: format!("Error: {en}"),
            };
            eprintln!("{}", message.get(lang));
            ExitCode::FAILURE
        }
    }
}

/// Nom d'une étape, pendant qu'elle avance.
fn stage_name(stage: Stage) -> Text<&'static str> {
    let (fr, en) = match stage {
        Stage::Download => ("Téléchargement", "Download"),
        Stage::Decode => ("Lecture", "Reading"),
        Stage::Separate => ("Isolation de la voix", "Voice separation"),
        Stage::Transcribe => ("Transcription", "Transcription"),
        Stage::Instruments => ("Écoute des instruments", "Instrument listening"),
        Stage::Rhythm => ("Rythme", "Rhythm"),
        Stage::Lyrics => ("Paroles", "Lyrics"),
        Stage::Clean => ("Nettoyage des pages", "Page cleaning"),
        Stage::Read => ("Lecture des notes", "Note reading"),
        Stage::Reread => ("Relecture", "Second reading"),
        Stage::Check => ("Vérification", "Checking"),
        Stage::Install => ("Installation", "Installation"),
    };
    Text { fr, en }
}

fn run(cli: Cli, lang: Lang) -> Result<()> {
    let cancel = AtomicBool::new(false);
    let report = |stage: Stage, ratio: f32| {
        let name = stage_name(stage);
        let name = name.get(lang);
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
                println!("{:<22}{}", i.id, i.name.get(lang));
            }
            Ok(())
        }
        Command::Install => models.install(&job),
        Command::Lire {
            pages,
            output,
            instrument,
            level,
            originaux,
        } => {
            let engine = Engine::new(&cli.lecture);
            if !pages.first().is_some_and(|p| sheet::is_musicxml(p)) && !engine.missing().is_empty()
            {
                engine.install(&job)?;
            }
            std::fs::create_dir_all(&output).map_err(|e| Error::file(&output, e))?;
            let read = sheet::open(&pages, &engine, &job)?;
            for notice in &read.notices {
                println!("{}", notice.get(lang));
            }
            for (i, part) in read.parts.iter().enumerate() {
                let part = if instrument.is_some() || level.is_some() {
                    let own = part.instrument.clone().unwrap_or_default();
                    let wish = Wish {
                        instrument: instrument.clone().unwrap_or(own),
                        level: level.map(Into::into),
                        ..Wish::default()
                    };
                    &simplify::version(part, &wish, lang)?
                } else {
                    part
                };
                let (rank, title) = (i + 1, &part.title);
                let heading = text!("{rank}. « {title} »", "{rank}. “{title}”");
                println!("{}, {}", heading.get(lang), part.label);
                for issue in &part.issues {
                    let place = issue
                        .measure
                        .map(|m| text!("mesure {m} : ", "measure {m}: "));
                    let done = match issue.fixed {
                        true => text!(" (réparé)", " (fixed)"),
                        false => Text::default(),
                    };
                    println!(
                        "   {}{}{}",
                        place.unwrap_or_default().get(lang),
                        issue.text.get(lang),
                        done.get(lang)
                    );
                }
                let file = output.join(format!("partie-{}.musicxml", i + 1));
                write_atomic(&file, sheet::export(part, lang)?.as_bytes())?;
            }
            if originaux {
                for (i, page) in read.pages.iter().enumerate() {
                    write_atomic(&output.join(format!("page-{}.jpg", i + 1)), page)?;
                }
            }
            Ok(())
        }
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
                        "{} (chantepart-cli install)",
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
                Some(level) => vec![level.into()],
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
                let (beats, unit) = score.time().signature();
                let (tempo, count) = (score.tempo, score.notes.len());
                let (key, name) = (&score.key_name, level.name());
                let beat = match score.compound {
                    true => text!("noire pointée", "dotted quarter note"),
                    false => text!("noire", "quarter note"),
                };
                let summary = Text {
                    fr: format!(
                        "{} : {}, {beats}/{unit}, {tempo} à la {}, {count} notes",
                        name.fr, key.fr, beat.fr
                    ),
                    en: format!(
                        "{}: {}, {beats}/{unit}, {} = {tempo}, {count} notes",
                        name.en, key.en, beat.en
                    ),
                };
                println!("{}", summary.get(lang));
                for notice in &score.notices {
                    println!("  {}", notice.get(lang));
                }
                // Les noms des fichiers ne dépendent pas de la langue : un script peut compter dessus.
                let suffix = level.name().fr.to_lowercase().replace('é', "e");
                let base = output.join(format!("{stem}-{instrument}-{suffix}"));
                write_atomic(
                    &base.with_extension("musicxml"),
                    musicxml::export(&score, &view, lang)?.xml.as_bytes(),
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
