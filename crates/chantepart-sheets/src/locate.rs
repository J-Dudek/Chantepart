//! Ce que le projet du moteur sait de la place des choses sur l'original : les mesures, pour
//! montrer celle qui pose question, et les textes, pour lire l'en-tête et les silences comptés.
//!
//! Sans correspondance certaine, aucune mesure n'est montrée : mieux vaut cela qu'un cadre faux.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use serde::{Deserialize, Serialize};

const MAX_SHEET: u64 = 80 * 1024 * 1024;
/// Marge autour des portées, en interlignes : de quoi garder les notes hors portée.
const MARGIN: f32 = 2.0;

/// Cadre d'une mesure, en fractions de la page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// Rang de la mesure, à partir de 1.
    pub measure: usize,
    /// Rang de la page parmi celles de la partie, à partir de 0.
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    width: f32,
    height: f32,
    pitch: f32,
    systems: Vec<System>,
    /// Lignes de texte, puis chaque mot à part.
    lines: Vec<Printed>,
    words: Vec<Printed>,
    /// Silences d'une mesure et plus : centre, et nombre de mesures que vaut le signe.
    rests: Vec<(f32, f32, u32)>,
}

/// Texte imprimé, à sa place.
#[derive(Debug, Clone, PartialEq)]
pub struct Printed {
    pub text: String,
    /// Rôle deviné par le moteur (« Title », « CreatorComposer »…).
    pub role: String,
    /// Taille des caractères, en points de l'image.
    pub size: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Printed {
    fn centre(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Le même endroit que cet autre texte.
    pub fn over(&self, other: &Self) -> bool {
        let (x, y) = self.centre();
        (other.x..other.x + other.width).contains(&x)
            && (other.y..other.y + other.height).contains(&y)
    }

    /// Placé au bord droit, comme le sont les auteurs.
    pub fn on_the_right(&self, layout: &Layout) -> bool {
        self.x > layout.width * 0.55 && self.x + self.width > layout.width * 0.85
    }
}

impl Layout {
    /// Textes au-dessus de la première portée, et noms écrits devant elle.
    pub fn header(&self) -> impl Iterator<Item = &Printed> {
        let first = self.systems.first();
        let top = first.map_or(0.0, |s| {
            s.staves.iter().map(|s| s.1).fold(f32::MAX, f32::min)
        });
        let bottom = first.map_or(0.0, |s| s.staves.iter().map(|s| s.2).fold(0.0, f32::max));
        let left = first.and_then(|s| s.measures.first()).map_or(0.0, |m| m.0);
        self.lines.iter().filter(move |t| {
            let (_, y) = t.centre();
            y < top - self.pitch / 2.0 || (y < bottom && t.x + t.width < left + self.pitch)
        })
    }

    /// Nombre écrit au-dessus d'une mesure de silence, ou dedans : tant de mesures à compter.
    fn count_over(&self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Option<u32> {
        self.words.iter().find_map(|word| {
            let (x, y) = word.centre();
            let place = (x - left) / (right - left).max(1.0);
            // Un numéro de mesure est plus petit, et au début de la ligne.
            let counted = (0.25..0.8).contains(&place)
                && y > top - 5.0 * self.pitch
                && y < bottom
                && word.height > 1.3 * self.pitch;
            let digits: String = word
                .text
                .chars()
                .map(|c| match c {
                    'I' | 'l' | '|' => '1',
                    'O' | 'o' => '0',
                    c => c,
                })
                .collect();
            digits
                .parse()
                .ok()
                .filter(|n| counted && (2..=200).contains(n))
        })
    }
}

impl Layout {
    /// Mesures que valent les signes de silence d'une mesure : un pavé de deux interlignes en vaut
    /// quatre, un d'un interligne en vaut deux. Rien pour une simple pause.
    fn count_signs(&self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Option<u32> {
        let inside =
            |(x, y, _): &&(f32, f32, u32)| (left..right).contains(x) && (top..bottom).contains(y);
        let count = self.rests.iter().filter(inside).map(|r| r.2).sum();
        (count > 1).then_some(count)
    }
}

#[derive(Debug, Clone, PartialEq)]
struct System {
    /// Bords gauche et droit de chaque mesure.
    measures: Vec<(f32, f32)>,
    /// Rang de la partie, haut et bas de chaque portée.
    staves: Vec<(usize, f32, f32)>,
}

/// Lit la place des mesures de chaque page (à partir de 0). Une page illisible est ignorée.
pub fn layouts(project: &[u8]) -> BTreeMap<usize, Layout> {
    let mut out = BTreeMap::new();
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(project)) else {
        return out;
    };
    for number in 1..=archive.len() {
        let Ok(entry) = archive.by_name(&format!("sheet#{number}/sheet#{number}.xml")) else {
            continue;
        };
        let mut text = String::new();
        if entry.take(MAX_SHEET).read_to_string(&mut text).is_err() {
            continue;
        }
        if let Some(layout) = parse(&text) {
            out.insert(number - 1, layout);
        }
    }
    out
}

fn parse(text: &str) -> Option<Layout> {
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    let child = |node: roxmltree::Node<'_, '_>, name: &str| {
        node.children()
            .find(|c| c.has_tag_name(name))
            .map(|c| c.id())
    };
    let number =
        |node: roxmltree::Node, name: &str| -> Option<f32> { node.attribute(name)?.parse().ok() };
    let picture = document.get_node(child(root, "picture")?)?;
    let scale = document.get_node(child(root, "scale")?)?;
    let interline = document.get_node(child(scale, "interline")?)?;
    let mut systems = Vec::new();
    let all = root
        .children()
        .filter(|c| c.has_tag_name("page"))
        .flat_map(|p| p.children().filter(|c| c.has_tag_name("system")));
    for system in all {
        let measures = system
            .children()
            // Un changement annoncé en fin de ligne n'est pas une mesure.
            .filter(|c| c.has_tag_name("stack") && c.attribute("special") != Some("CAUTIONARY"))
            .map(|s| Some((number(s, "left")?, number(s, "right")?)))
            .collect::<Option<Vec<_>>>()?;
        let mut staves = Vec::new();
        for (rank, part) in system
            .children()
            .filter(|c| c.has_tag_name("part"))
            .enumerate()
        {
            let rank = part
                .attribute("id")
                .and_then(|i| i.parse().ok())
                .unwrap_or(rank + 1);
            for staff in part.children().filter(|c| c.has_tag_name("staff")) {
                let heights: Vec<f32> = staff
                    .children()
                    .filter(|c| c.has_tag_name("lines"))
                    .flat_map(|l| l.descendants().filter(|c| c.has_tag_name("point")))
                    .filter_map(|p| number(p, "y"))
                    .collect();
                let top = heights.iter().copied().reduce(f32::min)?;
                let bottom = heights.iter().copied().reduce(f32::max)?;
                staves.push((rank, top, bottom));
            }
        }
        if staves.is_empty() {
            return None;
        }
        systems.push(System { measures, staves });
    }
    let (lines, words) = texts(root);
    let rests = root.descendants().filter(|n| n.has_tag_name("rest"));
    let rests = rests.filter_map(|rest| {
        let bars = match rest.attribute("shape")? {
            "LONG_REST" => 4,
            "BREVE_REST" => 2,
            "WHOLE_REST" => 1,
            _ => return None,
        };
        let bounds = document.get_node(child(rest, "bounds")?)?;
        let middle = |from, size| Some(number(bounds, from)? + number(bounds, size)? / 2.0);
        Some((middle("x", "w")?, middle("y", "h")?, bars))
    });
    Some(Layout {
        width: number(picture, "width")?,
        height: number(picture, "height")?,
        pitch: number(interline, "main")?,
        systems,
        lines,
        words,
        rests: rests.collect(),
    })
}

/// Lignes de texte et mots, chacun à sa place.
fn texts(root: roxmltree::Node) -> (Vec<Printed>, Vec<Printed>) {
    let read = |node: roxmltree::Node, text: &str| -> Option<Printed> {
        let bounds = node.children().find(|c| c.has_tag_name("bounds"))?;
        let number = |name: &str| -> Option<f32> { bounds.attribute(name)?.parse().ok() };
        // La police se lit « BIS-36 » : gras, italique, à empattements, 36 points.
        let size = node.attribute("font").and_then(|f| f.rsplit('-').next());
        Some(Printed {
            text: text.to_owned(),
            role: node.attribute("role").unwrap_or_default().to_owned(),
            size: size.and_then(|s| s.parse().ok()).unwrap_or(0.0),
            x: number("x")?,
            y: number("y")?,
            width: number("w")?,
            height: number("h")?,
        })
    };
    let mut words: Vec<Printed> = root
        .descendants()
        .filter(|n| n.has_tag_name("word"))
        .filter_map(|n| read(n, n.attribute("value")?))
        .collect();
    words.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut lines: Vec<Printed> = root
        .descendants()
        .filter(|n| n.has_tag_name("sentence"))
        .filter_map(|n| read(n, ""))
        .collect();
    for line in &mut lines {
        let inside: Vec<&str> = words
            .iter()
            .filter(|w| {
                let (x, y) = w.centre();
                x >= line.x && x <= line.x + line.width && y >= line.y && y <= line.y + line.height
            })
            .map(|w| w.text.as_str())
            .collect();
        line.text = tidy(&inside.join(" "));
    }
    lines.retain(|l| !l.text.is_empty());
    (lines, words)
}

/// Corrige ce que la reconnaissance du texte confond toujours : les ligatures, l'espace après
/// une apostrophe, et le « l » qui est un « I » au milieu de capitales.
fn tidy(text: &str) -> String {
    let text = text
        .replace('ﬁ', "fi")
        .replace('ﬂ', "fl")
        .replace("’ ", "’");
    let words: Vec<String> = text
        .split(' ')
        .map(|word| {
            let capitals = word.chars().filter(|c| c.is_uppercase()).count();
            let small = word.chars().any(|c| c.is_lowercase() && c != 'l');
            if capitals > 0 && !small && word.chars().count() > 1 {
                word.replace('l', "I")
            } else {
                word.to_owned()
            }
        })
        .collect();
    words.join(" ")
}

/// Mesures à compter, pour chaque mesure imprimée d'une partie, dans le même ordre que les
/// cadres. `again` vient d'une seconde lecture des mêmes pages.
pub fn counts(
    layouts: &BTreeMap<usize, Layout>,
    again: &BTreeMap<usize, Layout>,
    sheets: &[usize],
) -> Vec<Option<u32>> {
    let mut out = Vec::new();
    for sheet in sheets {
        let Some(layout) = layouts.get(sheet) else {
            return Vec::new();
        };
        for system in &layout.systems {
            let top = system.staves.iter().map(|s| s.1).fold(f32::MAX, f32::min);
            let bottom = system.staves.iter().map(|s| s.2).fold(0.0, f32::max);
            for place in &system.measures {
                // Le nombre d'abord ; s'il échappe à la lecture, le signe le dit aussi.
                let seen = || [Some(layout), again.get(sheet)].into_iter().flatten();
                let number = seen().find_map(|l| l.count_over(*place, (top, bottom)));
                let signs = || seen().find_map(|l| l.count_signs(*place, (top, bottom)));
                out.push(number.or_else(signs));
            }
        }
    }
    out
}

/// Cadre les mesures d'une partie. `sheets` donne ses pages, `rank` ses portées dans un
/// conducteur, `count` le nombre de mesures qu'on lui connaît.
pub fn frames(
    layouts: &BTreeMap<usize, Layout>,
    sheets: &[usize],
    rank: Option<usize>,
    count: usize,
) -> Vec<Frame> {
    let mut out = Vec::new();
    for (page, sheet) in sheets.iter().enumerate() {
        let Some(layout) = layouts.get(sheet) else {
            return Vec::new();
        };
        let margin = MARGIN * layout.pitch;
        for system in &layout.systems {
            let own: Vec<_> = system.staves.iter().filter(|s| Some(s.0) == rank).collect();
            let staves = if own.is_empty() {
                system.staves.iter().collect()
            } else {
                own
            };
            let top = staves.iter().map(|s| s.1).fold(f32::MAX, f32::min) - margin;
            let bottom = staves.iter().map(|s| s.2).fold(0.0, f32::max) + margin;
            let (top, bottom) = (top.max(0.0), bottom.min(layout.height));
            for (left, right) in &system.measures {
                let (left, right) = (left.max(0.0), right.min(layout.width));
                out.push(Frame {
                    measure: out.len() + 1,
                    page,
                    x: left / layout.width,
                    y: top / layout.height,
                    width: (right - left).max(0.0) / layout.width,
                    height: (bottom - top) / layout.height,
                });
            }
        }
    }
    if out.len() == count { out } else { Vec::new() }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn archive<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    pub fn project(sheet: &str) -> Vec<u8> {
        archive([("sheet#1/sheet#1.xml", sheet)])
    }

    pub const SHEET: &str = r#"<sheet><picture width="1000" height="2000"/><scale><interline min="19" main="20" max="21"/></scale>
      <page id="1"><system id="1"><stack left="100" right="400"/><stack left="400" right="900"/><stack left="900" right="950" special="CAUTIONARY"/>
        <part id="1"><staff><lines><line><point x="0" y="200"/></line><line><point x="0" y="280"/></line></lines></staff></part>
        <part id="2"><staff><lines><line><point x="0" y="400"/></line><line><point x="0" y="480"/></line></lines></staff></part>
        <sig><inters>
          <sentence font="S-60" role="Direction"><bounds x="300" y="60" w="400" h="50"/></sentence>
          <word value="étoiles" font="S-60"><bounds x="520" y="60" w="180" h="50"/></word>
          <word value="Marche" font="S-58"><bounds x="300" y="60" w="200" h="50"/></word>
          <sentence font="S-36" role="PartName"><bounds x="5" y="220" w="80" h="36"/></sentence>
          <word value="Trompette" font="S-36"><bounds x="5" y="220" w="80" h="36"/></word>
          <sentence font="S-36" role="Direction"><bounds x="700" y="120" w="200" h="36"/></sentence>
          <word value="J. Martin" font="S-36"><bounds x="700" y="120" w="200" h="36"/></word>
          <word value="8" font="BS-58"><bounds x="630" y="150" w="30" h="40"/></word>
          <word value="6" font="S-30"><bounds x="410" y="165" w="15" h="22"/></word>
        </inters></sig>
      </system></page></sheet>"#;

    #[test]
    fn corrige_les_confusions_du_texte() {
        assert_eq!(tidy("MAM’ ZELLE ZlZl"), "MAM’ZELLE ZIZI");
        assert_eq!(tidy("ﬁlle de l’ été, Elle"), "fille de l’été, Elle");
    }

    #[test]
    fn lit_les_textes_a_leur_place() {
        let layouts = layouts(&project(SHEET));
        let header: Vec<_> = layouts[&0].header().collect();
        let texts: Vec<_> = header.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["Marche étoiles", "Trompette", "J. Martin"]);
        assert!(header[2].on_the_right(&layouts[&0]) && !header[0].on_the_right(&layouts[&0]));
        // Le 8 est au-dessus de la seconde mesure ; le 6 n'est qu'un numéro.
        let none = BTreeMap::new();
        assert_eq!(counts(&layouts, &none, &[0]), [None, Some(8)]);
        assert!(counts(&layouts, &none, &[1]).is_empty());

        // Sans le nombre, le signe suffit : ici deux pavés, soit 4 et 2 mesures.
        let sign = |shape: &str, x: u32| {
            format!(
                "<rest shape=\"{shape}\"><bounds x=\"{x}\" y=\"220\" w=\"10\" h=\"40\"/></rest>"
            )
        };
        let signs = sign("LONG_REST", 600) + &sign("BREVE_REST", 640) + &sign("WHOLE_REST", 200);
        let text = SHEET
            .replace("value=\"8\"", "value=\"tr\"")
            .replace("</inters>", &(signs + "</inters>"));
        let layouts = super::layouts(&project(&text));
        assert_eq!(counts(&layouts, &none, &[0]), [None, Some(6)]);
    }

    #[test]
    fn cadre_les_mesures() {
        let files = [
            ("sheet#1/sheet#1.xml", SHEET),
            ("sheet#2/sheet#2.xml", "<sheet/>"),
        ];
        let layouts = layouts(&archive(files));
        assert_eq!(layouts.len(), 1);
        let all = frames(&layouts, &[0], None, 2);
        assert_eq!((all[1].measure, all[1].page), (2, 0));
        assert!((all[1].x - 0.4).abs() < 1e-6 && (all[1].width - 0.5).abs() < 1e-6);
        assert!((all[0].y - 0.08).abs() < 1e-6 && (all[0].height - 0.18).abs() < 1e-6);
        // Le second instrument n'occupe que ses portées.
        let second = frames(&layouts, &[0], Some(2), 2);
        assert!((second[0].y - 0.18).abs() < 1e-6);
    }

    #[test]
    fn rien_plutot_qu_un_cadre_faux() {
        let layouts = layouts(&project(SHEET));
        assert!(frames(&layouts, &[0], None, 3).is_empty());
        assert!(frames(&layouts, &[0, 1], None, 2).is_empty());
        assert!(super::layouts(b"n'importe quoi").is_empty());
    }
}
