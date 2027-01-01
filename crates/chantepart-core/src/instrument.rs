//! Profils d'instruments. Un instrument = un fichier JSON dans `instruments/`.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::{Error, Result, Text, text};

const SOURCES: &[&str] = &[
    include_str!("../instruments/clarinette-sib.json"),
    include_str!("../instruments/clarinette-mib.json"),
    include_str!("../instruments/clarinette-basse.json"),
    include_str!("../instruments/flute.json"),
    include_str!("../instruments/piccolo.json"),
    include_str!("../instruments/flute-a-bec-soprano.json"),
    include_str!("../instruments/hautbois.json"),
    include_str!("../instruments/basson.json"),
    include_str!("../instruments/saxophone-soprano.json"),
    include_str!("../instruments/saxophone-alto.json"),
    include_str!("../instruments/saxophone-tenor.json"),
    include_str!("../instruments/saxophone-baryton.json"),
    include_str!("../instruments/trompette-sib.json"),
    include_str!("../instruments/trompette-ut.json"),
    include_str!("../instruments/cornet-sib.json"),
    include_str!("../instruments/bugle-sib.json"),
    include_str!("../instruments/cor-en-fa.json"),
    include_str!("../instruments/cor-mib.json"),
    include_str!("../instruments/trombone.json"),
    include_str!("../instruments/trombone-sib.json"),
    include_str!("../instruments/euphonium-sib.json"),
    include_str!("../instruments/euphonium.json"),
    include_str!("../instruments/tuba.json"),
    include_str!("../instruments/soubassophone.json"),
    include_str!("../instruments/contrebasse-sib.json"),
    include_str!("../instruments/violon.json"),
    include_str!("../instruments/alto.json"),
    include_str!("../instruments/violoncelle.json"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Beginner,
    Intermediate,
    Expert,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Beginner, Self::Intermediate, Self::Expert];

    pub fn name(self) -> Text<&'static str> {
        let (fr, en) = match self {
            Self::Beginner => ("Débutant", "Beginner"),
            Self::Intermediate => ("Intermédiaire", "Intermediate"),
            Self::Expert => ("Expert", "Expert"),
        };
        Text { fr, en }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clef {
    /// Clé de sol.
    G2,
    /// Clé d'ut troisième ligne.
    C3,
    /// Clé de fa.
    F4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LevelProfile {
    /// Note écrite la plus grave et la plus aiguë (MIDI).
    pub range: [i32; 2],
    /// Nombre maximal d'altérations à la clé.
    pub max_accidentals: i8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Levels {
    beginner: LevelProfile,
    intermediate: LevelProfile,
    expert: LevelProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Instrument {
    pub id: String,
    pub name: Text,
    pub family: Text,
    /// Noms sous lesquels on le trouve imprimé sur une partition, en minuscules et sans accents.
    #[serde(default, skip_serializing)]
    pub aliases: Vec<String>,
    /// Demi-tons entre le son réel et la note écrite.
    pub transposition: i32,
    pub clef: Clef,
    levels: Levels,
    /// Note écrite autour de laquelle l'instrument est le plus à l'aise.
    pub centre: i32,
    /// Instrument à vent : on indique les respirations.
    pub breath: bool,
    pub sound: Sound,
}

/// De quoi faire entendre l'instrument.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sound {
    /// Banque d'enregistrements (dossier `sons`).
    pub bank: String,
    /// Demi-tons entre le registre de la banque et celui de l'instrument.
    pub shift: i32,
    /// Programme General MIDI, pour l'export.
    pub program: u8,
}

impl Instrument {
    pub fn level(&self, level: Level) -> &LevelProfile {
        match level {
            Level::Beginner => &self.levels.beginner,
            Level::Intermediate => &self.levels.intermediate,
            Level::Expert => &self.levels.expert,
        }
    }
}

static INSTRUMENTS: LazyLock<Vec<Instrument>> = LazyLock::new(|| {
    SOURCES
        .iter()
        .map(|s| serde_json::from_str(s).expect("profils vérifiés par les tests"))
        .collect()
});

pub fn all() -> &'static [Instrument] {
    &INSTRUMENTS
}

pub fn find(id: &str) -> Result<&'static Instrument> {
    all().iter().find(|i| i.id == id).ok_or_else(|| {
        Error::Invalid(text!(
            "instrument inconnu « {id} »",
            "unknown instrument “{id}”"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profils_valides() {
        let mut ids = std::collections::HashSet::new();
        for i in all() {
            assert!(ids.insert(&i.id), "doublon {}", i.id);
            for text in [&i.name, &i.family] {
                assert!(!text.fr.is_empty() && !text.en.is_empty(), "{}", i.id);
            }
            for level in Level::ALL {
                let p = i.level(level);
                let [low, high] = p.range;
                assert!(high - low >= 12, "{} : moins d'une octave", i.id);
                assert!((0..=7).contains(&p.max_accidentals));
                assert!((low..=high).contains(&i.centre), "{} : centre", i.id);
            }
            // Chaque niveau élargit le précédent.
            for (a, b) in [
                (Level::Beginner, Level::Intermediate),
                (Level::Intermediate, Level::Expert),
            ] {
                let (a, b) = (i.level(a).range, i.level(b).range);
                assert!(b[0] <= a[0] && b[1] >= a[1], "{}", i.id);
            }
        }
    }

    #[test]
    fn tous_les_fichiers_sont_declares() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/instruments");
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), all().len());
    }

    #[test]
    fn instrument_inconnu() {
        assert!(find("clarinette-sib").is_ok());
        assert!(find("../secret").is_err());
    }
}
