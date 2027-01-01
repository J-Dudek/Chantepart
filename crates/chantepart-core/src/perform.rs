//! Joue une partition avec de vrais sons d'instruments.
//!
//! Chaque note part d'un enregistrement (voir `scripts/sons.py`). Ce qui sépare un musicien
//! d'un séquenceur vient ensuite : notes liées ou articulées, phrases qui montent puis se
//! posent, appuis de la mesure, petites irrégularités, et la salle autour.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::Deserialize;

use crate::arrange::Arrangement;
use crate::audio::{self, SAMPLE_RATE};
use crate::instrument::{self, Instrument};
use crate::notation::Note;
use crate::{Error, Result, patch, text};

pub const RATE: u32 = SAMPLE_RATE;
const RATE_F: f64 = RATE as f64;

macro_rules! banks {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../sons/", $name, ".ogg")))),*]
    };
}

static FILES: &[(&str, &[u8])] = banks![
    "alto",
    "basson",
    "clarinette",
    "cor",
    "flute",
    "flute-droite",
    "hautbois",
    "saxophone",
    "trombone",
    "trompette",
    "tuba",
    "violon",
    "violoncelle",
];

static ZONES: LazyLock<HashMap<String, Vec<Zone>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../sons/sons.json")).expect("vérifié par les tests")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Layer {
    #[serde(rename = "doux")]
    Soft,
    #[serde(rename = "fort")]
    Loud,
}

/// Une note enregistrée. Les positions sont en échantillons.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Zone {
    layer: Layer,
    pitch: f64,
    start: usize,
    loop_start: usize,
    loop_end: usize,
}

struct Bank {
    zones: &'static [Zone],
    samples: Vec<f32>,
}

/// Les banques servent plusieurs fois : on ne les décode qu'une.
fn bank(name: &str) -> Result<Arc<Bank>> {
    static LOADED: LazyLock<Mutex<HashMap<String, Arc<Bank>>>> = LazyLock::new(Mutex::default);
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(bank) = loaded.get(name) {
        return Ok(bank.clone());
    }
    let unknown = || Error::Invalid(text!("son inconnu « {name} »", "unknown sound “{name}”"));
    let (_, data) = FILES.iter().find(|f| f.0 == name).ok_or_else(unknown)?;
    let zones = ZONES.get(name).ok_or_else(unknown)?;
    let mut samples = audio::decode_from(Box::new(Cursor::new(*data)), Some("ogg"))?.mono();
    // La compression décale un peu les ondes : ce fondu rend la boucle exacte.
    const BLEND: usize = 256;
    for z in zones {
        for k in 0..BLEND {
            let (to, from) = (z.loop_end - BLEND + k, z.loop_start - BLEND + k);
            let mix = (k + 1) as f32 / BLEND as f32;
            samples[to] = samples[to] * (1.0 - mix) + samples[from] * mix;
        }
    }
    let bank = Arc::new(Bank { zones, samples });
    loaded.insert(name.to_owned(), bank.clone());
    Ok(bank)
}

/// Une note telle qu'elle sera jouée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Played {
    /// Début et fin, en secondes.
    pub from: f64,
    pub to: f64,
    /// Hauteur réelle (MIDI).
    pub pitch: f64,
    /// Nuance, de 0 à 1.
    pub force: f32,
    /// Son plein plutôt que doux. Il ne change pas au milieu d'une phrase.
    pub loud: bool,
    /// Liée à la précédente, à la suivante.
    pub tied_in: bool,
    pub tied_out: bool,
    /// Dernière note d'une phrase.
    pub closing: bool,
}

impl Played {
    fn layer(&self) -> Layer {
        if self.loud { Layer::Loud } else { Layer::Soft }
    }
}

/// Rend la partition en stéréo entrelacée, à [`RATE`]. À la vitesse 1, l'instant 0 est
/// celui de l'enregistrement.
pub fn perform(score: &Arrangement, speed: f32) -> Result<Vec<f32>> {
    let speed = f64::from(speed.clamp(0.25, 2.0));
    let profile = instrument::find(&score.instrument)?;
    play(profile, &interpret(score, profile.transposition, speed))
}

/// Joue des notes avec le son d'un instrument, dans la même salle.
pub fn play(profile: &Instrument, notes: &[Played]) -> Result<Vec<f32>> {
    let bank = bank(&profile.sound.bank)?;
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    let sane =
        |n: &Played| n.from.is_finite() && n.to.is_finite() && (-24.0..=151.0).contains(&n.pitch);
    if !notes.iter().all(sane) {
        return Err(Error::Invalid(text!("note injouable", "unplayable note")));
    }
    let end = notes.iter().map(|n| n.to).fold(0.0, f64::max);
    if end > f64::from(audio::MAX_MINUTES) * 240.0 {
        return Err(Error::Invalid(text!(
            "partition trop longue",
            "score too long"
        )));
    }
    let mut dry = vec![0.0f32; ((end + 2.5) * RATE_F) as usize];
    for note in notes {
        sound(&mut dry, &bank, note, f64::from(profile.sound.shift));
    }
    Ok(room(&dry))
}

/// Décide de la façon de jouer chaque note.
fn interpret(score: &Arrangement, transposition: i32, speed: f64) -> Vec<Played> {
    let time = score.time();
    let at = |tick: u32| patch::seconds(&score.beats, time.beat(), tick) / speed;
    let notes = &score.notes;
    let mean = |notes: &[Note]| {
        notes.iter().map(|n| n.pitch as f32).sum::<f32>() / notes.len().max(1) as f32
    };
    let overall = mean(notes);
    let mut out = Vec::with_capacity(notes.len());
    let mut start = 0;
    while start < notes.len() {
        // Une phrase finit sur une respiration ou un silence d'une croche.
        let mut end = start + 1;
        while end < notes.len()
            && !notes[end - 1].breath
            && notes[end].start < notes[end - 1].end() + 6
        {
            end += 1;
        }
        let phrase = &notes[start..end];
        // Les phrases aiguës sont les plus intenses.
        let level = (0.5 + (mean(phrase) - overall) * 0.04).clamp(0.35, 0.7);
        let span = f64::from(phrase[phrase.len() - 1].end() - phrase[0].start);
        for (i, note) in phrase.iter().enumerate() {
            let place = f64::from(note.start - phrase[0].start) / span.max(1.0);
            let arch = (place.powf(0.8) * std::f64::consts::PI).sin() as f32 * 0.16;
            let accent = match note.start % time.bar() {
                0 => 0.07,
                t if t.is_multiple_of(time.beat()) => 0.02,
                _ => -0.03,
            };
            let height = ((note.pitch as f32 - mean(phrase)) * 0.015).clamp(-0.08, 0.08);
            let next = phrase.get(i + 1);
            let joined = |n: &Note, next: &Note| n.slur && next.start <= n.end();
            let tied_in = i > 0 && joined(&phrase[i - 1], note);
            // Petites irrégularités, toujours les mêmes pour une note donnée.
            let hash = note.start.wrapping_mul(2_654_435_761) ^ (note.pitch as u32) << 7;
            let wobble = |shift: u32| f64::from((hash >> shift) & 255) / 127.5 - 1.0;
            let late = if tied_in { 0.0 } else { wobble(3) * 0.005 };
            let (from, to) = (at(note.start), at(note.end()));
            // Une note détachée laisse passer un peu d'air avant la suivante.
            let air = match next {
                Some(n) if joined(note, n) => 0.0,
                Some(n) if n.start <= note.end() => ((to - from) * 0.06).min(0.03),
                _ => 0.0,
            };
            out.push(Played {
                from: (from + late).max(0.0),
                to: (to - air).max(from + 0.04),
                pitch: f64::from(note.pitch - transposition) + wobble(13) * 0.03,
                force: (level + arch + accent + height).clamp(0.15, 1.0),
                loud: level >= 0.48,
                tied_in,
                tied_out: next.is_some_and(|n| joined(note, n)),
                closing: next.is_none(),
            });
        }
        start = end;
    }
    out
}

/// Ajoute une note à `out`. `shift` déplace le registre d'une banque : une clarinette basse
/// est une clarinette une octave plus bas, un saxophone ténor un alto plus grand.
fn sound(out: &mut [f32], bank: &Bank, note: &Played, shift: f64) {
    const LEGATO: f64 = 0.045;
    let wanted = note.pitch - shift;
    let near = |z: &&Zone| (z.pitch - wanted).abs();
    let closest = |layer| {
        bank.zones
            .iter()
            .filter(|z| z.layer == layer)
            .min_by(|a, b| near(a).total_cmp(&near(b)))
    };
    let Some(zone) = closest(note.layer()).or_else(|| closest(Layer::Loud)) else {
        return;
    };
    let rate = 2f64.powf((note.pitch - zone.pitch) / 12.0);
    // Liée, la note entre sans attaque, en se fondant dans la précédente.
    let (lead, skip) = if note.tied_in {
        (LEGATO / 2.0, 0.16 * RATE_F)
    } else {
        (0.012, 0.0)
    };
    let first = ((note.from - lead) * RATE_F).max(0.0) as usize;
    // Suivie d'une autre, une note s'éteint vite ; seule, elle résonne un peu.
    let release = if note.closing { 0.12 } else { 0.035 };
    let hold = (note.to - note.from + lead) * RATE_F
        + if note.tied_out {
            -LEGATO / 2.0 * RATE_F
        } else {
            0.0
        };
    let total = (hold + release * 5.0 * RATE_F) as usize;
    let gain = 10f32.powf((note.force - 0.6) * 18.0 / 20.0);
    // Jouée doucement, une note perd ses harmoniques aiguës.
    let cutoff = 1_800.0 * 2f32.powf(note.force * 4.0);
    let smooth = 1.0 - (-std::f32::consts::TAU * cutoff / RATE as f32).exp();
    let (mut low, mut lower) = (0.0f32, 0.0f32);
    let mut position = zone.start as f64 + skip;
    let length = (zone.loop_end - zone.loop_start) as f64;
    let seconds = note.to - note.from;
    for k in 0..total {
        let Some(cell) = out.get_mut(first + k) else {
            break;
        };
        if position >= zone.loop_end as f64 {
            let start = zone.loop_start as f64;
            position = start + (position - start) % length;
        }
        let t = k as f64;
        let mut level = 1.0;
        if note.tied_in && t < LEGATO * RATE_F {
            level = (t / (LEGATO * RATE_F) * std::f64::consts::FRAC_PI_2).sin();
        }
        if note.closing && seconds > 0.5 {
            // La fin de phrase se pose.
            level *= 1.0 - 0.45 * (t / hold).min(1.0).powi(3);
        }
        if t > hold && note.tied_out {
            // Fondu exactement inverse de celui de la note suivante.
            let place = ((t - hold) / (LEGATO * RATE_F)).min(1.0);
            level *= (place * std::f64::consts::FRAC_PI_2).cos();
        } else if t > hold {
            level *= (-(t - hold) / (release * 0.4 * RATE_F)).exp();
        }
        let raw = read(&bank.samples, position) * level as f32;
        low += smooth * (raw - low);
        lower += smooth * (low - lower);
        *cell += lower * gain;
        position += rate;
    }
}

/// Lecture entre deux échantillons (interpolation d'Hermite).
fn read(samples: &[f32], position: f64) -> f32 {
    let i = position as usize;
    let x = (position - i as f64) as f32;
    let s = |k: usize| samples.get(k).copied().unwrap_or(0.0);
    let (a, b, c, d) = (s(i.saturating_sub(1)), s(i), s(i + 1), s(i + 2));
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * x + c2) * x + c1) * x + b
}

/// Place le son dans une petite salle de concert, en stéréo.
fn room(dry: &[f32]) -> Vec<f32> {
    const LINES: usize = 8;
    /// Longueurs premières entre elles, de 30 à 80 ms : aucun écho ne ressort.
    const DELAYS: [usize; LINES] = [1_327, 1_559, 1_801, 2_053, 2_311, 2_687, 3_019, 3_467];
    const DECAY: f32 = 1.5;
    const WET: f32 = 0.2;
    const EARLY: [(usize, f32, usize); 6] = [
        (487, 0.30, 0),
        (701, 0.26, 1),
        (1_013, 0.20, 1),
        (1_361, 0.17, 0),
        (1_787, 0.12, 0),
        (2_161, 0.10, 1),
    ];
    let mut lines: Vec<Vec<f32>> = DELAYS.iter().map(|d| vec![0.0; *d]).collect();
    let gains = DELAYS.map(|d| 10f32.powf(-3.0 * d as f32 / RATE as f32 / DECAY));
    let mut damped = [0.0f32; LINES];
    let mut out = Vec::with_capacity(dry.len() * 2);
    for (t, input) in dry.iter().enumerate() {
        let mut taps = [0.0; LINES];
        for (tap, (line, delay)) in taps.iter_mut().zip(lines.iter().zip(DELAYS)) {
            *tap = line[t % delay];
        }
        let sum: f32 = taps.iter().sum::<f32>() * 2.0 / LINES as f32;
        for k in 0..LINES {
            // Les murs absorbent l'aigu.
            damped[k] += 0.45 * (taps[k] - sum - damped[k]);
            lines[k][t % DELAYS[k]] = input * 0.35 + damped[k] * gains[k];
        }
        let mut sides = [*input; 2];
        for (delay, gain, side) in EARLY {
            if let Some(past) = t.checked_sub(delay) {
                sides[side] += dry[past] * gain * 0.6;
                sides[1 - side] += dry[past] * gain * 0.25;
            }
        }
        for (side, value) in sides.iter().enumerate() {
            let wet: f32 = (0..LINES)
                .map(|k| {
                    let sign = if (k >> side) & 1 == 0 { 1.0 } else { -1.0 };
                    taps[k] * sign
                })
                .sum();
            out.push(value + wet * WET);
        }
    }
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        out.iter_mut().for_each(|s| *s *= 0.75 / peak);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::tests::{analysis, clair, options};
    use crate::arrange::{Options, arrange};
    use crate::instrument::{Level, all};

    fn score(id: &str, level: Level) -> Arrangement {
        let options = Options {
            keep_key: true,
            ..options(id, level)
        };
        arrange(&analysis(&clair()), &options, &[]).unwrap()
    }

    fn left(sound: &[f32], from: f64, to: f64) -> Vec<f32> {
        sound[(from * RATE_F) as usize * 2..(to * RATE_F) as usize * 2]
            .iter()
            .step_by(2)
            .copied()
            .collect()
    }

    fn level(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Écart, en demi-tons, entre un son et la hauteur attendue.
    fn detune(x: &[f32], midi: f64) -> f64 {
        let period = RATE_F / (440.0 * 2f64.powf((midi - 69.0) / 12.0));
        let score = |lag: f64| -> f64 {
            (0..x.len() - (period * 4.5) as usize)
                .map(|i| f64::from(x[i]) * f64::from(read(x, i as f64 + lag * 4.0)))
                .sum()
        };
        (-30..=30)
            .map(|k| f64::from(k) * 0.05)
            .max_by(|a, b| {
                let of = |d: f64| score(period * 2f64.powf(-d / 12.0));
                of(*a).total_cmp(&of(*b))
            })
            .unwrap()
    }

    #[test]
    fn banques_completes_et_justes() {
        assert_eq!(FILES.len(), ZONES.len());
        for i in all() {
            let bank = bank(&i.sound.bank).unwrap();
            assert!(bank.zones.iter().any(|z| z.layer == Layer::Loud));
            for z in bank.zones {
                assert!(z.start < z.loop_start && z.loop_end <= bank.samples.len());
                assert!(z.loop_end - z.loop_start > 20_000);
            }
            // Toute l'étendue de l'instrument reste proche d'une note enregistrée.
            let [low, high] = i.level(Level::Expert).range;
            for written in low..=high {
                let wanted = f64::from(written - i.transposition - i.sound.shift);
                let gap = bank
                    .zones
                    .iter()
                    .map(|z| (z.pitch - wanted).abs())
                    .fold(99.0, f64::min);
                assert!(gap <= 9.5, "{} : {written} à {gap}", i.id);
            }
        }
    }

    #[test]
    fn chaque_instrument_joue_juste_et_a_temps() {
        for i in all() {
            let s = score(&i.id, Level::Expert);
            let sound = perform(&s, 1.0).unwrap();
            assert!(sound.iter().all(|x| x.is_finite() && x.abs() <= 0.76));
            for n in s.notes.iter().filter(|n| n.duration >= 12) {
                let from = f64::from(patch::seconds(&s.beats, 12, n.start) as f32);
                let part = left(&sound, from + 0.18, from + 0.4);
                assert!(level(&part) > 0.01, "{} : note muette", i.id);
                let gap = detune(&part, f64::from(n.pitch - i.transposition));
                assert!(gap.abs() <= 0.35, "{} : {gap} demi-ton", i.id);
            }
            // Silence avant la première note.
            let start = patch::seconds(&s.beats, 12, s.notes[0].start);
            if start > 0.1 {
                assert!(level(&left(&sound, 0.0, start - 0.05)) < 1e-4);
            }
        }
    }

    #[test]
    fn les_longues_tenues_ne_claquent_pas() {
        for i in all() {
            let mut s = score(&i.id, Level::Expert);
            s.notes.truncate(1);
            s.notes[0].duration = 12 * 16;
            s.beats = (0..20).map(|b| b as f32 * 0.5).collect();
            let sound = perform(&s, 1.0).unwrap();
            let start = patch::seconds(&s.beats, 12, s.notes[0].start);
            // Niveau par dixième de seconde : ni trou ni bosse aux reprises de la boucle.
            let levels: Vec<f32> = (4..70)
                .map(|k| {
                    level(&left(
                        &sound,
                        start + f64::from(k) * 0.1,
                        start + f64::from(k + 1) * 0.1,
                    ))
                })
                .collect();
            for w in levels.windows(2) {
                assert!((w[1] / w[0]).ln().abs() < 0.55, "{} : {w:?}", i.id);
            }
        }
    }

    #[test]
    fn aucun_clic() {
        for i in all() {
            let s = score(&i.id, Level::Expert);
            let sound = perform(&s, 1.0).unwrap();
            // Un clic est une cassure bien plus forte que celles du son qui l'entoure.
            let edges: Vec<f32> = sound
                .iter()
                .step_by(2)
                .copied()
                .collect::<Vec<f32>>()
                .windows(4)
                .map(|w| (w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).abs())
                .collect();
            for (k, part) in edges.chunks(4_410).enumerate() {
                let worst = part.iter().copied().fold(0.0, f32::max);
                let usual = crate::dsp::quantile(part, 0.98).max(2e-4);
                assert!(
                    worst / usual < 14.0,
                    "{} à {:.1} s : {}",
                    i.id,
                    k as f32 / 10.0,
                    worst / usual
                );
            }
        }
    }

    #[test]
    fn la_vitesse_change_la_duree_pas_la_hauteur() {
        let s = score("clarinette-sib", Level::Beginner);
        let (normal, slow) = (perform(&s, 1.0).unwrap(), perform(&s, 0.5).unwrap());
        let ratio =
            (slow.len() as f64 / 2.0 / RATE_F - 2.5) / (normal.len() as f64 / 2.0 / RATE_F - 2.5);
        assert!((ratio - 2.0).abs() < 0.02);
        let n = &s.notes[0];
        let from = patch::seconds(&s.beats, 12, n.start) * 2.0;
        assert!(detune(&left(&slow, from + 0.2, from + 0.5), f64::from(n.pitch - 2)).abs() <= 0.2);
    }

    #[test]
    fn une_liaison_ne_coupe_pas_le_son() {
        let mut s = score("clarinette-sib", Level::Beginner);
        let dip = |s: &Arrangement| {
            let sound = perform(s, 1.0).unwrap();
            let at = patch::seconds(&s.beats, 12, s.notes[4].start);
            (0..12)
                .map(|k| at - 0.06 + f64::from(k) * 0.01)
                .map(|t| level(&left(&sound, t, t + 0.015)))
                .fold(9.0, f32::min)
        };
        let tongued = dip(&s);
        s.notes[3].slur = true;
        assert!(dip(&s) > tongued * 1.1, "{} et {tongued}", dip(&s));
    }

    #[test]
    fn refuse_les_notes_absurdes() {
        let profile = instrument::find("flute").unwrap();
        let note = |to: f64, pitch: f64| Played {
            from: 0.0,
            to,
            pitch,
            force: 0.5,
            loud: false,
            tied_in: false,
            tied_out: false,
            closing: true,
        };
        assert!(play(profile, &[note(0.1, 127.0)]).is_ok());
        for bad in [note(0.1, 1e9), note(f64::NAN, 60.0), note(1e9, 60.0)] {
            assert!(play(profile, &[bad]).is_err());
        }
    }

    #[test]
    fn partition_vide() {
        let mut s = score("flute", Level::Beginner);
        s.notes.clear();
        assert!(perform(&s, 1.0).unwrap().is_empty());
    }
}
