//! Contrôle la musique lue, et répare les erreurs de lecture qui ne laissent aucun doute.
//!
//! Le reste est signalé, mesure par mesure : le musicien décide.

use std::collections::BTreeSet;

use chantepart_core::{Text, text};
use serde::{Deserialize, Serialize};

use crate::music::{self, Bar, QUARTER};
use crate::xml::{Element, Node};

/// Part minimale de notes chantées pour qu'une partie ait des paroles. En dessous, ce sont des
/// textes mal lus.
const SUNG: f32 = 0.2;
/// Part maximale de notes en accord dans une partie qui se joue une note à la fois.
const CHORDS: f32 = 0.05;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// Rang de la mesure, à partir de 1.
    pub measure: Option<usize>,
    pub text: Text,
    /// Corrigé d'office : à vérifier seulement.
    pub fixed: bool,
}

impl Issue {
    fn at(measure: usize, text: Text) -> Self {
        Self {
            measure: Some(measure),
            text,
            fixed: false,
        }
    }

    fn fixed(measure: usize, text: Text) -> Self {
        Self {
            fixed: true,
            ..Self::at(measure, text)
        }
    }

    /// Mesure que le moteur a laissée vide.
    pub fn blank(measure: usize) -> Self {
        Self::at(
            measure,
            text!(
                "rien n’a été lu ici : des mesures à compter, ou des notes manquées ?",
                "nothing was read here: measures of rest, or missed notes?"
            ),
        )
    }

    pub fn whole(text: Text) -> Self {
        Self {
            measure: None,
            text,
            fixed: false,
        }
    }
}

/// Numérote les mesures à partir de 1, dans l'ordre : c'est ainsi qu'on les désigne partout.
pub fn renumber(score: &mut Element) {
    for part in score.all_mut("part") {
        for (i, measure) in part.all_mut("measure").enumerate() {
            measure.set_attr("number", (i + 1).to_string());
        }
    }
}

// --- Réparations -----------------------------------------------------------------

/// Retire ce que le moteur a lu à tort sans ambiguïté, et dit ce qui touche à la musique.
pub fn repair(score: &mut Element) -> Vec<Issue> {
    let mut issues = Vec::new();
    for part in score.all_mut("part") {
        drop_stray_words(part);
        issues.extend(drop_open_octaves(part));
        drop_stray_lyrics(part);
        issues.extend(mend_flags(part));
        issues.extend(mend_time(part));
        for measure in part.all_mut("measure") {
            drop_empty_directions(measure);
        }
    }
    issues
}

/// Textes sans lettre posés sur la portée : numéros de mesure, traits, taches. Un tempo
/// (« ♩ = 120 ») est gardé.
fn drop_stray_words(part: &mut Element) {
    let speaks = |text: &str| {
        let signs = text.chars().filter(|c| !c.is_whitespace()).count();
        let letters = text.chars().filter(|c| c.is_alphabetic());
        // Une lettre de repère est une capitale ; « m- » est un numéro mal lu.
        let marks = letters.clone().any(char::is_uppercase) || letters.clone().count() > 1;
        let doubled = crate::names::normalize(text).replace(' ', "") == "a2";
        text.contains('=') || doubled || (marks && letters.count() * 2 >= signs)
    };
    for measure in part.all_mut("measure") {
        for direction in measure.all_mut("direction") {
            for kind in direction.all_mut("direction-type") {
                kind.retain(|e| e.name != "words" || speaks(&e.text()));
            }
        }
    }
}

fn drop_empty_directions(measure: &mut Element) {
    for direction in measure.all_mut("direction") {
        direction.retain(|e| e.name != "direction-type" || !e.children.is_empty());
    }
    measure.retain(|e| e.name != "direction" || e.has("direction-type"));
}

/// Indications d'octave sans début ou sans fin : un numéro de mesure « 8 » lu comme « 8va »
/// ferait graver toute la suite une octave trop bas.
fn drop_open_octaves(part: &mut Element) -> Vec<Issue> {
    // Rang de chaque signe, dans l'ordre de la partie.
    let mut signs: Vec<(usize, String, bool)> = Vec::new();
    for (i, measure) in part.all("measure").enumerate() {
        measure.walk(&mut |e| {
            if e.name == "octave-shift" {
                let number = e.attr("number").unwrap_or("1").to_owned();
                let opens = matches!(e.attr("type"), Some("up" | "down"));
                signs.push((i + 1, number, opens));
            }
        });
    }
    let mut wrong = BTreeSet::new();
    let mut open: Vec<(String, usize)> = Vec::new();
    for (rank, (_, number, opens)) in signs.iter().enumerate() {
        let pending = open.iter().position(|(n, _)| n == number);
        match (pending, opens) {
            (Some(k), true) => {
                wrong.insert(open.remove(k).1);
                open.push((number.clone(), rank));
            }
            (None, true) => open.push((number.clone(), rank)),
            (Some(k), false) => {
                open.remove(k);
            }
            (None, false) => {
                wrong.insert(rank);
            }
        }
    }
    wrong.extend(open.into_iter().map(|(_, rank)| rank));
    if wrong.is_empty() {
        return Vec::new();
    }
    let mut rank = 0;
    part.walk_mut(&mut |e| {
        if e.name == "direction-type" {
            let children = std::mem::take(&mut e.children);
            for child in children {
                let shift = matches!(&child, Node::Element(c) if c.name == "octave-shift");
                if shift {
                    rank += 1;
                    if wrong.contains(&(rank - 1)) {
                        continue;
                    }
                }
                e.children.push(child);
            }
        }
    });
    wrong
        .iter()
        .map(|rank| {
            Issue::fixed(
                signs[*rank].0,
                text!(
                    "indication d’octave (8va, 8vb) incomplète, ignorée : c’est souvent un numéro \
                     de mesure mal lu.",
                    "incomplete octave mark (8va, 8vb), ignored: it is often a misread measure \
                     number."
                ),
            )
        })
        .collect()
}

/// Paroles isolées d'une partie instrumentale : une nuance ou un bas de page mal lus.
fn drop_stray_lyrics(part: &mut Element) {
    let (mut notes, mut sung) = (0, 0);
    for measure in part.all("measure") {
        for note in measure.all("note").filter(|n| !n.has("rest")) {
            notes += 1;
            sung += usize::from(note.has("lyric"));
        }
    }
    if sung == 0 || sung as f32 >= SUNG * notes as f32 {
        return;
    }
    for measure in part.all_mut("measure") {
        for note in measure.all_mut("note") {
            note.remove("lyric");
        }
    }
}

/// Corrige un chiffrage que presque toutes les mesures contredisent, ou écrit celui qui manque.
fn mend_time(part: &mut Element) -> Vec<Issue> {
    /// Mesures d'accord entre elles, sur dix.
    const MOST: usize = 7;
    let bars = music::bars(part);
    // Passages d'un chiffrage au suivant.
    let mut starts: Vec<usize> = part
        .all("measure")
        .enumerate()
        .filter(|(_, m)| m.all("attributes").any(|a| a.has("time")))
        .map(|(i, _)| i)
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(bars.len());
    let mut changes = Vec::new();
    for bounds in starts.windows(2) {
        let run = &bars[bounds[0]..bounds[1]];
        let Some(first) = run.first() else { continue };
        let mut lengths: Vec<i64> = run.iter().map(|b| b.filled).filter(|f| *f > 0).collect();
        lengths.sort_unstable();
        let share = |length: i64| lengths.iter().filter(|l| **l == length).count();
        let Some(usual) = lengths.iter().copied().max_by_key(|l| share(*l)) else {
            continue;
        };
        let agreed = share(usual) >= 4 && share(usual) * 10 >= lengths.len() * MOST;
        if !agreed || first.expected == Some(usual) {
            continue;
        }
        if let Some(time) = signature(usual, first.time) {
            changes.push((bounds[0], first.time, time));
        }
    }
    let mut issues = Vec::new();
    for (index, before, (beats, unit)) in changes {
        let Some(measure) = part.all_mut("measure").nth(index) else {
            continue;
        };
        for attributes in measure.all_mut("attributes") {
            attributes.remove("time");
        }
        let mut time = Element::new("time");
        time.push(Element::with_text("beats", beats.to_string()));
        time.push(Element::with_text("beat-type", unit.to_string()));
        write_attribute(measure, time);
        issues.push(Issue::fixed(
            index + 1,
            match before {
                Some((b, u)) => text!(
                    "chiffrage lu {b}/{u} et corrigé en {beats}/{unit}, d’après la durée des \
                     mesures.",
                    "time signature read as {b}/{u}, corrected to {beats}/{unit} from the length \
                     of the measures."
                ),
                None => text!(
                    "chiffrage non lu, écrit {beats}/{unit} d’après la durée des mesures.",
                    "no time signature was read, {beats}/{unit} was written from the length of the \
                     measures."
                ),
            },
        ));
    }
    issues
}

/// Chiffrage d'une durée, au plus près de celui qui a été lu : un seul de ses deux nombres est
/// faux.
fn signature(length: i64, read: Option<(i64, i64)>) -> Option<(i64, i64)> {
    let fits = |(beats, unit): &(i64, i64)| beats * 4 * QUARTER == length * unit;
    if let Some((beats, unit)) = read {
        let same_beats = [2, 4, 8].map(|u| (beats, u));
        let same_unit = (2..=12).map(|b| (b, unit));
        return same_beats.into_iter().chain(same_unit).find(fits);
    }
    const USUAL: [(i64, i64); 7] = [(4, 4), (3, 4), (2, 4), (3, 8), (9, 8), (12, 8), (5, 4)];
    USUAL.into_iter().find(fits)
}

/// Écrit un réglage en tête de la mesure, à la place que lui donne MusicXML.
fn write_attribute(measure: &mut Element, setting: Element) {
    const LATER: [&str; 9] = [
        "staves",
        "part-symbol",
        "instruments",
        "clef",
        "staff-details",
        "transpose",
        "for-part",
        "directive",
        "measure-style",
    ];
    if !measure.has("attributes") {
        let before = [
            "note",
            "direction",
            "harmony",
            "backup",
            "forward",
            "barline",
        ];
        measure.insert_before(&before, Element::new("attributes"));
    }
    if let Some(attributes) = measure.child_mut("attributes") {
        attributes.insert_before(&LATER, setting);
    }
}

/// Hauteur écrite en degrés, sans altération : 7 par octave.
fn degree(note: &Element) -> Option<i32> {
    let pitch = note.child("pitch")?;
    let step = "CDEFGAB".find(&pitch.text_of("step")?)? as i32;
    Some(pitch.number::<i32>("octave")? * 7 + step)
}

/// Croches dont le crochet, au bout de la hampe, a été lu comme une seconde note : le moteur
/// écrit alors un accord de deux noires. Ne concerne que les parties qui se jouent une note à
/// la fois.
fn mend_flags(part: &mut Element) -> Vec<Issue> {
    let (mut played, mut chords) = (0, 0);
    for measure in part.all("measure") {
        let notes: Vec<&Element> = measure.all("note").collect();
        for (i, note) in notes.iter().enumerate() {
            let in_chord = note.has("chord");
            played += usize::from(!in_chord && !note.has("rest"));
            chords += usize::from(in_chord && !notes[i - 1].has("chord"));
        }
    }
    if chords == 0 || chords as f32 > CHORDS * played as f32 {
        return Vec::new();
    }
    let mut issues = Vec::new();
    let mut found: Vec<(usize, usize, bool)> = Vec::new();
    for (i, measure) in part.all("measure").enumerate() {
        let all: Vec<&Element> = measure.elements().collect();
        for k in 1..all.len() {
            let (first, second) = (all[k - 1], all[k]);
            let pair = first.name == "note"
                && second.name == "note"
                && second.has("chord")
                && !first.has("chord")
                && !all
                    .get(k + 1)
                    .is_some_and(|n| n.name == "note" && n.has("chord"));
            if pair && let Some(second_is_flag) = flag(first, second) {
                found.push((i, k - 1, second_is_flag));
                issues.push(Issue::fixed(
                    i + 1,
                    text!(
                        "croche dont le crochet avait été lu comme une note, corrigée.",
                        "eighth note whose flag had been read as a note, corrected."
                    ),
                ));
            }
        }
    }
    // De droite à gauche : les rangs restent justes.
    for (measure, place, second_is_flag) in found.into_iter().rev() {
        mend_flag(part, measure, place, second_is_flag);
    }
    issues
}

/// Dit laquelle des deux notes est un crochet (`true` : la seconde), si c'en est un.
fn flag(first: &Element, second: &Element) -> Option<bool> {
    const EXCLUDED: [&str; 6] = [
        "grace",
        "cue",
        "rest",
        "unpitched",
        "beam",
        "time-modification",
    ];
    let pair = [first, second];
    if pair.iter().any(|n| {
        n.text_of("type").as_deref() != Some("quarter") || EXCLUDED.iter().any(|e| n.has(e))
    }) {
        return None;
    }
    let stems: BTreeSet<String> = pair.iter().filter_map(|n| n.text_of("stem")).collect();
    let down = match stems.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["down"] => true,
        ["up"] => false,
        _ => return None,
    };
    let (a, b) = (degree(first)?, degree(second)?);
    // La hampe mesure 7 degrés, et le crochet en occupe le bout.
    if !(4..=7).contains(&(a - b).abs()) {
        return None;
    }
    // Hampe en bas : le crochet est sous la note.
    let second_is_flag = if down { b < a } else { b > a };
    let phantom = if second_is_flag { second } else { first };
    (!phantom.has("tie")).then_some(second_is_flag)
}

fn mend_flag(part: &mut Element, measure: usize, place: usize, second_is_flag: bool) {
    let odd = part
        .all("measure")
        .nth(measure)
        .and_then(|m| m.elements().nth(place))
        .and_then(|n| n.number::<i64>("duration"))
        .is_none_or(|d| d % 2 != 0);
    if odd {
        scale_divisions(part, 2);
    }
    let Some(measure) = part.all_mut("measure").nth(measure) else {
        return;
    };
    let mut positions = measure
        .children
        .iter()
        .enumerate()
        .filter(|(_, n)| matches!(n, Node::Element(_)))
        .map(|(i, _)| i)
        .skip(place);
    let (Some(first), Some(second)) = (positions.next(), positions.next()) else {
        return;
    };
    let (gone, kept) = if second_is_flag {
        (second, first)
    } else {
        (first, second)
    };
    // Les signes portés par le crochet (accent, liaison) reviennent à la vraie note.
    let signs = match &measure.children[gone] {
        Node::Element(e) => e.child("notations").cloned(),
        Node::Text(_) => None,
    };
    let mut half = 0;
    if let Node::Element(note) = &mut measure.children[kept] {
        note.remove("chord");
        half = note.number::<i64>("duration").unwrap_or(0) / 2;
        note.set_text_of("duration", half.to_string());
        note.set_text_of("type", "eighth");
        if let Some(signs) = signs {
            match note.child_mut("notations") {
                Some(own) => own.children.extend(signs.children),
                None => note.insert_before(&["lyric", "play", "listen"], signs),
            }
        }
    }
    measure.children.remove(gone);
    // La voix suivante repart d'autant moins loin.
    let after = first.min(second) + 1;
    let backup = measure.children[after..].iter_mut().find_map(|n| match n {
        Node::Element(e) if e.name == "backup" => Some(e),
        _ => None,
    });
    if let Some(backup) = backup
        && let Some(length) = backup.number::<i64>("duration")
    {
        backup.set_text_of("duration", (length - half).max(0).to_string());
    }
}

fn scale_divisions(part: &mut Element, factor: i64) {
    part.walk_mut(&mut |e| {
        if ["divisions", "duration", "offset"].contains(&e.name.as_str())
            && let Ok(value) = e.text().parse::<i64>()
        {
            e.set_text((value * factor).to_string());
        }
    });
}

// --- Contrôles -------------------------------------------------------------------

/// Ce qui ne tombe pas juste dans une partie.
pub fn inspect(part: &Element) -> Vec<Issue> {
    let bars = music::bars(part);
    let mut issues = Vec::new();
    if bars.iter().all(|b| b.expected.is_none()) {
        issues.push(Issue::whole(text!(
            "Aucun chiffrage de mesure n’a été lu : les durées ne peuvent pas être vérifiées.",
            "No time signature was read: durations cannot be checked."
        )));
    }
    let has_clef = part
        .all("measure")
        .any(|m| m.all("attributes").any(|a| a.has("clef")));
    if !has_clef {
        issues.push(Issue::whole(text!(
            "Aucune clé n’a été lue.",
            "No clef was read."
        )));
    }
    for (i, bar) in bars.iter().enumerate() {
        if let Some(text) = wrong_length(&bars, i) {
            issues.push(Issue::at(i + 1, text));
        }
        // Du la le plus grave du piano à son do le plus aigu.
        let odd = bar
            .notes
            .iter()
            .filter_map(|n| n.pitch)
            .any(|p| !(21..=108).contains(&p));
        if odd {
            issues.push(Issue::at(
                i + 1,
                text!("note hors de toute tessiture.", "note outside any range."),
            ));
        }
    }
    issues
}

/// Explique pourquoi une mesure n'a pas la bonne durée.
fn wrong_length(bars: &[Bar], i: usize) -> Option<Text> {
    let bar = &bars[i];
    let expected = bar.expected?;
    if bar.filled == expected || bar.partial {
        return None;
    }
    if bar.filled < expected {
        let edge = |k: usize| k == 0 || k + 1 == bars.len();
        // Une levée se complète de part et d'autre d'une reprise ou d'une double barre. Sans rien
        // pour la compléter, il manque une note.
        let completed = || {
            (0..bars.len()).any(|k| {
                k != i && (edge(k) || seam(bars, k)) && bars[k].filled + bar.filled == expected
            })
        };
        if edge(i) || (seam(bars, i) && bar.filled > 0 && completed()) {
            return None;
        }
    }
    let (beats, unit) = bar.time?;
    let (found, wanted) = (quarters(bar.filled), quarters(expected));
    Some(Text {
        fr: format!(
            "{} au lieu de {} pour une mesure à {beats}/{unit}.",
            found.fr, wanted.fr
        ),
        en: format!(
            "{} instead of {} in a {beats}/{unit} measure.",
            found.en, wanted.en
        ),
    })
}

/// La mesure touche-t-elle une reprise ou une double barre ?
fn seam(bars: &[Bar], i: usize) -> bool {
    let cut =
        |bar: &Bar| bar.signs.backward.is_some() || bar.signs.double || bar.signs.ending.is_some();
    bars[i].signs.forward || cut(&bars[i]) || (i > 0 && cut(&bars[i - 1]))
}

fn quarters(ticks: i64) -> Text {
    let value = ticks as f64 / QUARTER as f64;
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    Text {
        fr: format!(
            "{} noire{}",
            text.replace('.', ","),
            if value >= 2.0 { "s" } else { "" }
        ),
        en: format!("{text} quarter note{}", if text == "1" { "" } else { "s" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::{START, note, score};

    fn part(score: &Element) -> &Element {
        score.child("part").unwrap()
    }

    fn full() -> String {
        note("C5", 8)
    }

    #[test]
    fn signale_les_mesures_fausses() {
        let first = format!("{START}{}", full());
        let short = note("C5", 4) + &note("D5", 1);
        let long = note("C5", 8) + &note("D5", 2);
        let score = score(&[&first, &short, &long, &full(), &note("C5", 4)]);
        let issues = inspect(part(&score));
        let seen: Vec<_> = issues.iter().map(|i| i.measure.unwrap()).collect();
        // La dernière mesure peut être incomplète.
        assert_eq!(seen, [2, 3]);
        assert!(
            issues[0]
                .text
                .fr
                .starts_with("2,5 noires au lieu de 4 noires")
        );
        assert_eq!(
            issues[0].text.en,
            "2.5 quarter notes instead of 4 quarter notes in a 4/4 measure."
        );
        // Un projet enregistré avant la traduction s'ouvre toujours.
        let old = r#"{"measure":2,"text":"à vérifier","fixed":false}"#;
        let old: Issue = serde_json::from_str(old).unwrap();
        assert_eq!(old.text, Text::raw("à vérifier"));
    }

    #[test]
    fn retrouve_le_bon_chiffrage() {
        // Un 6/8 lu 6/4 : toutes les mesures durent trois noires.
        let bar = note("C5", 4) + &note("D5", 2);
        let start = START.replace("<beats>4", "<beats>6");
        let first = format!("{start}{bar}");
        let mut read = score(&[&first, &bar, &bar, &bar, &note("C5", 8)]);
        let fixed = repair(&mut read);
        assert_eq!(fixed.len(), 1);
        assert!(fixed[0].fixed && fixed[0].text.fr.contains("corrigé en 6/8"));
        // La mesure trop longue reste signalée.
        let left = inspect(part(&read));
        assert_eq!(
            left.iter().map(|i| i.measure).collect::<Vec<_>>(),
            [Some(5)]
        );

        let start = START.replace("<time><beats>4</beats><beat-type>4</beat-type></time>", "");
        let first = format!("{start}{bar}");
        let mut read = score(&[&first, &bar, &bar, &bar]);
        assert!(repair(&mut read)[0].text.fr.contains("écrit 3/4"));
        assert!(inspect(part(&read)).is_empty());
        // Trop peu d'accord entre les mesures : on ne touche à rien.
        let first = format!("{START}{bar}");
        let mut read = score(&[&first, &bar, &bar, &note("C5", 8), &note("C5", 8)]);
        assert!(repair(&mut read).is_empty());
    }

    #[test]
    fn accepte_les_levees() {
        let back = "<barline location=\"right\"><bar-style>light-heavy</bar-style><repeat direction=\"backward\"/></barline>";
        let three = note("C5", 4) + &note("D5", 2) + back;
        let first = format!("{START}{}", note("C5", 2));
        let score = score(&[&first, &full(), &three, &note("C5", 2), &full(), &full()]);
        assert_eq!(inspect(part(&score)), []);
    }

    #[test]
    fn signale_une_note_perdue_apres_une_reprise() {
        let back = "<barline location=\"right\"><bar-style>light-heavy</bar-style><repeat direction=\"backward\"/></barline>";
        let first = format!("{START}{}", full());
        let score = score(&[&first, &(full() + back), &note("C5", 4), &full(), &full()]);
        let found = inspect(part(&score));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].measure, Some(3));
    }

    #[test]
    fn dit_ce_qui_manque() {
        let score = score(&[&full()]);
        assert_eq!(inspect(part(&score)).len(), 2);
    }

    fn direction(content: &str) -> String {
        format!("<direction><direction-type>{content}</direction-type></direction>")
    }

    #[test]
    fn retire_les_textes_et_octaves_parasites() {
        let first = format!(
            "{START}{}{}{}{}",
            direction("<words>10</words>"),
            direction("<words>♩ = 120</words>"),
            direction("<octave-shift type=\"down\" size=\"8\"/>"),
            full()
        );
        let ok = direction("<octave-shift type=\"up\" number=\"2\"/>")
            + &full()
            + &direction("<octave-shift type=\"stop\" number=\"2\"/>");
        let mut score = score(&[&first, &ok]);
        let issues = repair(&mut score);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].fixed && issues[0].measure == Some(1));
        let text = score.to_document();
        assert!(text.contains("120") && !text.contains(">10<"));
        assert_eq!(text.matches("octave-shift").count(), 2);
        assert_eq!(text.matches("<direction>").count(), 3);
    }

    #[test]
    fn retire_les_paroles_isolees() {
        let sung = full().replace("</note>", "<lyric><text>mf</text></lyric></note>");
        let measures: Vec<String> = (0..10)
            .map(|i| if i == 3 { sung.clone() } else { full() })
            .collect();
        let few: Vec<&str> = measures.iter().map(String::as_str).collect();
        let mut instrumental = score(&few);
        repair(&mut instrumental);
        assert!(!instrumental.to_document().contains("lyric"));
        let mut song = score(&[&sung, &sung, &full()]);
        repair(&mut song);
        assert!(song.to_document().contains("lyric"));
    }

    #[test]
    fn retablit_une_croche_lue_comme_un_accord() {
        let quarter = |name: &str| {
            note(name, 1)
                .replace("eighth", "quarter")
                .replace("</type>", "</type><stem>down</stem>")
        };
        // Une division par noire : la croche demande de tout doubler.
        let start = START.replace("<divisions>2", "<divisions>1");
        let flagged = quarter("C5")
            + &quarter("F4").replace("<note>", "<note><chord/>")
            + &quarter("D5")
            + &quarter("E5")
            + &quarter("E5");
        let plain: String = (0..4).map(|_| quarter("C5")).collect();
        let mut measures = vec![format!("{start}{plain}")];
        measures.extend((0..6).map(|_| plain.clone()));
        measures.push(flagged);
        let measures: Vec<&str> = measures.iter().map(String::as_str).collect();
        let mut score = score(&measures);
        let issues = repair(&mut score);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].measure, Some(8));
        let last = &music::bars(part(&score))[7];
        assert_eq!(last.notes.len(), 4);
        assert_eq!(last.notes[0].duration, QUARTER / 2);
        assert_eq!(last.notes[1].duration, QUARTER);
    }
}
