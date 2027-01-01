//! Échanges avec le système d'exploitation.

use std::process::Command;

/// Temps de calcul sans pause au bout duquel un fil « temps réel » est averti.
#[cfg(target_os = "linux")]
const WARNING: u64 = 20_000;
/// Limite qu'exige le système pour accorder le temps réel. Au-delà, il tue le processus.
#[cfg(target_os = "linux")]
const LIMIT: u64 = 200_000;

/// Évite que le système tue l'affichage quand la machine est très chargée.
///
/// WebKit fait passer quelques-uns de ses fils en « temps réel ». Si l'un d'eux calcule 200 ms
/// sans pause, le noyau tue son processus : la page se recharge et le travail en cours est
/// perdu. Averti avant cette limite, WebKit rend cette priorité et continue. Une session de
/// bureau place souvent l'avertissement trop tard, au même moment que la limite : on l'avance.
/// Les processus de WebKit héritent de ce réglage.
pub fn warn_realtime_threads() {
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

        let maximum = getrlimit(Resource::Rttime)
            .maximum
            .map_or(LIMIT, |m| m.min(LIMIT));
        let _ = setrlimit(
            Resource::Rttime,
            Rlimit {
                current: Some(WARNING.min(maximum)),
                maximum: Some(maximum),
            },
        );
    }
}

/// Fait passer le fil courant, et ceux qu'il lancera, après l'affichage et les autres
/// logiciels.
pub fn work_in_background() {
    #[cfg(target_os = "linux")]
    {
        let _ = rustix::process::nice(10);
    }
}

/// Ouvre une page dans le navigateur de l'utilisateur.
#[cfg(windows)]
pub fn browse(page: &str) -> std::io::Result<()> {
    // Chemin complet : un programme du même nom, à côté de Chantepart, ne doit pas passer avant.
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let explorer = std::path::Path::new(&windows).join("explorer.exe");
    Command::new(explorer).arg(page).spawn().map(drop)
}

/// Ouvre une page dans le navigateur de l'utilisateur.
#[cfg(not(windows))]
pub fn browse(page: &str) -> std::io::Result<()> {
    let mut command = Command::new("xdg-open");
    command.arg(page);
    // Les bibliothèques de l'AppImage empêcheraient le navigateur de démarrer.
    if let Some(mount) = std::env::var("APPDIR").ok().filter(|m| !m.is_empty()) {
        for (name, value) in std::env::vars() {
            match without(&value, &mount) {
                Some(kept) if kept.is_empty() => command.env_remove(name),
                Some(kept) => command.env(name, kept),
                None => &mut command,
            };
        }
        command.env_remove("GDK_BACKEND").env_remove("GTK_THEME");
    }
    command.spawn().map(drop)
}

/// Liste de dossiers privée de ceux de l'AppImage, si elle en contient.
#[cfg(not(windows))]
fn without(value: &str, mount: &str) -> Option<String> {
    value.contains(mount).then(|| {
        let kept: Vec<_> = value.split(':').filter(|p| !p.contains(mount)).collect();
        kept.join(":")
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustix::process::{Resource, getpriority_process, getrlimit};

    #[test]
    fn retire_les_dossiers_de_l_appimage() {
        let clean = |value| without(value, "/tmp/.mount_x");
        assert_eq!(clean("/usr/bin:/bin"), None);
        let mixed = clean("/tmp/.mount_x/usr/bin:/usr/bin:/bin");
        assert_eq!(mixed.as_deref(), Some("/usr/bin:/bin"));
        assert_eq!(clean("/tmp/.mount_x/usr/lib").as_deref(), Some(""));
    }

    #[test]
    fn avertit_bien_avant_la_limite() {
        warn_realtime_threads();
        let limits = getrlimit(Resource::Rttime);
        assert_eq!(limits.current, Some(WARNING));
        assert!(limits.maximum.unwrap() <= LIMIT);
        // Un second appel ne change rien.
        warn_realtime_threads();
        assert_eq!(getrlimit(Resource::Rttime), limits);
    }

    #[test]
    fn seul_le_fil_de_travail_cede_la_place() {
        let before = getpriority_process(None).unwrap();
        let inside = std::thread::spawn(|| {
            work_in_background();
            getpriority_process(None).unwrap()
        });
        assert_eq!(inside.join().unwrap(), (before + 10).min(19));
        assert_eq!(getpriority_process(None).unwrap(), before);
    }
}
