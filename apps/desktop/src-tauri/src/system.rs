//! Réglages du système d'exploitation, sans effet hors de Linux.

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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustix::process::{Resource, getpriority_process, getrlimit};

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
