//! Échec d'une commande, tel que l'interface le reçoit.

use chantepart_core::{Error, Text, text};
use serde::Serialize;

pub type Answer<T> = Result<T, Failure>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Failure {
    #[serde(flatten)]
    text: Text,
    /// L'utilisateur a renoncé : il n'y a rien à lui annoncer.
    cancelled: bool,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self {
            text: error.text(),
            cancelled: matches!(error, Error::Cancelled),
        }
    }
}

impl From<Text> for Failure {
    fn from(text: Text) -> Self {
        Self {
            text,
            cancelled: false,
        }
    }
}

pub fn no_song() -> Failure {
    text!("Aucun morceau ouvert.", "No song is open.").into()
}

pub fn no_score() -> Failure {
    text!("Aucune partition ouverte.", "No score is open.").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lisible_par_l_interface() {
        let json = |f: Failure| serde_json::to_value(f).unwrap();
        let cancelled = json(Error::Cancelled.into());
        assert_eq!(cancelled["cancelled"], true);
        let missing = json(no_song());
        assert_eq!(missing["fr"], "Aucun morceau ouvert.");
        assert_eq!(missing["en"], "No song is open.");
        assert_eq!(missing["cancelled"], false);
    }
}
