//! Combine plusieurs lectures d'une même partie, mesure par mesure.
//!
//! Une partie imprimée deux fois, ou relue après un autre nettoyage, n'est jamais lue deux fois
//! de la même façon. Les mesures fausses de la meilleure lecture sont remplacées par celles
//! d'une autre qui les a comprises.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::check::{self, Issue};
use crate::music::{self, Bar};
use crate::split::content;
use crate::xml::{Element, Node};

/// Part des mesures saines qui doivent être identiques pour que deux lectures se
/// correspondent.
const AGREEMENT: f32 = 0.5;

fn flagged(issues: &[Issue]) -> BTreeSet<usize> {
    issues
        .iter()
        .filter(|i| !i.fixed)
        .filter_map(|i| i.measure)
        .collect()
}

/// Une lecture d'une partie, jugée.
struct Judged<'a> {
    part: &'a Element,
    wrong: BTreeSet<usize>,
    bars: Vec<Bar>,
}

impl<'a> Judged<'a> {
    fn new(part: &'a Element) -> Self {
        Self {
            wrong: flagged(&check::inspect(part)),
            bars: music::bars(part),
            part,
        }
    }

    /// Mesures fausses d'un passage, comptées depuis son début.
    fn wrong_in(&self, range: &Range<usize>) -> BTreeSet<usize> {
        let own = self
            .wrong
            .iter()
            .map(|n| n - 1)
            .filter(|i| range.contains(i));
        own.map(|i| i - range.start).collect()
    }
}

/// Remplace les mesures fausses du passage `own` d'une partie par celles, justes, du passage
/// `theirs` d'une autre lecture. Rend les mesures remplacées, comptées à partir de 1.
pub fn lend(
    part: &mut Element,
    own: Range<usize>,
    donor: &Element,
    theirs: Range<usize>,
) -> Vec<usize> {
    if own.len() != theirs.len() {
        return Vec::new();
    }
    let (base, other) = (Judged::new(part), Judged::new(donor));
    if own.end > base.bars.len() || theirs.end > other.bars.len() {
        return Vec::new();
    }
    let (wrong, theirs_wrong) = (base.wrong_in(&own), other.wrong_in(&theirs));
    if !agree(
        &base.bars[own.clone()],
        &other.bars[theirs.clone()],
        &wrong,
        &theirs_wrong,
    ) {
        return Vec::new();
    }
    let changes: Vec<(usize, Vec<Element>)> = wrong
        .into_iter()
        .filter(|i| !theirs_wrong.contains(i) && !other.bars[theirs.start + i].notes.is_empty())
        .filter_map(|i| {
            let (at, from) = (own.start + i, theirs.start + i);
            Some((at, notes(other.part, from, divisions(base.part, at))?))
        })
        .collect();
    let mut done = Vec::new();
    for (at, notes) in changes {
        if let Some(measure) = part.all_mut("measure").nth(at) {
            replace(measure, notes);
            done.push(at + 1);
        }
    }
    done
}

/// Garde la meilleure lecture et lui prête les mesures que les autres ont mieux lues. Rend la
/// partition et les mesures empruntées.
pub fn combine(readings: Vec<Element>) -> Option<(Element, Vec<usize>)> {
    // La mieux lue d'abord ; à égalité, la première. Une lecture qui a perdu des mesures semble
    // juste à tort : la plus complète passe avant.
    let mut order: Vec<(usize, std::cmp::Reverse<usize>, Element)> = readings
        .into_iter()
        .map(|score| {
            let judged = score.child("part").map(Judged::new);
            let (wrong, count) = judged.map_or((0, 0), |j| (j.wrong.len(), j.bars.len()));
            (wrong * 1000 / count.max(1), std::cmp::Reverse(count), score)
        })
        .collect();
    order.sort_by_key(|(wrong, count, _)| (*wrong, *count));
    let mut order = order.into_iter().map(|(_, _, score)| score);
    let mut base = order.next()?;
    let mut borrowed = Vec::new();
    for other in order {
        if let (Some(part), Some(donor)) = (base.child_mut("part"), other.child("part")) {
            let count = |p: &Element| p.all("measure").count();
            let (own, theirs) = (0..count(part), 0..count(donor));
            borrowed.extend(lend(part, own, donor, theirs));
        }
    }
    borrowed.sort_unstable();
    Some((base, borrowed))
}

fn agree(a: &[Bar], b: &[Bar], wrong_a: &BTreeSet<usize>, wrong_b: &BTreeSet<usize>) -> bool {
    let sound = (0..a.len()).filter(|i| !wrong_a.contains(i) && !wrong_b.contains(i));
    let (mut same, mut count) = (0, 0);
    for i in sound {
        count += 1;
        same += usize::from(content(&a[i]) == content(&b[i]));
    }
    count > 0 && same as f32 >= AGREEMENT * count as f32
}

/// Divisions de la noire en vigueur dans une mesure.
fn divisions(part: &Element, index: usize) -> i64 {
    part.all("measure")
        .take(index + 1)
        .flat_map(|m| m.all("attributes"))
        .filter_map(|a| a.number::<i64>("divisions"))
        .last()
        .unwrap_or(1)
        .max(1)
}

const MUSIC: [&str; 3] = ["note", "backup", "forward"];

/// Notes d'une mesure, dans d'autres divisions. Rien si une durée n'y tombe pas juste.
fn notes(part: &Element, index: usize, wanted: i64) -> Option<Vec<Element>> {
    let own = divisions(part, index);
    let mut notes: Vec<Element> = part
        .all("measure")
        .nth(index)?
        .elements()
        .filter(|e| MUSIC.contains(&e.name.as_str()))
        .cloned()
        .collect();
    for note in &mut notes {
        if let Some(value) = note.number::<i64>("duration") {
            if value * wanted % own != 0 {
                return None;
            }
            note.set_text_of("duration", (value * wanted / own).to_string());
        }
    }
    Some(notes)
}

/// Remplace les notes d'une mesure ; clé, armure, nuances et barres restent.
fn replace(measure: &mut Element, notes: Vec<Element>) {
    let is_music = |n: &Node| matches!(n, Node::Element(e) if MUSIC.contains(&e.name.as_str()));
    let ends = |n: &Node| matches!(n, Node::Element(e) if e.name == "barline" && e.attr("location") != Some("left"));
    let place = measure
        .children
        .iter()
        .position(is_music)
        .or_else(|| measure.children.iter().position(ends))
        .unwrap_or(measure.children.len());
    measure.children.retain(|n| !is_music(n));
    let place = place.min(measure.children.len());
    let notes = notes.into_iter().map(Node::Element);
    measure.children.splice(place..place, notes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};

    fn reading(second: &str, third: &str) -> Element {
        let first = format!("{START}{}", note("C5", 8));
        score(&[
            &first,
            second,
            third,
            &note("F5", 8),
            &note("G5", 8),
            &note("A5", 8),
        ])
    }

    #[test]
    fn emprunte_les_mesures_mieux_lues() {
        let good = note("D5", 4) + &note("E5", 4);
        let bad = note("D5", 4);
        let a = reading(&bad, &good);
        let b = reading(&good, &(good.clone() + &bad));
        let (best, borrowed) = combine(vec![a, b]).unwrap();
        assert_eq!(borrowed, [2]);
        assert!(check::inspect(best.child("part").unwrap()).is_empty());
    }

    #[test]
    fn adapte_les_divisions() {
        let good = note("D5", 4) + &note("E5", 4);
        let bad = note("D5", 4);
        let mut b = reading(&good, &good);
        b.walk_mut(&mut |e| {
            if ["divisions", "duration"].contains(&e.name.as_str()) {
                let value: i64 = e.text().parse().unwrap();
                e.set_text((value * 3).to_string());
            }
        });
        // La première a une mesure fausse de moins : elle reste la base.
        let a = reading(&bad, &good);
        let mut worse = b.clone();
        for measure in worse
            .child_mut("part")
            .unwrap()
            .all_mut("measure")
            .skip(3)
            .take(2)
        {
            measure.push(Element::with_text("forward", ""));
            measure.child_mut("forward").unwrap().children =
                vec![Node::Element(Element::with_text("duration", "6"))];
        }
        let (best, borrowed) = combine(vec![a, worse]).unwrap();
        assert_eq!(borrowed, [2]);
        assert!(check::inspect(best.child("part").unwrap()).is_empty());
    }

    #[test]
    fn ne_melange_pas_deux_musiques() {
        let a = reading(&note("D5", 4), &note("E5", 8));
        let other = |n: &str| note(n, 8);
        let first = format!("{START}{}", other("C3"));
        let b = score(&[
            &first,
            &other("D3"),
            &other("E3"),
            &other("C3"),
            &other("D3"),
            &other("E3"),
        ]);
        let (_, borrowed) = combine(vec![b, a]).unwrap();
        assert!(borrowed.is_empty());
        assert!(combine(Vec::new()).is_none());
    }
}
