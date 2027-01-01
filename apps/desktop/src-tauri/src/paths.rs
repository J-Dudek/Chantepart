use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

/// Présent à côté de l'exécutable, il rend l'application portable.
const MARKER: &str = "portable.txt";
const PORTABLE_DIR: &str = "donnees-chantepart";

/// Dossier des données : à côté de l'application en version portable, sinon
/// dans le dossier personnel de l'utilisateur.
pub fn data_dir(app: &AppHandle) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = match portable_dir(&program_dir()?) {
        Some(dir) => dir,
        None => app.path().app_local_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Dossier de la bibliothèque : avec le reste en version portable, sinon parmi les documents de
/// l'utilisateur, que désinstaller l'application n'efface pas.
pub fn library_dir(app: &AppHandle) -> PathBuf {
    let portable = program_dir().ok().and_then(|dir| portable_dir(&dir));
    let data = || app.path().app_local_data_dir();
    match portable {
        Some(dir) => dir.join("bibliotheque"),
        None => app
            .path()
            .document_dir()
            .or_else(|_| data())
            .unwrap_or_default()
            .join("Chantepart"),
    }
}

/// Dossier d'où l'application a été lancée. Une AppImage en change avant de démarrer ; celui de
/// départ reste dans l'environnement.
pub fn launch_dir() -> PathBuf {
    let mounted = std::env::var_os("APPDIR").is_some();
    ["OWD", "PWD"]
        .into_iter()
        .filter(|_| mounted)
        .find_map(std::env::var_os)
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default()
}

fn program_dir() -> std::io::Result<PathBuf> {
    // Une AppImage s'exécute depuis un montage temporaire : son vrai chemin est ici.
    let program = match std::env::var_os("APPIMAGE") {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()?,
    };
    Ok(program.parent().map(Path::to_path_buf).unwrap_or_default())
}

/// L'application range ses données à côté d'elle, sans rien installer.
pub fn is_portable() -> bool {
    program_dir().is_ok_and(|dir| portable_dir(&dir).is_some())
}

fn portable_dir(program: &Path) -> Option<PathBuf> {
    let dir = program.join(PORTABLE_DIR);
    (dir.is_dir() || program.join(MARKER).is_file()).then_some(dir)
}

/// Emplacement d'ONNX Runtime, toujours sous forme de chemin complet : le système
/// n'a jamais à le chercher, et ne peut donc pas en charger un autre.
pub fn runtime_library(app: &AppHandle) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "onnxruntime.dll"
    } else {
        "libonnxruntime.so"
    };
    let beside = std::env::current_exe()
        .ok()?
        .parent()?
        .join("lib")
        .join(name);
    let bundled = app.path().resource_dir().ok()?.join("lib").join(name);
    [beside, bundled].into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_seulement_sur_demande() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(portable_dir(dir.path()), None);
        std::fs::write(dir.path().join(MARKER), "").unwrap();
        assert_eq!(
            portable_dir(dir.path()),
            Some(dir.path().join(PORTABLE_DIR))
        );
    }
}
