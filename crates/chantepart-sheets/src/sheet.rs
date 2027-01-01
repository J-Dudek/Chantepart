//! Une partition importée : ses parties, et les pages d'où elles viennent.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use chantepart_core::instrument;
use chantepart_core::progress::{Job, Stage};
use chantepart_core::project::write_atomic;
use chantepart_core::{Error, Lang, Result, Text, text};
use serde::{Deserialize, Serialize};

use crate::check::{self, Issue};
use crate::clean::{self, Cleaned};
use crate::engine::{Engine, Reading};
use crate::locate::{self, Frame, Layout, Printed};
use crate::names::Heading;
use crate::split::{self, Excerpt};
use crate::transpose;
use crate::xml::{self, Element};
use crate::{collate, music, names, rests, source, tempo};

pub const MUSICXML: [&str; 3] = ["musicxml", "mxl", "xml"];
const VERSION: u32 = 1;
const DATA: &str = "partition.json";
/// Ce qu'il faut savoir d'une partition sans la charger.
const SUMMARY: &str = "resume.json";
/// Taille d'un projet une fois décompressé, et nombre de pages qu'il peut contenir.
const MAX_TOTAL: u64 = 500 * 1024 * 1024;
const MAX_SUMMARY: u64 = 1024 * 1024;
const MAX_PAGES: usize = 200;
/// Taille d'un fichier MusicXML.
const MAX_MUSICXML: u64 = 60 * 1024 * 1024;

/// Partie d'un instrument.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Part {
    pub title: String,
    pub composer: String,
    pub arranger: String,
    /// Nom imprimé de la partie (« 2e Trompette en Si♭ »).
    pub label: String,
    /// Instrument pour lequel elle est écrite, s'il est reconnu.
    pub instrument: Option<String>,
    /// Pupitre : 2 pour une deuxième trompette.
    pub desk: Option<u8>,
    pub percussion: bool,
    /// La musique, en MusicXML. Chaque note a un identifiant.
    pub xml: String,
    pub issues: Vec<Issue>,
    /// Pages de l'original, par leur rang dans la partition.
    pub pages: Vec<usize>,
    /// Place de chaque mesure sur ces pages, si elle est sûre.
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, Default)]
pub struct Sheet {
    pub parts: Vec<Part>,
    /// Pages de l'original, remises à plat (JPEG).
    pub pages: Vec<Vec<u8>>,
    /// Ce qu'il faut savoir de l'ensemble.
    pub notices: Vec<Text>,
    /// Réglages d'affichage, propres à l'interface.
    pub settings: serde_json::Value,
}

/// Partition en bref, pour une liste.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub title: String,
    pub composer: String,
    pub arranger: String,
    pub parts: Vec<Voice>,
}

/// Partie en bref.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub label: String,
    pub instrument: Option<String>,
    pub desk: Option<u8>,
    pub percussion: bool,
}

impl Summary {
    fn of(parts: &[Part]) -> Self {
        let first = parts.first().cloned().unwrap_or_default();
        Self {
            title: first.title,
            composer: first.composer,
            arranger: first.arranger,
            parts: parts
                .iter()
                .map(|p| Voice {
                    label: p.label.clone(),
                    instrument: p.instrument.clone(),
                    // Le nom a pu être corrigé depuis la lecture.
                    desk: names::desk(&p.label),
                    percussion: p.percussion,
                })
                .collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    version: u32,
    parts: Vec<Part>,
    pages: usize,
    #[serde(default)]
    settings: serde_json::Value,
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Vrai pour un fichier MusicXML, qui s'ouvre sans moteur de lecture.
pub fn is_musicxml(path: &Path) -> bool {
    MUSICXML.contains(&extension(path).as_str())
}

/// Ouvre des photos, des scans, des PDF ou un MusicXML. Plusieurs fichiers forment les pages
/// d'une même partition, dans l'ordre donné.
pub fn open(files: &[PathBuf], engine: &Engine, job: &Job) -> Result<Sheet> {
    let first = files
        .first()
        .ok_or_else(|| Error::Invalid(text!("aucun fichier choisi", "no file chosen")))?;
    let name = first
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if is_musicxml(first) {
        let size = std::fs::metadata(first).map_err(|e| Error::file(first, e))?;
        if size.len() > MAX_MUSICXML {
            return Err(too_large());
        }
        let data = std::fs::read(first).map_err(|e| Error::file(first, e))?;
        return import(&data, &name);
    }
    let mut pages = Vec::new();
    let mut title = None;
    for (i, file) in files.iter().enumerate() {
        job.step(Stage::Clean, i as f32 / files.len() as f32 * 0.2)?;
        let source = source::open(file)?;
        pages.extend(source.pages);
        title = title.or(source.title);
        if pages.len() > source::MAX_PAGES {
            return Err(Error::Sheet(text!(
                "Cela fait plus de {} pages : ouvrez-les en plusieurs fois.",
                "That is more than {} pages: open them in several batches.",
                source::MAX_PAGES
            )));
        }
    }
    let mut cleaned = clean::clean(&pages, job)?;
    drop(pages);
    let (score, whole, places) = read_pages(&mut cleaned, engine, job)?;
    job.step(Stage::Check, 0.0)?;
    let sheet = understand(score, whole, &places, cleaned, title.as_deref(), &name)?;
    job.step(Stage::Check, 1.0)?;
    Ok(sheet)
}

/// Lit les pages nettoyées, puis relit celles qui ont résisté et celles qui semblent fausses.
/// Une page que le moteur ne sait pas lire est mise de côté.
fn read_pages(
    cleaned: &mut Cleaned,
    engine: &Engine,
    job: &Job,
) -> Result<(Element, Vec<Issue>, Places)> {
    let images: Vec<_> = cleaned.pages.iter().map(|p| &p.image).collect();
    let first = engine.read(&images, job)?;
    // Désormais, une page est désignée par son rang parmi celles qui sont lues.
    let read = present(images.len(), &first.lost);
    let mut places = Places::of(&first);
    let mut score = assemble(&first)?;
    let mut doubtful = Vec::new();
    if let Some((score, _)) = &score {
        doubtful = doubtful_pages(score, read.len());
        // Sur une photo, un nombre au-dessus d'un silence échappe facilement à la lecture.
        for page in uncounted_pages(score, &places) {
            let bent = read.get(page).is_some_and(|p| cleaned.pages[*p].bent);
            if bent && !doubtful.contains(&page) {
                doubtful.push(page);
            }
        }
    }
    let mut again: Vec<usize> = doubtful.iter().map(|rank| read[*rank]).collect();
    again.extend(&first.lost);
    again.sort_unstable();
    let mut pages = read.clone();
    if !again.is_empty() {
        // Une image un peu différente n'est pas lue avec les mêmes fautes.
        let images: Vec<_> = again.iter().map(|i| &cleaned.pages[*i].other).collect();
        match engine.read_again(&images, job) {
            Ok(second) => {
                let found = present(again.len(), &second.lost);
                let found: Vec<usize> = found.into_iter().map(|i| again[i]).collect();
                let layouts = Places::of(&second).first;
                if let Some((other, _)) = assemble(&second)? {
                    score = match score {
                        Some((mut own, mut whole)) => {
                            lend_pages(&mut own, &read, &other, &found);
                            let rescued = split::weave(&own, &read, &other, &found);
                            if let Some((all, issues)) = rescued {
                                own = all;
                                whole.extend(issues);
                                pages.extend(found.iter().filter(|p| first.lost.contains(p)));
                            }
                            Some((own, whole))
                        }
                        None => {
                            pages.clone_from(&found);
                            Some((other, Vec::new()))
                        }
                    };
                }
                pages.sort_unstable();
                places = places.renumber(&read, &pages);
                for (rank, layout) in layouts {
                    let page = found[rank];
                    let Ok(now) = pages.binary_search(&page) else {
                        continue;
                    };
                    if read.contains(&page) {
                        places.again.insert(now, layout);
                    } else {
                        places.first.insert(now, layout);
                    }
                }
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) if score.is_none() => return Err(e),
            // La première lecture suffit.
            Err(_) => {}
        }
    }
    let Some((score, whole)) = score else {
        return Err(Error::Sheet(first.trouble.unwrap_or_else(|| {
            text!("Aucune musique n'a été lue.", "No music was read.")
        })));
    };
    cleaned.set_aside(&pages);
    Ok((score, whole, places))
}

/// Rangs de 0 à `count`, sauf ceux qui manquent.
fn present(count: usize, lost: &[usize]) -> Vec<usize> {
    (0..count).filter(|i| !lost.contains(i)).collect()
}

/// Réunit ce que le moteur a lu en un seul document. Rien s'il n'a rien lu.
fn assemble(reading: &Reading) -> Result<Option<(Element, Vec<Issue>)>> {
    let documents = reading
        .movements
        .iter()
        .map(|m| xml::read(m))
        .collect::<Result<Vec<_>>>()?;
    Ok(split::merge(documents))
}

/// Pages où des mesures ne tombent pas juste. Vide si les pages lues ne se reconnaissent pas.
fn doubtful_pages(score: &Element, count: usize) -> Vec<usize> {
    /// Relire prend autant de temps que lire : on se limite aux pages les plus fausses.
    const MOST: usize = 12;
    let ranges = split::page_ranges(score);
    if ranges.len() != count {
        return Vec::new();
    }
    let mut wrong = vec![0usize; count];
    for part in score.all("part") {
        for measure in check::inspect(part).iter().filter_map(|i| i.measure) {
            if let Some(page) = ranges.iter().position(|r| r.contains(&(measure - 1))) {
                wrong[page] += 1;
            }
        }
    }
    let mut pages: Vec<usize> = (0..count).filter(|p| wrong[*p] > 0).collect();
    pages.sort_by_key(|p| std::cmp::Reverse(wrong[*p]));
    pages.truncate(MOST);
    pages.sort_unstable();
    pages
}

/// Pages d'une partie seule où un silence n'est pas compté.
fn uncounted_pages(score: &Element, places: &Places) -> Vec<usize> {
    let mut parts = score.all("part");
    let (Some(part), None) = (parts.next(), parts.next()) else {
        return Vec::new();
    };
    let bars = music::bars(part);
    let ranges = split::page_ranges(score).into_iter().enumerate();
    ranges
        .filter(|(page, range)| {
            let counts = locate::counts(&places.first, &BTreeMap::new(), &[*page]);
            counts.len() == range.len()
                && bars[range.clone()]
                    .iter()
                    .zip(&counts)
                    .any(|(bar, count)| count.is_none() && rests::is_silent(bar))
        })
        .map(|(page, _)| page)
        .collect()
}

/// Prend dans une seconde lecture les mesures que la première a mal lues. `pages` et `others`
/// disent à quelle page correspond chacune des leurs.
fn lend_pages(score: &mut Element, pages: &[usize], other: &Element, others: &[usize]) {
    let (own, theirs) = (split::page_ranges(score), split::page_ranges(other));
    if own.len() != pages.len()
        || theirs.len() != others.len()
        || score.all("part").count() != other.all("part").count()
    {
        return;
    }
    for (part, donor) in score.all_mut("part").zip(other.all("part")) {
        for (page, range) in others.iter().zip(&theirs) {
            if let Ok(rank) = pages.binary_search(page) {
                collate::lend(part, own[rank].clone(), donor, range.clone());
            }
        }
    }
}

/// Place des choses sur les pages, d'après chaque lecture.
#[derive(Default)]
struct Places {
    first: BTreeMap<usize, Layout>,
    /// Pages relues.
    again: BTreeMap<usize, Layout>,
}

impl Places {
    /// Pages désignées par leur rang parmi celles qui ont été lues.
    fn of(reading: &Reading) -> Self {
        let layouts = reading.project.as_deref().map(locate::layouts);
        let missing = |page: usize| reading.lost.iter().filter(|l| **l < page).count();
        Self {
            first: layouts
                .unwrap_or_default()
                .into_iter()
                .filter(|(page, _)| !reading.lost.contains(page))
                .map(|(page, layout)| (page - missing(page), layout))
                .collect(),
            again: BTreeMap::new(),
        }
    }

    /// Les mêmes, quand d'autres pages viennent s'intercaler.
    fn renumber(self, before: &[usize], after: &[usize]) -> Self {
        let now = |rank: usize| after.binary_search(before.get(rank)?).ok();
        let first = self.first.into_iter();
        Self {
            first: first
                .filter_map(|(rank, layout)| Some((now(rank)?, layout)))
                .collect(),
            again: BTreeMap::new(),
        }
    }
}

/// Remplace les textes que le moteur a rangés hors des portées par ceux qui y sont vraiment : il
/// prend parfois un titre pour une indication de jeu, et l'accroche à une mesure.
fn write_headers(score: &mut Element, places: &Places) {
    for (page, layout) in &places.first {
        let mut texts: Vec<(&Layout, &Printed)> = layout.header().map(|t| (layout, t)).collect();
        if let Some(other) = places.again.get(page) {
            for text in other.header() {
                if !texts.iter().any(|(_, t)| t.over(text) || text.over(t)) {
                    texts.push((other, text));
                }
            }
        }
        if texts.is_empty() {
            continue;
        }
        score.retain(|e| e.name != "credit" || names::credit_page(e) != page + 1);
        for (layout, text) in texts {
            let kind = match text.role.as_str() {
                "Title" => "title",
                "CreatorComposer" => "composer",
                "CreatorArranger" => "arranger",
                "CreatorLyricist" => "lyricist",
                _ if text.on_the_right(layout) => "composer",
                _ => "",
            };
            let mut credit = Element::new("credit");
            credit.set_attr("page", (page + 1).to_string());
            if !kind.is_empty() {
                credit.push(Element::with_text("credit-type", kind));
            }
            let mut words = Element::with_text("credit-words", text.text.as_str());
            words.set_attr("font-size", text.size.to_string());
            credit.push(words);
            score.insert_before(&["part-list", "part"], credit);
        }
    }
}

/// Tire les parties de ce que le moteur a lu.
fn understand(
    mut score: Element,
    whole: Vec<Issue>,
    places: &Places,
    cleaned: Cleaned,
    document: Option<&str>,
    file: &str,
) -> Result<Sheet> {
    check::renumber(&mut score);
    let layouts = &places.first;
    // Une page écartée par le moteur décalerait toutes les suivantes.
    let count = cleaned.pages.len();
    let placed = layouts.len() == count;
    if placed {
        write_headers(&mut score, places);
    }
    let mut notices: Vec<Text> = whole.into_iter().map(|i| i.text).collect();
    notices.extend(left_out(&cleaned));
    let found = split::split(score);
    let mut parts = Vec::new();
    for part in found {
        let mut fixes = Vec::new();
        let sheets = part.copies.first().map(|c| (c.sheets.clone(), c.rank));
        let copies: Vec<Element> = part
            .copies
            .into_iter()
            .map(|Excerpt { mut score, .. }| {
                check::renumber(&mut score);
                let fixed = check::repair(&mut score);
                if fixes.is_empty() {
                    fixes = fixed;
                }
                score
            })
            .collect();
        let several = copies.len() > 1;
        let headings: Vec<Heading> = copies.iter().map(names::heading).collect();
        let mark = copies.iter().find_map(tempo::printed);
        let Some((mut score, borrowed)) = collate::combine(copies) else {
            continue;
        };
        if !has_notes(&score) {
            continue;
        }
        if several && !borrowed.is_empty() {
            notices.push(text!(
                "Une partie est imprimée plusieurs fois : {} mesure(s) mal lues sur un exemplaire \
                 viennent d’un autre.",
                "A part is printed several times: {} measure(s) misread on one copy were taken \
                 from another.",
                borrowed.len()
            ));
        }
        let (sheets, rank) = sheets.unwrap_or_default();
        let known = placed && sheets.iter().all(|s| *s < count);
        let (mut frames, mut counts) = (Vec::new(), Vec::new());
        if known {
            frames = locate::frames(layouts, &sheets, rank, measures(&score));
            counts = locate::counts(layouts, &places.again, &sheets);
        }
        let rests = rests::unfold(&mut score, &counts);
        check::renumber(&mut score);
        // Une mesure imprimée peut maintenant en valoir plusieurs.
        let place = |printed: usize| rests.origin.iter().position(|o| *o == printed);
        for issue in &mut fixes {
            issue.measure = issue.measure.and_then(|m| Some(place(m - 1)? + 1));
        }
        for blank in rests.blank.iter().filter_map(|b| place(*b)) {
            fixes.push(Issue::blank(blank + 1));
        }
        if let Some(part) = score.child_mut("part") {
            tempo::mend(part, mark.as_ref());
        }
        let heading = Heading::best(&headings);
        let mut part = describe(score, heading, document, file, fixes);
        part.frames = rests
            .origin
            .iter()
            .enumerate()
            .filter_map(|(i, printed)| {
                let frame = *frames.get(*printed)?;
                Some(Frame {
                    measure: i + 1,
                    ..frame
                })
            })
            .collect();
        part.pages = if known { sheets } else { (0..count).collect() };
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(Error::Sheet(text!(
            "Aucune note n'a été lue sur ces pages.",
            "No notes were read on these pages."
        )));
    }
    Ok(Sheet {
        parts,
        pages: cleaned.pages.into_iter().map(|p| p.preview).collect(),
        notices,
        ..Sheet::default()
    })
}

/// Pages du fichier qui ne sont pas dans la partition, et pourquoi.
fn left_out(cleaned: &Cleaned) -> Vec<Text> {
    let list = |pages: &[usize]| -> Vec<String> {
        let mut numbers: Vec<usize> = pages.iter().map(|i| i + 1).collect();
        numbers.dedup();
        numbers.iter().map(usize::to_string).collect()
    };
    let mut out = Vec::new();
    match list(&cleaned.skipped).as_slice() {
        [] => {}
        [page] => out.push(text!(
            "La page {page} n’a pas de portée : elle a été laissée de côté.",
            "Page {page} has no staff: it was left out."
        )),
        pages => out.push(text!(
            "Les pages {} n’ont pas de portée : elles ont été laissées de côté.",
            "Pages {} have no staff: they were left out.",
            pages.join(", ")
        )),
    }
    match list(&cleaned.unread).as_slice() {
        [] => {}
        [page] => out.push(text!(
            "Le moteur de lecture n’a pas su déchiffrer la page {page} : il manque sa musique. \
             Essayez de la scanner de nouveau.",
            "The reading engine could not make out page {page}: its music is missing. Try \
             scanning it again."
        )),
        pages => out.push(text!(
            "Le moteur de lecture n’a pas su déchiffrer les pages {} : il manque leur musique. \
             Essayez de les scanner de nouveau.",
            "The reading engine could not make out pages {}: their music is missing. Try scanning \
             them again.",
            pages.join(", ")
        )),
    }
    out
}

fn measures(score: &Element) -> usize {
    score.child("part").map_or(0, |p| p.all("measure").count())
}

fn has_notes(score: &Element) -> bool {
    score.child("part").is_some_and(|p| {
        p.all("measure")
            .any(|m| m.all("note").any(|n| !n.has("rest")))
    })
}

/// Nomme et contrôle une partie.
fn describe(
    mut score: Element,
    heading: Heading,
    document: Option<&str>,
    file: &str,
    mut issues: Vec<Issue>,
) -> Part {
    let title = heading
        .title
        .or_else(|| document.map(str::to_owned))
        .or_else(|| names::title_from_file(file))
        .unwrap_or_default();
    let label = heading.part.unwrap_or_default();
    for text in [
        Some(&title),
        heading.composer.as_ref(),
        heading.arranger.as_ref(),
        Some(&label),
    ] {
        drop_echo(&mut score, text.map_or("", String::as_str));
    }
    if let Some(part) = score.child_mut("part") {
        split::tidy(part);
        issues.extend(check::inspect(part));
    }
    issues.sort_by_key(|i| i.measure);
    identify(&mut score);
    Part {
        title,
        composer: heading.composer.unwrap_or_default(),
        arranger: heading.arranger.unwrap_or_default(),
        instrument: names::find_instrument(&label).map(|i| i.id.clone()),
        desk: names::desk(&label),
        percussion: names::is_percussion(&label),
        label,
        xml: score.to_document(),
        issues,
        pages: Vec::new(),
        frames: Vec::new(),
    }
}

/// Un texte de l'en-tête est parfois lu une seconde fois, comme une indication de jeu.
fn drop_echo(score: &mut Element, text: &str) {
    let wanted = names::normalize(text);
    if wanted.is_empty() {
        return;
    }
    for part in score.all_mut("part") {
        for measure in part.all_mut("measure") {
            for direction in measure.all_mut("direction") {
                for kind in direction.all_mut("direction-type") {
                    kind.retain(|e| e.name != "words" || names::normalize(&e.text()) != wanted);
                }
                direction.retain(|e| e.name != "direction-type" || !e.children.is_empty());
            }
            measure.retain(|e| e.name != "direction" || e.has("direction-type"));
        }
    }
}

/// Donne un identifiant à chaque note et retient le numéro d'origine de chaque mesure : la
/// gravure et l'original s'y réfèrent.
fn identify(score: &mut Element) {
    let mut count = 0;
    for part in score.all_mut("part") {
        for (i, measure) in part.all_mut("measure").enumerate() {
            measure.set_attr("source-number", (i + 1).to_string());
            for note in measure.all_mut("note") {
                count += 1;
                note.set_attr("id", format!("note-{count}"));
            }
        }
    }
}

/// Ouvre un fichier MusicXML : une partie par instrument.
pub fn import(data: &[u8], file: &str) -> Result<Sheet> {
    let mut score = xml::read(data)?;
    check::renumber(&mut score);
    let found = split::instruments(score);
    let parts: Vec<Part> = found
        .into_iter()
        .filter(has_notes)
        .map(|score| {
            let heading = names::heading(&score);
            describe(score, heading, None, file, Vec::new())
        })
        .collect();
    if parts.is_empty() {
        return Err(Error::Sheet(text!(
            "Ce fichier ne contient aucune note.",
            "This file contains no notes."
        )));
    }
    Ok(Sheet {
        parts,
        ..Sheet::default()
    })
}

/// Remplace la musique d'une partie par un fichier corrigé ailleurs. Son en-tête, son instrument
/// et ses pages d'origine restent.
pub fn replace(part: &Part, data: &[u8], file: &str) -> Result<Part> {
    if data.len() as u64 > MAX_MUSICXML {
        return Err(too_large());
    }
    let mut found = import(data, file)?.parts;
    let named = |p: &Part| names::normalize(&p.label) == names::normalize(&part.label);
    let alike = |p: &Part| p.instrument == part.instrument && p.desk == part.desk;
    let rank = match found.len() {
        1 => Some(0),
        _ => found
            .iter()
            .position(named)
            .or_else(|| found.iter().position(alike)),
    };
    let new = rank.map(|i| found.swap_remove(i)).ok_or_else(|| {
        Error::Sheet(text!(
            "Ce fichier contient plusieurs parties, et aucune ne s'appelle « {} ».",
            "This file contains several parts, and none is called “{}”.",
            part.label
        ))
    })?;
    let count = |text: &str| xml::parse(text).map_or(0, |score| measures(&score));
    // Les mesures ne se retrouvent sur l'original que si leur nombre n'a pas changé.
    let same = count(&new.xml) == count(&part.xml);
    Ok(Part {
        xml: new.xml,
        issues: new.issues,
        frames: if same {
            part.frames.clone()
        } else {
            Vec::new()
        },
        ..part.clone()
    })
}

fn too_large() -> Error {
    Error::Sheet(text!(
        "Ce fichier est trop volumineux.",
        "This file is too large."
    ))
}

/// Contrôle une partie corrigée.
pub fn inspect(text: &str) -> Result<Vec<Issue>> {
    let score = xml::parse(text)?;
    Ok(score.child("part").map(check::inspect).unwrap_or_default())
}

/// Réécrit une partie pour un autre instrument.
pub fn rewrite(text: &str, from: &str, to: &str, octaves: i32) -> Result<String> {
    let mut score = xml::parse(text)?;
    transpose::between(
        &mut score,
        instrument::find(from)?,
        instrument::find(to)?,
        octaves,
    )?;
    Ok(score.to_document())
}

/// Retire ce qui ne sert qu'à l'application, et inscrit l'en-tête : le fichier s'ouvre ailleurs.
/// `lang` est la langue du nom donné à une partie qui n'en a pas.
pub fn export(part: &Part, lang: Lang) -> Result<String> {
    let mut score = xml::parse(&part.xml)?;
    score.walk_mut(&mut |e| match e.name.as_str() {
        "note" => e.remove_attr("id"),
        "measure" => e.remove_attr("source-number"),
        _ => {}
    });
    score.retain(|e| {
        ![
            "credit",
            "work",
            "movement-title",
            "movement-number",
            "identification",
        ]
        .contains(&e.name.as_str())
    });
    let mut identification = Element::new("identification");
    for (kind, name) in [("composer", &part.composer), ("arranger", &part.arranger)] {
        if !name.is_empty() {
            let mut creator = Element::with_text("creator", name.as_str());
            creator.set_attr("type", kind);
            identification.push(creator);
        }
    }
    let mut encoding = Element::new("encoding");
    encoding.push(Element::with_text("software", "Chantepart"));
    identification.push(encoding);
    let after = ["defaults", "part-list", "part"];
    if !part.title.is_empty() {
        let mut work = Element::new("work");
        work.push(Element::with_text("work-title", part.title.as_str()));
        score.insert_before(&after, work);
    }
    score.insert_before(&after, identification);
    if let Some(list) = score.child_mut("part-list")
        && let Some(own) = list.child_mut("score-part")
    {
        let name = if part.label.is_empty() {
            match lang {
                Lang::Fr => "Partie",
                Lang::En => "Part",
            }
        } else {
            &part.label
        };
        own.set_text_of("part-name", name);
        own.remove("part-abbreviation");
    }
    Ok(score.to_document())
}

impl Sheet {
    pub fn save(&self, path: &Path) -> Result<()> {
        let bad = |e: &dyn std::fmt::Display| Error::Project(Text::raw(e));
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let packed = options.compression_method(zip::CompressionMethod::Deflated);
        let stored = options.compression_method(zip::CompressionMethod::Stored);
        let data = serde_json::to_vec(&Saved {
            version: VERSION,
            parts: self.parts.clone(),
            pages: self.pages.len(),
            settings: self.settings.clone(),
        })
        .map_err(|e| bad(&e))?;
        let summary = serde_json::to_vec(&Summary::of(&self.parts)).map_err(|e| bad(&e))?;
        for (name, data) in [(SUMMARY, &summary), (DATA, &data)] {
            zip.start_file(name, packed).map_err(|e| bad(&e))?;
            zip.write_all(data).map_err(|e| bad(&e))?;
        }
        for (i, page) in self.pages.iter().enumerate() {
            zip.start_file(format!("pages/{i}.jpg"), stored)
                .map_err(|e| bad(&e))?;
            zip.write_all(page).map_err(|e| bad(&e))?;
        }
        let bytes = zip.finish().map_err(|e| bad(&e))?.into_inner();
        write_atomic(path, &bytes)
    }

    /// Lit une partition enregistrée en bref, sans ses pages. Rend rien si ce projet est celui
    /// d'un morceau.
    pub fn summary(path: &Path) -> Result<Option<Summary>> {
        let file = std::fs::File::open(path).map_err(|e| Error::file(path, e))?;
        let Ok(mut archive) = zip::ZipArchive::new(file) else {
            return Ok(None);
        };
        let Ok(entry) = archive.by_name(SUMMARY) else {
            return Ok(Self::load(path)?.map(|sheet| Summary::of(&sheet.parts)));
        };
        let mut data = Vec::new();
        entry
            .take(MAX_SUMMARY)
            .read_to_end(&mut data)
            .map_err(|e| Error::file(path, e))?;
        Ok(serde_json::from_slice(&data).ok())
    }

    /// Ouvre une partition enregistrée. Rend rien si ce projet est celui d'un morceau.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        let bad = |e: &dyn std::fmt::Display| Error::Project(Text::raw(e));
        let file = std::fs::File::open(path).map_err(|e| Error::file(path, e))?;
        let Ok(mut archive) = zip::ZipArchive::new(file) else {
            return Ok(None);
        };
        let mut left = MAX_TOTAL;
        let mut member = |name: &str| -> Result<Vec<u8>> {
            let entry = archive.by_name(name).map_err(|e| bad(&e))?;
            let mut out = Vec::new();
            entry
                .take(left + 1)
                .read_to_end(&mut out)
                .map_err(|e| bad(&e))?;
            left = left.checked_sub(out.len() as u64).ok_or_else(|| {
                Error::Project(text!("fichier trop volumineux", "file too large"))
            })?;
            Ok(out)
        };
        let Ok(data) = member(DATA) else {
            return Ok(None);
        };
        let saved: Saved = serde_json::from_slice(&data).map_err(|e| bad(&e))?;
        if saved.version > VERSION {
            return Err(Error::Project(text!(
                "il a été créé avec une version plus récente de Chantepart",
                "it was created with a newer version of Chantepart"
            )));
        }
        if saved.parts.is_empty() || saved.parts.len() > 200 || saved.pages > MAX_PAGES {
            return Err(Error::Project(text!(
                "la partition est incohérente",
                "the score does not make sense"
            )));
        }
        let pages = (0..saved.pages)
            .map(|i| member(&format!("pages/{i}.jpg")))
            .collect::<Result<Vec<_>>>()?;
        for part in &saved.parts {
            xml::parse(&part.xml)?;
            if part.pages.iter().any(|p| *p >= pages.len()) {
                return Err(Error::Project(text!(
                    "la partition est incohérente",
                    "the score does not make sense"
                )));
            }
        }
        Ok(Some(Self {
            parts: saved.parts,
            pages,
            notices: Vec::new(),
            settings: saved.settings,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locate::tests::{SHEET, project};
    use crate::music::tests::{START, note, score};

    fn cleaned(pages: usize) -> Cleaned {
        Cleaned {
            pages: (0..pages)
                .map(|index| clean::Page {
                    index,
                    bent: false,
                    image: image::GrayImage::new(1, 1),
                    other: image::GrayImage::new(1, 1),
                    preview: vec![index as u8],
                })
                .collect(),
            skipped: vec![2],
            unread: Vec::new(),
        }
    }

    fn two_bars() -> Element {
        let first = format!("{START}{}", note("C5", 8));
        score(&[&first, &note("D5", 4)])
    }

    fn reading(score: &Element) -> Reading {
        Reading {
            movements: vec![score.to_document().into_bytes()],
            project: Some(project(SHEET)),
            ..Reading::default()
        }
    }

    fn understood(
        reading: &Reading,
        cleaned: Cleaned,
        title: Option<&str>,
        file: &str,
    ) -> Result<Sheet> {
        let (score, whole) = assemble(reading)?.unwrap();
        understand(score, whole, &Places::of(reading), cleaned, title, file)
    }

    #[test]
    fn relit_les_pages_douteuses() {
        let page = |n: &str| format!("<print new-page=\"yes\"/>{n}");
        let whole = |n: &str| note(n, 8);
        let first = format!("{START}{}", whole("C5"));
        let second = page(&whole("E5"));
        let measures = |wrong: &str| -> Element {
            score(&[
                &first,
                &whole("D5"),
                &second,
                wrong,
                &whole("G5"),
                &whole("A5"),
            ])
        };
        let mut read = measures(&note("F5", 4));
        assert_eq!(doubtful_pages(&read, 2), [1]);
        assert!(doubtful_pages(&read, 3).is_empty());
        // La seconde lecture ne porte que sur la page 2.
        let start = format!("{START}{}", whole("E5"));
        let again = score(&[&start, &whole("F5"), &whole("G5"), &whole("A5")]);
        lend_pages(&mut read, &[0, 4], &again, &[4]);
        assert!(doubtful_pages(&read, 2).is_empty());
        assert_eq!(read, measures(&whole("F5")));
    }

    #[test]
    fn de_la_lecture_a_la_partie() {
        let sheet = understood(&reading(&two_bars()), cleaned(1), None, "ma_marche.pdf").unwrap();
        let part = &sheet.parts[0];
        assert_eq!(part.title, "Marche étoiles");
        assert_eq!(part.composer, "J. Martin");
        assert_eq!(part.instrument.as_deref(), Some("trompette-sib"));
        assert_eq!(part.frames.len(), 2);
        assert_eq!(part.pages, [0]);
        assert!(part.xml.contains("id=\"note-2\"") && part.xml.contains("source-number=\"2\""));
        assert!(sheet.notices[0].fr.contains("page 3"));
    }

    #[test]
    fn compte_les_mesures_de_silence() {
        let first = format!("{START}{}", note("C5", 8));
        // Le nombre 8 est écrit au-dessus de cette mesure, que le moteur a laissée vide.
        let read = reading(&score(&[&first, ""]));
        let sheet = understood(&read, cleaned(1), None, "a.pdf").unwrap();
        let part = &sheet.parts[0];
        assert_eq!(part.xml.matches("measure=\"yes\"").count(), 8);
        assert!(part.issues.is_empty(), "{:?}", part.issues);
        // Toutes montrent la même mesure de l'original.
        assert_eq!(part.frames.len(), 9);
        assert_eq!(
            (part.frames[8].measure, part.frames[8].x),
            (9, part.frames[1].x)
        );
    }

    #[test]
    fn sans_place_certaine_on_montre_toutes_les_pages() {
        let sheet = understood(&reading(&two_bars()), cleaned(2), Some("Titre"), "x.pdf").unwrap();
        assert_eq!(sheet.parts[0].title, "Titre");
        assert_eq!(sheet.parts[0].pages, [0, 1]);
        assert!(sheet.parts[0].frames.is_empty());
    }

    #[test]
    fn rien_a_lire() {
        let silent = score(&[&(START.to_owned() + &note("r", 8))]);
        assert!(understood(&reading(&silent), cleaned(1), None, "x").is_err());
        assert!(assemble(&Reading::default()).unwrap().is_none());
    }

    /// Un faux moteur, qui rend à chaque lancement les fichiers du suivant de ces dossiers. Un
    /// fichier « echec » le fait échouer, comme quand une page l'a arrêté.
    #[cfg(unix)]
    fn fake_engine(dir: &Path, runs: &[&[(&str, &[u8])]]) -> Engine {
        use std::os::unix::fs::PermissionsExt;
        for (i, files) in runs.iter().enumerate() {
            let run = dir.join("rendu").join(i.to_string());
            std::fs::create_dir_all(&run).unwrap();
            for (name, data) in *files {
                std::fs::write(run.join(name), data).unwrap();
            }
        }
        let java = dir.join("audiveris-5.11.0/runtime/bin/java");
        std::fs::create_dir_all(java.parent().unwrap()).unwrap();
        let script = "#!/bin/sh\n\
            n=$(cat compte 2>/dev/null || echo 0); echo $((n + 1)) > compte\n\
            cp ../rendu/$n/* sortie/\n\
            [ -f sortie/echec ] || exit 0\n\
            rm sortie/echec\n\
            echo 'WARN  [pages#2]  Book 2044 | Error processing stub java.lang.Oups: rien'\n\
            echo 'WARN  []  Main 307  | Exit forced. Failure'\n\
            exit 1\n";
        std::fs::write(&java, script).unwrap();
        std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
        Engine::new(dir)
    }

    /// Une page d'une mesure par note.
    fn pages(notes: &[&str]) -> Vec<u8> {
        let measures: Vec<String> = notes
            .iter()
            .enumerate()
            .map(|(i, n)| match i {
                0 => format!("{START}{}", note(n, 8)),
                _ => format!("<print new-page=\"yes\"/>{}", note(n, 8)),
            })
            .collect();
        let measures: Vec<&str> = measures.iter().map(String::as_str).collect();
        score(&measures).to_document().into_bytes()
    }

    #[cfg(unix)]
    fn read_with(runs: &[&[(&str, &[u8])]], count: usize) -> Result<(Element, Places, Cleaned)> {
        let dir = tempfile::tempdir().unwrap();
        let engine = fake_engine(dir.path(), runs);
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut cleaned = cleaned(count);
        let job = Job::new(&|_, _| {}, &cancel);
        let (score, _, places) = read_pages(&mut cleaned, &engine, &job)?;
        Ok((score, places, cleaned))
    }

    #[cfg(unix)]
    fn played(score: &Element) -> Vec<i32> {
        let bars = music::bars(score.child("part").unwrap());
        let notes = bars.iter().flat_map(|b| &b.notes);
        notes.filter_map(|n| n.pitch).collect()
    }

    #[test]
    #[cfg(unix)]
    fn une_page_qui_resiste_est_relue_a_sa_place() {
        use crate::project::tests::project;
        let (broken, alone) = (project(&[true, false, true]), project(&[true]));
        let (score, places, cleaned) = read_with(
            &[
                &[("pages.omr", &broken), ("echec", b"")],
                &[("reste.mxl", &pages(&["C5", "E5"]))],
                &[("pages.omr", &alone), ("pages.mxl", &pages(&["D5"]))],
            ],
            3,
        )
        .unwrap();
        assert_eq!(played(&score), [72, 74, 76]);
        assert_eq!(split::page_ranges(&score), [0..1, 1..2, 2..3]);
        assert_eq!(places.first.len(), 3);
        assert!(places.again.is_empty() && cleaned.unread.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn une_page_illisible_n_empeche_pas_de_lire_les_autres() {
        use crate::project::tests::project;
        let (score, places, cleaned) = read_with(
            &[
                &[
                    ("pages.omr", &project(&[true, false, true])),
                    ("echec", b""),
                ],
                &[("reste.mxl", &pages(&["C5", "E5"]))],
                &[("pages.omr", &project(&[false])), ("echec", b"")],
            ],
            3,
        )
        .unwrap();
        assert_eq!(played(&score), [72, 76]);
        assert_eq!(places.first.keys().collect::<Vec<_>>(), [&0, &1]);
        assert_eq!(cleaned.unread, [1]);
        let kept: Vec<usize> = cleaned.pages.iter().map(|p| p.index).collect();
        assert_eq!(kept, [0, 2]);
        assert!(left_out(&cleaned)[1].fr.contains("déchiffrer la page 2"));
    }

    #[test]
    #[cfg(unix)]
    fn explique_pourquoi_rien_n_est_lu() {
        let failed: &[(&str, &[u8])] = &[("echec", b"")];
        let error = read_with(&[failed, failed], 1).err().unwrap().to_string();
        assert!(error.contains("java.lang.Oups"), "{error}");
        assert!(!error.contains("Exit forced") && !error.contains("Book 2044"));
    }

    #[test]
    #[cfg(unix)]
    fn la_seconde_lecture_peut_suffire() {
        let (score, _, cleaned) =
            read_with(&[&[("echec", b"")], &[("pages.mxl", &pages(&["G4"]))]], 1).unwrap();
        assert_eq!(played(&score), [67]);
        assert!(cleaned.unread.is_empty());
    }

    #[test]
    fn importe_transpose_et_exporte() {
        let sheet = import(two_bars().to_document().as_bytes(), "a.musicxml").unwrap();
        let mut part = sheet.parts[0].clone();
        assert!(part.issues.is_empty() && sheet.pages.is_empty());
        part.xml = rewrite(&part.xml, "trompette-sib", "saxophone-alto", -1).unwrap();
        assert!(part.xml.contains("<step>G</step><octave>4</octave>"));
        // Les identifiants survivent : la sélection reste en place.
        assert!(part.xml.contains("id=\"note-1\""));
        part.title = "Été & fanfare".into();
        part.composer = "J. Martin".into();
        part.label = "Saxophone alto 1".into();
        let text = export(&part, Lang::Fr).unwrap();
        assert!(!text.contains("note-1") && !text.contains("source-number"));
        assert!(text.contains("Été &amp; fanfare") && text.contains("type=\"composer\""));
        let back = import(text.as_bytes(), "b.musicxml").unwrap();
        assert_eq!(back.parts[0].title, "Été & fanfare");
        assert_eq!(back.parts[0].composer, "J. Martin");
        assert_eq!(back.parts[0].desk, Some(1));
        assert!(rewrite(&part.xml, "trompette-sib", "inconnu", 0).is_err());
    }

    #[test]
    fn remplace_une_partie_corrigee_ailleurs() {
        let mut part = import(two_bars().to_document().as_bytes(), "a.xml")
            .unwrap()
            .parts
            .remove(0);
        part.title = "Marche".into();
        part.label = "Clarinette 2".into();
        part.instrument = Some("clarinette-sib".into());
        part.desk = Some(2);
        part.pages = vec![3];
        part.frames = vec![Frame {
            measure: 1,
            page: 0,
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }];
        let first = format!("{START}{}", note("E5", 8));
        let fixed = score(&[&first, &note("F5", 8)]).to_document();
        let new = replace(&part, fixed.as_bytes(), "corrige.musicxml").unwrap();
        assert!(new.xml.contains("<step>E</step>") && new.issues.is_empty());
        assert_eq!((&new.title, &new.label), (&part.title, &part.label));
        assert_eq!((&new.pages, &new.frames), (&part.pages, &part.frames));
        // Avec une mesure de plus, on ne sait plus où elles sont sur l'original.
        let longer = score(&[&first, &note("F5", 8), &note("G5", 8)]).to_document();
        assert!(
            replace(&part, longer.as_bytes(), "b.xml")
                .unwrap()
                .frames
                .is_empty()
        );
        assert!(replace(&part, b"rien", "c.xml").is_err());
    }

    #[test]
    fn enregistre_et_rouvre() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.chantepart");
        let mut sheet = import(two_bars().to_document().as_bytes(), "a.xml").unwrap();
        sheet.pages = vec![vec![1, 2, 3], vec![4]];
        sheet.parts[0].pages = vec![1];
        sheet.save(&path).unwrap();
        let back = Sheet::load(&path).unwrap().unwrap();
        assert_eq!(back.parts, sheet.parts);
        assert_eq!(back.pages, sheet.pages);
        // Un renvoi vers une page absente est refusé.
        sheet.parts[0].pages = vec![9];
        sheet.save(&path).unwrap();
        assert!(Sheet::load(&path).is_err());
        std::fs::write(&path, "{}").unwrap();
        assert!(Sheet::load(&path).unwrap().is_none());
    }

    #[test]
    fn retire_le_titre_repete() {
        let echo =
            "<direction><direction-type><words>Ma  Marche</words></direction-type></direction>";
        let first = format!("{START}{echo}{}", note("C5", 8));
        let sheet = import(score(&[&first]).to_document().as_bytes(), "ma_marche.xml").unwrap();
        assert!(!sheet.parts[0].xml.contains("<words>"));
    }
}
