//! Choix de l'utilisateur, retenus d'un lancement à l'autre.

use std::path::{Path, PathBuf};

use chantepart_core::Lang;
use chantepart_core::project::write_atomic;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Langue choisie ; sinon, celle du système.
    pub lang: Option<Lang>,
    /// Chercher une mise à jour à chaque lancement.
    pub updates: bool,
    /// Dossier de la bibliothèque, s'il a été choisi.
    pub library: Option<PathBuf>,
    pub player: Option<Player>,
}

/// Musicien qui se sert de l'application : ses parties passent devant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub instrument: String,
    /// Pupitre : 2 pour une deuxième clarinette.
    #[serde(default)]
    pub desk: Option<u8>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            lang: None,
            updates: true,
            library: None,
            player: None,
        }
    }
}

pub struct Preferences {
    file: PathBuf,
}

impl Preferences {
    pub fn new(data: &Path) -> Self {
        Self {
            file: data.join("preferences.json"),
        }
    }

    /// Un fichier absent ou abîmé laisse les choix d'origine.
    pub fn read(&self) -> Choices {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    /// Le fichier est relu d'abord : une autre fenêtre a pu le changer.
    pub fn change(&self, change: impl FnOnce(&mut Choices)) {
        let mut choices = self.read();
        change(&mut choices);
        // Un dossier en lecture seule n'empêche pas de changer pour cette fois.
        if let Ok(data) = serde_json::to_vec_pretty(&choices) {
            let _ = write_atomic(&self.file, &data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retient_chaque_choix_sans_toucher_aux_autres() {
        let dir = tempfile::tempdir().unwrap();
        let one = Preferences::new(dir.path());
        assert_eq!(one.read(), Choices::default());
        one.change(|c| c.updates = false);
        Preferences::new(dir.path()).change(|c| c.lang = Some(Lang::En));
        let expected = Choices {
            lang: Some(Lang::En),
            updates: false,
            ..Choices::default()
        };
        assert_eq!(one.read(), expected);
        std::fs::write(dir.path().join("preferences.json"), "{").unwrap();
        assert_eq!(one.read(), Choices::default());
    }
}
