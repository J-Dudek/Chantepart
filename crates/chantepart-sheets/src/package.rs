//! Ouvre les paquets d'installation d'Audiveris sans les installer.
//!
//! Un seul fichier est publié par système : un `.deb` pour Linux, un `.msi` pour Windows. Les
//! deux contiennent la même chose, un dossier `app` (le programme) et un dossier `runtime` (son
//! Java). On n'en tire que ce qui sert ; aucun script d'installation n'est lancé.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use chantepart_core::{Error, Result};

/// Taille totale au-delà de laquelle un paquet est refusé.
const MAX_TOTAL: u64 = 600 * 1024 * 1024;

fn bad(e: impl std::fmt::Display) -> Error {
    Error::Checksum(format!("Audiveris : {e}"))
}

/// Copie dans `target` les dossiers `app` et `runtime` du paquet.
pub fn unpack(package: &Path, target: &Path) -> Result<()> {
    let mut file = File::open(package).map_err(|e| Error::file(package, e))?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic).map_err(bad)?;
    file.seek(SeekFrom::Start(0)).map_err(bad)?;
    let mut place = Place {
        target,
        written: 0,
        files: 0,
    };
    if &magic == b"!<arch>\n" {
        open_deb(file, &mut place)?;
    } else {
        open_msi(file, &mut place)?;
    }
    if place.files == 0 {
        return Err(bad("paquet vide"));
    }
    Ok(())
}

struct Place<'a> {
    target: &'a Path,
    written: u64,
    files: usize,
}

impl Place<'_> {
    /// Écrit un fichier du paquet, si on en a besoin.
    fn put(&mut self, path: &Path, source: &mut dyn Read, runnable: bool) -> Result<()> {
        if !wanted(path) {
            return Ok(());
        }
        let place = self.target.join(path);
        if let Some(folder) = place.parent() {
            std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
        }
        let mut out = File::create(&place).map_err(|e| Error::file(&place, e))?;
        let left = MAX_TOTAL - self.written;
        let size = std::io::copy(&mut source.take(left + 1), &mut out)
            .map_err(|e| Error::file(&place, e))?;
        if size > left {
            return Err(bad("paquet trop volumineux"));
        }
        self.written += size;
        self.files += 1;
        #[cfg(unix)]
        if runnable {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&place, mode).map_err(|e| Error::file(&place, e))?;
        }
        #[cfg(not(unix))]
        let _ = runnable;
        Ok(())
    }
}

/// Fichiers utiles, par leur chemin à partir de `app` ou `runtime`.
fn wanted(path: &Path) -> bool {
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    let depth = path.components().count();
    let name = path.to_string_lossy();
    plain
        && if path.starts_with("app") {
            depth == 2 && path.extension().is_some_and(|e| e == "jar") && !name.contains("arm64")
        } else {
            path.starts_with("runtime") && depth > 1
        }
}

/// Archive `ar` contenant `data.tar.zst`.
fn open_deb(mut file: File, place: &mut Place) -> Result<()> {
    const HEADER: usize = 60;
    file.seek(SeekFrom::Start(8)).map_err(bad)?;
    loop {
        let mut header = [0; HEADER];
        file.read_exact(&mut header)
            .map_err(|_| bad("données absentes"))?;
        let field = |range: std::ops::Range<usize>| {
            String::from_utf8_lossy(&header[range]).trim().to_owned()
        };
        let size: u64 = field(48..58).parse().map_err(bad)?;
        if field(0..16).starts_with("data.tar.zst") {
            let data = (&mut file).take(size);
            let plain = ruzstd::decoding::StreamingDecoder::new(data).map_err(bad)?;
            return open_tar(plain, place);
        }
        // Les membres sont alignés sur deux octets.
        let next = i64::try_from(size + size % 2).map_err(bad)?;
        file.seek(SeekFrom::Current(next)).map_err(bad)?;
    }
}

fn open_tar(data: impl Read, place: &mut Place) -> Result<()> {
    let mut tar = tar::Archive::new(data);
    for entry in tar.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        // Les liens (textes de licence en double) sont laissés de côté.
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(bad)?.into_owned();
        let Ok(path) = path
            .strip_prefix(".")
            .unwrap_or(&path)
            .strip_prefix("opt/audiveris/lib")
            .map(Path::to_owned)
        else {
            continue;
        };
        let runnable = entry.header().mode().is_ok_and(|m| m & 0o100 != 0);
        place.put(&path, &mut entry, runnable)?;
    }
    Ok(())
}

/// Base d'installation Windows : ses tables disent où va chaque fichier du `.cab` joint.
fn open_msi(file: File, place: &mut Place) -> Result<()> {
    let mut package = msi::Package::open(file).map_err(bad)?;
    let paths = msi_paths(&mut package)?;
    let stream = package
        .streams()
        .find(|s| s.ends_with(".cab"))
        .ok_or_else(|| bad("données absentes"))?;
    let data = package.read_stream(&stream).map_err(bad)?;
    let mut cabinet = cab::Cabinet::new(data).map_err(bad)?;
    let names: Vec<String> = cabinet
        .folder_entries()
        .flat_map(|f| f.file_entries())
        .map(|f| f.name().to_owned())
        .collect();
    for name in names {
        if let Some(path) = paths.get(&name).filter(|p| wanted(p)) {
            let mut source = cabinet.read_file(&name).map_err(bad)?;
            place.put(path, &mut source, false)?;
        }
    }
    Ok(())
}

/// Chemin de chaque fichier, à partir du dossier d'installation.
fn msi_paths(package: &mut msi::Package<File>) -> Result<HashMap<String, PathBuf>> {
    let mut table = |name: &str, columns: [usize; 3]| -> Result<Vec<[String; 3]>> {
        let rows = package.select_rows(msi::Select::table(name)).map_err(bad)?;
        Ok(rows
            .filter(|row| columns.iter().all(|c| *c < row.len()))
            .map(|row| columns.map(|c| row[c].as_str().unwrap_or_default().to_owned()))
            .collect())
    };
    let folders: HashMap<String, (String, String)> = table("Directory", [0, 1, 2])?
        .into_iter()
        .map(|[id, parent, name]| (id, (parent, long_name(&name))))
        .collect();
    let components: HashMap<String, String> = table("Component", [0, 2, 2])?
        .into_iter()
        .map(|[id, folder, _]| (id, folder))
        .collect();
    let mut out = HashMap::new();
    for [id, component, name] in table("File", [0, 1, 2])? {
        let mut path = vec![long_name(&name)];
        let mut at = components.get(&component);
        // Une base abîmée pourrait boucler : aucun dossier n'est aussi profond.
        while let Some(folder) = at.filter(|f| *f != "INSTALLDIR" && path.len() < 32) {
            let Some((parent, name)) = folders.get(folder) else {
                break;
            };
            path.push(name.clone());
            at = Some(parent);
        }
        path.reverse();
        out.insert(id, path.iter().collect());
    }
    Ok(out)
}

/// « COURT~1|nom long » → « nom long ».
fn long_name(name: &str) -> String {
    name.rsplit('|').next().unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn ne_garde_que_l_utile() {
        for path in ["app/audiveris.jar", "runtime/bin/java", "runtime/lib/x/y"] {
            assert!(wanted(Path::new(path)), "{path}");
        }
        for path in [
            "app/org/a.class",
            "app/leptonica-linux-arm64.jar",
            "bin/Audiveris",
            "runtime/../../evil",
            "/runtime/bin/java",
            "../app/a.jar",
        ] {
            assert!(!wanted(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn ouvre_un_deb() {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, mode) in [
            ("./opt/audiveris/lib/app/audiveris.jar", 0o644),
            ("./opt/audiveris/lib/runtime/bin/java", 0o755),
            ("./opt/audiveris/bin/Audiveris", 0o755),
            ("./etc/passwd", 0o644),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(3);
            header.set_mode(mode);
            header.set_cksum();
            tar.append_data(&mut header, path, &b"abc"[..]).unwrap();
        }
        let data = ruzstd::encoding::compress_to_vec(
            &tar.into_inner().unwrap()[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("a.deb");
        let mut deb = File::create(&package).unwrap();
        deb.write_all(b"!<arch>\n").unwrap();
        for (name, content) in [("debian-binary", b"2.0"), ("control", b"xyz")] {
            writeln!(deb, "{name:<48}{:<10}`", content.len()).unwrap();
            deb.write_all(content).unwrap();
            deb.write_all(b"\n").unwrap();
        }
        writeln!(deb, "{:<48}{:<10}`", "data.tar.zst", data.len()).unwrap();
        deb.write_all(&data).unwrap();
        drop(deb);

        let target = dir.path().join("moteur");
        unpack(&package, &target).unwrap();
        assert!(target.join("app/audiveris.jar").is_file());
        assert!(target.join("runtime/bin/java").is_file());
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &str| target.join(p).metadata().unwrap().permissions().mode();
            assert_eq!(mode("runtime/bin/java") & 0o111, 0o111);
            assert_eq!(mode("app/audiveris.jar") & 0o111, 0);
        }
    }

    #[test]
    fn refuse_un_faux_paquet() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("a.msi");
        for content in [&b""[..], b"!<arch>\n", b"n'importe quoi de plus long"] {
            std::fs::write(&package, content).unwrap();
            assert!(unpack(&package, &dir.path().join("m")).is_err());
        }
    }
}
