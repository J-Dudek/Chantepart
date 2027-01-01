//! Reconnaissance de la musique par Audiveris, lancé comme un programme à part.
//!
//! Audiveris n'est pas distribué avec Chantepart : il est récupéré chez ses auteurs à la
//! première partition, puis extrait sans installation. Tout ce qu'il écrit reste dans le
//! dossier de l'application.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use chantepart_core::models::{ModelInfo, obtain};
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::write_atomic;
use chantepart_core::{Error, Result, Text, text};
use image::GrayImage;

use crate::{package, project};

const VERSION: &str = "audiveris-5.11.0";
/// Étapes d'Audiveris pour une page.
const STEPS: usize = 20;
/// Au-delà, Audiveris est arrêté.
const PATIENCE: Duration = Duration::from_secs(45 * 60);
/// Lignes du journal gardées, parmi celles qui signalent un ennui.
const LOG_LINES: usize = 400;

#[cfg(not(windows))]
const PACKAGE: ModelInfo = ModelInfo {
    name: "Audiveris 5.11",
    role: Text {
        fr: "Lit la musique imprimée",
        en: "Reads printed music",
    },
    url: "https://github.com/Audiveris/audiveris/releases/download/5.11.0/Audiveris-5.11.0-ubuntu22.04-x86_64.deb",
    licence: Text {
        fr: "AGPL 3.0",
        en: "AGPL 3.0",
    },
    size: 78_048_872,
    file: "Audiveris-5.11.0-ubuntu22.04-x86_64.deb",
    sha256: "ae714594f40e54b1a4951fc3f914f08ae38fe5d07b7f2283b1a904fdb6e0a318",
};
#[cfg(windows)]
const PACKAGE: ModelInfo = ModelInfo {
    name: "Audiveris 5.11",
    role: Text {
        fr: "Lit la musique imprimée",
        en: "Reads printed music",
    },
    url: "https://github.com/Audiveris/audiveris/releases/download/5.11.0/Audiveris-5.11.0-windows-x86_64.msi",
    licence: Text {
        fr: "AGPL 3.0",
        en: "AGPL 3.0",
    },
    size: 85_062_430,
    file: "Audiveris-5.11.0-windows-x86_64.msi",
    sha256: "ac221b0d39a90e32b7f43dbf9f5d5a45ff8b5424076af21b65278955688dac71",
};

const FRENCH: ModelInfo = ModelInfo {
    name: "Tesseract (fra)",
    role: Text {
        fr: "Lit les titres et les textes",
        en: "Reads titles and text",
    },
    url: "https://raw.githubusercontent.com/tesseract-ocr/tessdata/4.1.0/fra.traineddata",
    licence: Text {
        fr: "Apache 2.0",
        en: "Apache 2.0",
    },
    size: 14_213_351,
    file: "fra.traineddata",
    sha256: "eac01c1d72540d6090facb7b2f42dd0a2ee8fc57c5be1b20548ae668e2761913",
};
const ENGLISH: ModelInfo = ModelInfo {
    name: "Tesseract (eng)",
    role: Text {
        fr: "Lit les titres et les textes",
        en: "Reads titles and text",
    },
    url: "https://raw.githubusercontent.com/tesseract-ocr/tessdata/4.1.0/eng.traineddata",
    licence: Text {
        fr: "Apache 2.0",
        en: "Apache 2.0",
    },
    size: 23_466_654,
    file: "eng.traineddata",
    sha256: "daa0c97d651c19fba3b25e81317cd697e9908c8208090c94c3905381c23fc047",
};

/// Ce qu'il faut télécharger avant de lire une première partition.
pub const ALL: [ModelInfo; 3] = [PACKAGE, FRENCH, ENGLISH];

/// Moteur de lecture, dans son dossier.
#[derive(Debug, Clone)]
pub struct Engine {
    dir: PathBuf,
    /// Dossier de travail, dans `dir`.
    work: String,
}

/// Ce qu'Audiveris a lu.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    /// Documents MusicXML (`.mxl` compressés), un par mouvement.
    pub movements: Vec<Vec<u8>>,
    /// Projet Audiveris : il donne la place des mesures sur les pages.
    pub project: Option<Vec<u8>>,
    /// Pages qu'il n'a pas su lire, à partir de 0 : elles manquent aux mouvements.
    pub lost: Vec<usize>,
    /// Pourquoi, quand des pages manquent.
    pub trouble: Option<Text>,
}

/// Comment une exécution d'Audiveris s'est terminée.
struct Ending {
    success: bool,
    /// Ce que son journal signale.
    log: Vec<String>,
}

impl Engine {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        // Audiveris travaille dans un autre dossier : un chemin relatif s'y perdrait.
        let dir = dir.into();
        Self {
            dir: std::path::absolute(&dir).unwrap_or(dir),
            work: "travail".into(),
        }
    }

    /// Même moteur, avec un autre dossier de travail : deux lectures ne se gênent pas.
    pub fn working_in(self, name: &str) -> Self {
        Self {
            work: name.into(),
            ..self
        }
    }

    /// Audiveris n'est publié que pour ces ordinateurs.
    pub fn supported() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            any(target_os = "linux", target_os = "windows")
        ))
    }

    fn home(&self) -> PathBuf {
        self.dir.join(VERSION)
    }

    fn java(&self) -> PathBuf {
        self.home()
            .join("runtime/bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" })
    }

    fn texts(&self) -> PathBuf {
        self.dir.join("textes")
    }

    /// Fichiers encore à télécharger.
    pub fn missing(&self) -> Vec<ModelInfo> {
        ALL.into_iter()
            .filter(|m| {
                if m.file == PACKAGE.file {
                    !self.java().is_file()
                } else {
                    let size = std::fs::metadata(self.texts().join(m.file)).map(|f| f.len());
                    size.ok() != Some(m.size)
                }
            })
            .collect()
    }

    pub fn install(&self, job: &Job) -> Result<()> {
        if !Self::supported() {
            return Err(Error::Sheet(text!(
                "La lecture des partitions demande un ordinateur Windows ou Linux 64 bits (x86).",
                "Reading scores requires a 64-bit (x86) Windows or Linux computer."
            )));
        }
        obtain(&self.dir, &self.missing(), job, |m, f| self.adopt(m, f))
    }

    /// Installe un fichier téléchargé à la main. Rend `false` s'il ne concerne pas ce moteur.
    pub fn import(&self, source: &Path) -> Result<bool> {
        let size = std::fs::metadata(source)
            .map_err(|e| Error::file(source, e))?
            .len();
        let Some(file) = ALL.into_iter().find(|m| m.size == size) else {
            return Ok(false);
        };
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::file(&self.dir, e))?;
        let copy = self.dir.join(format!("{}.part", file.file));
        let result = std::fs::copy(source, &copy)
            .map_err(|e| Error::file(source, e))
            .and_then(|_| self.adopt(&file, &copy));
        let _ = std::fs::remove_file(&copy);
        result.map(|()| true)
    }

    fn adopt(&self, info: &ModelInfo, file: &Path) -> Result<()> {
        info.verify(file)?;
        if info.file != PACKAGE.file {
            let place = self.texts().join(info.file);
            std::fs::create_dir_all(self.texts()).map_err(|e| Error::file(self.texts(), e))?;
            return std::fs::rename(file, &place).map_err(|e| Error::file(place, e));
        }
        // Rien n'apparaît sous son nom définitif avant d'être complet.
        let partial = self.dir.join("extraction.part");
        let _ = std::fs::remove_dir_all(&partial);
        let result = package::unpack(file, &partial).and_then(|()| {
            let _ = std::fs::remove_dir_all(self.home());
            std::fs::rename(&partial, self.home()).map_err(|e| Error::file(self.home(), e))
        });
        let _ = std::fs::remove_dir_all(&partial);
        result
    }

    /// Lit des pages déjà nettoyées. Une page qui résiste n'empêche pas de lire les autres.
    pub fn read(&self, pages: &[&GrayImage], job: &Job) -> Result<Reading> {
        self.attempt(pages, job, Stage::Read)
    }

    /// Seconde lecture, de pages mal comprises la première fois.
    pub fn read_again(&self, pages: &[&GrayImage], job: &Job) -> Result<Reading> {
        self.attempt(pages, job, Stage::Reread)
    }

    fn attempt(&self, pages: &[&GrayImage], job: &Job, stage: Stage) -> Result<Reading> {
        let work = self.dir.join(&self.work);
        let _ = std::fs::remove_dir_all(work.join("sortie"));
        std::fs::create_dir_all(work.join("sortie")).map_err(|e| Error::file(&work, e))?;
        write_atomic(&work.join("pages.tif"), &tiff(pages)?)?;
        let result = self.recognize(&work, pages.len(), job, stage);
        let _ = std::fs::remove_file(work.join("pages.tif"));
        let _ = std::fs::remove_dir_all(work.join("sortie"));
        result
    }

    fn recognize(&self, work: &Path, pages: usize, job: &Job, stage: Stage) -> Result<Reading> {
        let output = work.join("sortie");
        let steps = STEPS * pages;
        let ending = self.launch(work, "pages.tif", |done| {
            job.step(stage, (done as f32 / steps.max(1) as f32).min(0.99))
        })?;
        let mut reading = collect(&output)?;
        if ending.success && !reading.movements.is_empty() {
            return Ok(reading);
        }
        reading.trouble = Some(trouble(&ending));
        reading.lost = reading
            .project
            .as_deref()
            .and_then(project::missed)
            .unwrap_or_default();
        reading.lost.retain(|page| *page < pages);
        if reading.lost.is_empty() {
            reading.lost = (0..pages).collect();
        }
        if reading.lost.len() >= pages {
            return Ok(reading);
        }
        // Les autres pages sont lues : il ne reste qu'à les exporter.
        let rest = project::without_missed(reading.project.as_deref().unwrap_or_default())?;
        write_atomic(&output.join("reste.omr"), &rest)?;
        self.launch(work, "sortie/reste.omr", |_| job.step(stage, 0.99))?;
        let _ = std::fs::remove_file(output.join("reste.omr"));
        reading.movements = collect(&output)?.movements;
        if reading.movements.is_empty() {
            reading.lost = (0..pages).collect();
        }
        Ok(reading)
    }

    /// Lance Audiveris sur un fichier. `advance` reçoit le nombre d'étapes franchies ; une erreur
    /// de sa part arrête tout.
    fn launch(
        &self,
        work: &Path,
        input: &str,
        mut advance: impl FnMut(usize) -> Result<()>,
    ) -> Result<Ending> {
        advance(0)?;
        let mut command = Command::new(self.java());
        // Chemins relatifs : un nom d'utilisateur accentué ne gêne ni Java ni Tesseract.
        command
            .current_dir(work)
            .args([
                "-Xms256m",
                "-XX:MaxRAMPercentage=60",
                "-Djava.awt.headless=true",
                "-Dsun.java2d.uiScale=1",
                "-Dfile.encoding=UTF-8",
                "-Dstdout.encoding=UTF-8",
                "-Dorg.bytedeco.javacpp.cachedir=bibliotheques",
                "--add-exports=java.desktop/sun.awt.image=ALL-UNNAMED",
                "--enable-native-access=ALL-UNNAMED",
                "-cp",
            ])
            .arg(format!("../{VERSION}/app/*"))
            .args([
                "Audiveris",
                "-batch",
                "-export",
                "-constant",
                "org.audiveris.omr.text.Language.defaultSpecification=fra+eng",
                "-constant",
                "org.audiveris.omr.sheet.ProcessingSwitches.indentations=false",
                "-constant",
                // La dernière ligne d'une partie n'a parfois qu'une mesure.
                "org.audiveris.omr.sheet.grid.LinesRetriever.minStaffLength=10",
                "-constant",
                // D'un bloc, la page donne aussi les nombres isolés au-dessus des silences comptés.
                "org.audiveris.omr.text.tesseract.TesseractOCR.forceSingleBlock=true",
                "-constant",
                // Sans hampe pour la confirmer, une ronde photographiée serait écartée.
                "org.audiveris.omr.sheet.note.NoteHeadsBuilder.stemLessBoost=0.38",
                "-constant",
                // Au-delà de la première hypothèse, une marque « ♩ = 128 » le fait planter.
                "org.audiveris.omr.sig.inter.MetronomeInter.maxEvaluationRank=1",
                "-output",
                "sortie",
                "--",
                input,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("TESSDATA_PREFIX", "../textes");
        // Rien n'est écrit dans les dossiers personnels.
        for name in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "APPDATA",
        ] {
            command.env(name, work.join("reglages"));
        }
        // Les bibliothèques de l'application ne conviennent pas forcément à Java.
        for name in [
            "LD_LIBRARY_PATH",
            "LD_PRELOAD",
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "CLASSPATH",
            "JAVA_TOOL_OPTIONS",
            "_JAVA_OPTIONS",
            "JDK_JAVA_OPTIONS",
        ] {
            command.env_remove(name);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL: u32 = 0x0000_4000;
            command.creation_flags(NO_WINDOW | BELOW_NORMAL);
        }
        let child = command.spawn().map_err(|e| {
            Error::Sheet(text!(
                "Le moteur de lecture n'a pas pu démarrer : {e}",
                "The reading engine could not start: {e}"
            ))
        })?;
        follow(child, advance)
    }
}

/// Suit un processus jusqu'à sa fin, et l'arrête si l'utilisateur annule.
fn follow(mut child: Child, mut advance: impl FnMut(usize) -> Result<()>) -> Result<Ending> {
    let (sender, lines) = channel();
    let mut threads = Vec::new();
    let outputs: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|o| Box::new(o) as _),
        child.stderr.take().map(|o| Box::new(o) as _),
    ];
    for output in outputs.into_iter().flatten() {
        let sender = sender.clone();
        threads.push(std::thread::spawn(move || {
            for line in BufReader::new(output).split(b'\n').map_while(|l| l.ok()) {
                let line = String::from_utf8_lossy(&line).trim_end().to_owned();
                if sender.send(line).is_err() {
                    break;
                }
            }
        }));
    }
    drop(sender);

    let mut log: Vec<String> = Vec::new();
    let mut steps = 0;
    let started = Instant::now();
    let outcome = loop {
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                steps += usize::from(line.contains("StepMonitoring"));
                if log.len() < LOG_LINES && tells(&line) {
                    log.push(line);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        }
        if let Err(e) = advance(steps) {
            break Err(e);
        }
        if started.elapsed() > PATIENCE {
            break Err(Error::Sheet(text!(
                "La lecture a pris trop de temps : essayez avec moins de pages à la fois.",
                "Reading took too long: try fewer pages at a time."
            )));
        }
    };
    if outcome.is_err() {
        let _ = child.kill();
    }
    let status = child.wait();
    for thread in threads {
        let _ = thread.join();
    }
    outcome?;
    Ok(Ending {
        success: status.is_ok_and(|s| s.success()),
        log,
    })
}

/// Ligne du journal qui signale un ennui. La pile d'appels qui la suit n'apprend rien de plus, ni
/// la dernière ligne, qui annonce seulement l'arrêt.
fn tells(line: &str) -> bool {
    !line.starts_with(char::is_whitespace)
        && !line.contains("Exit forced")
        && ["Error", "Exception", "WARN", "SEVERE"]
            .iter()
            .any(|w| line.contains(w))
}

/// Ce qui a empêché de lire, pour l'utilisateur.
fn trouble(ending: &Ending) -> Text {
    let said = |word: &str| ending.log.iter().find(|l| l.contains(word));
    if said("OutOfMemoryError").is_some() {
        return text!(
            "La mémoire a manqué : essayez avec moins de pages à la fois.",
            "Not enough memory: try fewer pages at a time."
        );
    }
    let Some(line) = said("Exception").or_else(|| said("Error")) else {
        return text!(
            "Aucune musique n'a été lue. Vérifiez que l'image est nette, bien éclairée et prise \
             de face.",
            "No music was read. Check that the image is sharp, well lit and taken straight on."
        );
    };
    // « WARN [pages#2] Book 2044 | Error processing stub java.lang… » : la fin suffit.
    let detail: String = line
        .rsplit_once(" | ")
        .map_or(line.as_str(), |(_, said)| said)
        .chars()
        .take(160)
        .collect();
    text!(
        "Le moteur de lecture n'a pas su déchiffrer ces pages. Une image plus nette, ou un autre \
         scan, peut suffire. (Détail : {detail})",
        "The reading engine could not make out these pages. A sharper image, or another scan, may \
         be enough. (Detail: {detail})"
    )
}

/// Rassemble les fichiers produits.
fn collect(folder: &Path) -> Result<Reading> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).map_err(|e| Error::file(&folder, e))? {
            let path = entry.map_err(|e| Error::file(&folder, e))?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    let kind = |p: &Path| {
        p.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let load = |p: &PathBuf| std::fs::read(p).map_err(|e| Error::file(p, e));
    let mut scores: Vec<_> = files
        .iter()
        .filter(|p| ["mxl", "xml", "musicxml"].contains(&kind(p).as_str()))
        .collect();
    scores.sort_by_key(|p| (movement(p), p.to_owned()));
    Ok(Reading {
        movements: scores.into_iter().map(load).collect::<Result<_>>()?,
        project: files
            .iter()
            .find(|p| kind(p) == "omr")
            .map(load)
            .transpose()?,
        ..Reading::default()
    })
}

/// « pages.mvt2.mxl » → 2.
fn movement(path: &Path) -> u32 {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    stem.rsplit_once(".mvt")
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(0)
}

pub(crate) fn unprepared(e: &dyn std::fmt::Display) -> Error {
    Error::Sheet(text!(
        "Page impossible à préparer : {e}.",
        "A page could not be prepared: {e}."
    ))
}

/// Toutes les pages dans un seul fichier, comme en produit un scanner.
fn tiff(pages: &[&GrayImage]) -> Result<Vec<u8>> {
    let bad = |e: tiff::TiffError| unprepared(&e);
    let mut data = std::io::Cursor::new(Vec::new());
    let mut encoder = tiff::encoder::TiffEncoder::new(&mut data)
        .map_err(bad)?
        .with_compression(tiff::encoder::Compression::Lzw);
    for page in pages {
        encoder
            .write_image::<tiff::encoder::colortype::Gray8>(
                page.width(),
                page.height(),
                page.as_raw(),
            )
            .map_err(bad)?;
    }
    Ok(data.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_les_mouvements() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("pages");
        std::fs::create_dir_all(&sub).unwrap();
        for (name, content) in [
            ("pages.mvt10.mxl", "dix"),
            ("pages.mvt2.mxl", "deux"),
            ("pages.mvt1.mxl", "un"),
            ("pages.omr", "projet"),
            ("pages.log", "journal"),
        ] {
            std::fs::write(sub.join(name), content).unwrap();
        }
        let reading = collect(dir.path()).unwrap();
        assert_eq!(reading.movements, [&b"un"[..], b"deux", b"dix"]);
        assert_eq!(reading.project.unwrap(), b"projet");
    }

    #[test]
    fn plusieurs_pages_dans_un_fichier() {
        let pages = [GrayImage::new(30, 40), GrayImage::new(50, 20)];
        let data = tiff(&pages.each_ref()).unwrap();
        let mut decoder = tiff::decoder::Decoder::new(std::io::Cursor::new(data)).unwrap();
        assert_eq!(decoder.dimensions().unwrap(), (30, 40));
        decoder.next_image().unwrap();
        assert_eq!(decoder.dimensions().unwrap(), (50, 20));
        assert!(!decoder.more_images());
    }

    #[cfg(unix)]
    fn shell(script: &str) -> Child {
        Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    #[test]
    #[cfg(unix)]
    fn suit_l_avancement_et_les_echecs() {
        let mut seen = 0;
        let advance = |steps: usize| {
            seen = steps;
            Ok(())
        };
        let script = "for i in 1 2 3 4 5; do echo INFO StepMonitoring; done";
        assert!(follow(shell(script), advance).unwrap().success);
        assert_eq!(seen, 5);

        let failed = follow(
            shell("echo java.lang.OutOfMemoryError >&2; echo '\tat Error'; exit 1"),
            |_| Ok(()),
        )
        .unwrap();
        assert!(!failed.success && failed.log.len() == 1);
        assert!(trouble(&failed).fr.contains("mémoire"));
    }

    #[test]
    #[cfg(unix)]
    fn s_arrete_quand_on_annule() {
        let started = Instant::now();
        let stopped = follow(shell("exec sleep 30"), |_| Err(Error::Cancelled));
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn telechargements_verifies() {
        for file in ALL {
            assert!(file.url.starts_with("https://") && file.sha256.len() == 64);
        }
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(dir.path().join("moteur"));
        assert_eq!(engine.missing().len(), 3);
        // Un fichier de la bonne taille mais altéré est refusé.
        let fake = dir.path().join("faux");
        std::fs::File::create(&fake)
            .unwrap()
            .set_len(FRENCH.size)
            .unwrap();
        assert!(matches!(engine.import(&fake), Err(Error::Checksum(_))));
        assert_eq!(engine.missing().len(), 3);
        std::fs::write(&fake, "autre chose").unwrap();
        assert!(!engine.import(&fake).unwrap());
    }
}
