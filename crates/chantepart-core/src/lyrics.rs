//! Paroles : reconnaissance des mots chantés puis placement sous les notes.
//!
//! Le modèle (Parakeet TDT) reconnaît seul la langue parmi vingt-cinq et date chaque
//! fragment de mot à 80 ms près.

use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

use crate::dsp::{Stft, quantile, rms};
use crate::notation::Note;
use crate::progress::{Job, Stage};
use crate::{Error, Result, audio, runtime, text};

/// Mot chanté, daté en secondes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub start: f32,
    pub text: String,
}

const RATE: u32 = 16_000;
const HOP: usize = 160;
const WINDOW: usize = 400;
const FFT: usize = 512;
const MELS: usize = 128;
/// Durée d'une trame de l'encodeur.
const STEP: f32 = 0.08;
const FEATURES: usize = 1024;
const STATE: usize = 640;
/// Durées possibles d'un fragment, en trames.
const DURATIONS: usize = 5;
/// Passages analysés d'un seul tenant, en secondes.
const LONGEST: f32 = 24.0;

pub struct Listener {
    encoder: Session,
    decoder: Session,
    joiner: Session,
    tokens: Vec<String>,
    mel: Mel,
}

impl Listener {
    pub fn load(dir: &Path) -> Result<Self> {
        let list = dir.join("tokens.txt");
        let text = std::fs::read_to_string(&list).map_err(|e| Error::file(&list, e))?;
        Ok(Self {
            encoder: runtime::session(&dir.join("encoder.int8.onnx"))?,
            decoder: runtime::session(&dir.join("decoder.int8.onnx"))?,
            joiner: runtime::session(&dir.join("joiner.int8.onnx"))?,
            tokens: text
                .lines()
                .map(|l| l.rsplit_once(' ').map_or(l, |p| p.0).to_owned())
                .collect(),
            mel: Mel::new(),
        })
    }

    /// Mots chantés dans `voice` (mono).
    pub fn words(&mut self, voice: &[f32], rate: u32, job: &Job) -> Result<Vec<Word>> {
        job.step(Stage::Lyrics, 0.0)?;
        let signal = if rate == RATE {
            voice.to_vec()
        } else {
            audio::resample(vec![voice.to_vec()], rate, RATE)?.remove(0)
        };
        let parts = passages(&signal);
        let mut words = Vec::new();
        for (i, (a, b)) in parts.iter().enumerate() {
            job.step(Stage::Lyrics, i as f32 / parts.len() as f32)?;
            let pieces = self.pieces(&signal[*a..*b])?;
            let start = *a as f32 / RATE as f32;
            words.extend(
                pieces
                    .iter()
                    .map(|(t, id)| (start + *t as f32 * STEP, self.tokens[*id].as_str()))
                    .fold(Vec::new(), join),
            );
        }
        job.step(Stage::Lyrics, 1.0)?;
        Ok(words)
    }

    /// Fragments de mots et leur trame, par décodage glouton.
    fn pieces(&mut self, signal: &[f32]) -> Result<Vec<(usize, usize)>> {
        let features = self.mel.features(signal);
        let frames = features.len() / MELS;
        let outputs = self.encoder.run(ort::inputs![
            "audio_signal" => Tensor::from_array(([1usize, MELS, frames], features))?,
            "length" => Tensor::from_array(([1usize], vec![frames as i64]))?
        ])?;
        let (_, encoded) = outputs["outputs"].try_extract_tensor::<f32>()?;
        let steps = encoded.len() / FEATURES;

        let blank = self.tokens.len() - 1;
        let mut state = Predictor::start(&mut self.decoder, blank)?;
        let (mut out, mut t, mut burst) = (Vec::new(), 0, 0);
        while t < steps {
            let frame: Vec<f32> = (0..FEATURES).map(|k| encoded[k * steps + t]).collect();
            let outputs = self.joiner.run(ort::inputs![
                "encoder_outputs" => Tensor::from_array(([1usize, FEATURES, 1], frame))?,
                "decoder_outputs" => Tensor::from_array(([1usize, STATE, 1], state.output.clone()))?
            ])?;
            let (_, logits) = outputs["outputs"].try_extract_tensor::<f32>()?;
            if logits.len() != self.tokens.len() + DURATIONS {
                return Err(Error::Runtime(text!(
                    "modèle de paroles inattendu",
                    "unexpected lyrics model"
                )));
            }
            let token = strongest(&logits[..=blank]);
            let mut skip = strongest(&logits[blank + 1..]);
            burst += 1;
            if token != blank {
                out.push((t, token));
                state = state.next(&mut self.decoder, token)?;
            }
            if skip == 0 && (token == blank || burst > 8) {
                skip = 1;
            }
            if skip > 0 {
                burst = 0;
            }
            t += skip;
        }
        Ok(out)
    }
}

/// Mémoire du modèle de langue.
struct Predictor {
    output: Vec<f32>,
    hidden: Vec<f32>,
    cell: Vec<f32>,
}

impl Predictor {
    fn start(decoder: &mut Session, blank: usize) -> Result<Self> {
        Self {
            output: Vec::new(),
            hidden: vec![0.0; 2 * STATE],
            cell: vec![0.0; 2 * STATE],
        }
        .next(decoder, blank)
    }

    fn next(self, decoder: &mut Session, token: usize) -> Result<Self> {
        let outputs = decoder.run(ort::inputs![
            "targets" => Tensor::from_array(([1usize, 1], vec![token as i32]))?,
            "target_length" => Tensor::from_array(([1usize], vec![1i32]))?,
            "states.1" => Tensor::from_array(([2usize, 1, STATE], self.hidden))?,
            "onnx::Slice_3" => Tensor::from_array(([2usize, 1, STATE], self.cell))?
        ])?;
        let take = |name: &str| -> Result<Vec<f32>> {
            Ok(outputs[name].try_extract_tensor::<f32>()?.1.to_vec())
        };
        Ok(Self {
            output: take("outputs")?,
            hidden: take("states")?,
            cell: take("162")?,
        })
    }
}

fn strongest(values: &[f32]) -> usize {
    values
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(i, _)| i)
}

/// Réunit les fragments : « ▁ » ouvre un nouveau mot.
fn join(mut words: Vec<Word>, (start, piece): (f32, &str)) -> Vec<Word> {
    if piece.starts_with("<|") || piece == "<unk>" || piece == "<pad>" {
        return words;
    }
    let text = piece.trim_start_matches('▁');
    let opens = piece.starts_with('▁') || words.is_empty();
    let sound = text.chars().any(char::is_alphanumeric);
    match words.last_mut() {
        Some(last) if !opens || !sound => last.text.push_str(text),
        _ if sound => words.push(Word {
            start,
            text: text.into(),
        }),
        _ => {}
    }
    words
}

/// Découpe la voix aux endroits les plus calmes et laisse de côté les silences.
fn passages(signal: &[f32]) -> Vec<(usize, usize)> {
    const BLOCK: usize = RATE as usize / 20;
    let level: Vec<f32> = signal.chunks(BLOCK).map(rms).collect();
    let floor = (quantile(&level, 0.95) * 0.03).max(1e-4);
    let mut out: Vec<(usize, usize)> = Vec::new();
    // Passages sonores, soudés quand moins d'une seconde les sépare.
    for (i, _) in level.iter().enumerate().filter(|(_, l)| **l > floor) {
        match out.last_mut() {
            Some(last) if i - last.1 < 20 => last.1 = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    let most = (LONGEST * 20.0) as usize;
    let mut parts = Vec::new();
    for (mut a, b) in out {
        while b - a > most {
            let range = a + most / 2..a + most;
            let cut = range
                .min_by(|x, y| level[*x].total_cmp(&level[*y]))
                .unwrap_or(b);
            parts.push((a, cut));
            a = cut;
        }
        parts.push((a, b));
    }
    parts
        .into_iter()
        .filter(|(a, b)| b - a >= 4)
        .map(|(a, b)| {
            (
                a.saturating_sub(4) * BLOCK,
                ((b + 4) * BLOCK).min(signal.len()),
            )
        })
        .collect()
}

/// Spectrogramme de mels, réglé comme à l'entraînement du modèle.
struct Mel {
    stft: Stft,
    /// Pour chaque bande : première raie et poids.
    filters: Vec<(usize, Vec<f32>)>,
}

impl Mel {
    fn new() -> Self {
        let mut stft = Stft::new(FFT, HOP);
        // Fenêtre de 25 ms au milieu de la trame.
        let mut window = vec![0.0; FFT];
        let side = (FFT - WINDOW) / 2;
        // Fenêtre symétrique : le dernier point vaut zéro comme le premier.
        window[side..side + WINDOW].copy_from_slice(
            &(0..WINDOW)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (WINDOW - 1) as f32).cos())
                .collect::<Vec<_>>(),
        );
        stft.set_window(window);
        // Échelle de Slaney : linéaire jusqu'à 1 kHz, logarithmique ensuite.
        let ratio = 6.4f32.ln() / 27.0;
        let hz = |mel: f32| {
            if mel < 15.0 {
                mel * 200.0 / 3.0
            } else {
                1000.0 * ((mel - 15.0) * ratio).exp()
            }
        };
        let top = 15.0 + 8.0f32.ln() / ratio;
        let edge = |i: usize| hz(top * i as f32 / (MELS + 1) as f32);
        let bin = RATE as f32 / FFT as f32;
        let filters = (0..MELS)
            .map(|m| {
                let (low, middle, high) = (edge(m), edge(m + 1), edge(m + 2));
                let first = (low / bin).ceil() as usize;
                let last = ((high / bin).floor() as usize).min(FFT / 2);
                let weights = (first..=last)
                    .map(|k| {
                        let f = k as f32 * bin;
                        let rise = (f - low) / (middle - low);
                        let fall = (high - f) / (high - middle);
                        rise.min(fall).max(0.0) * 2.0 / (high - low)
                    })
                    .collect();
                (first, weights)
            })
            .collect();
        Self { stft, filters }
    }

    /// Bandes × trames, chaque bande centrée et réduite.
    fn features(&self, signal: &[f32]) -> Vec<f32> {
        let mut emphasised = Vec::with_capacity(signal.len());
        let mut previous = 0.0;
        for s in signal {
            emphasised.push(s - 0.97 * previous);
            previous = *s;
        }
        let frames = signal.len() / HOP + 1;
        let mut out = vec![0.0; MELS * frames];
        for t in 0..frames {
            let start = (t * HOP) as isize - (FFT / 2) as isize;
            let power: Vec<f32> = self
                .stft
                .frame(&emphasised, start)
                .iter()
                .map(|c| c.norm_sqr())
                .collect();
            for (m, (first, weights)) in self.filters.iter().enumerate() {
                let sum: f32 = weights
                    .iter()
                    .zip(&power[*first..])
                    .map(|(w, p)| w * p)
                    .sum();
                out[m * frames + t] = (sum + 2f32.powi(-24)).ln();
            }
        }
        for band in out.chunks_mut(frames) {
            let mean = band.iter().sum::<f32>() / frames as f32;
            let spread = band.iter().map(|v| (v - mean).powi(2)).sum::<f32>();
            let spread = (spread / (frames - 1).max(1) as f32).sqrt() + 1e-5;
            band.iter_mut().for_each(|v| *v = (*v - mean) / spread);
        }
        out
    }
}

/// Place les mots sous les notes, une syllabe par note. `time` donne l'instant, dans
/// l'enregistrement, d'une position de la partition.
pub(crate) fn place(notes: &mut [Note], words: &[Word], time: impl Fn(u32) -> f64) {
    /// Écart toléré entre l'attaque d'un mot et celle de sa note, en secondes.
    const SLACK: f64 = 0.6;
    /// Silence, en secondes, qui sépare deux mots plutôt que deux syllabes.
    const REST: f64 = 0.5;
    if notes.is_empty() {
        return;
    }
    let onsets: Vec<f64> = notes.iter().map(|n| time(n.start)).collect();
    let nearest = |t: f64| -> usize {
        let i = onsets.partition_point(|o| *o < t);
        if i == 0 || (i < onsets.len() && onsets[i] - t < t - onsets[i - 1]) {
            i
        } else {
            i - 1
        }
    };
    let mut free = 0;
    for (w, word) in words.iter().enumerate() {
        let start = f64::from(word.start);
        let at = nearest(start);
        let sounding = start < time(notes[at].end());
        if (onsets[at] - start).abs() > SLACK && !sounding {
            continue;
        }
        let first = at.max(free);
        // Le mot dispose des notes qui précèdent celle du mot suivant.
        let until = words.get(w + 1).map_or(onsets.len(), |next| {
            let start = f64::from(next.start);
            if start - f64::from(word.start) > 4.0 {
                first + 4
            } else {
                nearest(start)
            }
        });
        // La note la plus proche lui revient toujours si elle est encore libre.
        let least = if first == at { first + 1 } else { 0 };
        let until = until.max(least).min(notes.len());
        // Un mot ne s'étale pas par-dessus un silence.
        let until = (first + 1..until)
            .find(|k| onsets[*k] - time(notes[*k - 1].end()) > REST)
            .unwrap_or(until);
        if first >= until {
            // Plus de mots que de notes : ils se partagent la dernière.
            if let Some(note) = free.checked_sub(1).and_then(|i| notes.get_mut(i)) {
                if !note.lyric.is_empty() && !note.lyric.ends_with('-') {
                    note.lyric.push('\u{a0}');
                }
                let text = std::mem::take(&mut note.lyric);
                note.lyric = text.trim_end_matches('-').to_owned() + &word.text;
            }
            continue;
        }
        let mut parts = syllables(&word.text);
        let room = until - first;
        if parts.len() > room {
            let rest = parts.split_off(room - 1).concat();
            parts.push(rest);
        }
        let count = parts.len();
        for (k, part) in parts.into_iter().enumerate() {
            let note = &mut notes[first + k];
            note.lyric = if k + 1 < count { part + "-" } else { part };
        }
        free = first + count;
    }
}

/// Coupe un mot en syllabes chantées (français, et langues voisines à peu près).
fn syllables(word: &str) -> Vec<String> {
    let letters: Vec<char> = word.chars().collect();
    let lower: Vec<char> = word.to_lowercase().chars().collect();
    if lower.len() != letters.len() {
        return vec![word.into()];
    }
    let vowel = |i: usize| {
        lower.get(i).is_some_and(|c| {
            "aeiouyàâäéèêëîïôöùûüœæáíóúñ".contains(*c) && *c != 'ñ'
                // « qu » et « gu » ne forment pas de voyelle.
                && !(*c == 'u' && i > 0 && matches!(lower[i - 1], 'q' | 'g')
                    && lower.get(i + 1).is_some_and(|n| "aeiouyéèê".contains(*n)))
        })
    };
    // Débuts des noyaux de voyelles.
    let mut cores: Vec<(usize, usize)> = Vec::new();
    for i in (0..lower.len()).filter(|i| vowel(*i)) {
        match cores.last_mut() {
            Some(last) if last.1 == i && !splits(lower[i - 1], lower[i]) => last.1 = i + 1,
            _ => cores.push((i, i + 1)),
        }
    }
    // Le « e » final ne se chante pas à part : « chante », « rêves », « donnent ».
    if cores.len() > 1 {
        let (start, _) = cores[cores.len() - 1];
        let tail: String = lower[start..]
            .iter()
            .filter(|c| c.is_alphabetic())
            .collect();
        let after_vowel = cores[cores.len() - 2].1 == start;
        if matches!(tail.as_str(), "e" | "es") || (tail == "ent" && after_vowel) {
            cores.pop();
        }
    }
    let mut cuts = Vec::new();
    for pair in cores.windows(2) {
        let (from, to) = (pair[0].1, pair[1].0);
        let gap = &lower[from..to];
        let cut = match gap.len() {
            0 | 1 => from,
            // Groupes inséparables : « br », « ch », « gn »…
            n => {
                let (a, b) = (gap[n - 2], gap[n - 1]);
                let glued = (matches!(b, 'r' | 'l') && "bcdfgptv".contains(a))
                    || (b == 'h' && "cpt".contains(a))
                    || (a == 'g' && b == 'n')
                    || (a == 'q' && b == 'u');
                to - if glued { 2 } else { 1 }
            }
        };
        cuts.push(cut);
    }
    let mut out = Vec::new();
    let mut from = 0;
    for cut in cuts.into_iter().chain([letters.len()]) {
        if cut > from {
            out.push(letters[from..cut].iter().collect());
            from = cut;
        }
    }
    out
}

/// Deux voyelles voisines qui se chantent séparément.
fn splits(a: char, b: char) -> bool {
    (matches!(a, 'é' | 'ï' | 'ë') && b != 'e') || matches!(b, 'ï' | 'ë' | 'é' | 'è') && a != 'i'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(word: &str) -> String {
        syllables(word).join("-")
    }

    #[test]
    fn coupe_les_mots_en_syllabes() {
        for expected in [
            "lune",
            "clair",
            "a-mi",
            "Pier-rot",
            "chan-delle",
            "plume",
            "por-te",
            "ou-vre",
            "mon-tagne",
            "quel-que",
            "é-cri-re",
            "l'a-mour,",
            "Dieu",
            "No-ël",
            "thé-âtre",
            "som-breil",
            "bon-jour",
            "pro-che",
            "chan-ter",
            "2024",
        ] {
            // Le « e » muet final reste avec la syllabe précédente.
            let word: String = expected.replace('-', "");
            let expected = match expected {
                "por-te" => "porte",
                "ou-vre" => "ouvre",
                "quel-que" => "quelque",
                "é-cri-re" => "é-crire",
                "pro-che" => "proche",
                other => other,
            };
            assert_eq!(cut(&word), expected);
        }
        assert_eq!(cut(""), "");
    }

    fn song(onsets: &[u32]) -> Vec<Note> {
        onsets
            .iter()
            .enumerate()
            .map(|(i, start)| Note {
                id: i as u32,
                start: *start,
                duration: 10,
                pitch: 60,
                ..Note::default()
            })
            .collect()
    }

    fn words(list: &[(f32, &str)]) -> Vec<Word> {
        list.iter()
            .map(|(start, text)| Word {
                start: *start,
                text: (*text).into(),
            })
            .collect()
    }

    fn sung(onsets: &[u32], list: &[(f32, &str)]) -> Vec<String> {
        let mut notes = song(onsets);
        place(&mut notes, &words(list), |t| f64::from(t) / 10.0);
        notes.into_iter().map(|n| n.lyric).collect()
    }

    #[test]
    fn une_syllabe_par_note() {
        // Une note de plus que de syllabes : la voix y prolonge la précédente.
        assert_eq!(
            sung(
                &[0, 10, 20, 30, 40],
                &[(0.1, "Mon"), (1.05, "ami"), (4.0, "Pierrot")]
            ),
            ["Mon", "a-", "mi", "", "Pierrot"]
        );
        // Un silence coupe le mot : la suite va avec la note chantée.
        assert_eq!(
            sung(&[0, 30], &[(0.0, "ami"), (3.0, "non")]),
            ["ami", "non"]
        );
    }

    #[test]
    fn mots_trop_nombreux_ou_isoles() {
        assert_eq!(
            sung(
                &[0, 10],
                &[(0.0, "je"), (0.2, "te"), (1.0, "dis"), (9.0, "non")]
            ),
            ["je\u{a0}te", "dis"]
        );
        assert!(sung(&[], &[(0.0, "la")]).is_empty());
    }

    #[test]
    fn reunit_les_fragments() {
        let pieces = [
            (0.0, "<|fr|>"),
            (0.1, "▁Au"),
            (0.4, "▁cl"),
            (0.5, "air"),
            (0.8, "."),
            (1.0, "▁de"),
            (1.2, "▁!"),
        ];
        let out = pieces.into_iter().fold(Vec::new(), join);
        assert_eq!(out, words(&[(0.1, "Au"), (0.4, "clair."), (1.0, "de!")]));
    }

    #[test]
    fn passages_sans_les_silences() {
        let rate = RATE as usize;
        let mut voice = vec![0.0; rate * 60];
        for (a, b) in [(2, 5), (10, 58)] {
            for (i, v) in voice[a * rate..b * rate].iter_mut().enumerate() {
                *v = (i as f32 * 0.1).sin() * 0.3;
            }
        }
        let parts = passages(&voice);
        assert!(parts.len() >= 3);
        assert!(
            parts
                .iter()
                .all(|(a, b)| b - a <= (LONGEST as usize + 1) * rate)
        );
        assert!(parts[0].0 >= rate && parts[0].1 <= 6 * rate);
        assert!(passages(&vec![0.0; rate]).is_empty());
    }
}
