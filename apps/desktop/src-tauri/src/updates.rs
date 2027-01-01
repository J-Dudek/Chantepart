//! Mises à jour : recherche d'une version plus récente, puis installation.
//!
//! Une version installée se remplace elle-même, à partir d'un fichier signé par l'auteur : une
//! signature absente, ou faite pour un autre numéro de version, arrête tout. Une version portable
//! annonce seulement la nouvelle ; c'est à l'utilisateur de la remplacer.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use chantepart_core::progress::{Job, Stage};
use chantepart_core::{Error, Text, text};
use serde::Serialize;
use tauri::utils::config::BundleType;
use tauri::utils::platform::bundle_type;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::commands::heavy;
use crate::failure::{Answer, Failure};
use crate::state::AppState;
use crate::{paths, system};

const DOWNLOADS: &str = "https://github.com/J-Dudek/chantepart/releases/latest";
/// Au-delà, GitHub est tenu pour injoignable.
const SEARCH: Duration = Duration::from_secs(15);
/// Silence au-delà duquel un téléchargement est abandonné.
const STALLED: Duration = Duration::from_secs(30);

/// Version plus récente que celle-ci.
#[derive(Serialize)]
pub struct Release {
    version: String,
    /// L'application sait l'installer elle-même.
    automatic: bool,
}

/// Paquet dont vient cette application : il désigne le fichier qui la remplace.
fn package() -> &'static str {
    match bundle_type() {
        _ if paths::is_portable() => "portable",
        Some(BundleType::Nsis) => "nsis",
        Some(BundleType::Deb) => "deb",
        Some(BundleType::Rpm) => "rpm",
        _ => "portable",
    }
}

/// Une application construite sans la clé publique de l'auteur ne peut rien vérifier.
fn has_key(app: &AppHandle) -> bool {
    let plugins = &app.config().plugins.0;
    plugins
        .get("updater")
        .and_then(|c| c["pubkey"].as_str())
        .is_some_and(|key| !key.is_empty())
}

async fn find(app: &AppHandle) -> Answer<Option<Update>> {
    let (system, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let failed = |e: tauri_plugin_updater::Error| {
        Failure::from(text!(
            "La recherche d'une nouvelle version a échoué : {e}",
            "Could not look for a new version: {e}"
        ))
    };
    app.updater_builder()
        .target(format!("{system}-{arch}-{}", package()))
        .timeout(SEARCH)
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)
}

/// Cherche une version plus récente.
#[tauri::command]
pub async fn find_update(app: AppHandle) -> Answer<Option<Release>> {
    let automatic = package() != "portable" && has_key(&app);
    Ok(find(&app).await?.map(|update| Release {
        version: update.version,
        automatic,
    }))
}

/// Télécharge et installe la nouvelle version, puis relance l'application.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Answer<()> {
    // L'installeur de Windows fermerait les autres fenêtres sans prévenir.
    if !state.is_alone() {
        return Err(text!(
            "Chantepart est ouvert dans une autre fenêtre. Enregistrez votre travail et fermez-la, \
             puis recommencez.",
            "Chantepart is open in another window. Save your work, close it and try again."
        )
        .into());
    }
    heavy(app.clone(), |app, _, job| {
        let update = tauri::async_runtime::block_on(find(app))?.ok_or_else(|| {
            text!(
                "Cette version est déjà la dernière.",
                "This is already the latest version."
            )
        })?;
        let package = download(&update, job)?;
        job.step(Stage::Install, 1.0)?;
        install(&update, &package)
    })
    .await?;
    app.request_restart();
    Ok(())
}

/// Ouvre la page de téléchargement dans le navigateur de l'utilisateur.
#[tauri::command]
pub async fn open_downloads() -> Answer<()> {
    system::browse(DOWNLOADS).map_err(|e| {
        text!(
            "La page n'a pas pu s'ouvrir ({e}). Son adresse : {DOWNLOADS}",
            "The page could not be opened ({e}). Its address: {DOWNLOADS}"
        )
        .into()
    })
}

/// Chercher ou non une mise à jour à chaque lancement.
#[tauri::command]
pub async fn set_updates(state: State<'_, AppState>, enabled: bool) -> Answer<()> {
    state.preferences.change(|c| c.updates = enabled);
    Ok(())
}

enum Step {
    Received { bytes: u64, total: Option<u64> },
    Done(Result<Vec<u8>, tauri_plugin_updater::Error>),
}

/// Télécharge le paquet et vérifie sa signature.
fn download(update: &Update, job: &Job) -> Answer<Vec<u8>> {
    let (send, steps) = mpsc::channel();
    let update = update.clone();
    let task = tauri::async_runtime::spawn(async move {
        let mut bytes = 0;
        let received = |length: usize, total| {
            bytes += length as u64;
            let _ = send.send(Step::Received { bytes, total });
        };
        let done = update.download(received, || {}).await;
        let _ = send.send(Step::Done(done));
    });
    let mut ratio = 0.0;
    let mut heard = Instant::now();
    loop {
        if let Err(cancelled) = job.step(Stage::Download, ratio) {
            task.abort();
            return Err(cancelled.into());
        }
        match steps.recv_timeout(Duration::from_millis(100)) {
            Ok(Step::Received { bytes, total }) => {
                heard = Instant::now();
                ratio = total.map_or(0.0, |total| bytes as f32 / total.max(1) as f32);
            }
            Ok(Step::Done(done)) => {
                return done.map_err(|e| Error::Download(Text::raw(e)).into());
            }
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < STALLED => {}
            Err(_) => {
                task.abort();
                return Err(Error::Download(text!(
                    "la connexion ne répond plus",
                    "the connection stopped responding"
                ))
                .into());
            }
        }
    }
}

fn refused(reason: impl std::fmt::Display) -> Failure {
    text!(
        "La mise à jour n'a pas pu être installée ({reason}). Vous pouvez la télécharger sur \
         {DOWNLOADS}",
        "The update could not be installed ({reason}). You can download it from {DOWNLOADS}"
    )
    .into()
}

/// Lance l'installeur et ferme l'application : il la rouvrira.
#[cfg(not(target_os = "linux"))]
fn install(update: &Update, package: &[u8]) -> Answer<()> {
    update.install(package).map_err(refused)
}

/// Confie le paquet au gestionnaire du système, qui demande le mot de passe.
#[cfg(target_os = "linux")]
fn install(_: &Update, data: &[u8]) -> Answer<()> {
    use std::path::Path;
    use std::process::Command;

    // Réponses de pkexec quand l'utilisateur renonce.
    const DISMISSED: Option<i32> = Some(126);

    // Ce dossier n'est ouvert qu'à l'utilisateur, et disparaît ensuite.
    let folder = tempfile::tempdir().map_err(refused)?;
    let file = folder.path().join(format!("chantepart.{}", package()));
    std::fs::write(&file, data).map_err(refused)?;
    let manager: &[&str] = match package() {
        "deb" => &[
            "/usr/bin/apt-get",
            "install",
            "--yes",
            // Le système fait parfois ses propres mises à jour au même moment.
            "--option=DPkg::Lock::Timeout=120",
        ],
        _ if Path::new("/usr/bin/dnf").exists() => &["/usr/bin/dnf", "install", "--assumeyes"],
        _ => &["/usr/bin/rpm", "--upgrade"],
    };
    let status = Command::new("pkexec")
        .args(manager)
        .arg(&file)
        .status()
        .map_err(|e| refused(format!("pkexec : {e}")))?;
    match status.code() {
        _ if status.success() => Ok(()),
        DISMISSED => Err(Error::Cancelled.into()),
        _ => Err(refused(format!("{} : {status}", manager[0]))),
    }
}
