//! Fichiers projet `.chantepart` (JSON) : analyse et partitions corrigées.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::analysis::Analysis;
use crate::arrange::Arrangement;
use crate::{Error, Result};

const VERSION: u32 = 1;
const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub analysis: Analysis,
    /// Partitions corrigées à la main, par « instrument/niveau ».
    #[serde(default)]
    pub scores: BTreeMap<String, Arrangement>,
    /// Réglages de l'écran, opaques pour le moteur.
    #[serde(default)]
    pub settings: serde_json::Value,
}

impl Project {
    pub fn new(analysis: Analysis) -> Self {
        Self {
            version: VERSION,
            analysis,
            scores: BTreeMap::new(),
            settings: serde_json::Value::Null,
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path).map_err(|e| Error::file(path, e))?;
        let mut text = String::new();
        file.take(MAX_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|e| Error::Project(e.to_string()))?;
        if text.len() as u64 > MAX_BYTES {
            return Err(Error::Project("fichier trop volumineux".into()));
        }
        let project: Self =
            serde_json::from_str(&text).map_err(|e| Error::Project(e.to_string()))?;
        if project.version > VERSION {
            return Err(Error::Project(
                "il a été créé avec une version plus récente de Chantepart".into(),
            ));
        }
        project.analysis.check()?;
        Ok(project)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let data = serde_json::to_vec(self).map_err(|e| Error::Project(e.to_string()))?;
        write_atomic(path, &data)
    }
}

/// Écrit à côté puis renomme : un fichier existant n'est jamais laissé à moitié écrit.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let result = std::fs::File::create(&temporary)
        .and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|e| Error::file(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::tests::{analysis, clair};

    #[test]
    fn aller_retour() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chanson.chantepart");
        let project = Project::new(analysis(&clair()));
        project.save(&path).unwrap();
        project.save(&path).unwrap();
        let back = Project::load(&path).unwrap();
        assert_eq!(back.analysis.notes, project.analysis.notes);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn refuse_les_projets_corrompus() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.chantepart");
        std::fs::write(&path, "{\"version\":1").unwrap();
        assert!(matches!(Project::load(&path), Err(Error::Project(_))));

        let mut future = Project::new(analysis(&clair()));
        future.version = 99;
        future.save(&path).unwrap();
        assert!(Project::load(&path).is_err());

        let mut broken = Project::new(analysis(&clair()));
        broken.analysis.notes[0].onset = 1e300;
        broken.save(&path).unwrap();
        assert!(Project::load(&path).is_err());
    }
}
