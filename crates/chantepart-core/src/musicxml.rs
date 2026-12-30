//! Export MusicXML 4.0, lisible par MuseScore, Finale, Sibelius, Verovio…

use std::fmt::Write;

use crate::arrange::Arrangement;
use crate::instrument::{self, Clef};
use crate::notation::{BEAT, Figure, beam_groups, measures, normalise};
use crate::{Error, Result};

/// Au-delà, le projet est jugé incohérent.
const MAX_MEASURES: u32 = 2_000;

pub fn export(score: &Arrangement) -> Result<String> {
    let instrument = instrument::find(&score.instrument)?;
    if !(2..=4).contains(&score.meter) || !(-7..=7).contains(&score.key.fifths) {
        return Err(Error::Invalid("mesure ou tonalité".into()));
    }
    let bar = u32::from(score.meter) * BEAT;
    let mut notes = score.notes.clone();
    notes.retain(|n| n.start < MAX_MEASURES * bar && n.duration < MAX_MEASURES * bar);
    normalise(&mut notes);
    let bars = measures(&notes, score.meter);

    let mut x = String::with_capacity(64 * 1024);
    let title = escape(&score.title);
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
        credit(
            "part name",
            "left",
            "bottom",
            &format!(
                "{}, niveau {}",
                instrument.name,
                score.level.name().to_lowercase()
            ),
        ),
        credit("composer", "right", "bottom", &score.artist),
        escape(&instrument.name),
    );

    let empty = |i: usize| {
        bars.get(i)
            .is_some_and(|b| b.iter().all(|f| f.note.is_none()))
    };
    let mut slurring = false;
    for (index, figures) in bars.iter().enumerate() {
        let _ = writeln!(x, "<measure number=\"{}\">", index + 1);
        let first_of_rest = empty(index) && (index == 0 || !empty(index - 1));
        // La première mesure reste seule : l'indication de tempo y a besoin de place.
        let first_of_rest = first_of_rest || (index == 1 && empty(1));
        let run = if first_of_rest && index > 0 {
            (index..).take_while(|i| empty(*i)).count()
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
                let _ = write!(
                    x,
                    "<divisions>{BEAT}</divisions><key><fifths>{}</fifths><mode>{}</mode></key>\
                     <time><beats>{}</beats><beat-type>4</beat-type></time>\
                     <clef><sign>{sign}</sign><line>{line}</line></clef>",
                    score.key.fifths,
                    if score.key.minor { "minor" } else { "major" },
                    score.meter,
                );
                transposition(&mut x, instrument.transposition);
            }
            if run > 1 {
                let _ = write!(
                    x,
                    "<measure-style><multiple-rest>{run}</multiple-rest></measure-style>"
                );
            }
            x.push_str("</attributes>\n");
        }
        if index == 0 {
            let tempo = score.tempo.round();
            let _ = writeln!(
                x,
                "<direction placement=\"above\"><direction-type><metronome><beat-unit>quarter\
                 </beat-unit><per-minute>{tempo}</per-minute></metronome></direction-type>\
                 <sound tempo=\"{tempo}\"/></direction>"
            );
        }
        if empty(index) {
            let _ = writeln!(
                x,
                "<note><rest measure=\"yes\"/><duration>{bar}</duration><voice>1</voice></note>"
            );
        } else {
            let beams = beams(figures, score.meter);
            for (i, figure) in figures.iter().enumerate() {
                write_figure(
                    &mut x,
                    score,
                    &notes,
                    figures,
                    i,
                    figure,
                    &beams[i],
                    &mut slurring,
                );
            }
        }
        if index + 1 == bars.len() {
            x.push_str(
                "<barline location=\"right\"><bar-style>light-heavy</bar-style></barline>\n",
            );
        }
        x.push_str("</measure>\n");
    }
    x.push_str("</part>\n</score-partwise>\n");
    Ok(x)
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

#[allow(clippy::too_many_arguments)]
fn write_figure(
    x: &mut String,
    score: &Arrangement,
    notes: &[crate::notation::Note],
    figures: &[Figure],
    index: usize,
    figure: &Figure,
    beams: &[&'static str],
    slurring: &mut bool,
) {
    let (kind, dotted) = figure.value();
    let source = figure.note.map(|i| (i, &notes[i]));
    match source {
        Some((_, note)) => {
            let s = score.key.spell(note.pitch);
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
        let linked = note.slur && notes.get(i + 1).is_some_and(|n| n.start == note.end());
        if *slurring && !linked && !figure.tie_out {
            marks.push_str("<slur number=\"1\" type=\"stop\"/>");
            *slurring = false;
        } else if !*slurring && linked && !figure.tie_in {
            marks.push_str("<slur number=\"1\" type=\"start\"/>");
            *slurring = true;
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
    x.push_str("</note>\n");
}

/// État des ligatures de chaque figure, par niveau (croche, double croche).
fn beams(figures: &[Figure], meter: u8) -> Vec<Vec<&'static str>> {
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
            },
            spoken: Default::default(),
            follow: Default::default(),
        };
        arrange(&analysis(&clair()), &options).unwrap()
    }

    #[test]
    fn document_bien_forme_pour_tous_les_instruments() {
        for i in instrument::all() {
            let xml = export(&score(&i.id)).unwrap();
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
        let xml = export(&s).unwrap();
        assert!(!xml.contains("<script>"));
        svg2pdf::usvg::roxmltree::Document::parse(&xml).unwrap();
    }

    #[test]
    fn refuse_ou_borne_les_projets_incoherents() {
        let mut s = score("flute");
        s.meter = 0;
        assert!(export(&s).is_err());
        let mut s = score("flute");
        s.notes[0].start = u32::MAX - 50;
        assert!(export(&s).unwrap().len() < 1_000_000);
    }

    #[test]
    fn liaisons_ouvertes_et_fermees() {
        let mut s = score("flute");
        for n in &mut s.notes[2..6] {
            n.slur = true;
        }
        let xml = export(&s).unwrap();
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
        let xml = export(&s).unwrap();
        assert!(xml.contains("<multiple-rest>3</multiple-rest>"));
        let first = xml.split("</measure>").next().unwrap();
        assert!(!first.contains("multiple-rest"));
    }
}
