//! Modèles d'analyse : emplacement, téléchargement et vérification.
//!
//! Les modèles ne sont pas distribués avec Chantepart. Ils sont récupérés chez
//! leurs auteurs au premier lancement, et leur empreinte SHA-256 est vérifiée
//! avant toute utilisation.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::progress::{Job, Stage};
use crate::project::write_atomic;
use crate::{Error, Result, Text, text};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: &'static str,
    pub role: Text<&'static str>,
    pub url: &'static str,
    pub licence: Text<&'static str>,
    pub size: u64,
    /// Nom du fichier à télécharger, aussi accepté en import manuel.
    pub file: &'static str,
    #[serde(skip)]
    pub sha256: &'static str,
}

const SEPARATOR: ModelInfo = ModelInfo {
    name: "Kim Vocal 2 (MDX-Net)",
    role: Text {
        fr: "Isole la voix du reste du morceau",
        en: "Separates the voice from the rest of the song",
    },
    url: "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/Kim_Vocal_2.onnx",
    licence: Text {
        fr: "Modèle de la communauté UVR, sans licence explicite",
        en: "UVR community model, no explicit license",
    },
    size: 66_759_214,
    file: "Kim_Vocal_2.onnx",
    sha256: "ce74ef3b6a6024ce44211a07be9cf8bc6d87728cc852a68ab34eb8e58cde9c8b",
};

const TRANSCRIBER: ModelInfo = ModelInfo {
    name: "GAME 1.0.3 small",
    role: Text {
        fr: "Transforme la voix en notes",
        en: "Turns the voice into notes",
    },
    url: "https://github.com/openvpi/GAME/releases/download/v1.0.3/GAME-1.0.3-small-onnx.zip",
    licence: Text {
        fr: "CC BY-NC-SA 4.0 (usage non commercial)",
        en: "CC BY-NC-SA 4.0 (non-commercial use)",
    },
    size: 45_676_364,
    file: "GAME-1.0.3-small-onnx.zip",
    sha256: "00ba0c64115b6b874d9ea4afd3e6cf822abda2a04e52569233b0a044fd40e4e8",
};

/// Facultatif : installé quand l'utilisateur demande les paroles.
pub const LYRICS: ModelInfo = ModelInfo {
    name: "Parakeet TDT 0.6B v3",
    role: Text {
        fr: "Reconnaît les paroles chantées",
        en: "Recognizes sung lyrics",
    },
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
    licence: Text {
        fr: "CC BY 4.0 (NVIDIA)",
        en: "CC BY 4.0 (NVIDIA)",
    },
    size: 488_140_948,
    file: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
    sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
};

const LYRICS_FILES: [&str; 5] = [
    "encoder.int8.onnx",
    "encoder.int8.weights",
    "decoder.int8.onnx",
    "joiner.int8.onnx",
    "tokens.txt",
];

pub const ALL: [ModelInfo; 2] = [SEPARATOR, TRANSCRIBER];

/// Fichiers extraits de l'archive GAME. Rien d'autre n'en sort.
const GAME_FILES: [&str; 4] = [
    "encoder.onnx",
    "segmenter.onnx",
    "estimator.onnx",
    "bd2dur.onnx",
];
/// Taille maximale d'un fichier extrait.
const MAX_ENTRY: u64 = 64 * 1024 * 1024;
const MAX_LYRICS_ENTRY: u64 = 1024 * 1024 * 1024;
/// Silence du réseau au bout duquel un téléchargement est abandonné.
const STALL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct Models {
    dir: PathBuf,
}

impl Models {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn separator(&self) -> PathBuf {
        self.dir.join(SEPARATOR.file)
    }

    pub(crate) fn transcriber(&self) -> PathBuf {
        self.dir.join("game-1.0.3-small")
    }

    pub fn lyrics(&self) -> PathBuf {
        self.dir.join("parakeet-tdt-0.6b-v3")
    }

    pub fn has_lyrics(&self) -> bool {
        LYRICS_FILES.iter().all(|f| self.lyrics().join(f).is_file())
    }

    /// Modèles encore à installer.
    pub fn missing(&self) -> Vec<ModelInfo> {
        let mut out = Vec::new();
        let size = std::fs::metadata(self.separator()).map_or(0, |m| m.len());
        if size != SEPARATOR.size {
            out.push(SEPARATOR);
        }
        let game = self.transcriber();
        if !GAME_FILES.iter().all(|f| game.join(f).is_file()) {
            out.push(TRANSCRIBER);
        }
        out
    }

    /// Télécharge ce qui manque.
    pub fn install(&self, job: &Job) -> Result<()> {
        self.fetch(&self.missing(), job)
    }

    /// Télécharge le modèle des paroles.
    pub fn install_lyrics(&self, job: &Job) -> Result<()> {
        self.fetch(&[LYRICS], job)
    }

    fn fetch(&self, wanted: &[ModelInfo], job: &Job) -> Result<()> {
        obtain(&self.dir, wanted, job, |model, file| {
            self.adopt(model, file)
        })
    }

    /// Installe un modèle déjà téléchargé par l'utilisateur (poste sans accès à GitHub).
    pub fn import(&self, source: &Path) -> Result<&'static str> {
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::file(&self.dir, e))?;
        let size = std::fs::metadata(source)
            .map_err(|e| Error::file(source, e))?
            .len();
        let model = ALL
            .into_iter()
            .chain([LYRICS])
            .find(|m| m.size == size)
            .ok_or_else(|| Error::Checksum(file_name(source)))?;
        let copy = self.dir.join(format!("{}.part", model.file));
        let result = std::fs::copy(source, &copy)
            .map_err(|e| Error::file(source, e))
            .and_then(|_| self.adopt(&model, &copy));
        let _ = std::fs::remove_file(&copy);
        result.map(|()| model.name)
    }

    /// Vérifie l'empreinte de `file` puis le met en place.
    fn adopt(&self, model: &ModelInfo, file: &Path) -> Result<()> {
        model.verify(file)?;
        if model.file == SEPARATOR.file {
            let target = self.separator();
            return std::fs::rename(file, &target).map_err(|e| Error::file(target, e));
        }
        if model.file == LYRICS.file {
            return unpack(file, &self.lyrics());
        }
        extract(file, &self.transcriber())
    }
}

impl ModelInfo {
    /// Vérifie qu'un fichier est bien celui attendu.
    pub fn verify(&self, file: &Path) -> Result<()> {
        if sha256(file)? == self.sha256 {
            Ok(())
        } else {
            Err(Error::Checksum(self.file.into()))
        }
    }
}

/// Télécharge des fichiers dans `dir`, l'un après l'autre. `adopt` vérifie chacun et le met
/// en place ; rien ne reste s'il refuse.
pub fn obtain(
    dir: &Path,
    wanted: &[ModelInfo],
    job: &Job,
    adopt: impl Fn(&ModelInfo, &Path) -> Result<()>,
) -> Result<()> {
    let total: u64 = wanted.iter().map(|m| m.size).sum();
    let mut done = 0;
    std::fs::create_dir_all(dir).map_err(|e| Error::file(dir, e))?;
    for model in wanted {
        let partial = dir.join(format!("{}.part", model.file));
        let result = download(model, &partial, |bytes| {
            job.step(Stage::Download, (done + bytes) as f32 / total as f32)
        })
        .and_then(|()| adopt(model, &partial));
        let _ = std::fs::remove_file(&partial);
        result?;
        done += model.size;
    }
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn extract(archive: &Path, target: &Path) -> Result<()> {
    let bad = |e: &dyn std::fmt::Display| Error::Checksum(e.to_string());
    std::fs::create_dir_all(target).map_err(|e| Error::file(target, e))?;
    let file = File::open(archive).map_err(|e| Error::file(archive, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| bad(&e))?;
    for name in GAME_FILES {
        // On cherche des noms connus : le chemin inscrit dans l'archive n'est jamais utilisé.
        let index = (0..zip.len())
            .find(|i| {
                zip.name_for_index(*i)
                    .and_then(|n| n.ok())
                    .is_some_and(|n| n.rsplit('/').next() == Some(name))
            })
            .ok_or_else(|| Error::Checksum(name.into()))?;
        let entry = zip.by_index(index).map_err(|e| bad(&e))?;
        let mut data = Vec::new();
        entry
            .take(MAX_ENTRY + 1)
            .read_to_end(&mut data)
            .map_err(|e| bad(&e))?;
        if data.len() as u64 > MAX_ENTRY {
            return Err(Error::Checksum(name.into()));
        }
        write_atomic(&target.join(name), &data)?;
    }
    Ok(())
}

/// Extrait les fichiers du modèle des paroles, trop gros pour tenir en mémoire.
fn unpack(archive: &Path, target: &Path) -> Result<()> {
    let bad = |e: std::io::Error| Error::Checksum(e.to_string());
    let file = File::open(archive).map_err(|e| Error::file(archive, e))?;
    // Rien n'apparaît sous son nom définitif avant d'être complet.
    let partial = target.with_extension("part");
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial).map_err(|e| Error::file(&partial, e))?;
    let result = (|| {
        let mut found = 0;
        let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(file));
        for entry in tar.entries().map_err(bad)? {
            let mut entry = entry.map_err(bad)?;
            let path = entry.path().map_err(bad)?;
            // On cherche des noms connus : le chemin de l'archive n'est jamais utilisé.
            let Some(name) = LYRICS_FILES
                .into_iter()
                .find(|f| path.file_name().is_some_and(|n| n == *f))
            else {
                continue;
            };
            if !entry.header().entry_type().is_file() || entry.size() > MAX_LYRICS_ENTRY {
                return Err(Error::Checksum(name.into()));
            }
            let place = partial.join(name);
            let mut out = File::create(&place).map_err(|e| Error::file(&place, e))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| Error::file(&place, e))?;
            found += 1;
        }
        if found != LYRICS_FILES.len() {
            return Err(Error::Checksum(LYRICS.file.into()));
        }
        let _ = std::fs::remove_dir_all(target);
        std::fs::rename(&partial, target).map_err(|e| Error::file(target, e))
    })();
    let _ = std::fs::remove_dir_all(&partial);
    result
}

fn sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|e| Error::file(path, e))?;
    file.rewind().map_err(|e| Error::file(path, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buffer).map_err(|e| Error::file(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn download(model: &ModelInfo, target: &Path, progress: impl Fn(u64) -> Result<()>) -> Result<()> {
    let tls = ureq::tls::TlsConfig::builder()
        // Magasin de certificats du système : fonctionne derrière un proxy d'entreprise.
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(3600)))
        .build()
        .into();
    let url = model.url;
    let source = move || Ok(agent.get(url).call()?.into_body().into_reader());
    let mut file = File::create(target).map_err(|e| Error::file(target, e))?;
    let mut received = 0u64;
    receive(source, STALL, |data| {
        let Some(data) = data else {
            return progress(received);
        };
        received += data.len() as u64;
        if received > model.size {
            return Err(Error::Checksum(model.file.into()));
        }
        file.write_all(data).map_err(|e| Error::file(target, e))?;
        progress(received)
    })
    .map_err(|e| match e {
        Received::Failed(detail) => Error::Download(detail),
        Received::Stopped(e) => e,
    })?;
    file.sync_all().map_err(|e| Error::file(target, e))
}

enum Received {
    /// Le réseau a échoué.
    Failed(Text),
    /// Le destinataire n'en veut plus.
    Stopped(Error),
}

/// Lit `source` dans un fil à part et passe les données à `take`. Pendant les silences du réseau,
/// `take` est quand même appelé, sans données : l'utilisateur peut renoncer à tout moment.
fn receive<R: Read>(
    source: impl FnOnce() -> std::result::Result<R, Box<dyn std::error::Error + Send + Sync>>
    + Send
    + 'static,
    patience: Duration,
    mut take: impl FnMut(Option<&[u8]>) -> Result<()>,
) -> std::result::Result<(), Received> {
    let (sender, parts) = sync_channel(16);
    std::thread::spawn(move || {
        let mut reader = match source() {
            Ok(reader) => reader,
            Err(e) => {
                let _ = sender.send(Err(e));
                return;
            }
        };
        let mut buffer = vec![0; 1 << 16];
        loop {
            let part = match reader.read(&mut buffer) {
                Ok(0) => return,
                Ok(n) => Ok(buffer[..n].to_vec()),
                Err(e) => Err(e.into()),
            };
            let over = part.is_err();
            if sender.send(part).is_err() || over {
                return;
            }
        }
    });
    let mut last = Instant::now();
    loop {
        match parts.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(data)) => {
                last = Instant::now();
                take(Some(&data)).map_err(Received::Stopped)?;
            }
            Ok(Err(e)) => return Err(Received::Failed(Text::raw(e))),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                take(None).map_err(Received::Stopped)?;
                if last.elapsed() > patience {
                    return Err(Received::Failed(text!(
                        "la connexion ne répond plus",
                        "the connection stopped responding"
                    )));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreinte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, "abc").unwrap();
        assert_eq!(
            sha256(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn recoit_abandonne_ou_renonce() {
        /// Donne trois octets, puis plus rien pendant longtemps.
        struct Stalled(bool);
        impl Read for Stalled {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                if std::mem::replace(&mut self.0, true) {
                    std::thread::sleep(Duration::from_secs(20));
                    return Ok(0);
                }
                buffer[..3].copy_from_slice(b"abc");
                Ok(3)
            }
        }
        let mut got = Vec::new();
        let whole = receive(
            || Ok(&b"bonjour"[..]),
            STALL,
            |data| {
                got.extend_from_slice(data.unwrap_or_default());
                Ok(())
            },
        );
        assert!(whole.is_ok() && got == b"bonjour");

        let started = Instant::now();
        let silent = receive(
            || Ok(Stalled(false)),
            Duration::from_millis(300),
            |_| Ok(()),
        );
        assert!(matches!(silent, Err(Received::Failed(_))));
        let refused = receive(
            || Ok(Stalled(false)),
            STALL,
            |data| data.map(|_| ()).ok_or(Error::Cancelled),
        );
        assert!(matches!(refused, Err(Received::Stopped(Error::Cancelled))));
        let failed = receive::<&[u8]>(|| Err("hors ligne".into()), STALL, |_| Ok(()));
        assert!(matches!(failed, Err(Received::Failed(_))));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn refuse_un_fichier_altere() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("faux.onnx");
        let file = File::create(&fake).unwrap();
        file.set_len(SEPARATOR.size).unwrap();
        let models = Models::new(dir.path().join("modeles"));
        assert!(matches!(models.import(&fake), Err(Error::Checksum(_))));
        assert_eq!(models.missing().len(), 2);
        assert_eq!(std::fs::read_dir(models.dir()).unwrap().count(), 0);
    }

    #[test]
    fn n_extrait_que_les_fichiers_attendus() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for name in GAME_FILES
            .iter()
            .map(|f| format!("../../{f}"))
            .chain(["../../evil.sh".into()])
        {
            zip.start_file(name, options).unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        let target = dir.path().join("a/b/c");
        extract(&archive, &target).unwrap();
        assert_eq!(
            std::fs::read_dir(&target).unwrap().count(),
            GAME_FILES.len()
        );
        assert!(!dir.path().join("a/evil.sh").exists() && !dir.path().join("evil.sh").exists());
    }

    #[test]
    fn archive_des_paroles() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("a.tar.bz2");
        let write = |names: &[&str]| {
            let file = File::create(&archive).unwrap();
            let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(
                file,
                bzip2::Compression::fast(),
            ));
            for name in names {
                let mut header = tar::Header::new_gnu();
                header.set_size(1);
                header.set_cksum();
                tar.append_data(&mut header, format!("modele/{name}"), &b"x"[..])
                    .unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        };
        let models = Models::new(dir.path().join("m"));
        write(&LYRICS_FILES[1..]);
        assert!(unpack(&archive, &models.lyrics()).is_err());
        assert!(!models.has_lyrics());
        write(&[&LYRICS_FILES[..], &["intrus.sh"]].concat());
        unpack(&archive, &models.lyrics()).unwrap();
        assert!(models.has_lyrics());
        assert_eq!(std::fs::read_dir(models.lyrics()).unwrap().count(), 5);
        assert_eq!(std::fs::read_dir(models.dir()).unwrap().count(), 1);
    }

    #[test]
    fn adresses_securisees() {
        assert!(
            ALL.iter()
                .chain([&LYRICS])
                .all(|m| m.url.starts_with("https://github.com/") && m.sha256.len() == 64)
        );
    }
}
