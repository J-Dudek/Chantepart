//! Marque de tempo d'un scan : « ♩ = 128 Powerfully ».
//!
//! Le moteur y lit surtout du texte : la note devient une tache, et le nombre est parsemé de
//! poussières. On en refait une vraie marque, que l'on peut jouer et graver.

use crate::names;
use crate::xml::{Element, Node};

/// Nombre et texte d'une marque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    number: u32,
    words: String,
}

/// Lit ce qui suit le signe « = ».
fn parse(text: &str) -> Option<Mark> {
    let (_, after) = text.split_once('=')?;
    let end = after
        .find(|c: char| c.is_alphabetic() || c == '(')
        .unwrap_or(after.len());
    let digits: String = after[..end]
        .chars()
        .filter(char::is_ascii_digit)
        .take(4)
        .collect();
    let number = digits.parse().ok().filter(|n| (30..=300).contains(n))?;
    let words = after[end..].split_whitespace().collect::<Vec<_>>();
    Some(Mark {
        number,
        words: words.join(" "),
    })
}

/// Marque imprimée dans l'en-tête de la première page.
pub fn printed(score: &Element) -> Option<Mark> {
    names::credits(score)
        .iter()
        .filter(|c| c.page == 1)
        .find_map(|c| parse(&c.text))
}

/// Refait les marques lues comme du texte. Celle de l'en-tête, mieux connue, remplace ou
/// complète celle de la première mesure.
pub fn mend(part: &mut Element, printed: Option<&Mark>) {
    let mut beat = "quarter";
    let mut dotted = false;
    let mut printed = printed;
    for measure in part.all_mut("measure") {
        if let Some(time) = measure.find(&["attributes", "time"]) {
            let of = |name| time.number::<u32>(name).unwrap_or(4);
            // À 6/8, on compte en noires pointées ; à 2/2, en blanches.
            (beat, dotted) = match (of("beats"), of("beat-type")) {
                (6 | 9 | 12, 8) => ("quarter", true),
                (2 | 3, 2) => ("half", false),
                _ => ("quarter", false),
            };
        }
        let known = measure
            .all("direction")
            .any(|d| d.all("direction-type").any(|k| k.has("metronome")));
        let header = printed.take().filter(|_| !known);
        for direction in measure.all_mut("direction") {
            let read = direction
                .all("direction-type")
                .flat_map(|k| k.all("words"))
                .find_map(|w| parse(&w.text()));
            if let Some(read) = read {
                direction.retain(|e| e.name != "direction-type");
                if header.is_none() {
                    fill(direction, &read, beat, dotted);
                }
            }
        }
        measure.retain(|e| e.name != "direction" || e.has("direction-type"));
        if let Some(mark) = header {
            let mut direction = Element::new("direction");
            direction.set_attr("placement", "above");
            fill(&mut direction, mark, beat, dotted);
            let first = measure
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if !["print", "attributes"].contains(&e.name.as_str())))
                .unwrap_or(measure.children.len());
            measure.children.insert(first, Node::Element(direction));
        }
    }
}

fn fill(direction: &mut Element, mark: &Mark, beat: &str, dotted: bool) {
    let mut metronome = Element::new("metronome");
    metronome.push(Element::with_text("beat-unit", beat));
    if dotted {
        metronome.push(Element::new("beat-unit-dot"));
    }
    metronome.push(Element::with_text("per-minute", mark.number.to_string()));
    let words = (!mark.words.is_empty()).then(|| {
        let mut words = Element::with_text("words", mark.words.as_str());
        words.set_attr("font-weight", "bold");
        words
    });
    for content in [Some(metronome), words].into_iter().flatten() {
        let mut kind = Element::new("direction-type");
        kind.push(content);
        direction.children.insert(0, Node::Element(kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};
    use crate::play::written_tempo;

    #[test]
    fn lit_une_marque_abimee() {
        for (text, number, words) in [
            ("=.1'28 Powerfully", 128, "Powerfully"),
            ("J =128 Powerfully", 128, "Powerfully"),
            ("♩ = 96", 96, ""),
            ("Allegro = 120 (env.)", 120, "(env.)"),
        ] {
            let words = words.to_owned();
            assert_eq!(parse(text), Some(Mark { number, words }), "{text}");
        }
        for text in ["Powerfully", "( = 2", "a = b", "= 1999"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn refait_la_marque() {
        let words = |t: &str| {
            format!("<direction><direction-type><words>{t}</words></direction-type></direction>")
        };
        let first = format!("{START}{}{}", words("=.1'28 Powerfuüy"), note("C5", 8));
        let second = format!("{}{}", words("J = 72 Slower"), note("C5", 8));
        let mut read = score(&[&first, &second]);
        let part = read.child_mut("part").unwrap();
        let header = parse("= 128 Powerfully");
        mend(part, header.as_ref());
        assert!((written_tempo(part) - 128.0).abs() < 1e-6);
        let text = read.to_document();
        assert!(text.contains("<words font-weight=\"bold\">Powerfully</words>"));
        assert!(text.contains("<per-minute>72</per-minute>") && text.contains(">Slower<"));
        assert!(!text.contains("Powerfuüy"));

        // Sans rien dans la mesure, l'en-tête suffit ; une vraie marque est laissée telle quelle.
        let mut bare = score(&[&format!("{START}{}", note("C5", 8))]);
        let part = bare.child_mut("part").unwrap();
        mend(part, header.as_ref());
        mend(part, parse("= 60").as_ref());
        assert!((written_tempo(part) - 128.0).abs() < 1e-6);
        assert_eq!(bare.to_document().matches("<metronome>").count(), 1);
    }
}
