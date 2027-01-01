//! Documents MusicXML : un petit arbre que l'on peut retoucher.
//!
//! La partition est gardée telle qu'elle a été lue. Chaque traitement ne touche qu'aux éléments
//! qui le concernent ; tout le reste (nuances, liaisons, textes…) traverse sans changement.

use std::io::{Cursor, Read};

use chantepart_core::{Error, Result, Text, text};

/// Taille d'un document décompressé. Une partie en fait moins d'un million d'octets.
const MAX_BYTES: u64 = 60 * 1024 * 1024;
const MAX_NODES: u32 = 6_000_000;
/// Une partition n'imbrique pas plus d'une dizaine d'éléments. Sans limite, un fichier fait exprès
/// épuiserait la pile du programme.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn with_text(name: &str, text: impl Into<String>) -> Self {
        let mut out = Self::new(name);
        out.children.push(Node::Text(text.into()));
        out
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attributes.iter_mut().find(|(n, _)| n == name) {
            Some(found) => found.1 = value,
            None => self.attributes.push((name.into(), value)),
        }
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attributes.retain(|(n, _)| n != name);
    }

    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Self> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Self> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl DoubleEndedIterator<Item = &'a Self> {
        self.elements().filter(move |e| e.name == name)
    }

    pub fn all_mut<'a>(
        &'a mut self,
        name: &'a str,
    ) -> impl DoubleEndedIterator<Item = &'a mut Self> {
        self.elements_mut().filter(move |e| e.name == name)
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.elements().find(|e| e.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Self> {
        self.elements_mut().find(|e| e.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.child(name).is_some()
    }

    /// Descendant désigné par ses parents successifs.
    pub fn find(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |at, name| at.child(name))
    }

    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|n| match n {
                Node::Text(t) => Some(t.as_str()),
                Node::Element(_) => None,
            })
            .collect::<String>()
            .trim()
            .to_owned()
    }

    /// Texte d'un enfant, s'il existe et n'est pas vide.
    pub fn text_of(&self, name: &str) -> Option<String> {
        self.child(name).map(Self::text).filter(|t| !t.is_empty())
    }

    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.child(name)?.text().parse().ok()
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.children = vec![Node::Text(text.into())];
    }

    /// Change le texte d'un enfant existant.
    pub fn set_text_of(&mut self, name: &str, text: impl Into<String>) {
        if let Some(child) = self.child_mut(name) {
            child.set_text(text);
        }
    }

    pub fn push(&mut self, child: Self) {
        self.children.push(Node::Element(child));
    }

    /// Ajoute un enfant avant le premier de ceux nommés, ou à la fin.
    pub fn insert_before(&mut self, names: &[&str], child: Self) {
        let place = self
            .children
            .iter()
            .position(|n| matches!(n, Node::Element(e) if names.contains(&e.name.as_str())))
            .unwrap_or(self.children.len());
        self.children.insert(place, Node::Element(child));
    }

    /// Ne garde que les enfants voulus ; les textes restent.
    pub fn retain(&mut self, mut keep: impl FnMut(&Self) -> bool) {
        self.children.retain(|n| match n {
            Node::Element(e) => keep(e),
            Node::Text(_) => true,
        });
    }

    pub fn remove(&mut self, name: &str) {
        self.retain(|e| e.name != name);
    }

    /// Visite l'élément et tous ses descendants.
    pub fn walk(&self, visit: &mut impl FnMut(&Self)) {
        visit(self);
        for child in self.elements() {
            child.walk(visit);
        }
    }

    pub fn walk_mut(&mut self, visit: &mut impl FnMut(&mut Self)) {
        visit(self);
        for child in self.elements_mut() {
            child.walk_mut(visit);
        }
    }

    pub fn to_document(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n",
        );
        self.write(&mut out);
        out.push('\n');
        out
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attributes {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape(out, value);
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for child in &self.children {
            match child {
                Node::Element(e) => e.write(out),
                Node::Text(t) => escape(out, t),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

/// Refus d'un fichier. `detail` vient d'une bibliothèque.
fn unreadable(detail: impl std::fmt::Display) -> Error {
    refused(Text::raw(detail))
}

fn refused(Text { fr, en }: Text) -> Error {
    Error::Sheet(Text {
        fr: format!(
            "Ce fichier MusicXML est illisible ({fr}). Exportez-le depuis MuseScore au format \
             MusicXML."
        ),
        en: format!(
            "This MusicXML file cannot be read ({en}). Export it from MuseScore in MusicXML format."
        ),
    })
}

/// Lit un document MusicXML, en clair ou compressé (`.mxl`).
pub fn read(data: &[u8]) -> Result<Element> {
    let plain;
    let data = if data.starts_with(b"PK\x03\x04") {
        plain = open_mxl(data)?;
        &plain
    } else {
        data
    };
    let text = decode(data)?;
    parse(&text)
}

pub fn parse(text: &str) -> Result<Element> {
    let options = roxmltree::ParsingOptions {
        // Les documents MusicXML annoncent leur DTD ; elle n'est jamais chargée.
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options).map_err(unreadable)?;
    let root = document.root_element();
    match root.tag_name().name() {
        "score-partwise" => convert(root, 0),
        "score-timewise" => Err(Error::Sheet(text!(
            "Ce fichier MusicXML est rangé par mesure (score-timewise). Ouvrez-le dans MuseScore, \
             puis exportez-le de nouveau.",
            "This MusicXML file is ordered by measure (score-timewise). Open it in MuseScore, then \
             export it again."
        ))),
        _ => Err(refused(text!(
            "ce n'est pas une partition",
            "it is not a score"
        ))),
    }
}

/// Ramène dans ses bornes un nombre absurde, venu d'un fichier abîmé : il ferait déborder les calculs.
fn bounded(name: &str, text: &str) -> Option<String> {
    let (low, high) = match name {
        "octave" | "display-octave" => (0.0, 9.0),
        "alter" => (-3.0, 3.0),
        "fifths" => (-7.0, 7.0),
        "duration" => (0.0, 1e8),
        "divisions" => (1.0, 1e6),
        _ => return None,
    };
    let value: f64 = text.trim().parse().ok()?;
    let value = if value.is_nan() { 0.0 } else { value };
    (!(low..=high).contains(&value)).then(|| value.clamp(low, high).to_string())
}

fn convert(node: roxmltree::Node, depth: usize) -> Result<Element> {
    if depth > MAX_DEPTH {
        return Err(refused(text!(
            "trop d'éléments imbriqués",
            "too many nested elements"
        )));
    }
    // Les blancs de mise en forme, entre deux éléments, ne servent à rien.
    let has_elements = node.children().any(|c| c.is_element());
    Ok(Element {
        name: node.tag_name().name().to_owned(),
        attributes: node
            .attributes()
            .map(|a| {
                let name = match a.namespace() {
                    Some("http://www.w3.org/XML/1998/namespace") => format!("xml:{}", a.name()),
                    _ => a.name().to_owned(),
                };
                (name, a.value().to_owned())
            })
            .collect(),
        children: node
            .children()
            .filter_map(|child| {
                if child.is_element() {
                    Some(convert(child, depth + 1).map(Node::Element))
                } else if child.is_text() && !has_elements {
                    let text = child.text()?;
                    let text = bounded(node.tag_name().name(), text).unwrap_or(text.to_owned());
                    Some(Ok(Node::Text(text)))
                } else {
                    None
                }
            })
            .collect::<Result<_>>()?,
    })
}

fn decode(data: &[u8]) -> Result<String> {
    match data {
        [0xff, 0xfe, rest @ ..] => Ok(utf16(rest, u16::from_le_bytes)),
        [0xfe, 0xff, rest @ ..] => Ok(utf16(rest, u16::from_be_bytes)),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).map_err(unreadable),
        _ => String::from_utf8(data.to_vec()).map_err(unreadable),
    }
}

fn utf16(data: &[u8], join: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| join(*c)).collect();
    String::from_utf16_lossy(&units)
}

/// Document d'une archive `.mxl` : celui que désigne `META-INF/container.xml`.
fn open_mxl(data: &[u8]) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(unreadable)?;
    let mut member = |name: &str| contents(archive.by_name(name).map_err(unreadable)?);
    let named = member("META-INF/container.xml").ok().and_then(|c| {
        let text = String::from_utf8(c).ok()?;
        let document = roxmltree::Document::parse(&text).ok()?;
        document
            .descendants()
            .find(|n| n.tag_name().name() == "rootfile")
            .and_then(|n| n.attribute("full-path"))
            .map(str::to_owned)
    });
    if let Some(name) = named {
        return member(&name);
    }
    let index = (0..archive.len())
        .find(|i| {
            archive
                .name_for_index(*i)
                .and_then(|n| n.ok())
                .is_some_and(|n| {
                    !n.starts_with("META-INF/") && (n.ends_with(".xml") || n.ends_with(".musicxml"))
                })
        })
        .ok_or_else(|| refused(text!("archive sans partition", "no score in the archive")))?;
    contents(archive.by_index(index).map_err(unreadable)?)
}

/// Contenu d'un membre d'archive, sans jamais dépasser une taille raisonnable.
fn contents(member: impl Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    member
        .take(MAX_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(unreadable)?;
    if out.len() as u64 > MAX_BYTES {
        return Err(Error::Sheet(text!(
            "Ce fichier MusicXML est trop volumineux.",
            "This MusicXML file is too large."
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const SCORE: &str = r#"<?xml version="1.0"?>
<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://x/partwise.dtd">
<score-partwise version="4.0">
  <work><work-title>Trois &lt;p'tits&gt; &amp; tours</work-title></work>
  <part id="P1"><measure number="1"><note><rest/><duration>4</duration></note></measure></part>
</score-partwise>"#;

    #[test]
    fn aller_retour() {
        let score = parse(SCORE).unwrap();
        assert_eq!(
            score.find(&["work", "work-title"]).unwrap().text(),
            "Trois <p'tits> & tours"
        );
        let note = score.find(&["part", "measure", "note"]).unwrap();
        assert_eq!(note.number::<i32>("duration"), Some(4));
        assert!(note.has("rest") && !note.has("chord"));
        assert_eq!(parse(&score.to_document()).unwrap(), score);
    }

    #[test]
    fn refuse_une_imbrication_sans_fin() {
        let deep = |n: usize| {
            format!(
                "<score-partwise>{}{}</score-partwise>",
                "<a>".repeat(n),
                "</a>".repeat(n)
            )
        };
        assert!(parse(&deep(20)).is_ok());
        assert!(parse(&deep(200_000)).is_err());
    }

    #[test]
    fn ramene_les_nombres_absurdes() {
        let read = |name: &str, text: &str| {
            let score = format!("<score-partwise><{name}>{text}</{name}></score-partwise>");
            parse(&score).unwrap().child(name).unwrap().text()
        };
        for (name, text, wanted) in [
            ("alter", "999999999", "3"),
            ("alter", "-0.5", "-0.5"),
            ("octave", "-2147483648", "0"),
            ("fifths", "12", "7"),
            ("duration", "9223372036854775807", "100000000"),
            ("divisions", "0", "1"),
            ("words", "999999999", "999999999"),
        ] {
            assert_eq!(read(name, text), wanted, "{name}");
        }
    }

    #[test]
    fn retouches() {
        let mut note = Element::new("note");
        note.push(Element::with_text("duration", "4"));
        note.push(Element::with_text("type", "quarter"));
        note.insert_before(&["duration"], Element::new("chord"));
        note.set_text_of("type", "half");
        note.set_attr("id", "n1");
        note.set_attr("id", "n2");
        let names: Vec<_> = note.elements().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["chord", "duration", "type"]);
        assert_eq!(note.text_of("type").as_deref(), Some("half"));
        assert_eq!(note.attributes.len(), 1);
        note.remove("chord");
        assert!(!note.has("chord"));
    }

    fn mxl(container: Option<&str>, files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let container = container.map(|c| {
            format!("<container><rootfiles><rootfile full-path=\"{c}\"/></rootfiles></container>")
        });
        if let Some(text) = &container {
            zip.start_file("META-INF/container.xml", options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        for (name, content) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn ouvre_les_archives() {
        let files = [("autre.xml", "<x/>"), ("partie.musicxml", SCORE)];
        let score = parse(SCORE).unwrap();
        assert_eq!(read(&mxl(Some("partie.musicxml"), &files)).unwrap(), score);
        assert_eq!(read(&mxl(None, &files[1..])).unwrap(), score);
        assert!(read(&mxl(Some("absent.xml"), &files)).is_err());
        assert!(read(&mxl(None, &[])).is_err());
    }

    #[test]
    fn refuse_ce_qui_n_est_pas_une_partition() {
        for text in [
            "",
            "bonjour",
            "<html/>",
            "<score-timewise/>",
            "<score-partwise>",
        ] {
            assert!(read(text.as_bytes()).is_err(), "{text}");
        }
        // Une entité externe n'est jamais suivie, une bombe est refusée.
        let bomb = r#"<!DOCTYPE a [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;">]><score-partwise>&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;</score-partwise>"#;
        let expanded = parse(bomb).map(|s| s.text().len()).unwrap_or(0);
        assert!(expanded <= 100_000);
        let external = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/passwd">]><score-partwise>&x;</score-partwise>"#;
        assert!(
            parse(external)
                .map(|s| s.text())
                .unwrap_or_default()
                .is_empty()
        );
    }
}
