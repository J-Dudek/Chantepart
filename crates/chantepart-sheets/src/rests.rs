//! Silences comptés : une seule mesure imprimée, un nombre au-dessus, et tant de mesures à
//! attendre. Le moteur n'en lit qu'une mesure, souvent vide.

use crate::music::{self, Bar, QUARTER};
use crate::xml::{Element, Node};

/// Partie où les silences comptés sont dépliés.
#[derive(Debug, Default)]
pub struct Unfolded {
    /// Pour chaque mesure, le rang de celle qui est imprimée, à partir de 0.
    pub origin: Vec<usize>,
    /// Mesures imprimées qui restent vides sans qu'on sache pourquoi.
    pub blank: Vec<usize>,
}

/// Déplie les silences comptés de chaque partie du document. `counts` donne le nombre écrit
/// au-dessus de chaque mesure imprimée ; il est ignoré s'il ne correspond pas aux mesures.
pub fn unfold(score: &mut Element, counts: &[Option<u32>]) -> Unfolded {
    let mut out = Unfolded::default();
    for part in score.all_mut("part") {
        out = unfold_part(part, counts);
    }
    out
}

fn unfold_part(part: &mut Element, counts: &[Option<u32>]) -> Unfolded {
    let mut out = Unfolded::default();
    let bars = music::bars(part);
    let known = counts.len() == bars.len();
    let mut divisions = 1;
    let mut measures = Vec::new();
    for (i, measure) in part.all("measure").enumerate() {
        let mut own = measure
            .all("attributes")
            .filter_map(|a| a.number("divisions"));
        divisions = own.next_back().unwrap_or(divisions);
        let bar = &bars[i];
        let blank = !measure.has("note");
        let count = counts
            .get(i)
            .copied()
            .flatten()
            .filter(|_| known && is_silent(bar));
        if count.is_none() && !blank {
            measures.push(measure.clone());
            out.origin.push(i);
            continue;
        }
        if count.is_none() {
            out.blank.push(i);
        }
        let length = bar.expected.unwrap_or(4 * QUARTER) * divisions / QUARTER;
        let count = count.unwrap_or(1) as usize;
        for k in 0..count {
            let mut one = Element::new("measure");
            // Ce qui ouvre la mesure reste au début, ce qui la ferme à la fin.
            let closes = |e: &Element| e.name == "barline" && e.attr("location") != Some("left");
            let played = |e: &Element| ["note", "backup", "forward"].contains(&e.name.as_str());
            if k == 0 {
                let opening = measure.elements().filter(|e| !closes(e) && !played(e));
                one.children = opening.cloned().map(Node::Element).collect();
            }
            one.push(rest(length));
            if k + 1 == count {
                let closing = measure.elements().filter(|e| closes(e));
                one.children.extend(closing.cloned().map(Node::Element));
            }
            measures.push(one);
            out.origin.push(i);
        }
    }
    part.children = measures.into_iter().map(Node::Element).collect();
    out
}

/// Mesure où rien ne se joue.
pub fn is_silent(bar: &Bar) -> bool {
    bar.notes.iter().all(|n| n.pitch.is_none() && !n.grace)
        && bar
            .expected
            .is_none_or(|e| bar.filled == 0 || bar.filled == e)
}

/// Silence d'une mesure entière.
fn rest(duration: i64) -> Element {
    let mut note = Element::new("note");
    let mut rest = Element::new("rest");
    rest.set_attr("measure", "yes");
    note.push(rest);
    note.push(Element::with_text("duration", duration.to_string()));
    note.push(Element::with_text("voice", "1"));
    note
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check;
    use crate::music::tests::{START, note, score};

    #[test]
    fn deplie_les_silences_comptes() {
        let first = format!("{START}{}", note("C5", 8));
        let end = "<barline location=\"right\"><repeat direction=\"backward\"/></barline>";
        let words = "<direction><direction-type><words>Trio</words></direction-type></direction>";
        let blank = format!("{words}{end}");
        let mut score = score(&[&first, &blank, &note("D5", 8), &note("r", 8), ""]);
        let counts = [None, Some(3), Some(5), Some(2), None];
        let done = unfold(&mut score, &counts);
        // Une mesure jouée ne se compte pas, quel que soit le nombre écrit au-dessus.
        assert_eq!(done.origin, [0, 1, 1, 1, 2, 3, 3, 4]);
        assert_eq!(done.blank, [4]);
        let part = score.child("part").unwrap();
        assert!(
            check::inspect(part).is_empty(),
            "{:?}",
            check::inspect(part)
        );
        let measures: Vec<_> = part.all("measure").collect();
        assert!(measures[1].has("direction") && !measures[1].has("barline"));
        assert!(!measures[3].has("direction") && measures[3].has("barline"));
    }

    #[test]
    fn des_nombres_mal_ranges_ne_comptent_pas() {
        let first = format!("{START}{}", note("r", 8));
        let mut score = score(&[&first, &note("D5", 8)]);
        assert_eq!(unfold(&mut score, &[Some(8)]).origin, [0, 1]);
    }
}
