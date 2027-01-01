//! Bibliothèque : des morceaux et leurs parties, rangés dans un dossier.
//!
//! Chaque morceau est un fichier `.chantepart` ordinaire : il s'ouvre, se copie et se partage
//! comme les autres. Le dossier peut être commun à un groupe.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chantepart_core::{Error, Result, text};
use serde::Serialize;

use crate::names;
use crate::sheet::{Part, Sheet, Summary};

const EXTENSION: &str = "chantepart";
/// Au-delà, le dossier n'est sans doute pas une bibliothèque.
const MOST: usize = 5000;

/// Morceau rangé.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Piece {
    /// Nom du fichier, dans le dossier.
    pub file: String,
    #[serde(flatten)]
    pub summary: Summary,
}

#[derive(Debug, Clone)]
pub struct Library {
    dir: PathBuf,
}

impl Library {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Chemin d'un morceau. Un nom qui sortirait du dossier est refusé.
    pub fn path(&self, file: &str) -> Result<PathBuf> {
        let name = Path::new(file);
        let plain = name.file_name().is_some_and(|n| n == name.as_os_str());
        let known = name.extension().is_some_and(|e| e == EXTENSION);
        if plain && known {
            Ok(self.dir.join(name))
        } else {
            Err(Error::Invalid(text!(
                "ce morceau n'est pas dans la bibliothèque",
                "this piece is not in the library"
            )))
        }
    }

    /// Nom du fichier d'un morceau, si ce chemin est dans la bibliothèque.
    pub fn name_of(&self, path: &Path) -> Option<String> {
        let inside = path.parent()? == self.dir;
        inside.then(|| path.file_name()?.to_str().map(str::to_owned))?
    }

    /// Morceaux, par ordre alphabétique. Ce qui n'est pas une partition est ignoré.
    pub fn pieces(&self) -> Result<Vec<Piece>> {
        if !self.dir.is_dir() {
            return Ok(Vec::new());
        }
        let entries = std::fs::read_dir(&self.dir).map_err(|e| Error::file(&self.dir, e))?;
        let mut pieces: Vec<Piece> = entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == EXTENSION))
            .take(MOST)
            .filter_map(|path| {
                Some(Piece {
                    file: self.name_of(&path)?,
                    summary: Sheet::summary(&path).ok()??,
                })
            })
            .collect();
        pieces.sort_by_cached_key(|p| (names::normalize(&p.summary.title), p.file.clone()));
        Ok(pieces)
    }

    /// Range des parties : dans un morceau déjà présent, ou dans un nouveau, sous le nom `name`.
    /// Une partie de même nom est remplacée. Rend le nom du fichier.
    pub fn add(&self, sheet: &Sheet, into: Option<&str>, name: &str) -> Result<String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::file(&self.dir, e))?;
        let Some(file) = into else {
            let file = self.free_name(name);
            sheet.save(&self.dir.join(&file))?;
            return Ok(file);
        };
        let path = self.path(file)?;
        let mut piece = Sheet::load(&path)?.ok_or_else(|| {
            Error::Invalid(text!(
                "ce fichier n'est pas une partition",
                "this file is not a score"
            ))
        })?;
        piece.take(sheet);
        piece.save(&path)?;
        Ok(file.to_owned())
    }

    /// Nom libre : aucun morceau n'en remplace un autre.
    fn free_name(&self, name: &str) -> String {
        (1..)
            .map(|i| match i {
                1 => format!("{name}.{EXTENSION}"),
                _ => format!("{name} ({i}).{EXTENSION}"),
            })
            .find(|file| !self.dir.join(file).exists())
            .unwrap_or_default()
    }

    /// Efface un morceau.
    pub fn remove(&self, file: &str) -> Result<()> {
        let path = self.path(file)?;
        std::fs::remove_file(&path).map_err(|e| Error::file(&path, e))
    }
}

impl Sheet {
    /// Ajoute les parties d'une autre partition du même morceau, avec leurs pages d'origine. Une
    /// partie de même nom est remplacée ; l'en-tête est celui du morceau.
    fn take(&mut self, other: &Self) {
        let (title, composer, arranger) = self
            .parts
            .first()
            .map(|p| (p.title.clone(), p.composer.clone(), p.arranger.clone()))
            .unwrap_or_default();
        let shift = self.pages.len();
        self.pages.extend(other.pages.iter().cloned());
        for part in &other.parts {
            let mut part = Part {
                title: title.clone(),
                composer: composer.clone(),
                arranger: arranger.clone(),
                ..part.clone()
            };
            for page in &mut part.pages {
                *page += shift;
            }
            let same = |p: &Part| {
                !part.label.is_empty()
                    && names::normalize(&p.label) == names::normalize(&part.label)
            };
            match self.parts.iter().position(same) {
                Some(i) => self.parts[i] = part,
                None => self.parts.push(part),
            }
        }
        self.drop_unused_pages();
    }

    /// Oublie les pages d'origine qu'aucune partie ne montre plus.
    fn drop_unused_pages(&mut self) {
        let used: BTreeSet<usize> = self.parts.iter().flat_map(|p| &p.pages).copied().collect();
        if used.len() == self.pages.len() {
            return;
        }
        let kept: Vec<usize> = used.into_iter().collect();
        self.pages = kept
            .iter()
            .filter_map(|i| self.pages.get(*i).cloned())
            .collect();
        for page in self.parts.iter_mut().flat_map(|p| &mut p.pages) {
            *page = kept.binary_search(page).unwrap_or_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};
    use crate::sheet::import;

    fn sheet(title: &str, label: &str, pages: usize) -> Sheet {
        let text = score(&[&format!("{START}{}", note("C5", 8))]).to_document();
        let mut sheet = import(text.as_bytes(), "a.xml").unwrap();
        sheet.pages = (0..pages).map(|i| vec![i as u8; 3]).collect();
        let part = &mut sheet.parts[0];
        part.title = title.into();
        part.label = label.into();
        part.pages = (0..pages).collect();
        sheet
    }

    #[test]
    fn range_et_retrouve_les_morceaux() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path().join("biblio"));
        assert!(library.pieces().unwrap().is_empty());
        let march = library
            .add(&sheet("Marche", "Clarinette 1", 2), None, "Marche")
            .unwrap();
        let other = library
            .add(&sheet("Élégie", "Clarinette 2", 0), None, "Marche")
            .unwrap();
        assert_eq!(
            (march.as_str(), other.as_str()),
            ("Marche.chantepart", "Marche (2).chantepart")
        );
        std::fs::write(library.dir().join("note.txt"), "rien").unwrap();
        std::fs::write(library.dir().join("abime.chantepart"), "rien").unwrap();
        let pieces = library.pieces().unwrap();
        let titles: Vec<_> = pieces.iter().map(|p| p.summary.title.as_str()).collect();
        // L'accent ne compte pas dans l'ordre alphabétique.
        assert_eq!(titles, ["Élégie", "Marche"]);
        assert_eq!(pieces[0].summary.parts[0].desk, Some(2));
        assert_eq!(library.name_of(&library.dir().join(&march)), Some(march));
    }

    #[test]
    fn complete_un_morceau_avec_d_autres_parties() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path());
        let file = library
            .add(&sheet("Marche", "Clarinette 1", 2), None, "Marche")
            .unwrap();
        library
            .add(&sheet("MARCHE !", "Trompette", 1), Some(&file), "")
            .unwrap();
        let whole = Sheet::load(&library.path(&file).unwrap()).unwrap().unwrap();
        assert_eq!(whole.parts.len(), 2);
        assert_eq!(whole.parts[1].title, "Marche");
        assert_eq!(whole.parts[1].pages, [2]);
        // Une nouvelle version de la même partie la remplace, et ses pages avec elle.
        library
            .add(&sheet("Marche", "clarinette 1", 1), Some(&file), "")
            .unwrap();
        let whole = Sheet::load(&library.path(&file).unwrap()).unwrap().unwrap();
        assert_eq!(whole.parts.len(), 2);
        assert_eq!(whole.pages.len(), 2);
        assert_eq!(
            (&whole.parts[0].pages, &whole.parts[1].pages),
            (&vec![1], &vec![0])
        );
    }

    #[test]
    fn ne_sort_pas_du_dossier() {
        let library = Library::new("/biblio");
        for file in [
            "../a.chantepart",
            "/a.chantepart",
            "b/a.chantepart",
            "a.txt",
            "",
            "..",
        ] {
            assert!(library.path(file).is_err(), "{file}");
        }
        assert!(
            library
                .name_of(Path::new("/ailleurs/a.chantepart"))
                .is_none()
        );
    }

    #[test]
    fn efface_un_morceau() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path());
        let file = library
            .add(&sheet("Marche", "Clarinette", 0), None, "Marche")
            .unwrap();
        library.remove(&file).unwrap();
        assert!(library.pieces().unwrap().is_empty());
        assert!(library.remove(&file).is_err());
    }
}
