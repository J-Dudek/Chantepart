//! Export MusicXML 4.0, lisible par MuseScore, Finale, Sibelius, Verovio…

use std::collections::BTreeMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::arrange::Arrangement;
use crate::instrument::{self, Clef};
use crate::lang::Lang;
use crate::notation::{BEAT, Figure, Meter, Note, beam_groups, measures, normalise_as};
use crate::repeats::{self, Section};
use crate::{Error, Result, Text, text};

/// Au-delà, le projet est jugé incohérent.
const MAX_MEASURES: u32 = 2_000;

/// Ce que l'on écrit en plus des notes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct View {
    pub chords: Chords,
    /// Passages répétés écrits une seule fois, entre barres de reprise.
    pub repeats: bool,
    pub lyrics: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Chords {
    #[default]
    None,
    /// Noms lus par l'instrument de la partition.
    Instrument,
    /// Sons réels, pour un piano ou une guitare.
    Concert,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engraving {
    pub xml: String,
    /// Notes des passages répétés → note écrite qui les représente.
    pub passes: BTreeMap<u32, u32>,
}

/// Écrit la partition. `lang` est la langue de son en-tête.
pub fn export(score: &Arrangement, view: &View, lang: Lang) -> Result<Engraving> {
    let instrument = instrument::find(&score.instrument)?;
    if !(2..=4).contains(&score.meter) || !(-7..=7).contains(&score.key.fifths) {
        return Err(Error::Invalid(text!("mesure ou tonalité", "meter or key")));
    }
    let meter = score.time();
    let bar = meter.bar();
    let mut notes = score.notes.clone();
    notes.retain(|n| n.start < MAX_MEASURES * bar && n.duration < MAX_MEASURES * bar);
    normalise_as(&mut notes, meter.compound);
    let bars = measures(&notes, meter);
    let chords = chord_names(score, view.chords, instrument.transposition, bars.len());

    let sections = if view.repeats {
        let extra: Vec<String> = chords.iter().map(|c| c.concat_all()).collect();
        repeats::sections(&bars, &notes, &extra)
    } else {
        vec![Section {
            first: 0,
            length: bars.len(),
            times: 1,
        }]
    };

    let mut x = String::with_capacity(64 * 1024);
    let title = escape(&score.title);
    let level = score.level.name();
    let subtitle = Text {
        fr: format!("{}, niveau {}", instrument.name.fr, level.fr.to_lowercase()),
        en: format!("{}, {} level", instrument.name.en, level.en.to_lowercase()),
    };
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<score-partwise version=\"4.0\">\n");
    let _ = write!(
        x,
        "<work><work-title>{title}</work-title></work>\n<identification>\
         <creator type=\"composer\">{}</creator>\
         <encoding><software>Chantepart</software></encoding></identification>\n\
         {}{}{}\
         <part-list><score-part id=\"P1\"><part-name print-object=\"no\">{}</part-name>\
         </score-part></part-list>\n<part id=\"P1\">\n",
        escape(&score.artist),
        credit("title", "center", "top", &score.title),
        credit("part name", "left", "bottom", subtitle.get(lang),),
        credit("composer", "right", "bottom", &score.artist),
        escape(instrument.name.get(lang)),
    );

    let empty = |i: usize| {
        bars.get(i)
            .is_some_and(|b| b.iter().all(|f| f.note.is_none()))
            && chords.get(i).is_none_or(|c| c.0.is_empty())
    };
    let mut writer = Writer {
        score,
        notes: &notes,
        lyrics: view.lyrics,
        slurring: false,
    };
    for section in &sections {
        let end = section.first + section.length;
        let repeated = section.times > 1;
        let mut rest_until = 0;
        for index in section.first..end {
            let figures = &bars[index];
            let _ = writeln!(x, "<measure number=\"{}\">", index + 1);
            // La première mesure reste seule : l'indication de tempo y a besoin de place.
            let run = if index > 0 && index >= rest_until && empty(index) {
                (index..end).take_while(|i| empty(*i)).count()
            } else {
                0
            };
            if index == 0 || run > 1 {
                x.push_str("<attributes>");
                if index == 0 {
                    let (sign, line) = match instrument.clef {
                        Clef::G2 => ('G', 2),
                        Clef::C3 => ('C', 3),
                        Clef::F4 => ('F', 4),
                    };
                    let (beats, unit) = meter.signature();
                    let _ = write!(
                        x,
                        "<divisions>{BEAT}</divisions><key><fifths>{}</fifths><mode>{}</mode></key>\
                         <time><beats>{beats}</beats><beat-type>{unit}</beat-type></time>\
                         <clef><sign>{sign}</sign><line>{line}</line></clef>",
                        score.key.fifths,
                        if score.key.minor { "minor" } else { "major" },
                    );
                    transposition(&mut x, instrument.transposition);
                }
                if run > 1 {
                    rest_until = index + run;
                    let _ = write!(
                        x,
                        "<measure-style><multiple-rest>{run}</multiple-rest></measure-style>"
                    );
                }
                x.push_str("</attributes>\n");
            }
            if repeated && index == section.first {
                x.push_str(
                    "<barline location=\"left\"><bar-style>heavy-light</bar-style>\
                     <repeat direction=\"forward\"/></barline>\n",
                );
            }
            if index == 0 {
                let tempo = score.tempo.round();
                let _ = writeln!(
                    x,
                    "<direction placement=\"above\"><direction-type><metronome><beat-unit>quarter\
                     </beat-unit>{}<per-minute>{tempo}</per-minute></metronome></direction-type>\
                     <sound tempo=\"{}\"/></direction>",
                    if meter.compound {
                        "<beat-unit-dot/>"
                    } else {
                        ""
                    },
                    if meter.compound { tempo * 1.5 } else { tempo },
                );
            }
            if section.times > 2 && index == section.first {
                let _ = writeln!(
                    x,
                    "<direction placement=\"above\"><direction-type><words font-style=\"italic\">\
                     {} fois</words></direction-type></direction>",
                    section.times
                );
            }
            let names = chords.get(index).map_or(&[][..], |c| &c.0);
            if figures.iter().all(|f| f.note.is_none()) {
                for (at, name) in names {
                    harmony(&mut x, name, *at);
                }
                let _ = writeln!(
                    x,
                    "<note><rest measure=\"yes\"/><duration>{bar}</duration><voice>1</voice></note>"
                );
            } else {
                let beams = beams(figures, meter);
                for i in 0..figures.len() {
                    let figure = &figures[i];
                    for (at, name) in names {
                        if (figure.at..figure.at + figure.ticks).contains(at) {
                            harmony(&mut x, name, at - figure.at);
                        }
                    }
                    // Paroles de chaque passage, sur des lignes successives.
                    let verses: Vec<usize> = (0..section.times)
                        .filter_map(|pass| bars[index + pass * section.length][i].note)
                        .collect();
                    writer.figure(&mut x, figures, i, &beams[i], &verses, index + 1 == end);
                }
            }
            if repeated && index + 1 == end {
                let _ = writeln!(
                    x,
                    "<barline location=\"right\"><bar-style>light-heavy</bar-style>\
                     <repeat direction=\"backward\" times=\"{}\"/></barline>",
                    section.times
                );
            } else if end + section.length * (section.times - 1) == bars.len() && index + 1 == end {
                x.push_str(
                    "<barline location=\"right\"><bar-style>light-heavy</bar-style></barline>\n",
                );
            }
            x.push_str("</measure>\n");
        }
    }
    x.push_str("</part>\n</score-partwise>\n");
    Ok(Engraving {
        xml: x,
        passes: repeats::passes(&bars, &notes, &sections),
    })
}

/// Accords d'une mesure : position et écriture MusicXML.
#[derive(Default, Clone)]
struct BarChords(Vec<(u32, String)>);

impl BarChords {
    fn concat_all(&self) -> String {
        self.0.iter().map(|(at, n)| format!("{at}{n}")).collect()
    }
}

fn chord_names(
    score: &Arrangement,
    chords: Chords,
    transposition: i32,
    bars: usize,
) -> Vec<BarChords> {
    let mut out = vec![BarChords::default(); bars];
    let (key, shift) = match chords {
        Chords::None => return Vec::new(),
        Chords::Instrument => (score.key, transposition),
        Chords::Concert => (score.key.transpose(-transposition), 0),
    };
    let bar = score.time().bar();
    for chord in &score.chords {
        let Some(place) = out.get_mut((chord.start / bar) as usize) else {
            break;
        };
        let s = key.spell(60 + i32::from(chord.root) + shift);
        let alter = if s.alter == 0 {
            String::new()
        } else {
            format!("<root-alter>{}</root-alter>", s.alter)
        };
        let (kind, text) = if chord.minor {
            ("minor", "m")
        } else {
            ("major", "")
        };
        place.0.push((
            chord.start % bar,
            format!(
                "<root><root-step>{}</root-step>{alter}</root><kind text=\"{text}\">{kind}</kind>",
                s.step
            ),
        ));
    }
    out
}

fn harmony(x: &mut String, chord: &str, offset: u32) {
    let offset = if offset == 0 {
        String::new()
    } else {
        format!("<offset>{offset}</offset>")
    };
    let _ = writeln!(x, "<harmony placement=\"above\">{chord}{offset}</harmony>");
}

/// Texte d'en-tête de la première page.
fn credit(kind: &str, justify: &str, valign: &str, text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let weight = if kind == "title" {
        " font-weight=\"bold\""
    } else {
        ""
    };
    format!(
        "<credit page=\"1\"><credit-type>{kind}</credit-type><credit-words justify=\"{justify}\" \
         halign=\"{justify}\" valign=\"{valign}\"{weight}>{}</credit-words></credit>\n",
        escape(text)
    )
}

/// MusicXML décrit la transposition dans l'autre sens : de l'écrit vers l'entendu.
fn transposition(x: &mut String, written_above: i32) {
    if written_above == 0 {
        return;
    }
    let sounding = -written_above;
    let octaves = sounding / 12;
    let chromatic = sounding % 12;
    // Nombre de degrés correspondant à l'intervalle (secondes, quintes, sixtes…).
    let steps = [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6][chromatic.unsigned_abs() as usize];
    let _ = write!(
        x,
        "<transpose><diatonic>{}</diatonic><chromatic>{chromatic}</chromatic>",
        steps * chromatic.signum()
    );
    if octaves != 0 {
        let _ = write!(x, "<octave-change>{octaves}</octave-change>");
    }
    x.push_str("</transpose>");
}

struct Writer<'a> {
    score: &'a Arrangement,
    notes: &'a [Note],
    lyrics: bool,
    slurring: bool,
}

impl Writer<'_> {
    /// `verses` : la note de cette place à chaque passage. `last` : dernière mesure d'un
    /// passage, au-delà de laquelle aucune liaison ne se prolonge.
    fn figure(
        &mut self,
        x: &mut String,
        figures: &[Figure],
        index: usize,
        beams: &[&'static str],
        verses: &[usize],
        last: bool,
    ) {
        let notes = self.notes;
        let figure = &figures[index];
        let (kind, dotted) = figure.value();
        let source = figure.note.map(|i| (i, &notes[i]));
        match source {
            Some((_, note)) => {
                let s = self.score.key.spell(note.pitch);
                let _ = write!(
                    x,
                    "<note id=\"n{}-{}\"><pitch><step>{}</step>",
                    note.id, figure.at, s.step
                );
                if s.alter != 0 {
                    let _ = write!(x, "<alter>{}</alter>", s.alter);
                }
                let _ = write!(x, "<octave>{}</octave></pitch>", s.octave);
            }
            None => x.push_str("<note><rest/>"),
        }
        let _ = write!(x, "<duration>{}</duration>", figure.ticks);
        if figure.tie_in {
            x.push_str("<tie type=\"stop\"/>");
        }
        if figure.tie_out {
            x.push_str("<tie type=\"start\"/>");
        }
        let _ = write!(x, "<voice>1</voice><type>{kind}</type>");
        if dotted {
            x.push_str("<dot/>");
        }
        if figure.triplet {
            x.push_str(
                "<time-modification><actual-notes>3</actual-notes>\
             <normal-notes>2</normal-notes></time-modification>",
            );
        }
        if source.is_some_and(|(_, n)| n.spoken) {
            x.push_str("<notehead>x</notehead>");
        }
        for (level, state) in beams.iter().enumerate() {
            let _ = write!(x, "<beam number=\"{}\">{state}</beam>", level + 1);
        }

        let mut marks = String::new();
        if figure.tie_in {
            marks.push_str("<tied type=\"stop\"/>");
        }
        if figure.tie_out {
            marks.push_str("<tied type=\"start\"/>");
        }
        if let Some((i, note)) = source {
            let closing = last && index + 1 == figures.len();
            let linked =
                note.slur && !closing && notes.get(i + 1).is_some_and(|n| n.start == note.end());
            if self.slurring && !linked && !figure.tie_out {
                marks.push_str("<slur number=\"1\" type=\"stop\"/>");
                self.slurring = false;
            } else if !self.slurring && linked && !figure.tie_in {
                marks.push_str("<slur number=\"1\" type=\"start\"/>");
                self.slurring = true;
            }
        }
        if figure.triplet {
            let beat = figure.at / BEAT;
            let same = |j: Option<&Figure>| j.is_some_and(|f| f.at / BEAT == beat);
            if index == 0 || !same(figures.get(index - 1)) {
                marks.push_str("<tuplet type=\"start\" bracket=\"yes\"/>");
            }
            if !same(figures.get(index + 1)) {
                marks.push_str("<tuplet type=\"stop\"/>");
            }
        }
        if source.is_some_and(|(_, n)| n.breath) && !figure.tie_out {
            marks.push_str("<articulations><breath-mark>comma</breath-mark></articulations>");
        }
        if !marks.is_empty() {
            let _ = write!(x, "<notations>{marks}</notations>");
        }
        if self.lyrics && !figure.tie_in {
            self.syllables(x, verses);
        }
        x.push_str("</note>\n");
    }

    fn syllables(&self, x: &mut String, verses: &[usize]) {
        let text = |i: usize| self.notes[i].lyric.as_str();
        let same = verses.iter().all(|v| text(*v) == text(verses[0]));
        let shown = if same {
            verses.len().min(1)
        } else {
            verses.len()
        };
        for (number, &v) in verses[..shown].iter().enumerate() {
            let word = text(v).trim_end_matches('-');
            if word.is_empty() {
                continue;
            }
            // Mot commencé sur la dernière note chantée.
            let inside = self.notes[..v]
                .iter()
                .rev()
                .map(|n| n.lyric.as_str())
                .find(|l| !l.is_empty())
                .is_some_and(|l| l.ends_with('-'));
            let syllabic = match (inside, text(v).ends_with('-')) {
                (false, false) => "single",
                (false, true) => "begin",
                (true, true) => "middle",
                (true, false) => "end",
            };
            let _ = write!(
                x,
                "<lyric number=\"{}\"><syllabic>{syllabic}</syllabic><text>{}</text></lyric>",
                number + 1,
                escape(word)
            );
        }
    }
}

/// État des ligatures de chaque figure, par niveau (croche, double croche).
fn beams(figures: &[Figure], meter: Meter) -> Vec<Vec<&'static str>> {
    let mut out = vec![Vec::new(); figures.len()];
    for group in beam_groups(figures, meter) {
        for (k, &i) in group.iter().enumerate() {
            for level in 1..=figures[i].beams() {
                let reaches = |j: Option<&usize>| j.is_some_and(|j| figures[*j].beams() >= level);
                let before = k > 0 && reaches(group.get(k - 1));
                let after = reaches(group.get(k + 1));
                out[i].push(match (before, after) {
                    (false, true) => "begin",
                    (true, true) => "continue",
                    (true, false) => "end",
                    (false, false) if k == 0 => "forward hook",
                    (false, false) => "backward hook",
                });
            }
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::{
        Options, arrange,
        tests::{analysis, clair},
    };
    use crate::chords::Chord;
    use crate::instrument::Level;
    use crate::rhythm::RhythmOptions;

    fn score(instrument: &str) -> Arrangement {
        let options = Options {
            instrument: instrument.into(),
            level: Level::Expert,
            keep_key: true,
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
        };
        arrange(&analysis(&clair()), &options, &[]).unwrap()
    }

    fn plain(score: &Arrangement) -> Result<String> {
        export(score, &View::default(), Lang::Fr).map(|e| e.xml)
    }

    #[test]
    fn en_tete_dans_la_langue_choisie() {
        let score = score("clarinette-sib");
        let of = |lang| export(&score, &View::default(), lang).unwrap().xml;
        assert!(of(Lang::Fr).contains(">Clarinette si♭, niveau expert<"));
        assert!(of(Lang::En).contains(">B♭ clarinet, expert level<"));
    }

    #[test]
    fn document_bien_forme_pour_tous_les_instruments() {
        for i in instrument::all() {
            let xml = plain(&score(&i.id)).unwrap();
            let tree = svg2pdf::usvg::roxmltree::Document::parse(&xml).unwrap();
            let sum: u32 = tree
                .descendants()
                .filter(|n| n.has_tag_name("duration"))
                .map(|n| n.text().unwrap().parse::<u32>().unwrap())
                .sum();
            let bars = tree
                .descendants()
                .filter(|n| n.has_tag_name("measure"))
                .count();
            assert_eq!(sum as usize, bars * 48);
        }
    }

    #[test]
    fn transpositions() {
        let of = |n| {
            let mut x = String::new();
            transposition(&mut x, n);
            x
        };
        assert_eq!(of(0), "");
        assert!(of(2).contains("<diatonic>-1</diatonic><chromatic>-2</chromatic>"));
        assert!(of(9).contains("<diatonic>-5</diatonic><chromatic>-9</chromatic>"));
        assert!(of(7).contains("<diatonic>-4</diatonic><chromatic>-7</chromatic>"));
        assert!(of(21).contains("<chromatic>-9</chromatic><octave-change>-1</octave-change>"));
        assert!(of(-12).contains("<octave-change>1</octave-change>"));
    }

    #[test]
    fn neutralise_les_titres_malveillants() {
        let mut s = score("flute");
        s.title = "</work-title><script>alert(1)</script>&\u{0}".into();
        let xml = plain(&s).unwrap();
        assert!(!xml.contains("<script>"));
        svg2pdf::usvg::roxmltree::Document::parse(&xml).unwrap();
    }

    #[test]
    fn refuse_ou_borne_les_projets_incoherents() {
        let mut s = score("flute");
        s.meter = 0;
        assert!(plain(&s).is_err());
        let mut s = score("flute");
        s.notes[0].start = u32::MAX - 50;
        assert!(plain(&s).unwrap().len() < 1_000_000);
    }

    #[test]
    fn liaisons_ouvertes_et_fermees() {
        let mut s = score("flute");
        for n in &mut s.notes[2..6] {
            n.slur = true;
        }
        let xml = plain(&s).unwrap();
        let count = |t: &str| {
            xml.matches(&format!("<slur number=\"1\" type=\"{t}\"/>"))
                .count()
        };
        assert_eq!((count("start"), count("stop")), (1, 1));
    }

    #[test]
    fn regroupe_les_silences_apres_la_premiere_mesure() {
        let mut s = score("flute");
        for n in &mut s.notes {
            n.start += 4 * 48;
        }
        let xml = plain(&s).unwrap();
        assert!(xml.contains("<multiple-rest>3</multiple-rest>"));
        let first = xml.split("</measure>").next().unwrap();
        assert!(!first.contains("multiple-rest"));
    }

    /// Quatre fois la même phrase de deux mesures, la dernière note liée.
    fn refrain() -> Arrangement {
        let mut s = score("clarinette-sib");
        s.notes = (0..32)
            .map(|i| Note {
                id: i + 1,
                start: i * 12,
                duration: 12,
                pitch: 60 + i as i32 % 8,
                slur: i % 8 == 7,
                lyric: if i % 8 == 0 {
                    format!("la{}", i / 8)
                } else {
                    String::new()
                },
                ..Note::default()
            })
            .collect();
        s
    }

    #[test]
    fn barres_de_reprise() {
        let s = refrain();
        let full = export(
            &s,
            &View {
                repeats: false,
                lyrics: true,
                ..View::default()
            },
            Lang::Fr,
        )
        .unwrap();
        assert_eq!(full.xml.matches("<measure ").count(), 8);
        assert!(full.passes.is_empty());
        let short = export(
            &s,
            &View {
                repeats: true,
                lyrics: true,
                ..View::default()
            },
            Lang::Fr,
        )
        .unwrap();
        svg2pdf::usvg::roxmltree::Document::parse(&short.xml).unwrap();
        assert_eq!(short.xml.matches("<measure ").count(), 2);
        assert!(
            short
                .xml
                .contains("<repeat direction=\"backward\" times=\"4\"/>")
        );
        assert!(short.xml.contains("4 fois"));
        assert_eq!(short.passes[&25], 1);
        // Un couplet par ligne, et aucune liaison laissée ouverte sur la reprise.
        assert!(
            short
                .xml
                .contains("<lyric number=\"4\"><syllabic>single</syllabic><text>la3</text>")
        );
        assert!(!short.xml.contains("<slur"));
    }

    #[test]
    fn paroles_coupees_en_syllabes() {
        let mut s = score("flute");
        for (n, text) in s
            .notes
            .iter_mut()
            .zip(["Au", "clai-", "re-", "ment", "", "<&>"])
        {
            n.lyric = text.into();
        }
        let xml = export(
            &s,
            &View {
                lyrics: true,
                ..View::default()
            },
            Lang::Fr,
        )
        .unwrap()
        .xml;
        for part in [
            "<syllabic>single</syllabic><text>Au<",
            "<syllabic>begin</syllabic><text>clai<",
            "<syllabic>middle</syllabic><text>re<",
            "<syllabic>end</syllabic><text>ment<",
            "<text>&lt;&amp;&gt;<",
        ] {
            assert!(xml.contains(part), "{part}");
        }
        assert!(!plain(&s).unwrap().contains("<lyric"));
    }

    #[test]
    fn accords_dans_les_deux_tons() {
        let mut s = score("clarinette-sib");
        s.chords = vec![
            Chord {
                start: 0,
                root: 0,
                minor: false,
            },
            Chord {
                start: 30,
                root: 9,
                minor: true,
            },
        ];
        let of = |chords| {
            export(
                &s,
                &View {
                    chords,
                    ..View::default()
                },
                Lang::Fr,
            )
            .unwrap()
            .xml
        };
        assert!(of(Chords::Concert).contains("<root-step>C</root-step>"));
        let written = of(Chords::Instrument);
        assert!(written.contains("<root-step>D</root-step></root><kind text=\"\">major"));
        assert!(
            written
                .contains("<root-step>B</root-step></root><kind text=\"m\">minor</kind><offset>6<")
        );
        assert!(!of(Chords::None).contains("<harmony"));
    }

    #[test]
    fn mesure_a_six_huit() {
        let mut s = score("flute");
        (s.meter, s.compound) = (2, true);
        let xml = plain(&s).unwrap();
        assert!(xml.contains("<beats>6</beats><beat-type>8</beat-type>"));
        assert!(xml.contains("<beat-unit-dot/><per-minute>120<") && xml.contains("tempo=\"180\""));
    }
}
