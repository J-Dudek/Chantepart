//! Découpe ce qui a été lu en parties, une par instrument ou pupitre.
//!
//! Une page commence une nouvelle partie si elle répète en grand le titre du morceau, ou si
//! elle nomme un autre instrument ; sinon elle continue la précédente. Une partie imprimée
//! plusieurs fois n'en fait qu'une, avec plusieurs exemplaires. Un conducteur donne ensuite une
//! partie par instrument.

use std::collections::BTreeMap;

use chantepart_core::text;

use crate::check::Issue;
use crate::music;
use crate::names::{self, Credit};
use crate::xml::{Element, Node};

/// Un texte de la page est un titre s'il est presque aussi grand que celui du morceau.
const TITLE_SIZE: f32 = 0.8;
/// Ressemblance à partir de laquelle deux textes sont le même, malgré les fautes de lecture.
const SAME: f32 = 0.82;
/// Ressemblance de deux exemplaires d'une même page de musique.
const SAME_MUSIC: f32 = 0.8;

/// Attributs valables jusqu'à nouvel ordre, dans l'ordre où MusicXML les veut.
const ATTRIBUTES: [&str; 11] = [
    "divisions",
    "key",
    "time",
    "staves",
    "part-symbol",
    "instruments",
    "clef",
    "staff-details",
    "transpose",
    "directive",
    "measure-style",
];

/// Un exemplaire d'une partie.
#[derive(Debug, Clone)]
pub struct Excerpt {
    pub score: Element,
    /// Rangs de ses pages parmi celles qui ont été lues.
    pub sheets: Vec<usize>,
    /// Dans un conducteur, rang de ses portées dans chaque système, à partir de 1.
    pub rank: Option<usize>,
}

/// Une partie, et ses exemplaires.
#[derive(Debug, Clone)]
pub struct Found {
    pub copies: Vec<Excerpt>,
}

/// Réunit des documents qui se suivent (le moteur en rend un par mouvement).
pub fn merge(documents: Vec<Element>) -> Option<(Element, Vec<Issue>)> {
    let mut documents = documents.into_iter();
    let mut score = documents.next()?;
    let mut issues = Vec::new();
    for mut next in documents {
        let shift = pages(&score);
        for credit in next.all_mut("credit") {
            let page = names::credit_page(credit) + shift;
            credit.set_attr("page", page.to_string());
        }
        let credits: Vec<Element> = next.all("credit").cloned().collect();
        for credit in credits {
            score.insert_before(&["part-list", "part"], credit);
        }
        let count = score.all("part").count();
        if next.all("part").count() != count {
            issues.push(Issue::whole(text!(
                "Toutes les pages n’ont pas le même nombre de portées par ligne : vérifiez leur \
                 ordre et leur contenu.",
                "The pages do not all have the same number of staves per system: check their order \
                 and contents."
            )));
        }
        for (own, other) in score.all_mut("part").zip(next.all("part")) {
            for (i, measure) in other.all("measure").enumerate() {
                let mut measure = measure.clone();
                if i == 0 {
                    page_break(&mut measure);
                }
                own.push(measure);
            }
        }
    }
    Some((score, issues))
}

/// Ajoute à un document les pages d'un autre qui lui manquent, chacune à sa place. `pages` et
/// `others` disent à quelle page correspond chacune des leurs, dans l'ordre. Rien si les documents
/// n'ont pas le nombre de pages annoncé.
pub fn weave(
    score: &Element,
    pages: &[usize],
    other: &Element,
    others: &[usize],
) -> Option<(Element, Vec<Issue>)> {
    let mut all: Vec<(usize, Element)> = Vec::new();
    for (score, pages) in [(score, pages), (other, others)] {
        let sheets = sheets(score);
        if sheets.len() != pages.len() {
            return None;
        }
        for (rank, page) in pages.iter().enumerate() {
            if !all.iter().any(|(known, _)| known == page) {
                all.push((*page, extract(score, &sheets, &[rank]).score));
            }
        }
    }
    if all.len() == pages.len() {
        return None;
    }
    all.sort_by_key(|(page, _)| *page);
    merge(all.into_iter().map(|(_, score)| score).collect())
}

fn page_break(measure: &mut Element) {
    if let Some(print) = measure.child_mut("print") {
        print.set_attr("new-page", "yes");
        return;
    }
    let mut print = Element::new("print");
    print.set_attr("new-page", "yes");
    measure.children.insert(0, Node::Element(print));
}

fn starts_page(measure: &Element) -> bool {
    measure
        .child("print")
        .is_some_and(|p| p.attr("new-page") == Some("yes"))
}

/// Mesures de chaque page.
pub fn page_ranges(score: &Element) -> Vec<std::ops::Range<usize>> {
    sheets(score)
        .into_iter()
        .map(|s| s.measures.0..s.measures.1)
        .collect()
}

/// Nombre de pages d'un document.
fn pages(score: &Element) -> usize {
    let measures = score
        .child("part")
        .into_iter()
        .flat_map(|p| p.all("measure"));
    1 + measures.skip(1).filter(|m| starts_page(m)).count()
}

struct Sheet {
    index: usize,
    /// Mesures de la page : [première, dernière[.
    measures: (usize, usize),
    credits: Vec<Credit>,
    /// Hauteurs et silences de la première portée.
    music: Vec<Option<i32>>,
}

/// Instrument et pupitre.
type Label = (String, Option<u8>);

impl Sheet {
    /// Instrument et pupitre imprimés sur la page.
    fn label(&self) -> Option<Label> {
        let text = names::printed_part(&self.credits)?;
        let name =
            names::find_instrument(&text).map_or_else(|| names::normalize(&text), |i| i.id.clone());
        Some((name, names::desk(&text)))
    }

    /// Un autre exemplaire de cette page, même si son en-tête est illisible. Deux pupitres d'un
    /// même instrument ont des passages en commun, jamais une page entière.
    fn copies(&self, other: &Self) -> bool {
        const LEAST: usize = 16;
        self.music.len() >= LEAST && likeness(&self.music, &other.music) >= SAME_MUSIC
    }
}

pub fn split(mut score: Element) -> Vec<Found> {
    names::agree(&mut score, alike);
    let sheets = sheets(&score);
    // Chaque partie, et les pages de chacun de ses exemplaires.
    let mut parts: Vec<(Option<Label>, Vec<Vec<usize>>)> = Vec::new();
    let alike = |parts: &[(Option<Label>, Vec<Vec<usize>>)], own: &Option<Label>, sheet: &Sheet| {
        parts.iter().position(|(label, copies)| {
            (label.is_none() || own.is_none() || label == own)
                && copies.iter().any(|pages| sheets[pages[0]].copies(sheet))
        })
    };
    let title = sheets
        .first()
        .and_then(|s| names::printed_title(&s.credits).cloned());
    let mut current: Option<(usize, usize)> = None;
    let mut label = None;
    for (i, sheet) in sheets.iter().enumerate() {
        let own = sheet.label();
        let fresh = title.as_ref().is_some_and(|t| repeats(sheet, t))
            || (own.is_some() && label.is_some() && own != label)
            || alike(&parts, &own, sheet).is_some();
        if let Some((part, copy)) = current.filter(|_| !fresh) {
            parts[part].1[copy].push(i);
            continue;
        }
        label.clone_from(&own);
        // Une partie déjà rencontrée : un autre exemplaire.
        let twin = own
            .is_some()
            .then(|| parts.iter().position(|(l, _)| *l == own))
            .flatten()
            .or_else(|| alike(&parts, &own, sheet));
        let part = twin.unwrap_or_else(|| {
            parts.push((None, Vec::new()));
            parts.len() - 1
        });
        parts[part].0 = parts[part].0.take().or(own);
        parts[part].1.push(vec![i]);
        current = Some((part, parts[part].1.len() - 1));
    }
    if parts.len() <= 1 && parts.iter().all(|(_, copies)| copies.len() == 1) {
        let whole = Excerpt {
            score,
            sheets: (0..sheets.len()).collect(),
            rank: None,
        };
        return by_instrument(whole);
    }
    parts
        .into_iter()
        .flat_map(|(_, copies)| {
            let mut copies: Vec<Excerpt> = copies
                .into_iter()
                .map(|pages| extract(&score, &sheets, &pages))
                .collect();
            if copies.len() == 1 {
                by_instrument(copies.remove(0))
            } else {
                vec![Found { copies }]
            }
        })
        .collect()
}

/// Une partition par instrument, pour un document qui n'a pas à être découpé en pages.
pub fn instruments(score: Element) -> Vec<Element> {
    by_instrument(Excerpt {
        score,
        sheets: Vec::new(),
        rank: None,
    })
    .into_iter()
    .flat_map(|f| f.copies)
    .map(|c| c.score)
    .collect()
}

/// La page répète-t-elle en grand le titre du morceau ?
fn repeats(sheet: &Sheet, title: &Credit) -> bool {
    sheet
        .credits
        .iter()
        .any(|c| c.size >= TITLE_SIZE * title.size && alike(&c.text, &title.text) >= SAME)
}

/// Ressemblance de deux textes, de 0 à 1, sans tenir compte des accents ni des espaces.
fn alike(a: &str, b: &str) -> f32 {
    let letters =
        |t: &str| -> Vec<char> { names::normalize(t).chars().filter(|c| *c != ' ').collect() };
    let (a, b) = (letters(a), letters(b));
    likeness(&a, &b)
}

/// Ressemblance de deux suites, de 0 à 1, d'après leur distance d'édition.
fn likeness<T: PartialEq>(a: &[T], b: &[T]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = change.min(before + 1).min(row[j] + 1);
        }
    }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()) as f32
}

fn sheets(score: &Element) -> Vec<Sheet> {
    let measures: Vec<&Element> = score
        .child("part")
        .into_iter()
        .flat_map(|p| p.all("measure"))
        .collect();
    let mut starts: Vec<usize> = (0..measures.len())
        .filter(|i| *i == 0 || starts_page(measures[*i]))
        .collect();
    starts.push(measures.len());
    let credits = names::credits(score);
    let bars = score.child("part").map(music::bars).unwrap_or_default();
    starts
        .windows(2)
        .enumerate()
        .map(|(index, bounds)| Sheet {
            index,
            measures: (bounds[0], bounds[1]),
            credits: credits
                .iter()
                .filter(|c| c.page == index + 1)
                .cloned()
                .collect(),
            music: bars[bounds[0]..bounds[1]]
                .iter()
                .flat_map(|b| b.notes.iter().map(|n| n.pitch))
                .collect(),
        })
        .collect()
}

/// Document réduit à des pages qui se suivent.
fn extract(score: &Element, sheets: &[Sheet], pages: &[usize]) -> Excerpt {
    let (first, last) = (&sheets[pages[0]], &sheets[pages[pages.len() - 1]]);
    let kept = first.measures.0..last.measures.1;
    let mut score = score.clone();
    score.retain(|e| {
        e.name != "credit" || (first.index..=last.index).contains(&(names::credit_page(e) - 1))
    });
    for credit in score.all_mut("credit") {
        let page = names::credit_page(credit) - first.index;
        credit.set_attr("page", page.to_string());
    }
    // Le titre du document est celui de la première page ; chaque page porte le sien.
    for part in score.all_mut("part") {
        let all: Vec<Element> = part.all("measure").cloned().collect();
        let state = lasting(&all[..kept.start].iter().collect::<Vec<_>>());
        part.children = all[kept.clone()]
            .iter()
            .cloned()
            .map(Node::Element)
            .collect();
        if let Some(measure) = part.child_mut("measure") {
            if let Some(print) = measure.child_mut("print") {
                print.remove_attr("new-page");
            }
            restore(measure, state);
        }
    }
    Excerpt {
        score,
        sheets: pages.iter().map(|p| sheets[*p].index).collect(),
        rank: None,
    }
}

type State = BTreeMap<(usize, String), Element>;

/// Attributs (clé, armure, chiffrage…) en vigueur après ces mesures.
fn lasting(measures: &[&Element]) -> State {
    let mut state = State::new();
    for attributes in measures.iter().flat_map(|m| m.all("attributes")) {
        for element in attributes.elements() {
            let place = ATTRIBUTES.iter().position(|a| *a == element.name);
            let lasts = !["directive", "measure-style"].contains(&element.name.as_str());
            if let Some(place) = place.filter(|_| lasts) {
                let number = element.attr("number").unwrap_or_default().to_owned();
                state.insert((place, number), element.clone());
            }
        }
    }
    state
}

/// Reporte au début d'une mesure les attributs en vigueur qu'elle ne redonne pas.
fn restore(measure: &mut Element, state: State) {
    let mut leading = 0;
    let mut place = None;
    for (i, node) in measure.children.iter().enumerate() {
        let Node::Element(e) = node else { continue };
        match e.name.as_str() {
            "attributes" => {
                place = Some(i);
                break;
            }
            "note" | "backup" | "forward" => break,
            "print" => leading = i + 1,
            _ => {}
        }
    }
    let place = place.unwrap_or_else(|| {
        measure
            .children
            .insert(leading, Node::Element(Element::new("attributes")));
        leading
    });
    let Node::Element(attributes) = &mut measure.children[place] else {
        return;
    };
    let mut all = state;
    for element in attributes.elements() {
        let order = ATTRIBUTES.iter().position(|a| *a == element.name);
        let number = element.attr("number").unwrap_or_default().to_owned();
        all.insert((order.unwrap_or(ATTRIBUTES.len()), number), element.clone());
    }
    attributes.children = all.into_values().map(Node::Element).collect();
}

/// Retire les clés, armures et chiffrages redonnés sans changer, au début d'une page par exemple, et
/// montre les portées que l'original cache quand elles se taisent.
pub fn tidy(part: &mut Element) {
    fn content(element: &Element) -> Vec<(String, String)> {
        element
            .elements()
            .map(|e| (e.name.clone(), e.text()))
            .collect()
    }
    let mut current: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
    for measure in part.all_mut("measure") {
        for attributes in measure.all_mut("attributes") {
            for details in attributes.all_mut("staff-details") {
                details.remove_attr("print-object");
            }
            attributes.retain(|e| match e.name.as_str() {
                "key" | "time" | "clef" => {
                    let number = e.attr("number").unwrap_or_default().to_owned();
                    let new = content(e);
                    let old = current.insert((e.name.clone(), number), new.clone());
                    old != Some(new)
                }
                "staff-details" => e.elements().next().is_some(),
                _ => true,
            });
        }
        measure.retain(|e| e.name != "attributes" || e.elements().next().is_some());
    }
}

/// Une partie par instrument d'un conducteur ; la partie telle quelle s'il n'y en a qu'un.
fn by_instrument(mut excerpt: Excerpt) -> Vec<Found> {
    join_relays(&mut excerpt.score);
    let ids: Vec<String> = excerpt
        .score
        .all("part")
        .filter_map(|p| p.attr("id").map(str::to_owned))
        .collect();
    if ids.len() < 2 {
        return vec![Found {
            copies: vec![excerpt],
        }];
    }
    ids.iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let mut score = excerpt.score.clone();
            score.retain(|e| e.name != "part" || e.attr("id") == Some(id));
            // Un instrument muet sur ces pages ne donne pas de partie.
            if !score.child("part")?.all("measure").any(sounds) {
                return None;
            }
            if let Some(list) = score.child_mut("part-list") {
                list.retain(|e| e.name == "score-part" && e.attr("id") == Some(id));
            }
            Some(Found {
                copies: vec![Excerpt {
                    score,
                    sheets: excerpt.sheets.clone(),
                    rank: Some(i + 1),
                }],
            })
        })
        .collect()
}

fn sounds(measure: &Element) -> bool {
    measure.all("note").any(|n| !n.has("rest"))
}

/// Réunit des portées qui se relaient sans jamais jouer ensemble. Une partie imprime souvent
/// « Trompette 2 » sur la première ligne et « Tpt » ensuite : le moteur y voit deux instruments.
fn join_relays(score: &mut Element) {
    let columns: Vec<Vec<&Element>> = score
        .all("part")
        .map(|p| p.all("measure").collect())
        .collect();
    if columns.len() < 2 || columns.iter().any(|c| c.len() != columns[0].len()) {
        return;
    }
    // Portée qui joue, mesure par mesure ; un silence prolonge la précédente.
    let mut sources = Vec::with_capacity(columns[0].len());
    for row in 0..columns[0].len() {
        let mut playing = (0..columns.len()).filter(|c| sounds(columns[*c][row]));
        let source = playing.next().or(sources.last().copied()).unwrap_or(0);
        if playing.next().is_some() {
            return;
        }
        sources.push(source);
    }
    // Chaque portée a ses propres attributs : on les redonne quand on passe à elle.
    let mut merged: Vec<Element> = Vec::with_capacity(sources.len());
    for (row, source) in sources.iter().enumerate() {
        let mut measure = columns[*source][row].clone();
        if row > 0 && sources[row - 1] != *source {
            let mut state = lasting(&columns[*source][..row]);
            // Une clé ou un chiffrage déjà en place n'est pas réimprimé.
            let known = lasting(&columns[sources[row - 1]][..row]);
            state.retain(|key, value| known.get(key) != Some(value));
            if !state.is_empty() {
                restore(&mut measure, state);
            }
        }
        merged.push(measure);
    }
    let name = score
        .child("part-list")
        .into_iter()
        .flat_map(|l| l.all("score-part"))
        .filter_map(|p| p.text_of("part-name"))
        .max_by_key(|n| n.chars().count());
    let mut seen = 0;
    score.retain(|e| {
        seen += usize::from(e.name == "part");
        e.name != "part" || seen == 1
    });
    if let Some(part) = score.child_mut("part") {
        part.children = merged.into_iter().map(Node::Element).collect();
    }
    if let Some(list) = score.child_mut("part-list") {
        let kept = list.child("score-part").cloned().map(|mut p| {
            if let Some(name) = name {
                p.set_text_of("part-name", name);
            }
            Node::Element(p)
        });
        list.children = kept.into_iter().collect();
    }
}

/// Ce que joue une mesure, pour comparer deux exemplaires : départ, durée et hauteur.
pub fn content(bar: &music::Bar) -> Vec<(i64, i64, Option<i32>)> {
    bar.notes
        .iter()
        .map(|n| (n.start, n.duration, n.pitch))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note};
    use crate::xml::parse;

    const PAGE: &str = "<print new-page=\"yes\"/>";

    fn credit(page: usize, text: &str, size: u32) -> String {
        format!(
            "<credit page=\"{page}\"><credit-words font-size=\"{size}\">{text}</credit-words></credit>"
        )
    }

    /// Partition : crédits, puis mesures de chaque partie.
    fn build(credits: &str, parts: &[(&str, Vec<String>)]) -> Element {
        let list: String = parts
            .iter()
            .enumerate()
            .map(|(i, (name, _))| {
                format!("<score-part id=\"P{i}\"><part-name>{name}</part-name></score-part>")
            })
            .collect();
        let bodies: String = parts
            .iter()
            .enumerate()
            .map(|(i, (_, measures))| {
                let all: String = measures
                    .iter()
                    .enumerate()
                    .map(|(k, m)| format!("<measure number=\"{}\">{m}</measure>", k + 1))
                    .collect();
                format!("<part id=\"P{i}\">{all}</part>")
            })
            .collect();
        parse(&format!(
            "<score-partwise>{credits}<part-list>{list}</part-list>{bodies}</score-partwise>"
        ))
        .unwrap()
    }

    fn whole(name: &str) -> String {
        note(name, 8)
    }

    fn pitches(excerpt: &Excerpt) -> Vec<i32> {
        music::bars(excerpt.score.child("part").unwrap())
            .iter()
            .flat_map(|b| b.notes.iter().filter_map(|n| n.pitch))
            .collect()
    }

    #[test]
    fn une_partie_de_plusieurs_pages() {
        let credits = credit(1, "Grande Marche", 24) + &credit(2, "Trompette", 9);
        let score = build(
            &credits,
            &[(
                "Voice",
                vec![
                    START.to_owned() + &whole("C5"),
                    PAGE.to_owned() + &whole("D5"),
                ],
            )],
        );
        let found = split(score);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].copies[0].sheets, [0, 1]);
    }

    #[test]
    fn un_fichier_de_plusieurs_parties() {
        let credits = credit(1, "BAD ROMANCE", 24)
            + &credit(1, "Clarinet 1", 12)
            + &credit(2, "BAD R0MANCE", 24)
            + &credit(2, "Clarinet 2", 12)
            + &credit(3, "Clarinet 2", 9)
            + &credit(4, "BAD ROMANCE", 24)
            + &credit(4, "Clarinet 1", 12);
        let page = |n: &str| PAGE.to_owned() + &whole(n);
        let measures = vec![
            START.to_owned() + &whole("C5"),
            page("D5"),
            page("E5"),
            page("C5"),
        ];
        let found = split(build(&credits, &[("Voice", measures)]));
        assert_eq!(found.len(), 2);
        // La première est imprimée deux fois.
        assert_eq!(found[0].copies.len(), 2);
        assert_eq!(found[0].copies[1].sheets, [3]);
        assert_eq!(found[1].copies[0].sheets, [1, 2]);
        assert_eq!(pitches(&found[1].copies[0]), [74, 76]);
        // La clé et le chiffrage sont reportés, les crédits renumérotés.
        let second = &found[1].copies[0].score;
        let first = second.find(&["part", "measure"]).unwrap();
        assert!(first.find(&["attributes", "clef"]).is_some());
        assert!(!starts_page(first));
        assert_eq!(names::heading(second).part.as_deref(), Some("Clarinet 2"));
    }

    #[test]
    fn retire_ce_qui_ne_change_rien() {
        let again = "<attributes><key><fifths>0</fifths></key><clef><sign>F</sign><line>4</line>\
                     </clef><staff-details print-object=\"no\"/></attributes>";
        let same = "<attributes><clef><sign>F</sign><line>4</line></clef></attributes>";
        let mut score = build(
            "",
            &[(
                "Voice",
                vec![
                    START.to_owned() + &whole("C5"),
                    again.to_owned() + &whole("D5"),
                    same.to_owned() + &whole("E5"),
                ],
            )],
        );
        let part = score.child_mut("part").unwrap();
        tidy(part);
        let measures: Vec<_> = part.all("measure").collect();
        assert!(measures[0].find(&["attributes", "key"]).is_some());
        let second = measures[1].child("attributes").unwrap();
        assert!(second.has("clef") && !second.has("key") && !second.has("staff-details"));
        assert!(!measures[2].has("attributes"));
    }

    #[test]
    fn un_conducteur() {
        let score = build(
            "",
            &[
                ("Flûte", vec![START.to_owned() + &whole("C6"), whole("D6")]),
                ("Tuba", vec![START.to_owned() + &whole("C3"), whole("D3")]),
                ("Cor", vec![START.to_owned() + &whole("r"), whole("r")]),
            ],
        );
        let found = split(score);
        // Le cor ne joue pas.
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].copies[0].rank, Some(2));
        assert_eq!(pitches(&found[1].copies[0]), [48, 50]);
        assert_eq!(found[1].copies[0].score.all("part").count(), 1);
    }

    #[test]
    fn des_portees_qui_se_relaient() {
        let other = START.replace("<divisions>2", "<divisions>4");
        let long = note("E5", 8).replace(">8<", ">16<");
        let score = build(
            "",
            &[
                (
                    "Trompette 2",
                    vec![START.to_owned() + &whole("C5"), whole("r")],
                ),
                (
                    "Tpt",
                    vec![other + &whole("r").replace(">8<", ">16<"), long],
                ),
            ],
        );
        let found = split(score);
        assert_eq!(found.len(), 1);
        let score = &found[0].copies[0].score;
        assert_eq!(names::heading(score).part.as_deref(), Some("Trompette 2"));
        let bars = music::bars(score.child("part").unwrap());
        assert!(bars.iter().all(|b| Some(b.filled) == b.expected));
        assert_eq!(pitches(&found[0].copies[0]), [72, 76]);
    }

    #[test]
    fn reunit_les_mouvements() {
        let one = |n: &str| {
            build(
                &credit(1, "Titre", 20),
                &[("Voice", vec![START.to_owned() + &whole(n)])],
            )
        };
        let (score, issues) = merge(vec![one("C5"), one("D5")]).unwrap();
        assert!(issues.is_empty());
        assert_eq!(pages(&score), 2);
        assert_eq!(names::credits(&score)[1].page, 2);
        assert!(merge(Vec::new()).is_none());
    }

    #[test]
    fn textes_ressemblants() {
        assert!(alike("BAD R0MANCE", "Bad Romance") > SAME);
        assert!(alike("Clarinet 2", "Bad Romance") < 0.5);
        assert!(alike("", "x") < 0.1);
    }
}
