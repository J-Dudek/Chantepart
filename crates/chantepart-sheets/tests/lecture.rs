//! Lecture d'une vraie page avec le vrai moteur, qui est téléchargé s'il manque.
//!
//! `CHANTEPART_LECTURE=dossier cargo test --release -p chantepart-sheets -- --ignored`

use std::path::Path;
use std::sync::atomic::AtomicBool;

use chantepart_core::Lang;
use chantepart_core::instrument::Level;
use chantepart_core::progress::Job;
use chantepart_sheets::engine::Engine;
use chantepart_sheets::music;
use chantepart_sheets::sheet::{self, Part};
use chantepart_sheets::simplify::{Wish, version};
use chantepart_sheets::xml;

fn read(file: &str) -> Part {
    let dir = std::env::var("CHANTEPART_LECTURE")
        .map_or_else(|_| std::env::temp_dir().join("lecture"), Into::into);
    let cancel = AtomicBool::new(false);
    let job = Job::new(&|_, _| {}, &cancel);
    let engine = Engine::new(dir);
    engine.install(&job).unwrap();
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(file);
    let mut sheet = sheet::open(&[page], &engine, &job).unwrap();
    assert_eq!(sheet.parts.len(), 1);
    assert!(sheet.pages[0].starts_with(&[0xff, 0xd8]));
    sheet.parts.remove(0)
}

/// Hauteurs jouées et durée de chaque mesure, en noires.
fn content(part: &Part) -> (Vec<i32>, Vec<i64>) {
    let score = xml::parse(&part.xml).unwrap();
    let bars = music::bars(score.child("part").unwrap());
    let notes = bars.iter().flat_map(|b| &b.notes);
    (
        notes.filter_map(|n| n.pitch).collect(),
        bars.iter().map(|b| b.filled / music::QUARTER).collect(),
    )
}

/// Les deux lectures se suivent : le moteur ne travaille que sur une à la fois.
#[test]
#[ignore = "télécharge le moteur de lecture"]
fn lit_un_scan_et_une_photo() {
    let scan = read("partition.png");
    assert_eq!(scan.title, "Le Retour des hirondelles");
    assert_eq!(scan.instrument.as_deref(), Some("trompette-sib"));
    assert_eq!(scan.desk, Some(2));
    assert!(scan.issues.is_empty(), "{:?}", scan.issues);
    let (notes, bars) = content(&scan);
    assert_eq!(notes.len(), 71);
    assert_eq!(notes[..8], [74, 65, 77, 70, 69, 67, 74, 77]);
    // Silences comptés compris : 8, 4 et 2 mesures.
    assert_eq!(bars, [4; 37]);
    assert_eq!(scan.frames.len(), 37);

    let easy = Wish {
        instrument: "clarinette-sib".into(),
        level: Some(Level::Beginner),
        ..Wish::default()
    };
    assert!(version(&scan, &easy, Lang::Fr).unwrap().issues.is_empty());

    // La même page photographiée de biais, dans l'ombre.
    let (seen, bars) = content(&read("photo.jpg"));
    assert_eq!(bars.len(), 37);
    let right = seen.iter().zip(&notes).filter(|(a, b)| a == b).count();
    assert!(right >= 67, "{right} notes justes sur {}", notes.len());
}
