//! Mélodie jouée par les instruments.
//!
//! Le modèle Basic Pitch (Spotify, Apache 2.0) donne toutes les notes entendues à
//! chaque instant. On y suit ensuite une seule ligne : la voix du dessus, celle que
//! l'oreille retient, en évitant de sauter d'un instrument à l'autre.
//!
//! Beaucoup de morceaux (rap, électro) reposent sur une boucle. Quand il y en a une,
//! ses passages sont superposés : ce que la voix masque ici s'entend ailleurs.

use ort::session::Session;
use ort::value::Tensor;

use crate::audio::{SAMPLE_RATE, resample};
use crate::progress::{Job, Stage};
use crate::transcription::RawNote;
use crate::{Result, runtime};

/// Assez léger (230 Ko) pour être livré avec l'application.
const MODEL: &[u8] = include_bytes!("../modeles/basic-pitch.onnx");

const RATE: u32 = 22_050;
const HOP: usize = 256;
const WINDOW: usize = 43_844;
const KEYS: usize = 88;
/// Trames écartées au bord de chaque fenêtre, où le modèle est moins sûr.
const EDGE: usize = 15;
/// Trames gardées par fenêtre.
const KEPT: usize = 141;
const FRAME: f64 = HOP as f64 / RATE as f64;

/// Tessiture suivie : du do 2 au do 6. En dessous, c'est le domaine de la basse.
const LOW: usize = 48;
const HIGH: usize = 96;
const PITCHES: usize = HIGH - LOW + 1;

/// Présence et attaque de chaque note de la tessiture, par trame.
struct Activity {
    note: Vec<[f32; PITCHES]>,
    onset: Vec<[f32; PITCHES]>,
}

/// Relève la mélodie de `accompaniment` (mono, 44,1 kHz).
///
/// Rend aussi la durée de la boucle, en secondes, si le morceau en répète une.
pub fn melody(accompaniment: &[f32], job: &Job) -> Result<(Vec<RawNote>, Option<f32>)> {
    let mut session = runtime::session_from(MODEL)?;
    let signal = resample(vec![accompaniment.to_vec()], SAMPLE_RATE, RATE)?
        .pop()
        .unwrap_or_default();
    let mut activity = listen(&mut session, &signal, job)?;
    let period = loop_period(&activity);
    if let Some(period) = period {
        activity = superpose(&activity, period);
    }
    Ok((
        notes(&activity, &follow(&activity)),
        period.map(|p| (p as f64 * FRAME) as f32),
    ))
}

fn listen(session: &mut Session, signal: &[f32], job: &Job) -> Result<Activity> {
    let frames = signal.len() / HOP;
    let mut out = Activity {
        note: Vec::with_capacity(frames + KEPT),
        onset: Vec::with_capacity(frames + KEPT),
    };
    let windows = frames.div_ceil(KEPT);
    for index in 0..windows {
        job.step(Stage::Instruments, index as f32 / windows as f32)?;
        // La première trame gardée de chaque fenêtre suit la dernière de la précédente.
        let start = (index * KEPT) as isize - EDGE as isize;
        let block: Vec<f32> = (0..WINDOW as isize)
            .map(|i| {
                usize::try_from(start * HOP as isize + i)
                    .ok()
                    .and_then(|p| signal.get(p).copied())
                    .unwrap_or(0.0)
            })
            .collect();
        let outputs = session.run(ort::inputs![
            "serving_default_input_2:0" => Tensor::from_array(([1usize, WINDOW, 1], block))?,
        ])?;
        for (name, target) in [
            ("StatefulPartitionedCall:1", &mut out.note),
            ("StatefulPartitionedCall:2", &mut out.onset),
        ] {
            let (_, data) = outputs[name].try_extract_tensor::<f32>()?;
            for frame in data.as_chunks::<KEYS>().0.iter().skip(EDGE).take(KEPT) {
                // La première touche du modèle est le la 0 (21 en MIDI).
                target.push(std::array::from_fn(|p| frame[LOW - 21 + p]));
            }
        }
    }
    out.note.truncate(frames);
    out.onset.truncate(frames);
    job.step(Stage::Instruments, 1.0)?;
    Ok(out)
}

/// Attaques nettes, étalées sur quelques trames pour tolérer de petits décalages.
fn strikes(activity: &Activity) -> Vec<[f32; PITCHES]> {
    const SPREAD: [f32; 5] = [0.14, 0.61, 1.0, 0.61, 0.14];
    let count = activity.onset.len();
    let mut out = vec![[0.0f32; PITCHES]; count];
    for (t, frame) in activity.onset.iter().enumerate() {
        for (p, value) in frame.iter().enumerate().filter(|(_, v)| **v > 0.2) {
            for (k, weight) in SPREAD.iter().enumerate() {
                if let Some(target) = (t + k).checked_sub(2).and_then(|i| out.get_mut(i)) {
                    target[p] += (value - 0.2) * weight;
                }
            }
        }
    }
    out
}

fn dot(a: &[f32; PITCHES], b: &[f32; PITCHES]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Durée de la boucle en trames, si le morceau en répète une.
fn loop_period(activity: &Activity) -> Option<usize> {
    /// Une chanson folk plafonne à 0,5, un orchestre à 0,2 ; une vraie boucle dépasse 0,7.
    const CLEAR: f32 = 0.6;
    let hits = strikes(activity);
    let energy: Vec<f32> = hits.iter().map(|h| dot(h, h)).collect();
    let likeness = |lag: usize, step: usize| -> f32 {
        let (mut common, mut a, mut b) = (0.0, 0.0, 0.0);
        for t in (0..hits.len() - lag).step_by(step) {
            a += energy[t];
            b += energy[t + lag];
            if energy[t] > 0.0 && energy[t + lag] > 0.0 {
                common += dot(&hits[t], &hits[t + lag]);
            }
        }
        common / (a * b).sqrt().max(1e-6)
    };
    let seconds = |s: f64| (s / FRAME) as usize;
    let last = seconds(24.0).min(hits.len() / 2);
    let best = |lags: &mut dyn Iterator<Item = usize>, step: usize| {
        lags.map(|lag| (likeness(lag, step), lag))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (_, rough) = best(&mut (seconds(3.0)..last).step_by(2), 2)?;
    let (score, lag) = best(&mut (rough.saturating_sub(2)..=(rough + 2).min(last)), 1)?;
    (score > CLEAR).then_some(lag)
}

/// Remplace chaque instant par ses trois répétitions les plus nettes.
fn superpose(activity: &Activity, period: usize) -> Activity {
    const REACH: isize = 4;
    const ALIKE: f32 = 0.45;
    const BEST: usize = 3;
    let count = activity.note.len();
    let hits = strikes(activity);
    let half = (1.5 / FRAME) as usize;
    // Sommes cumulées : la ressemblance de deux passages de trois secondes se lit en une soustraction.
    let window = |values: &mut dyn Iterator<Item = f32>| -> Vec<f32> {
        let mut sums = vec![0.0f64];
        for v in values {
            sums.push(sums[sums.len() - 1] + f64::from(v));
        }
        (0..count)
            .map(|t| (sums[(t + half).min(count)] - sums[t.saturating_sub(half)]) as f32)
            .collect()
    };
    let energy = window(&mut hits.iter().map(|h| dot(h, h)));
    // Pendant une vraie pause des instruments, la boucle ne doit pas continuer toute seule.
    let sounding: Vec<bool> = activity
        .note
        .iter()
        .map(|frame| frame.iter().any(|v| *v > 0.3))
        .collect();
    let quarter = (0.25 / FRAME) as usize;
    let alive = |t: usize| {
        sounding[t.saturating_sub(quarter)..(t + quarter).min(count)]
            .iter()
            .any(|s| *s)
    };
    let mut twins: Vec<Vec<usize>> = (0..count).map(|t| vec![t]).collect();
    for k in (-REACH..=REACH).filter(|k| *k != 0) {
        let other = |t: usize| {
            usize::try_from(t as isize + k * period as isize)
                .ok()
                .filter(|o| *o < count)
        };
        let common =
            window(&mut (0..count).map(|t| other(t).map_or(0.0, |o| dot(&hits[t], &hits[o]))));
        for t in 0..count {
            if alive(t)
                && let Some(o) = other(t)
                && common[t] / (energy[t] * energy[o]).sqrt().max(1e-6) > ALIKE
            {
                twins[t].push(o);
            }
        }
    }
    let merge = |source: &[[f32; PITCHES]], blur: usize| -> Vec<[f32; PITCHES]> {
        twins
            .iter()
            .enumerate()
            .map(|(t, group)| {
                std::array::from_fn(|p| {
                    let mut values: Vec<f32> = group
                        .iter()
                        .map(|&o| {
                            let blur = if o == t { 0 } else { blur };
                            source[o.saturating_sub(blur)..(o + blur + 1).min(count)]
                                .iter()
                                .map(|f| f[p])
                                .fold(0.0, f32::max)
                        })
                        .collect();
                    values.sort_by(|a, b| b.total_cmp(a));
                    values.truncate(BEST);
                    values.iter().sum::<f32>() / values.len() as f32
                })
            })
            .collect()
    };
    Activity {
        note: merge(&activity.note, 0),
        onset: merge(&activity.onset, 1),
    }
}

/// Meilleur chemin (Viterbi) : une hauteur par trame, ou `PITCHES` pour un silence.
fn follow(activity: &Activity) -> Vec<usize> {
    const THRESHOLD: f32 = 0.3;
    /// Avantage donné à chaque demi-ton vers l'aigu, pour les notes bien présentes.
    const UPPER: f32 = 0.02;
    /// Coût d'un changement de note, et d'une entrée ou sortie de silence.
    const JUMP: f32 = 4.0;
    const SILENCE: f32 = 4.0;

    let states = PITCHES + 1;
    let gain = |t: usize, p: usize| -> f32 {
        let note = activity.note[t][p];
        let upper = if note > 0.25 { UPPER * p as f32 } else { 0.0 };
        note + 0.3 * activity.onset[t][p] + upper - THRESHOLD
    };
    let frames = activity.note.len();
    let mut origin = vec![0u8; frames * states];
    // Avant la première note, il n'y a que du silence.
    let mut score = vec![-1e6f32; states];
    score[PITCHES] = 0.0;
    for t in 0..frames {
        let previous = score.clone();
        for to in 0..states {
            let (from, best) = (0..states)
                .map(|from| {
                    let cost = if from == to {
                        0.0
                    } else if from == PITCHES || to == PITCHES {
                        SILENCE
                    } else {
                        JUMP + 0.01 * from.abs_diff(to) as f32
                    };
                    (from, previous[from] - cost)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((to, 0.0));
            origin[t * states + to] = from as u8;
            score[to] = best + if to < PITCHES { gain(t, to) } else { 0.0 };
        }
    }
    let mut state = (0..states)
        .max_by(|a, b| score[*a].total_cmp(&score[*b]))
        .unwrap_or(PITCHES);
    let mut path = vec![PITCHES; frames];
    for t in (0..frames).rev() {
        path[t] = state;
        state = usize::from(origin[t * states + state]);
    }
    path
}

/// Transforme le chemin en notes, en séparant les notes répétées à leurs attaques.
fn notes(activity: &Activity, path: &[usize]) -> Vec<RawNote> {
    const SHORTEST: usize = 5;
    const AUDIBLE: f32 = 0.2;
    let mut out: Vec<RawNote> = Vec::new();
    let mut start = 0;
    for t in 1..=path.len() {
        let state = path[t - 1];
        let changed = t == path.len() || path[t] != state;
        let struck = !changed && state < PITCHES && t - start > 6 && {
            let onset = |i: usize| activity.onset[i][state];
            onset(t) > 0.5
                && (t.saturating_sub(3)..(t + 4).min(path.len())).all(|i| onset(i) <= onset(t))
        };
        if !changed && !struck {
            continue;
        }
        // Le chemin déborde un peu sur les silences : on s'en tient à ce qui sonne vraiment.
        let sounds = |i: &usize| state < PITCHES && activity.note[*i][state] > AUDIBLE;
        if let (Some(first), Some(last)) = ((start..t).find(sounds), (start..t).rfind(sounds))
            && last + 1 - first >= SHORTEST
        {
            out.push(RawNote {
                onset: first as f64 * FRAME,
                offset: (last + 1) as f64 * FRAME,
                pitch: (LOW + state) as f32,
                spoken: false,
            });
        }
        start = t;
    }
    keep_upper(&out)
}

/// Retire les notes nettement sous la ligne : l'accompagnement qui comble les silences.
fn keep_upper(notes: &[RawNote]) -> Vec<RawNote> {
    const AROUND: f64 = 3.0;
    const BELOW: f32 = 4.0;
    notes
        .iter()
        .filter(|n| {
            let first = notes.partition_point(|m| m.onset <= n.onset - AROUND);
            let last = notes.partition_point(|m| m.onset < n.onset + AROUND);
            let (sum, total) = notes[first..last].iter().fold((0.0, 0.0), |(s, d), m| {
                let length = m.duration() as f32;
                (s + m.pitch * length, d + length)
            });
            n.pitch >= sum / total.max(1e-6) - BELOW
        })
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Activité idéale : (hauteur, première trame, dernière trame).
    fn activity(frames: usize, played: &[(usize, usize, usize)]) -> Activity {
        let mut a = Activity {
            note: vec![[0.02; PITCHES]; frames],
            onset: vec![[0.01; PITCHES]; frames],
        };
        for &(pitch, from, to) in played {
            for frame in &mut a.note[from..to] {
                frame[pitch - LOW] = 0.7;
            }
            a.onset[from][pitch - LOW] = 0.9;
        }
        a
    }

    fn line(a: &Activity) -> Vec<(i32, i64)> {
        notes(a, &follow(a))
            .iter()
            .map(|n| (n.pitch as i32, (n.onset / FRAME).round() as i64))
            .collect()
    }

    #[test]
    fn suit_la_voix_du_dessus() {
        // Mélodie au-dessus d'un accord tenu.
        let a = activity(
            200,
            &[
                (72, 10, 50),
                (74, 50, 90),
                (76, 90, 180),
                (60, 10, 180),
                (64, 10, 180),
            ],
        );
        assert_eq!(line(&a), [(72, 10), (74, 50), (76, 90)]);
    }

    #[test]
    fn separe_les_notes_repetees() {
        let a = activity(120, &[(70, 10, 40), (70, 40, 70), (70, 70, 100)]);
        assert_eq!(line(&a), [(70, 10), (70, 40), (70, 70)]);
    }

    #[test]
    fn ignore_l_accompagnement_dans_les_silences() {
        let a = activity(400, &[(79, 10, 100), (55, 120, 160), (79, 180, 300)]);
        assert_eq!(line(&a), [(79, 10), (79, 180)]);
    }

    #[test]
    fn silence_et_signal_vide() {
        assert!(line(&activity(100, &[])).is_empty());
        assert!(line(&activity(0, &[])).is_empty());
    }

    /// Une phrase de quatre secondes, répétée ; `hidden` indique les notes masquées.
    fn looped(times: usize, hidden: impl Fn(usize, usize) -> bool) -> (Activity, usize) {
        let period = (4.0 / FRAME) as usize;
        let phrase = [(72, 0), (75, 60), (70, 110), (74, 200), (77, 270)];
        let mut played = Vec::new();
        for k in 0..times {
            for (i, (pitch, at)) in phrase.iter().enumerate() {
                if !hidden(k, i) {
                    played.push((*pitch, 20 + k * period + at, 20 + k * period + at + 40));
                }
            }
        }
        // Un accord tenu, qui s'arrête avec la dernière boucle.
        played.push((52, 20, times * period));
        (activity(times * period + 60, &played), period)
    }

    #[test]
    fn retrouve_la_boucle() {
        let (a, period) = looped(8, |_, _| false);
        let found = loop_period(&a).unwrap();
        assert!(
            found.is_multiple_of(period) || found.abs_diff(period) <= 1,
            "{found} / {period}"
        );
        // Une mélodie qui ne se répète pas n'est pas une boucle.
        let free: Vec<_> = (0..40)
            .map(|i| (60 + (i * i * 7 + i * 3) % 23, 20 + i * 47, 60 + i * 47))
            .collect();
        assert_eq!(loop_period(&activity(2_000, &free)), None);
    }

    #[test]
    fn la_boucle_comble_les_notes_masquees() {
        // Une note sur cinq est masquée, jamais la même.
        let (a, period) = looped(8, |k, i| (k + i) % 5 == 0);
        let upper = |a: &Activity| line(a).iter().filter(|n| n.0 != 52).count();
        assert!(upper(&a) <= 32);
        // La toute première note n'a pas de passé auquel se comparer.
        assert!(upper(&superpose(&a, period)) >= 39);
    }

    #[test]
    fn la_boucle_ecarte_les_bruits_isoles() {
        let (mut a, period) = looped(8, |_, _| false);
        for frame in &mut a.note[20 + 3 * period + 160..20 + 3 * period + 190] {
            frame[90 - LOW] = 0.7;
        }
        let found = line(&superpose(&a, period));
        assert!(found.iter().all(|n| n.0 != 90), "{found:?}");
        assert_eq!(found.iter().filter(|n| n.0 != 52).count(), 40, "{found:?}");
    }
}
