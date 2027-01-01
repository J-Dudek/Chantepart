//! Projet d'Audiveris : les pages qu'il a lues jusqu'au bout, et celles qu'il a manquées.
//!
//! Quand une page le fait échouer, Audiveris n'exporte plus rien, même les pages qu'il a bien
//! lues. Son projet les contient pourtant : sans la page fautive, il les exporte aussitôt.

use std::io::{Cursor, Read, Write};

use chantepart_core::Result;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::engine::unprepared;

const BOOK: &str = "book.xml";
const MAX_BOOK: u64 = 16 * 1024 * 1024;
/// Dernière étape d'une page lue.
const LAST_STEP: &str = "PAGE";

fn book(project: &[u8]) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(project)).ok()?;
    let mut text = String::new();
    let entry = archive.by_name(BOOK).ok()?;
    entry.take(MAX_BOOK).read_to_string(&mut text).ok()?;
    Some(text)
}

fn is_read(sheet: roxmltree::Node) -> bool {
    let steps = sheet.children().find(|c| c.has_tag_name("steps"));
    let steps = steps.and_then(|s| s.text()).unwrap_or_default();
    sheet.attribute("invalid") != Some("true") && steps.split_whitespace().any(|s| s == LAST_STEP)
}

/// Pages manquées, à partir de 0. Rien si le projet est illisible.
pub fn missed(project: &[u8]) -> Option<Vec<usize>> {
    let text = book(project)?;
    let document = roxmltree::Document::parse(&text).ok()?;
    let sheets = document.root_element().children();
    Some(
        sheets
            .filter(|s| s.has_tag_name("sheet"))
            .enumerate()
            .filter(|(_, sheet)| !is_read(*sheet))
            .map(|(i, _)| i)
            .collect(),
    )
}

/// Le même projet, où les pages manquées sont déclarées sans musique.
pub fn without_missed(project: &[u8]) -> Result<Vec<u8>> {
    let text = book(project).unwrap_or_default();
    let document = roxmltree::Document::parse(&text).map_err(|e| unprepared(&e))?;
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for node in document.root_element().children() {
        let range = node.range();
        match node.tag_name().name() {
            // L'ordre des pages sera refait sans celles qui manquent.
            "score" => {
                out.push_str(&text[done..range.start]);
                done = range.end;
            }
            "sheet" if !is_read(node) && node.attribute("invalid").is_none() => {
                let name = range.start + "<sheet".len();
                out.push_str(&text[done..name]);
                out.push_str(" invalid=\"true\"");
                done = name;
            }
            _ => {}
        }
    }
    out.push_str(&text[done..]);

    let bad = |e: zip::result::ZipError| unprepared(&e);
    let mut archive = ZipArchive::new(Cursor::new(project)).map_err(bad)?;
    let mut copy = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(bad)?;
        if entry.name().map_err(bad)? != BOOK {
            copy.raw_copy_file(entry).map_err(bad)?;
        }
    }
    copy.start_file(BOOK, SimpleFileOptions::default())
        .map_err(bad)?;
    copy.write_all(out.as_bytes()).map_err(|e| unprepared(&e))?;
    Ok(copy.finish().map_err(bad)?.into_inner())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::locate::tests::{SHEET, archive};

    /// Projet dont certaines pages ont été lues jusqu'au bout.
    pub fn project(read: &[bool]) -> Vec<u8> {
        let sheets: String = (1..)
            .zip(read)
            .map(|(n, read)| {
                let last = if *read { " PAGE" } else { "" };
                format!("<sheet number=\"{n}\"><steps>LOAD BINARY CURVES{last}</steps></sheet>")
            })
            .collect();
        let book = format!(
            "<book path=\"é\">{sheets}<sheet number=\"9\" invalid=\"true\"/>\
             <score><page sheet-number=\"2\"/></score></book>"
        );
        let names = (1..).map(|n| (format!("sheet#{n}/sheet#{n}.xml"), SHEET));
        let files: Vec<_> = names.take(read.len()).collect();
        archive(
            files
                .iter()
                .map(|(name, text)| (name.as_str(), *text))
                .chain([(BOOK, book.as_str())]),
        )
    }

    #[test]
    fn ecarte_les_pages_manquees() {
        let data = project(&[true, false, true]);
        let text = book(&data).unwrap();
        assert_eq!(missed(&data), Some(vec![1, 3]));

        let rest = without_missed(&data).unwrap();
        let wanted = text
            .replace(
                "<sheet number=\"2\"",
                "<sheet invalid=\"true\" number=\"2\"",
            )
            .replace("<score><page sheet-number=\"2\"/></score>", "");
        assert_eq!(book(&rest), Some(wanted));
        // Le reste du projet est intact.
        let mut archive = ZipArchive::new(Cursor::new(rest)).unwrap();
        assert!(archive.by_name("sheet#1/sheet#1.xml").is_ok());
    }

    #[test]
    fn projet_illisible() {
        assert_eq!(missed(b"rien"), None);
        assert!(without_missed(&archive([(BOOK, "<book>")])).is_err());
    }
}
