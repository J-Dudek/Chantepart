//! Adaptation de la mélodie à un instrument et à un niveau.

use serde::{Deserialize, Serialize};

use crate::analysis::Analysis;
use crate::chords::{self, Chord};
use crate::instrument::{self, Clef, Instrument, Level};
use crate::key::{self, Key};
use crate::lyrics;
use crate::notation::{BEAT, Meter, Note, normalise_as};
use crate::parlando;
use crate::patch::{self, Patch};
use crate::rhythm::{self, Rhythm, RhythmOptions};
use crate::transcription::RawNote;
use crate::{Error, Result, Text, text};

/// Mélodie à écrire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Follow {
    #[default]
    Voice,
    Instruments,
}

/// Façon d'écrire les passages parlés ou rappés.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Spoken {
    /// Une mélodie tirée de l'intonation, posée sur la gamme et les accords.
    #[default]
    #[serde(alias = "pitch")]
    Melody,
    /// Le rythme seul, sur une même note.
    Rhythm,
    /// Des silences.
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub instrument: String,
    pub level: Level,
    /// Garde la tonalité de l'enregistrement, pour jouer par-dessus.
    #[serde(default)]
    pub keep_key: bool,
    /// Octaves ajoutées à celle choisie automatiquement.
    #[serde(default)]
    pub octave: i8,
    #[serde(default)]
    pub rhythm: RhythmOptions,
    #[serde(default)]
    pub spoken: Spoken,
    #[serde(default)]
    pub follow: Follow,
    /// Demi-tons de transposition imposés, pour accorder plusieurs pupitres.
    #[serde(default)]
    pub shift: Option<i32>,
}

/// Partition prête à être affichée, corrigée et exportée.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrangement {
    pub instrument: String,
    pub level: Level,
    pub title: String,
    pub artist: String,
    pub meter: u8,
    /// Temps divisés en trois (6/8, 9/8, 12/8).
    #[serde(default)]
    pub compound: bool,
    pub tempo: f32,
    /// Tonalité écrite pour l'instrument.
    pub key: Key,
    pub key_name: Text,
    /// Demi-tons entre l'enregistrement et cette partition (octaves exclues).
    pub shift: i32,
    /// Demi-tons entre le son du morceau et la note écrite, octaves comprises.
    #[serde(default)]
    pub offset: i32,
    /// Accords, en sons réels de cette partition.
    #[serde(default)]
    pub chords: Vec<Chord>,
    /// Durée de la boucle du morceau, si elle tombe sur des mesures entières.
    #[serde(default)]
    pub loop_ticks: Option<u32>,
    /// Instant de chaque temps dans l'enregistrement, en secondes.
    pub beats: Vec<f32>,
    pub notes: Vec<Note>,
    /// Remarques à montrer au musicien.
    pub notices: Vec<Text>,
}

impl Arrangement {
    pub fn time(&self) -> Meter {
        Meter {
            beats: self.meter,
            compound: self.compound,
        }
    }
}

/// Produit la partition pour un instrument et un niveau, corrections comprises.
pub fn arrange(analysis: &Analysis, options: &Options, patches: &[Patch]) -> Result<Arrangement> {
    let rhythm = rhythm_of(analysis, &options.rhythm);
    arrange_on(analysis, options, patches, rhythm)
}

/// Tempo, temps et mesures. Les changements d'accords départagent le trois et le quatre
/// temps, là où les accents trompent.
fn rhythm_of(analysis: &Analysis, options: &RhythmOptions) -> Rhythm {
    /// Avance nécessaire pour l'emporter sur les accents.
    const MARGIN: f32 = 0.12;
    if let Some(written) = &analysis.written {
        let span = written.beats[written.beats.len() - 1] - written.beats[0];
        return Rhythm {
            tempo: 60.0 * (written.beats.len() - 1) as f32 / span,
            meter: options.meter.unwrap_or(written.meter),
            beats: written.beats.clone(),
        };
    }
    let rhythm = rhythm::track(&analysis.envelopes, options);
    if options.meter.is_some() {
        return rhythm;
    }
    let Some((three, four)) = chords::pulse(&analysis.chromas, &rhythm) else {
        return rhythm;
    };
    let meter = if three > four { 3 } else { 4 };
    if (three - four).abs() < MARGIN || meter == rhythm.meter {
        return rhythm;
    }
    let options = RhythmOptions {
        meter: Some(meter),
        ..*options
    };
    rhythm::track(&analysis.envelopes, &options)
}

/// Comme [`arrange`], sur un rythme déjà connu.
fn arrange_on(
    analysis: &Analysis,
    options: &Options,
    patches: &[Patch],
    mut rhythm: Rhythm,
) -> Result<Arrangement> {
    let instrument = instrument::find(&options.instrument)?;
    let source = match options.follow {
        Follow::Voice => &analysis.notes,
        Follow::Instruments => &analysis.lead,
    };
    if source.is_empty() {
        return Err(match options.follow {
            Follow::Voice => Error::NoVoice,
            Follow::Instruments => Error::NoLead,
        });
    }
    let mut voice = source.clone();
    match options.spoken {
        Spoken::Melody | Spoken::Rhythm => {}
        Spoken::Rest => voice.retain(|n| !n.spoken),
    }
    if voice.is_empty() {
        return Err(Error::OnlySpoken);
    }
    // La parole ne renseigne ni sur la tonalité, ni sur le diapason, ni sur la tessiture.
    let sung: Vec<RawNote> = voice.iter().filter(|n| !n.spoken).copied().collect();
    let tuning = key::tuning(&sung);
    let concert = key::detect(&sung, &analysis.chroma, tuning);

    let compound = options
        .rhythm
        .compound
        .or_else(|| analysis.written.as_ref().map(|w| w.compound))
        .unwrap_or_else(|| is_compound(&voice, &rhythm));
    if compound && options.rhythm.meter.is_none() && rhythm.meter == 4 && analysis.written.is_none()
    {
        // Le 6/8 se lit mieux que le 12/8, et ses barres tombent aux mêmes endroits.
        rhythm.meter = 2;
    }
    let meter = Meter {
        beats: rhythm.meter,
        compound,
    };

    let loop_ticks = analysis
        .loop_period
        .and_then(|period| whole_bars(period, &rhythm, meter));
    let turn = loop_ticks.map(|t| (t / meter.beat()) as usize);
    let mut chords = chords::detect(&analysis.chromas, &rhythm, meter, 0, turn);
    let recited = recited_bars(&voice, &rhythm);
    if options.spoken == Spoken::Melody {
        let at = |time: f64| {
            let tick = position(&rhythm.beats, time).max(0.0) as u32 * meter.beat();
            let next = chords.partition_point(|c| c.start <= tick);
            next.checked_sub(1).map(|i| &chords[i])
        };
        parlando::sing(&mut voice, concert, tuning, at);
        voice.iter_mut().for_each(|n| n.spoken = false);
    }

    let mut notes = quantise(&voice, &rhythm, tuning, options.level, compound);
    let melody: Vec<Note> = notes.iter().filter(|n| !n.spoken).cloned().collect();
    let fit = choose_key(&melody, concert, instrument, options);
    let folded = transpose(&mut notes, instrument, options, &fit);
    if options.level != Level::Expert {
        // La réduction peut laisser des notes répétées très courtes : on les réunit.
        merge_repeats(&mut notes);
    }
    normalise_as(&mut notes, compound);
    if instrument.breath {
        mark_breaths(&mut notes, rhythm.tempo, meter.beat());
    }
    if options.follow == Follow::Voice {
        let time = |tick| patch::seconds(&rhythm.beats, meter.beat(), tick);
        lyrics::place(&mut notes, &analysis.words, time);
    }
    let offset = fit.total + i32::from(options.octave.clamp(-3, 3)) * 12;
    let range = instrument.level(options.level).range;
    patch::apply(
        &mut notes,
        patches,
        options.follow,
        &patch::Frame {
            beats: &rhythm.beats,
            beat: meter.beat(),
            offset,
            origin: patch::origin(&instrument.id, options.level),
            range,
            grid: if options.level == Level::Beginner {
                6
            } else {
                3
            },
            spoken: spoken_line(instrument, range, fit.key),
        },
    );
    normalise_as(&mut notes, compound);
    for (i, note) in notes.iter_mut().enumerate() {
        note.id = i as u32 + 1;
    }

    let mut notices = Vec::new();
    if notes.is_empty() {
        notices.push(text!(
            "Toutes les notes ont été effacées.",
            "All notes have been deleted."
        ));
    }
    let share = analysis.spoken_share();
    if options.follow == Follow::Instruments {
        notices.push(text!(
            "Mélodie relevée dans les instruments : des notes d'accompagnement peuvent s'y glisser, \
             surtout quand la mélodie tient une note.",
            "Melody taken from the instruments: some accompaniment notes may slip in, especially \
             while the melody holds a note."
        ));
    } else if share >= 0.02 {
        let percent = (share * 100.0).round();
        let Text { fr, en } = recited;
        notices.push(match options.spoken {
            Spoken::Melody if share >= 0.5 => text!(
                "Voix parlée ou rappée à {percent} % : la mélodie est une proposition, tirée de \
                 l'intonation et des accords. Celle des instruments conviendra peut-être mieux.",
                "{percent}% of the vocal is spoken or rapped: the melody is a suggestion, based on \
                 intonation and chords. The instrumental melody may suit you better."
            ),
            Spoken::Melody => Text {
                fr: format!(
                    "Passages dits plus que chantés ({fr}) : leur mélodie est déduite de \
                     l'intonation et des accords. Vérifiez-la à l'oreille."
                ),
                en: format!(
                    "Passages that are spoken more than sung ({en}): their melody is inferred from \
                     intonation and chords. Check it by ear."
                ),
            },
            Spoken::Rhythm => Text {
                fr: format!(
                    "Passages parlés ou rappés ({fr}) : seul leur rythme est écrit, en croix, sur \
                     une même note."
                ),
                en: format!(
                    "Spoken or rapped passages ({en}): only their rhythm is written, with cross \
                     noteheads on a single pitch."
                ),
            },
            Spoken::Rest => Text {
                fr: format!("Passages parlés ou rappés ({fr}) : ils sont en silence."),
                en: format!("Spoken or rapped passages ({en}): they are written as rests."),
            },
        });
    }
    if fit.shift != 0 {
        let count = fit.shift.unsigned_abs();
        let plural = if count > 1 { "s" } else { "" };
        let up = fit.shift > 0;
        notices.push(Text {
            fr: format!(
                "Morceau transposé de {count} demi-ton{plural} vers {} pour simplifier la lecture : \
                 cette partition ne peut pas se jouer par-dessus l'enregistrement.",
                if up { "l'aigu" } else { "le grave" },
            ),
            en: format!(
                "Song transposed {} by {count} semitone{plural} to make it easier to read: this \
                 score cannot be played along with the recording.",
                if up { "up" } else { "down" },
            ),
        });
    }
    match folded {
        0 => {}
        1 => notices.push(text!(
            "1 note hors de portée a changé d'octave.",
            "1 note out of range was moved by an octave."
        )),
        _ => notices.push(text!(
            "{folded} notes hors de portée ont changé d'octave.",
            "{folded} notes out of range were moved by an octave."
        )),
    }
    let signs = fit.key.fifths.abs();
    if signs > instrument.level(options.level).max_accidentals && !melody.is_empty() {
        notices.push(text!(
            "La tonalité d'origine impose {signs} altérations à la clé, plus que prévu pour ce \
             niveau.",
            "The original key needs {signs} sharps or flats in the key signature, more than this \
             level should have."
        ));
    }

    for chord in &mut chords {
        chord.root = (i32::from(chord.root) + fit.shift).rem_euclid(12) as u8;
    }
    Ok(Arrangement {
        instrument: instrument.id.clone(),
        level: options.level,
        title: analysis.title.clone(),
        artist: analysis.artist.clone(),
        meter: rhythm.meter,
        compound,
        tempo: rhythm.tempo,
        key: fit.key,
        key_name: fit.key.name(),
        shift: fit.shift,
        offset,
        chords,
        loop_ticks,
        beats: rhythm.beats,
        notes,
        notices,
    })
}

/// « mesures 11 à 15 et 20 » : où la voix parle plus qu'elle ne chante.
fn recited_bars(voice: &[RawNote], rhythm: &Rhythm) -> Text {
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for note in voice.iter().filter(|n| n.spoken) {
        let beat = position(&rhythm.beats, note.onset).max(0.0) as u32;
        let bar = beat / u32::from(rhythm.meter.max(1)) + 1;
        match spans.last_mut() {
            Some(last) if bar <= last.1 + 1 => last.1 = last.1.max(bar),
            _ => spans.push((bar, bar)),
        }
    }
    let many = spans.len() > 1 || spans.first().is_some_and(|s| s.0 != s.1);
    let shown = |to: &str| -> String {
        let list: Vec<String> = spans
            .iter()
            .take(6)
            .map(|(a, b)| {
                if a == b {
                    a.to_string()
                } else {
                    format!("{a}{to}{b}")
                }
            })
            .collect();
        list.join(", ")
    };
    let plural = if many { "s" } else { "" };
    let more = if spans.len() > 6 { "…" } else { "" };
    Text {
        fr: format!("mesure{plural} {}{more}", shown(" à ")),
        en: format!("measure{plural} {}{more}", shown("–")),
    }
}

/// La mélodie divise-t-elle ses temps en trois ?
fn is_compound(voice: &[RawNote], rhythm: &Rhythm) -> bool {
    if rhythm.beats.len() < 2 {
        return false;
    }
    let inner: Vec<f64> = voice
        .iter()
        .map(|n| position(&rhythm.beats, n.onset).rem_euclid(1.0))
        .filter(|x| (0.12..0.88).contains(x))
        .collect();
    let cost = |parts: f64| -> f64 {
        let sum: f64 = inner
            .iter()
            .map(|x| (x - (x * parts).round() / parts).abs())
            .sum();
        // Rapporté à l'erreur d'un placement au hasard sur cette grille.
        sum / inner.len().max(1) as f64 * parts * 4.0
    };
    inner.len() * 5 > voice.len()
        && inner.len() >= 8
        && cost(3.0) < 0.55
        && cost(3.0) < cost(4.0) * 0.6
}

/// Boucle en nombre entier de mesures, si le tempo s'y prête.
fn whole_bars(period: f32, rhythm: &Rhythm, meter: Meter) -> Option<u32> {
    let last = rhythm.beats.len().checked_sub(1).filter(|l| *l > 0)?;
    let beat = (rhythm.beats[last] - rhythm.beats[0]) / last as f32;
    let beats = period / beat;
    if (beats - beats.round()).abs() > 0.2 || beats < 1.0 {
        return None;
    }
    let beats = beats.round() as u32;
    let bar = u32::from(meter.beats);
    (1..=bar)
        .map(|k| beats * k)
        .find(|b| b.is_multiple_of(bar) && b / bar <= 32)
        .map(|b| b * meter.beat())
}

/// Position en temps (décimale) d'un instant de l'enregistrement.
pub(crate) fn position(beats: &[f32], time: f64) -> f64 {
    let next = beats
        .partition_point(|b| f64::from(*b) <= time)
        .clamp(1, beats.len() - 1);
    let (a, b) = (f64::from(beats[next - 1]), f64::from(beats[next]));
    (next - 1) as f64 + (time - a) / (b - a).max(1e-3)
}

struct Placed {
    start: f64,
    end: f64,
    pitch: i32,
    /// La note suivante s'enchaîne sans coupure.
    joined: bool,
    spoken: bool,
}

fn quantise(
    raw: &[RawNote],
    rhythm: &Rhythm,
    tuning: f32,
    level: Level,
    compound: bool,
) -> Vec<Note> {
    if rhythm.beats.len() < 2 {
        return Vec::new();
    }
    let mut placed: Vec<Placed> = raw
        .iter()
        .enumerate()
        .map(|(i, n)| Placed {
            start: position(&rhythm.beats, n.onset),
            end: position(&rhythm.beats, n.offset),
            pitch: (n.pitch - tuning).round() as i32,
            spoken: n.spoken,
            joined: raw.get(i + 1).is_some_and(|m| m.onset - n.offset < 0.03),
        })
        .collect();
    let lag = usual_lag(&placed, if compound { 6.0 } else { 4.0 });
    for p in &mut placed {
        p.start = (p.start - lag).max(0.0);
        p.end = (p.end - lag).max(p.start);
    }

    let beat = f64::from(if compound { BEAT * 3 / 2 } else { BEAT });
    // Durée (en temps) sous laquelle une note est considérée comme un ornement.
    let ornament = match level {
        Level::Beginner => 0.3,
        Level::Intermediate => 0.17,
        Level::Expert => 0.09,
    };
    absorb_ornaments(&mut placed, ornament);

    let triplets = match level {
        Level::Expert if !compound => triplet_beats(&placed),
        _ => Default::default(),
    };
    let snap = |x: f64| -> u32 {
        let grid = match level {
            Level::Beginner => 6.0,
            Level::Intermediate => 3.0,
            Level::Expert if triplets.contains(&(x.floor() as u32)) => 4.0,
            Level::Expert => 3.0,
        };
        ((x * beat / grid).round() * grid) as u32
    };
    let smallest = if level == Level::Beginner { 6 } else { 3 };
    let mut notes: Vec<(Note, bool)> = Vec::new();
    for p in &placed {
        let start = snap(p.start);
        let duration = snap(p.end).max(start + smallest) - start;
        let note = Note {
            id: 0,
            start,
            duration,
            pitch: p.pitch,
            slur: false,
            breath: false,
            spoken: p.spoken,
            lyric: String::new(),
        };
        if let Some((last, joined)) = notes.last_mut() {
            if last.start >= note.start {
                // Deux notes au même endroit : la plus longue porte la mélodie.
                if note.duration > last.duration {
                    *last = Note {
                        start: last.start,
                        ..note
                    };
                    *joined = p.joined;
                }
                continue;
            }
            last.duration = last.duration.min(note.start - last.start);
        }
        notes.push((note, p.joined));
    }

    if level == Level::Beginner && !compound {
        straighten_syncopation(&mut notes);
    }
    // Les micro-silences entre deux notes sont des articulations, pas des soupirs.
    let gap = match level {
        Level::Beginner if !compound => 12,
        Level::Beginner => 6,
        Level::Intermediate => 6,
        Level::Expert => 3,
    };
    for i in 0..notes.len() {
        let next = notes.get(i + 1).map(|n| n.0.start);
        let joined = notes[i].1;
        let note = &mut notes[i].0;
        if let Some(next) = next {
            if next - note.end() <= gap {
                note.duration = next - note.start;
            }
            // Un passage rapide sur une même syllabe se joue lié.
            note.slur = level != Level::Beginner && joined && note.duration <= 3 && !note.spoken;
        }
        if level == Level::Beginner && !compound {
            simplify_end(note, next);
        } else if note.duration > 6 && note.end() % 6 == 3 && next.is_none_or(|n| n > note.end()) {
            // La fin d'une tenue avant un silence n'a pas besoin d'être à la double croche.
            note.duration += 3;
        }
    }
    let mut notes: Vec<Note> = notes.into_iter().map(|n| n.0).collect();
    // On ne lie pas deux notes identiques : ce serait une tenue.
    for i in 1..notes.len() {
        if notes[i].pitch == notes[i - 1].pitch || notes[i - 1].end() != notes[i].start {
            notes[i - 1].slur = false;
        }
    }
    if let Some(last) = notes.last_mut() {
        last.slur = false;
    }
    notes
}

/// Retard (ou avance) habituel du chanteur sur la pulsation, en temps.
fn usual_lag(placed: &[Placed], parts: f64) -> f64 {
    (-12..=12)
        .map(|k| f64::from(k) * 0.01)
        .map(|lag| {
            let cost: f64 = placed
                .iter()
                .map(|p| {
                    let x = (p.start - lag) * parts;
                    (x - x.round()).powi(2)
                })
                .sum::<f64>()
                / placed.len().max(1) as f64;
            (cost + lag * lag * 0.5, lag)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(0.0, |b| b.1)
}

/// Fond les notes très brèves dans leur voisine immédiate.
fn absorb_ornaments(placed: &mut Vec<Placed>, limit: f64) {
    let mut i = 0;
    while i < placed.len() {
        if placed[i].end - placed[i].start >= limit || placed.len() == 1 {
            i += 1;
            continue;
        }
        let short = placed.remove(i);
        if short.joined && i < placed.len() {
            // Appoggiature : la note principale commence à la place de l'ornement.
            placed[i].start = short.start;
        } else if i > 0 && short.start - placed[i - 1].end < 0.05 {
            placed[i - 1].end = short.end;
            placed[i - 1].joined = short.joined;
        } else if limit < 0.2 || short.end - short.start > limit * 0.6 {
            // Note isolée et brève mais bien réelle : on la garde.
            placed.insert(i, short);
            i += 1;
        }
    }
}

/// Temps dont les attaques tombent nettement mieux sur des triolets.
fn triplet_beats(placed: &[Placed]) -> std::collections::HashSet<u32> {
    let mut beats: std::collections::BTreeMap<u32, Vec<f64>> = Default::default();
    for p in placed {
        beats
            .entry(p.start.floor() as u32)
            .or_default()
            .push(p.start.fract());
    }
    let cost = |points: &[f64], parts: f64| -> f64 {
        points
            .iter()
            .map(|x| (x - (x * parts).round() / parts).powi(2))
            .sum()
    };
    beats
        .into_iter()
        .filter(|(_, points)| {
            let inner = points.iter().filter(|x| (0.2..0.8).contains(*x)).count();
            inner >= 2 && points.len() <= 3 && cost(points, 3.0) < cost(points, 4.0) * 0.4
        })
        .map(|(beat, _)| beat)
        .collect()
}

/// Débutant : une attaque à contretemps n'est gardée que dans une paire de croches.
fn straighten_syncopation(notes: &mut [(Note, bool)]) {
    for i in 0..notes.len() {
        let (start, end) = (notes[i].0.start, notes[i].0.end());
        if start.is_multiple_of(BEAT) {
            continue;
        }
        let beat = start / BEAT * BEAT;
        let paired = i > 0 && notes[i - 1].0.start == beat;
        if paired {
            let after = beat + BEAT;
            let free = notes.get(i + 1).is_none_or(|n| n.0.start > after);
            if end >= after + 6 && free {
                // Note tenue à contretemps : elle attend le temps suivant.
                notes[i - 1].0.duration = BEAT;
                notes[i].0.start = after;
                notes[i].0.duration = end - after;
            }
            continue;
        }
        // Le temps est libre : la note s'y installe.
        notes[i].0.start = beat;
        notes[i].0.duration = end - beat;
        if i > 0 {
            let limit = beat - notes[i - 1].0.start;
            notes[i - 1].0.duration = notes[i - 1].0.duration.min(limit);
        }
    }
}

/// Débutant : une note suivie d'un silence s'arrête sur un temps.
fn simplify_end(note: &mut Note, next: Option<u32>) {
    if next == Some(note.end()) || note.end().is_multiple_of(BEAT) {
        return;
    }
    let up = note.end().next_multiple_of(BEAT);
    if next.is_none_or(|n| up <= n) {
        note.duration = up - note.start;
    }
}

fn merge_repeats(notes: &mut Vec<Note>) {
    let mut i = 1;
    while i < notes.len() {
        let same = notes[i].pitch == notes[i - 1].pitch && notes[i - 1].end() == notes[i].start;
        if same && notes[i].duration <= 3 && !notes[i].spoken {
            notes[i - 1].duration += notes[i].duration;
            notes.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Transposition commune la plus confortable pour jouer ensemble.
pub fn common_shift(analysis: &Analysis, parts: &[Options]) -> Result<i32> {
    let Some(first) = parts.first() else {
        return Ok(0);
    };
    let rhythm = rhythm_of(analysis, &first.rhythm);
    let mut best = (f64::MAX, 0);
    for shift in -6..=6i32 {
        let mut cost = if shift == 0 {
            0.0
        } else {
            2.0 + f64::from(shift.abs()) * 0.3
        };
        for part in parts {
            let options = Options {
                shift: Some(shift),
                ..part.clone()
            };
            let score = arrange_on(analysis, &options, &[], rhythm.clone())?;
            let limit = instrument::find(&part.instrument)?
                .level(part.level)
                .max_accidentals;
            let fifths = score.key.fifths.abs();
            cost += f64::from(fifths) * 0.15 + f64::from((fifths - limit).max(0)) * 3.0;
        }
        if cost < best.0 {
            best = (cost, shift);
        }
    }
    Ok(best.1)
}

struct Fit {
    key: Key,
    shift: i32,
    /// Transposition totale entre le son réel et la note écrite, octave comprise.
    total: i32,
}

/// Choisit la tonalité et l'octave les plus confortables.
fn choose_key(notes: &[Note], concert: Key, instrument: &Instrument, options: &Options) -> Fit {
    let level = instrument.level(options.level);
    let fits = |shift: i32| concert.transpose(shift + instrument.transposition);
    let mut shifts: Vec<i32> = if let Some(shift) = options.shift {
        vec![shift.clamp(-6, 6)]
    } else if options.keep_key || options.level == Level::Expert || notes.is_empty() {
        vec![0]
    } else {
        (-6..=6)
            .filter(|s| fits(*s).fifths.abs() <= level.max_accidentals)
            .collect()
    };
    if shifts.is_empty() {
        shifts.push(0);
    }
    shifts
        .into_iter()
        .map(|shift| {
            let (octave, strain) = best_octave(
                notes,
                shift + instrument.transposition,
                instrument,
                level.range,
            );
            let key = fits(shift);
            // Rester dans le ton d'origine vaut un petit effort de lecture ou de tessiture.
            let moved = if shift == 0 {
                0.0
            } else {
                0.5 + f64::from(shift.abs()) * 0.1
            };
            let cost = strain * 6.0 + moved + f64::from(key.fifths.abs()) * 0.08;
            let total = shift + instrument.transposition + octave * 12;
            (cost, Fit { key, shift, total })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("au moins une tonalité candidate")
        .1
}

/// Octave qui garde le plus de notes dans la tessiture ; rend aussi l'inconfort restant.
fn best_octave(notes: &[Note], shift: i32, instrument: &Instrument, range: [i32; 2]) -> (i32, f64) {
    let total: f64 = notes
        .iter()
        .map(|n| f64::from(n.duration))
        .sum::<f64>()
        .max(1.0);
    (-6..=6)
        .map(|octave| {
            let (mut outside, mut sum) = (0.0, 0.0);
            for n in notes {
                let pitch = n.pitch + shift + octave * 12;
                let weight = f64::from(n.duration) / total;
                if pitch < range[0] || pitch > range[1] {
                    outside += weight;
                }
                sum += f64::from(pitch) * weight;
            }
            let distance = (sum - f64::from(instrument.centre)).abs();
            (octave, outside + distance * 0.01)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 0.0))
}

/// Note sur laquelle s'écrit la parole : la tonique la plus proche du milieu de la portée.
fn spoken_line(instrument: &Instrument, [low, high]: [i32; 2], key: Key) -> i32 {
    let middle = match instrument.clef {
        Clef::G2 => 71,
        Clef::C3 => 60,
        Clef::F4 => 50,
    };
    (low..=high)
        .filter(|p| p.rem_euclid(12) == key.tonic())
        .min_by_key(|p| (p - middle).abs())
        .unwrap_or(low)
}

/// Applique la transposition et ramène dans la tessiture les notes qui en sortent.
/// Rend leur nombre.
fn transpose(notes: &mut [Note], instrument: &Instrument, options: &Options, fit: &Fit) -> usize {
    let [low, high] = instrument.level(options.level).range;
    let line = spoken_line(instrument, [low, high], fit.key);
    let total = fit.total + i32::from(options.octave.clamp(-3, 3)) * 12;
    let mut folded = 0;
    for note in notes {
        if note.spoken {
            note.pitch = line;
            continue;
        }
        let wanted = note.pitch + total;
        let mut pitch = wanted;
        while pitch < low {
            pitch += 12;
        }
        while pitch > high {
            pitch -= 12;
        }
        folded += usize::from(pitch != wanted);
        note.pitch = pitch;
    }
    folded
}

/// Place une respiration dans les longues phrases sans silence.
fn mark_breaths(notes: &mut [Note], tempo: f32, beat: u32) {
    // Environ sept secondes de souffle.
    let limit = (7.0 * tempo / 60.0 * beat as f32) as u32;
    let mut phrase = 0;
    for i in 0..notes.len() {
        let next = notes.get(i + 1).map(|n| n.start);
        if next != Some(notes[i].end()) {
            phrase = i + 1;
            continue;
        }
        if notes[i].end() - notes[phrase].start < limit {
            continue;
        }
        // On respire après la plus longue note de la seconde moitié de la phrase.
        let half = notes[phrase].start + limit / 2;
        let best = (phrase..=i)
            .filter(|k| notes[*k].end() > half && !notes[*k].slur)
            .max_by_key(|k| (notes[*k].duration, *k));
        if let Some(k) = best {
            notes[k].breath = true;
            phrase = k + 1;
        } else {
            phrase = i + 1;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::rhythm::Envelopes;

    /// Analyse fictive : une mélodie parfaitement en place à 120 à la noire.
    pub(crate) fn analysis(melody: &[(f64, f64, f32)]) -> Analysis {
        let end = melody.last().map_or(0.0, |n| n.0 + n.1) / 2.0 + 2.0;
        let frames = (end * 100.0) as usize;
        let pulse = |every: usize| -> Vec<u8> {
            (0..frames)
                .map(|t| if t % every < 2 { 255 } else { 0 })
                .collect()
        };
        Analysis {
            title: "Essai".into(),
            artist: "Anonyme".into(),
            duration: end as f32,
            notes: melody
                .iter()
                .map(|(start, length, pitch)| RawNote {
                    onset: start / 2.0,
                    offset: (start + length) / 2.0,
                    pitch: *pitch,
                    spoken: false,
                })
                .collect(),
            envelopes: Envelopes {
                onset: pulse(50),
                bass: pulse(200),
                harmony: pulse(200),
            },
            chroma: [0.0; 12],
            lead: Vec::new(),
            chromas: Vec::new(),
            loop_period: None,
            words: Vec::new(),
            written: None,
        }
    }

    pub(crate) fn options(instrument: &str, level: Level) -> Options {
        Options {
            instrument: instrument.into(),
            level,
            keep_key: false,
            octave: 0,
            rhythm: RhythmOptions {
                tempo: Some(120.0),
                meter: Some(4),
                downbeat_shift: 0,
                compound: None,
            },
            spoken: Spoken::Melody,
            follow: Follow::Voice,
            shift: None,
        }
    }

    /// Au clair de la lune, en do (positions et durées en temps).
    pub(crate) fn clair() -> Vec<(f64, f64, f32)> {
        vec![
            (0., 1., 60.),
            (1., 1., 60.),
            (2., 1., 60.),
            (3., 1., 62.),
            (4., 2., 64.),
            (6., 2., 62.),
            (8., 1., 60.),
            (9., 1., 64.),
            (10., 1., 62.),
            (11., 1., 62.),
            (12., 4., 60.),
        ]
    }

    #[test]
    fn melodie_simple_restituee_a_l_identique() {
        for level in Level::ALL {
            let mut opts = options("clarinette-sib", level);
            opts.keep_key = true;
            let a = arrange(&analysis(&clair()), &opts, &[]).unwrap();
            let durations: Vec<u32> = a.notes.iter().map(|n| n.duration).collect();
            assert_eq!(
                durations,
                [12, 12, 12, 12, 24, 24, 12, 12, 12, 12, 48],
                "{level:?}"
            );
            // Clarinette si♭ : un ton au-dessus, à l'octave près.
            assert_eq!(a.notes[0].pitch.rem_euclid(12), 2);
            assert_eq!(a.key.fifths, 2);
            let intervals: Vec<i32> = a
                .notes
                .windows(2)
                .map(|w| w[1].pitch - w[0].pitch)
                .collect();
            assert_eq!(intervals, [0, 0, 2, 2, -2, -2, 4, -2, 0, -2]);
        }
    }

    #[test]
    fn chaque_instrument_respecte_sa_tessiture() {
        let wild: Vec<(f64, f64, f32)> = (0..40)
            .map(|i| (f64::from(i), 1.0, 45.0 + ((i * 17) % 37) as f32))
            .collect();
        for instrument in instrument::all() {
            for level in Level::ALL {
                let a = arrange(&analysis(&wild), &options(&instrument.id, level), &[]).unwrap();
                let [low, high] = instrument.level(level).range;
                assert!(
                    a.notes.iter().all(|n| (low..=high).contains(&n.pitch)),
                    "{}",
                    instrument.id
                );
            }
        }
    }

    #[test]
    fn les_armures_restent_simples() {
        // Le même air dans les douze tons.
        for shift in 0..12 {
            let song: Vec<_> = clair()
                .into_iter()
                .map(|(s, d, p)| (s, d, p + shift as f32))
                .collect();
            for instrument in instrument::all() {
                for level in [Level::Beginner, Level::Intermediate] {
                    let a =
                        arrange(&analysis(&song), &options(&instrument.id, level), &[]).unwrap();
                    assert!(a.key.fifths.abs() <= instrument.level(level).max_accidentals);
                }
                let expert = arrange(
                    &analysis(&song),
                    &options(&instrument.id, Level::Expert),
                    &[],
                )
                .unwrap();
                assert_eq!(expert.shift, 0);
            }
        }
    }

    #[test]
    fn garder_la_tonalite_de_l_enregistrement() {
        let song: Vec<_> = clair()
            .into_iter()
            .map(|(s, d, p)| (s, d, p + 1.0))
            .collect();
        let mut opts = options("saxophone-alto", Level::Beginner);
        assert_ne!(arrange(&analysis(&song), &opts, &[]).unwrap().shift, 0);
        opts.keep_key = true;
        let kept = arrange(&analysis(&song), &opts, &[]).unwrap();
        assert_eq!(kept.shift, 0);
        assert!(!kept.notices.is_empty());
    }

    #[test]
    fn debutant_sans_double_croche_ni_syncope() {
        let busy = vec![
            (0., 0.25, 60.),
            (0.25, 0.25, 62.),
            (0.5, 0.5, 64.),
            (1.5, 1., 65.),
            (2.5, 1.0, 67.),
            (3.5, 0.5, 65.),
            (4., 0.75, 64.),
            (4.75, 0.25, 62.),
            (5., 1.5, 60.),
        ];
        let a = arrange(&analysis(&busy), &options("flute", Level::Beginner), &[]).unwrap();
        for (i, n) in a.notes.iter().enumerate() {
            assert!(n.start % 6 == 0 && n.duration % 6 == 0, "{n:?}");
            if n.start % 12 != 0 {
                assert_eq!(a.notes[i - 1].start, n.start - 6, "syncope {n:?}");
                assert_eq!(n.duration, 6, "contretemps tenu {n:?}");
            }
        }
        let b = arrange(&analysis(&busy), &options("flute", Level::Expert), &[]).unwrap();
        assert_eq!(b.notes.len(), busy.len());
    }

    #[test]
    fn expert_reconnait_les_triolets() {
        let third = 1.0 / 3.0;
        let song = vec![
            (0., third, 60.),
            (third, third, 62.),
            (2. * third, third, 64.),
            (1., 1., 65.),
            (2., 0.5, 64.),
            (2.5, 0.5, 62.),
            (3., 1., 60.),
        ];
        let a = arrange(&analysis(&song), &options("flute", Level::Expert), &[]).unwrap();
        let starts: Vec<u32> = a.notes.iter().map(|n| n.start - a.notes[0].start).collect();
        assert_eq!(starts, [0, 4, 8, 12, 24, 30, 36]);
    }

    #[test]
    fn corrige_un_chanteur_en_retard_et_un_diapason_bas() {
        let song: Vec<_> = clair()
            .into_iter()
            .map(|(s, d, p)| (s + 0.08, d - 0.1, p - 0.35))
            .collect();
        let a = arrange(
            &analysis(&song),
            &options("flute", Level::Intermediate),
            &[],
        )
        .unwrap();
        let clean = arrange(
            &analysis(&clair()),
            &options("flute", Level::Intermediate),
            &[],
        )
        .unwrap();
        assert_eq!(a.notes, clean.notes);
    }

    #[test]
    fn respirations_pour_les_vents_seulement() {
        let song: Vec<_> = (0..64)
            .map(|i| (f64::from(i), 1.0, 60.0 + (i % 5) as f32))
            .collect();
        let breaths = |id: &str| {
            let a = arrange(&analysis(&song), &options(id, Level::Intermediate), &[]).unwrap();
            a.notes.iter().filter(|n| n.breath).count()
        };
        assert!(breaths("clarinette-sib") >= 3);
        assert_eq!(breaths("violon"), 0);
    }

    #[test]
    fn sans_chant_ni_instrument() {
        assert!(matches!(
            arrange(&analysis(&[]), &options("flute", Level::Expert), &[]),
            Err(Error::NoVoice)
        ));
        assert!(arrange(&analysis(&clair()), &options("ocarina", Level::Expert), &[]).is_err());
    }

    /// Un couplet rappé, puis le refrain chanté.
    fn rap() -> Analysis {
        let mut a = analysis(
            &(0..32)
                .map(|i| (f64::from(i) * 0.5, 0.4, 47.3 + (i * 7 % 5) as f32 * 0.7))
                .chain(clair().into_iter().map(|(s, d, p)| (s + 16.0, d, p)))
                .collect::<Vec<_>>(),
        );
        a.notes[..32].iter_mut().for_each(|n| n.spoken = true);
        a
    }

    #[test]
    fn la_parole_devient_une_melodie_dans_le_ton() {
        for level in Level::ALL {
            let a = arrange(&rap(), &options("clarinette-sib", level), &[]).unwrap();
            assert!(a.notes.iter().all(|n| !n.spoken));
            // Le rythme est gardé, et la ligne bouge.
            let said: Vec<i32> = a
                .notes
                .iter()
                .filter(|n| n.start < 32 * 12)
                .map(|n| n.pitch)
                .collect();
            assert!(
                said.iter().collect::<std::collections::BTreeSet<_>>().len() >= 3,
                "{said:?}"
            );
            // Les notes appartiennent à la gamme écrite.
            let scale = [0, 2, 4, 5, 7, 9, 11].map(|s| (s + a.key.tonic()) % 12);
            let foreign = said
                .iter()
                .filter(|p| !scale.contains(&p.rem_euclid(12)))
                .count();
            assert!(
                foreign * 10 <= said.len(),
                "{level:?} : {foreign} sur {}",
                said.len()
            );
            assert!(
                a.notices
                    .iter()
                    .any(|n| n.fr.contains("proposition") || n.fr.contains("mesures 1 à"))
            );
        }
    }

    #[test]
    fn la_parole_garde_son_rythme_sur_une_seule_note() {
        for instrument in instrument::all() {
            for level in Level::ALL {
                let opts = Options {
                    spoken: Spoken::Rhythm,
                    ..options(&instrument.id, level)
                };
                let a = arrange(&rap(), &opts, &[]).unwrap();
                let clean =
                    arrange(&analysis(&clair()), &options(&instrument.id, level), &[]).unwrap();
                let spoken: Vec<&Note> = a.notes.iter().filter(|n| n.spoken).collect();
                assert_eq!(spoken.len(), 32);
                assert!(spoken.iter().all(|n| n.pitch == spoken[0].pitch && !n.slur));
                // Le chant n'est pas perturbé par la parole.
                let sung: Vec<i32> = a
                    .notes
                    .iter()
                    .filter(|n| !n.spoken)
                    .map(|n| n.pitch)
                    .collect();
                assert_eq!(
                    sung,
                    clean.notes.iter().map(|n| n.pitch).collect::<Vec<_>>()
                );
                assert_eq!(a.key, clean.key);
                assert!(a.notices.iter().any(|n| n.fr.contains("en croix")));
            }
        }
    }

    #[test]
    fn la_parole_peut_etre_ignoree_ou_suivie() {
        let mut opts = options("flute", Level::Expert);
        opts.spoken = Spoken::Rest;
        assert_eq!(
            arrange(&rap(), &opts, &[]).unwrap().notes.len(),
            clair().len()
        );
        let mut only = rap();
        only.notes.truncate(32);
        opts.spoken = Spoken::Rest;
        assert!(matches!(arrange(&only, &opts, &[]), Err(Error::OnlySpoken)));
        opts.spoken = Spoken::Rhythm;
        // Sans mélodie, transposer n'aurait aucun intérêt.
        for level in Level::ALL {
            opts.level = level;
            for instrument in instrument::all() {
                opts.instrument = instrument.id.clone();
                let a = arrange(&only, &opts, &[]).unwrap();
                assert_eq!((a.notes.len(), a.shift, a.notices.len()), (32, 0, 1));
            }
        }
    }

    #[test]
    fn suit_les_instruments_sur_demande() {
        let mut song = rap();
        song.lead = analysis(&clair()).notes;
        let mut opts = options("flute", Level::Intermediate);
        opts.follow = Follow::Instruments;
        let a = arrange(&song, &opts, &[]).unwrap();
        let clean = arrange(
            &analysis(&clair()),
            &options("flute", Level::Intermediate),
            &[],
        )
        .unwrap();
        assert_eq!((a.notes, a.key), (clean.notes, clean.key));
        assert_eq!(a.notices.len(), 1);
        song.lead.clear();
        assert!(matches!(arrange(&song, &opts, &[]), Err(Error::NoLead)));
    }

    #[test]
    fn reconnait_une_mesure_a_six_huit() {
        let t = 1.0 / 3.0;
        let tune: Vec<(f64, f64, f32)> = (0..12)
            .flat_map(|b| {
                let b = f64::from(b);
                [
                    (b, 2.0 * t, 60.0),
                    (b + 2.0 * t, t, 64.0),
                    (b + 1.0, t, 65.0),
                    (b + 1.0 + t, t, 64.0),
                    (b + 1.0 + 2.0 * t, t, 62.0),
                ]
            })
            .filter(|n| (n.0 * 3.0).round() as i32 % 6 < 6)
            .collect();
        // Deux temps par motif : on espace les motifs.
        let tune: Vec<_> = tune
            .chunks(5)
            .enumerate()
            .flat_map(|(i, c)| {
                c.iter()
                    .map(move |n| (n.0 + i as f64, n.1, n.2))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut opts = options("flute", Level::Expert);
        opts.rhythm.meter = None;
        for level in Level::ALL {
            opts.level = level;
            let a = arrange(&analysis(&tune), &opts, &[]).unwrap();
            assert!(a.compound, "{level:?}");
            assert_eq!(a.time().signature(), (6, 8));
            let ticks: Vec<u32> = a.notes[..5].iter().map(|n| n.duration).collect();
            assert_eq!(ticks, [12, 6, 6, 6, 6], "{level:?}");
        }
        opts.rhythm.compound = Some(false);
        assert!(!arrange(&analysis(&tune), &opts, &[]).unwrap().compound);
        // Une mélodie binaire ne doit jamais basculer.
        opts.rhythm.compound = None;
        assert!(!arrange(&analysis(&clair()), &opts, &[]).unwrap().compound);
    }

    #[test]
    fn boucle_en_mesures_entieres() {
        let mut song = analysis(&clair());
        song.loop_period = Some(4.01); // deux mesures à 120
        let mut opts = options("flute", Level::Expert);
        assert_eq!(arrange(&song, &opts, &[]).unwrap().loop_ticks, Some(96));
        opts.rhythm.meter = Some(3);
        assert_eq!(arrange(&song, &opts, &[]).unwrap().loop_ticks, Some(288));
        song.loop_period = Some(4.2);
        assert_eq!(arrange(&song, &opts, &[]).unwrap().loop_ticks, None);
    }

    #[test]
    fn ensemble_dans_un_ton_commun() {
        let song: Vec<_> = clair()
            .into_iter()
            .map(|(s, d, p)| (s, d, p + 1.0))
            .collect();
        let song = analysis(&song);
        let parts: Vec<Options> = ["clarinette-sib", "saxophone-alto", "trombone"]
            .map(|i| options(i, Level::Beginner))
            .into();
        let shift = common_shift(&song, &parts).unwrap();
        for part in &parts {
            let a = arrange(
                &song,
                &Options {
                    shift: Some(shift),
                    ..part.clone()
                },
                &[],
            )
            .unwrap();
            assert_eq!(a.shift, shift);
            assert!(
                a.key.fifths.abs() <= 3,
                "{} : {}",
                part.instrument,
                a.key_name.fr
            );
        }
    }

    #[test]
    fn les_accords_revelent_une_valse() {
        let tune: Vec<_> = (0..6)
            .flat_map(|k| {
                clair()
                    .into_iter()
                    .map(move |(s, d, p)| (s + f64::from(k) * 8.0, d, p))
            })
            .collect();
        let mut song = analysis(&tune);
        let opts = RhythmOptions::default();
        assert_eq!(rhythm_of(&song, &opts).meter, 4);
        // Un accord par mesure de trois temps (à 120 : une seconde et demie).
        let chords = |length: usize| {
            (0..400)
                .map(|t| {
                    let root = [0usize, 9, 5, 7][t / length % 4];
                    std::array::from_fn(|k| u8::from(k == root || k == (root + 7) % 12) * 200)
                })
                .collect::<Vec<chords::Frame>>()
        };
        song.chromas = chords(6);
        assert_eq!(rhythm_of(&song, &opts).meter, 3);
        song.chromas = chords(8);
        assert_eq!(rhythm_of(&song, &opts).meter, 4);
        // Le choix de l'utilisateur passe avant tout.
        let forced = RhythmOptions {
            meter: Some(2),
            ..opts
        };
        assert_eq!(rhythm_of(&song, &forced).meter, 2);
    }
}
