//! Réécrit une partie pour un autre instrument ou un autre niveau.
//!
//! Pour un autre niveau, la mélodie passe par les mêmes outils que celle d'un enregistrement.

use chantepart_core::analysis::{Analysis, Written};
use chantepart_core::arrange::{Options, arrange};
use chantepart_core::instrument::{self, Level};
use chantepart_core::musicxml::{self, Chords, View};
use chantepart_core::transcription::RawNote;
use chantepart_core::{Error, Lang, Result, text};
use serde::Deserialize;

use crate::music::{self, QUARTER};
use crate::play;
use crate::sheet::{self, Part};
use crate::xml::{self, Element};

/// Version voulue d'une partie.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wish {
    pub instrument: String,
    /// Aucun : toutes les notes.
    pub level: Option<Level>,
    pub octave: i8,
    /// Garde la tonalité, pour jouer avec les autres.
    pub keep_key: bool,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            instrument: String::new(),
            level: None,
            octave: 0,
            keep_key: true,
        }
    }
}

/// Réécrit une partie ; son nom est donné dans la langue `lang`. L'original est intact.
pub fn version(part: &Part, wish: &Wish, lang: Lang) -> Result<Part> {
    let target = instrument::find(&wish.instrument)?;
    let own = part.instrument.as_deref().ok_or_else(|| {
        Error::Sheet(text!(
            "Indiquez d'abord pour quel instrument cette partie est écrite.",
            "First choose which instrument this part is written for."
        ))
    })?;
    let mut label = target.name.get(lang).to_owned();
    if let Some(desk) = part.desk {
        label += &format!(" {desk}");
    }
    let Some(level) = wish.level else {
        let xml = sheet::rewrite(&part.xml, own, &target.id, wish.octave.into())?;
        return Ok(Part {
            label,
            instrument: Some(target.id.clone()),
            issues: sheet::inspect(&xml)?,
            xml,
            ..part.clone()
        });
    };

    let score = xml::parse(&part.xml)?;
    let source = instrument::find(own)?;
    let song = melody(&score, source.transposition, &part.title, &part.composer)?;
    let options = Options {
        instrument: target.id.clone(),
        level,
        keep_key: wish.keep_key,
        octave: wish.octave,
        rhythm: Default::default(),
        spoken: Default::default(),
        follow: Default::default(),
        shift: None,
    };
    let measures = |score: &Element| score.child("part").map_or(0, |p| p.all("measure").count());
    let bars = score.child("part").map(music::bars).unwrap_or_default();
    let view = View {
        chords: Chords::None,
        // Des reprises écrites le restent.
        repeats: music::order(&bars).len() > bars.len(),
        lyrics: false,
    };
    let arranged = arrange(&song, &options, &[])?;
    let written = musicxml::export(&arranged, &view, lang)?.xml;
    let mut new = sheet::import(written.as_bytes(), "")?
        .parts
        .into_iter()
        .next()
        .ok_or_else(|| {
            Error::Sheet(text!(
                "Il ne reste aucune note à ce niveau.",
                "No notes are left at this level."
            ))
        })?;
    let mut rewritten = xml::parse(&new.xml)?;
    keep_tempo(&score, &mut rewritten);
    new.xml = rewritten.to_document();
    // Les mesures ne se retrouvent sur l'original que si elles se suivent de la même façon.
    let aligned = !view.repeats && measures(&rewritten) == measures(&score);
    new.frames = if aligned {
        part.frames.clone()
    } else {
        Vec::new()
    };
    new.label = format!("{label}, {}", level.name().get(lang).to_lowercase());
    Ok(Part {
        title: part.title.clone(),
        composer: part.composer.clone(),
        arranger: part.arranger.clone(),
        instrument: Some(target.id.clone()),
        desk: part.desk,
        percussion: false,
        pages: part.pages.clone(),
        ..new
    })
}

/// Reprend le mouvement de l'original à la place de celui de l'arrangeur, qui en écrit toujours un.
fn keep_tempo(original: &Element, version: &mut Element) {
    let first = |score: &Element| Some(score.child("part")?.child("measure")?.clone());
    let marks: Vec<Element> = first(original)
        .map(|m| play::tempo_marks(&m).cloned().collect())
        .unwrap_or_default();
    let Some(measure) = version
        .child_mut("part")
        .and_then(|p| p.child_mut("measure"))
    else {
        return;
    };
    let added: Vec<Element> = play::tempo_marks(measure).cloned().collect();
    measure.retain(|e| !added.contains(e));
    for mark in marks {
        measure.insert_before(&["note"], mark);
    }
}

/// Mélodie d'une partie. `transposition` est celle de l'instrument pour lequel elle est écrite.
/// Les reprises sont déroulées ; l'arrangeur sait les replier.
pub fn melody(
    score: &Element,
    transposition: i32,
    title: &str,
    composer: &str,
) -> Result<Analysis> {
    let part = score
        .child("part")
        .ok_or_else(|| Error::Sheet(text!("Cette partition est vide.", "This score is empty.")))?;
    let bars = music::bars(part);
    let times: Vec<(i64, i64)> = bars.iter().filter_map(|b| b.time).collect();
    let (beats, unit) = *times.first().ok_or_else(|| {
        Error::Sheet(text!(
            "Sans chiffrage de mesure, cette partition ne peut pas être simplifiée.",
            "Without a time signature, this score cannot be simplified."
        ))
    })?;
    if times.iter().any(|t| *t != (beats, unit)) {
        return Err(Error::Sheet(text!(
            "Cette partition change de mesure en cours de route : elle ne peut pas être simplifiée.",
            "This score changes time signature along the way: it cannot be simplified."
        )));
    }
    // Un 6/8 a deux temps divisés en trois ; un 2/2 s'écrit à quatre noires.
    let compound = unit == 8 && beats % 3 == 0 && beats > 3;
    let (meter, beat) = if compound {
        (beats / 3, 3 * QUARTER / 2)
    } else if unit == 2 {
        (beats * 2, QUARTER)
    } else {
        (beats, 4 * QUARTER / unit)
    };
    let meter = u8::try_from(meter)
        .ok()
        .filter(|m| (1..=12).contains(m))
        .ok_or_else(|| {
            Error::Sheet(text!(
                "Cette mesure ne peut pas être simplifiée.",
                "This time signature cannot be simplified."
            ))
        })?;
    let bar = beat * i64::from(meter);
    let tempo = play::written_tempo(part);
    let seconds = |ticks: i64| ticks as f64 / QUARTER as f64 * 60.0 / tempo;

    let elements: Vec<&Element> = part.all("measure").collect();
    let mut notes: Vec<RawNote> = Vec::new();
    let mut held: Vec<(i32, usize)> = Vec::new();
    let mut at = 0i64;
    for (rank, index) in music::order(&bars).into_iter().enumerate() {
        let own = &bars[index];
        // Une levée s'appuie sur la fin de la mesure ; une mesure mal lue est ramenée à sa durée.
        let offset = if rank == 0 && own.filled < bar {
            bar - own.filled
        } else {
            0
        };
        let inside: Vec<&Element> = elements[index].elements().collect();
        for note in top_line(own) {
            let Some(written) = note.pitch else { continue };
            let start = offset + note.start;
            if start >= bar {
                continue;
            }
            let end = (start + note.duration).min(bar);
            let tie = |kind: &str| {
                inside[note.place]
                    .all("tie")
                    .any(|t| t.attr("type") == Some(kind))
            };
            if tie("stop")
                && let Some(k) = held.iter().position(|(p, _)| *p == written)
            {
                let (_, i) = held.remove(k);
                notes[i].offset = seconds(at + end);
                if tie("start") {
                    held.push((written, i));
                }
                continue;
            }
            if tie("start") {
                held.push((written, notes.len()));
            }
            notes.push(RawNote {
                onset: seconds(at + start),
                offset: seconds(at + end),
                pitch: (written - transposition) as f32,
                spoken: false,
            });
        }
        at += bar;
    }
    if notes.is_empty() {
        return Err(Error::Sheet(text!(
            "Cette partie ne contient aucune note.",
            "This part contains no notes."
        )));
    }
    let mut chroma = [0.0f32; 12];
    for note in &notes {
        chroma[(note.pitch as i32).rem_euclid(12) as usize] += note.duration() as f32;
    }
    let total: f32 = chroma.iter().sum();
    chroma.iter_mut().for_each(|c| *c /= total.max(1e-6));
    let count = at / beat + 1;
    let analysis = Analysis {
        title: title.into(),
        artist: composer.into(),
        duration: seconds(at) as f32,
        notes,
        chroma,
        written: Some(Written {
            beats: (0..=count).map(|i| seconds(i * beat) as f32).collect(),
            meter,
            compound,
        }),
        ..Analysis::default()
    };
    analysis.check()?;
    Ok(analysis)
}

/// Note la plus aiguë à chaque instant : c'est elle qui chante.
fn top_line(bar: &music::Bar) -> Vec<&music::Note> {
    let mut sounding: Vec<&music::Note> = bar
        .notes
        .iter()
        .filter(|n| !n.grace && n.pitch.is_some() && n.duration > 0)
        .collect();
    sounding.sort_by_key(|n| (n.start, std::cmp::Reverse(n.pitch)));
    let mut out: Vec<&music::Note> = Vec::new();
    for note in sounding {
        match out.last() {
            Some(last) if note.start < last.start + last.duration => {}
            _ => out.push(note),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};
    use chantepart_core::arrange::{Options, arrange};

    fn options(instrument: &str, level: &str) -> Options {
        serde_json::from_value(serde_json::json!({
            "instrument": instrument, "level": level, "keepKey": true,
        }))
        .unwrap()
    }

    #[test]
    fn retrouve_la_melodie_dans_l_arrangeur() {
        // Une levée d'un temps, puis trois mesures.
        let first = format!("{START}{}", note("G4", 2));
        let score = score(&[
            &first,
            &(note("C5", 4) + &note("E5", 2) + &note("D5", 2)),
            &(note("C5", 4) + &note("G4", 4)),
            &note("C5", 8),
        ]);
        let song = melody(&score, 2, "Essai", "").unwrap();
        assert_eq!(song.notes.len(), 7);
        assert_eq!(song.notes[0].pitch, 65.0);
        let out = arrange(&song, &options("trompette-sib", "expert"), &[]).unwrap();
        let written: Vec<_> = out
            .notes
            .iter()
            .map(|n| (n.start, n.duration, n.pitch))
            .collect();
        // 12 unités par noire : la levée est au quatrième temps.
        assert_eq!(
            written,
            [
                (36, 12, 67),
                (48, 24, 72),
                (72, 12, 76),
                (84, 12, 74),
                (96, 24, 72),
                (120, 24, 67),
                (144, 48, 72)
            ]
        );
        assert_eq!((out.meter, out.compound), (4, false));
        // Et la même mélodie pour un autre instrument.
        let sax = arrange(&song, &options("saxophone-alto", "beginner"), &[]).unwrap();
        assert!(!sax.notes.is_empty());
    }

    #[test]
    fn mesures_ternaires_et_prolongations() {
        let start = START.replace(
            "<beats>4</beats><beat-type>4",
            "<beats>6</beats><beat-type>8",
        );
        let tied =
            |n: String, kind: &str| n.replace("<voice>", &format!("<tie type=\"{kind}\"/><voice>"));
        let half = |n: &str| note(n, 6).replace("whole", "half");
        let first = format!("{start}{}", tied(half("C5"), "start"));
        let song = melody(
            &score(&[&first, &tied(half("C5"), "stop"), &half("D5")]),
            0,
            "",
            "",
        )
        .unwrap();
        assert_eq!(song.notes.len(), 2);
        let written = song.written.as_ref().unwrap();
        assert!(written.compound && written.meter == 2);
        let out = arrange(&song, &options("flute", "expert"), &[]).unwrap();
        assert_eq!((out.meter, out.compound), (2, true));
        assert_eq!(out.notes[0].duration, 72);
    }

    fn part(score: &Element) -> Part {
        Part {
            title: "Essai".into(),
            composer: "J. Martin".into(),
            instrument: Some("trompette-sib".into()),
            desk: Some(2),
            frames: vec![crate::locate::Frame {
                measure: 1,
                page: 0,
                x: 0.0,
                y: 0.0,
                width: 0.5,
                height: 0.1,
            }],
            xml: score.to_document(),
            ..Part::default()
        }
    }

    #[test]
    fn fait_une_version_pour_un_autre_pupitre() {
        let first = START.to_owned() + &note("C5", 4) + &note("E5", 2) + &note("G5", 2);
        let original = part(&score(&[&first, &note("C5", 8)]));
        let wish = |level| Wish {
            instrument: "saxophone-alto".into(),
            level,
            ..Wish::default()
        };
        let whole = version(&original, &wish(None), Lang::Fr).unwrap();
        assert_eq!(whole.label, "Saxophone alto 2");
        let english = version(&original, &wish(Some(Level::Beginner)), Lang::En).unwrap();
        assert_eq!(english.label, "Alto saxophone 2, beginner");
        assert!(whole.xml.contains("<step>G</step>") && whole.frames.len() == 1);
        assert_eq!((whole.title.as_str(), whole.desk), ("Essai", Some(2)));

        let easy = version(&original, &wish(Some(Level::Beginner)), Lang::Fr).unwrap();
        assert!(easy.label.ends_with(", débutant"), "{}", easy.label);
        assert_eq!(easy.composer, "J. Martin");
        assert_eq!(easy.frames.len(), 1);
        assert!(easy.issues.is_empty(), "{:?}", easy.issues);
        assert!(easy.xml.contains("id=\"note-1\""));
        // Le mouvement est celui de l'original, ou rien.
        assert!(!easy.xml.contains("metronome"));
        let quick = "<direction><direction-type><words>Allegro</words></direction-type>\
                     <sound tempo=\"132\"/></direction>";
        let marked = Part {
            xml: original
                .xml
                .replacen("</attributes>", &format!("</attributes>{quick}"), 1),
            ..original.clone()
        };
        let easy = version(&marked, &wish(Some(Level::Beginner)), Lang::Fr).unwrap();
        assert!(easy.xml.contains("Allegro") && !easy.xml.contains("metronome"));

        let unknown = Part {
            instrument: None,
            ..original
        };
        assert!(version(&unknown, &wish(None), Lang::Fr).is_err());
    }

    #[test]
    fn dit_pourquoi_c_est_impossible() {
        let change =
            "<attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>";
        let first = START.to_owned() + &note("C5", 8);
        let second = change.to_owned() + &note("C5", 4);
        let e = melody(&score(&[&first, &second]), 0, "", "").unwrap_err();
        assert!(e.to_string().contains("change de mesure"));
        let e = melody(&score(&[&note("C5", 8)]), 0, "", "").unwrap_err();
        assert!(e.to_string().contains("chiffrage"));
    }
}
