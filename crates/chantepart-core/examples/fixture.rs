//! Produit les données des tests d'interface à partir d'un air du domaine public.
//! `cargo run --example fixture > apps/desktop/e2e/fixture.json`
use chantepart_core::Lang;
use chantepart_core::analysis::Analysis;
use chantepart_core::arrange::{Options, arrange};
use chantepart_core::instrument::{self, Level};
use chantepart_core::musicxml;
use chantepart_core::rhythm::{Envelopes, RhythmOptions};
use chantepart_core::transcription::RawNote;
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Au clair de la lune : hauteur et durée en temps.
    let phrase = [
        (60., 1.),
        (60., 1.),
        (60., 1.),
        (62., 1.),
        (64., 2.),
        (62., 2.),
        (60., 1.),
        (64., 1.),
        (62., 1.),
        (62., 1.),
        (60., 4.),
    ];
    let mut clock = 0.0;
    let mut notes = Vec::new();
    for (pitch, beats) in phrase.iter().chain(&phrase) {
        notes.push(RawNote {
            onset: clock / 2.0,
            offset: (clock + beats) / 2.0,
            pitch: *pitch,
            spoken: false,
        });
        clock += beats;
    }
    let frames = (clock * 50.0) as usize;
    let pulse = |every: usize| {
        (0..frames)
            .map(|t| if t % every < 2 { 255 } else { 0 })
            .collect()
    };
    let analysis = Analysis {
        title: "Au clair de la lune".into(),
        artist: "Traditionnel".into(),
        duration: clock as f32 / 2.0,
        notes,
        envelopes: Envelopes {
            onset: pulse(50),
            bass: pulse(200),
            harmony: pulse(200),
        },
        chroma: [0.0; 12],
        lead: Vec::new(),
        // Do majeur et sol majeur en alternance, une mesure (deux secondes) chacun.
        chromas: (0..clock as usize * 2)
            .map(|t| {
                let root = if t / 8 % 2 == 0 { 0 } else { 7 };
                let mut frame = [0; 24];
                for step in [0, 4, 7] {
                    frame[(root + step) % 12] = 200;
                }
                frame[12 + root] = 200;
                frame
            })
            .collect(),
        loop_period: None,
        words: Vec::new(),
        written: None,
    };
    let score = arrange(
        &analysis,
        &Options {
            instrument: "clarinette-sib".into(),
            level: Level::Beginner,
            keep_key: false,
            octave: 0,
            rhythm: RhythmOptions {
                tempo: Some(120.0),
                meter: Some(4),
                downbeat_shift: 0,
                compound: None,
            },
            spoken: Default::default(),
            follow: Default::default(),
            shift: None,
        },
        &[],
    )?;
    println!(
        "{}",
        serde_json::to_string(&json!({
            "instruments": instrument::all(),
            "score": score,
            "engraving": musicxml::export(&score, &Default::default(), Lang::Fr)?,
        }))?
    );
    Ok(())
}
