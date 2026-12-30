//! Chaîne complète, avec les vrais modèles et une voix de synthèse.
//!
//! `CHANTEPART_MODELS=… ORT_DYLIB_PATH=… cargo test --release -p chantepart-core -- --ignored`

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use chantepart_core::analysis::{Analysis, analyse};
use chantepart_core::arrange::{Options, arrange};
use chantepart_core::audio::wav;
use chantepart_core::chords::detect;
use chantepart_core::instrument::Level;
use chantepart_core::models::Models;
use chantepart_core::progress::Job;
use chantepart_core::rhythm::{RhythmOptions, track};
use chantepart_core::{Error, init_runtime};

const RATE: f32 = 44_100.0;
const TEMPO: f32 = 100.0;

/// Hauteur, position et durée en temps.
const MELODY: [(f32, f32, f32); 15] = [
    (60., 0., 1.),
    (62., 1., 1.),
    (64., 2., 1.),
    (60., 3., 1.),
    (64., 4., 1.),
    (65., 5., 1.),
    (67., 6., 2.),
    (67., 8., 0.5),
    (69., 8.5, 0.5),
    (67., 9., 1.),
    (65., 10., 1.),
    (64., 11., 1.),
    (62., 12., 1.),
    (59., 13., 1.),
    (60., 14., 2.),
];

/// Bruit reproductible.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Voix chantée rudimentaire : impulsions glottiques, formants, vibrato et consonnes.
fn sing(offset: f32) -> Vec<f32> {
    const VOWELS: [[(f32, f32); 4]; 3] = [
        [(800., 90.), (1200., 110.), (2700., 170.), (3400., 250.)],
        [
            (450.0, 70.0),
            (1900.0, 110.0),
            (2600.0, 170.0),
            (3400.0, 250.0),
        ],
        [
            (480.0, 70.0),
            (900.0, 90.0),
            (2600.0, 170.0),
            (3400.0, 250.0),
        ],
    ];
    let beat = 60.0 / TEMPO;
    let mut out = vec![0.0; ((offset + 18.0) * beat * RATE) as usize];
    let mut noise = Noise(7);
    for (index, (pitch, start, length)) in MELODY.iter().enumerate() {
        let from = ((offset + start) * beat * RATE) as usize;
        let count = (length * beat * 0.94 * RATE) as usize;
        let mut phase = 0.0;
        let mut previous = 0.0;
        let mut filters = [[0.0f32; 2]; 4];
        for i in 0..count {
            let t = i as f32 / RATE;
            let vibrato = 0.3 * (TAU * 5.5 * t).sin() * ((t - 0.2) / 0.2).clamp(0.0, 1.0);
            // Glissé depuis la note précédente.
            let glide = MELODY
                .get(index.wrapping_sub(1))
                .map_or(0.0, |p| p.0 - pitch)
                * (1.0 - t / 0.05).max(0.0).powi(2);
            let sung = pitch + vibrato + glide;
            phase = (phase + 440.0 * 2f32.powf((sung - 69.0) / 12.0) / RATE).fract();
            let pulse = (TAU * phase).sin().max(0.0).powi(2);
            let source =
                (pulse - previous) * 8.0 + (2.0 * phase - 1.0) * 0.15 + noise.next() * 0.02;
            previous = pulse;
            let mut value = 0.0;
            for (k, (frequency, width)) in VOWELS[index % 3].iter().enumerate() {
                let r = (-std::f32::consts::PI * width / RATE).exp();
                let y = (1.0 - r) * source
                    + 2.0 * r * (TAU * frequency / RATE).cos() * filters[k][0]
                    - r * r * filters[k][1];
                filters[k] = [y, filters[k][0]];
                value += y * [1.0, 0.6, 0.35, 0.2][k];
            }
            let end = (count - i) as f32 / RATE;
            out[from + i] += value * (t / 0.03).min(end / 0.04).min(1.0);
        }
        for i in 0..(0.035 * RATE) as usize {
            out[from + i - (0.03 * RATE) as usize] += noise.next() * 0.03;
        }
    }
    // Petite pièce : quelques centaines d'échos décroissants.
    let dry = out.clone();
    for _ in 0..300 {
        let delay = (noise.next().abs() * 0.35 * RATE) as usize + 200;
        let gain = noise.next() * 0.05 * (-(delay as f32) / RATE * 12.0).exp();
        for i in delay..out.len() {
            out[i] += dry[i - delay] * gain;
        }
    }
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    out.iter().map(|s| s / peak * 0.6).collect()
}

/// Accords, basse et batterie sommaires.
fn band(len: usize) -> Vec<f32> {
    const CHORDS: [[f32; 3]; 4] = [
        [48., 52., 55.],
        [48., 53., 57.],
        [48., 52., 55.],
        [47., 50., 55.],
    ];
    let beat = 60.0 / TEMPO * RATE;
    let mut noise = Noise(99);
    (0..len)
        .map(|i| {
            let position = i as f32 / beat;
            let inside = position.fract() * beat / RATE;
            let t = i as f32 / RATE;
            let tone = |p: f32| (TAU * 440.0 * 2f32.powf((p - 69.0) / 12.0) * t).sin();
            let chord = CHORDS[(position / 4.0) as usize % 4];
            let pad: f32 = chord.iter().map(|p| tone(*p) + 0.3 * tone(p + 12.0)).sum();
            let on = position as usize % 4;
            let drum = if on.is_multiple_of(2) {
                (TAU * 60.0 * inside).sin() * (-inside * 25.0).exp()
            } else {
                noise.next() * (-inside * 35.0).exp() * 0.6
            };
            let bass = tone(chord[0] - 12.0) * if on == 0 { (-inside * 2.0).exp() } else { 0.3 };
            0.05 * pad + 0.3 * drum + 0.15 * bass
        })
        .collect()
}

fn run(name: &str, samples: &[f32], solo: bool) -> Result<Analysis, Error> {
    let models = std::env::var("CHANTEPART_MODELS").expect("CHANTEPART_MODELS");
    let library = std::env::var("ORT_DYLIB_PATH").expect("ORT_DYLIB_PATH");
    init_runtime(Path::new(&library))?;
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join(name);
    std::fs::write(&path, wav(RATE as u32, 1, samples)).unwrap();
    let cancel = AtomicBool::new(false);
    let outcome = analyse(
        &path,
        &Models::new(models),
        solo,
        &Job::new(&|_, _| {}, &cancel),
    )?;
    assert_eq!(outcome.voice.len(), outcome.mix.len());
    Ok(outcome.analysis)
}

/// Nombre de notes à la fois justes et en place, au meilleur calage en temps.
fn exact(analysis: &Analysis, rhythm: RhythmOptions) -> usize {
    let score = arrange(
        analysis,
        &Options {
            instrument: "flute".into(),
            level: Level::Expert,
            keep_key: true,
            octave: 0,
            rhythm,
            spoken: Default::default(),
            follow: Default::default(),
            shift: None,
        },
        &[],
    )
    .unwrap();
    (0..16)
        .map(|shift| {
            MELODY
                .iter()
                .filter(|(pitch, start, _)| {
                    score.notes.iter().any(|n| {
                        n.start == ((start + shift as f32) * 12.0) as u32
                            && (n.pitch - *pitch as i32) % 12 == 0
                    })
                })
                .count()
        })
        .max()
        .unwrap()
}

#[test]
#[ignore = "demande les modèles d'analyse"]
fn chanson_accompagnee() {
    let voice = sing(4.0);
    let mix: Vec<f32> = voice
        .iter()
        .zip(band(voice.len()))
        .map(|(v, b)| v * 0.7 + b)
        .collect();
    // La CI rejoue cette chanson dans l'application Windows.
    if let Ok(path) = std::env::var("CHANTEPART_ECHANTILLON") {
        std::fs::write(path, wav(RATE as u32, 1, &mix)).unwrap();
    }
    let analysis = run("chanson.wav", &mix, false).unwrap();
    // Tempo, mesure et premier temps sont trouvés sans aide.
    let found = exact(&analysis, RhythmOptions::default());
    assert!(found >= 11, "{found} notes exactes sur {}", MELODY.len());

    // Do, fa, do, sol : une mesure chacun.
    let rhythm = track(&analysis.envelopes, &RhythmOptions::default());
    let chords = detect(&analysis.chromas, &rhythm, 4.into(), 0, None);
    let good = chords
        .iter()
        .filter(|c| !c.minor && [0, 5, 7].contains(&c.root));
    assert!(good.count() * 4 >= chords.len() * 3, "{chords:?}");
}

#[test]
#[ignore = "demande les modèles d'analyse"]
fn voix_seule() {
    let analysis = run("voix.wav", &sing(1.0), true).unwrap();
    let found = exact(
        &analysis,
        RhythmOptions {
            tempo: Some(TEMPO),
            ..Default::default()
        },
    );
    assert!(found >= 11, "{found} notes exactes sur {}", MELODY.len());
}

#[test]
#[ignore = "demande les modèles d'analyse"]
fn morceau_sans_chant() {
    let analysis = run("instrumental.wav", &band((RATE * 12.0) as usize), false).unwrap();
    assert!(analysis.notes.len() <= 2);
    // Il reste une mélodie à suivre : celle des instruments.
    assert!(analysis.lead.len() >= 4, "{} notes", analysis.lead.len());
}
