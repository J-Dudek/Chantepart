//! Assemblage des pages gravées (SVG) en un PDF vectoriel.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{Arc, LazyLock};

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, TextStr};
use svg2pdf::usvg::{self, ImageHrefResolver, fontdb, roxmltree};

use crate::{Error, Result, Text, text};

const MAX_PAGES: usize = 200;
const MAX_SVG: usize = 20 * 1024 * 1024;

/// Format de papier, en points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Paper {
    A4,
    /// Format courant en Amérique du Nord : 8,5 × 11 pouces.
    Letter,
    A5,
    /// Carton de lyre : A5 couché, en gros caractères.
    Lyre,
}

impl Paper {
    fn size(self) -> (f32, f32) {
        match self {
            Self::A4 => (595.28, 841.89),
            Self::Letter => (612.0, 792.0),
            Self::A5 => (419.53, 595.28),
            Self::Lyre => (595.28, 419.53),
        }
    }
}

static FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut db = fontdb::Database::new();
    // Polices embarquées : le PDF est identique sur toutes les machines.
    for font in [
        include_bytes!("../fonts/LiberationSerif-Regular.ttf").as_slice(),
        include_bytes!("../fonts/LiberationSerif-Bold.ttf").as_slice(),
        include_bytes!("../fonts/LiberationSerif-Italic.ttf").as_slice(),
        include_bytes!("../fonts/DejaVuSerif.ttf").as_slice(),
        include_bytes!("../fonts/Leipzig.ttf").as_slice(),
    ] {
        db.load_font_data(font.to_vec());
    }
    // Celles du système dépannent pour les autres écritures (titres en japonais…).
    db.load_system_fonts();
    db.set_serif_family("Liberation Serif");
    Arc::new(db)
});

/// Assemble des pages SVG en PDF. Les ressources externes sont ignorées.
pub fn export(pages: &[String], paper: Paper, title: &str) -> Result<Vec<u8>> {
    let bad = |e: &dyn std::fmt::Display| Error::Export(Text::raw(e));
    if pages.is_empty() || pages.len() > MAX_PAGES || pages.iter().any(|p| p.len() > MAX_SVG) {
        return Err(Error::Export(text!(
            "nombre ou taille de pages inattendus",
            "unexpected number or size of pages"
        )));
    }
    let options = usvg::Options {
        fontdb: FONTS.clone(),
        font_family: "Liberation Serif".into(),
        // Aucune image n'est attendue : on ne lit ni fichier ni donnée incorporée.
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };

    let mut alloc = Ref::new(1);
    let (catalog, tree_id, info) = (alloc.bump(), alloc.bump(), alloc.bump());
    let (width, height) = paper.size();
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(tree_id);
    pdf.document_info(info)
        .title(TextStr(title))
        .producer(TextStr("Chantepart"));

    let mut kids = Vec::new();
    for svg in pages {
        let tree = usvg::Tree::from_str(&flatten_text(svg)?, &options).map_err(|e| bad(&e))?;
        let (chunk, root) =
            svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| bad(&e))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let root = map[&root];

        let (page_id, content_id) = (alloc.bump(), alloc.bump());
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, width, height));
        page.parent(tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(Name(b"S"), root);
        page.finish();

        // La page gravée a déjà les proportions du papier ; on préserve son ratio.
        let size = tree.size();
        let scale = (width / size.width()).min(height / size.height());
        let (w, h) = (size.width() * scale, size.height() * scale);
        let mut content = Content::new();
        content
            .transform([w, 0.0, 0.0, h, (width - w) / 2.0, height - h])
            .x_object(Name(b"S"));
        pdf.stream(content_id, &content.finish());
        pdf.extend(&chunk);
        kids.push(page_id);
    }
    pdf.pages(tree_id)
        .count(kids.len() as i32)
        .kids(kids.iter().copied());
    Ok(pdf.finish())
}

/// Réécrit les textes gravés par Verovio.
///
/// Verovio imbrique plusieurs `<tspan>` sous un `<text>` de taille nulle, ce que le
/// convertisseur PDF place mal. On les remplace par des textes simples équivalents.
fn flatten_text(svg: &str) -> Result<String> {
    let document = roxmltree::Document::parse(svg).map_err(|e| Error::Export(Text::raw(e)))?;
    let mut out = String::with_capacity(svg.len());
    let mut copied = 0;
    for node in document.descendants().filter(|n| n.has_tag_name("text")) {
        let range = node.range();
        if range.start < copied {
            continue;
        }
        out.push_str(&svg[copied..range.start]);
        copied = range.end;
        write_runs(&mut out, node);
    }
    out.push_str(&svg[copied..]);
    Ok(out)
}

fn write_runs(out: &mut String, text: roxmltree::Node) {
    let class = |name: &str| {
        text.ancestors()
            .filter_map(|n| n.attribute("class"))
            .any(|c| c.split_whitespace().any(|c| c == name))
    };
    let bold = class("tempo") || class("reh");
    let italic = class("mNum") || class("dir") || class("dynam");
    // Une nouvelle position ouvre un nouveau texte ; sinon les fragments se suivent.
    let mut current = None;
    for run in text.descendants().filter(|n| n.is_text()) {
        let Some(parent) = run.parent().filter(|p| !p.has_tag_name("title")) else {
            continue;
        };
        let inherited = |name: &str| {
            parent
                .ancestors()
                .take_while(|n| n.is_element())
                .find_map(|n| n.attribute(name))
        };
        // Les blancs de mise en forme du SVG ont une taille nulle.
        let Some(size) = parent.attribute("font-size").filter(|s| *s != "0px") else {
            continue;
        };
        let content: String = run
            .text()
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let anchor = parent
            .ancestors()
            .find(|n| n.has_tag_name("text") || n.has_attribute("x") || n.has_attribute("y"));
        if anchor.map(|a| a.id()) != current {
            if current.is_some() {
                out.push_str("</text>");
            }
            current = anchor.map(|a| a.id());
            let _ = write!(
                out,
                "<text xml:space=\"preserve\" x=\"{}\" y=\"{}\" text-anchor=\"{}\" \
                 font-weight=\"{}\" font-style=\"{}\">",
                xml(inherited("x").unwrap_or("0")),
                xml(inherited("y").unwrap_or("0")),
                xml(inherited("text-anchor").unwrap_or("start")),
                if bold || inherited("font-weight") == Some("bold") {
                    "bold"
                } else {
                    "normal"
                },
                if italic || inherited("font-style") == Some("italic") {
                    "italic"
                } else {
                    "normal"
                },
            );
        }
        let music = inherited("font-family") == Some("Leipzig");
        // Les altérations manquent à Liberation : elles passent seules dans une autre police.
        for part in content.split_inclusive(['♭', '♯']) {
            let (plain, sign) = match part.char_indices().next_back() {
                Some((i, '♭' | '♯')) => part.split_at(i),
                _ => (part, ""),
            };
            let family = if music { "Leipzig" } else { "Liberation Serif" };
            // La police musicale n'existe pas en gras.
            let weight = if music { " font-weight=\"normal\"" } else { "" };
            for (text, family) in [(plain, family), (sign, "DejaVu Serif")] {
                if !text.is_empty() {
                    let _ = write!(
                        out,
                        "<tspan font-size=\"{}\" font-family=\"{family}\"{weight}>{}</tspan>",
                        xml(size),
                        xml(text)
                    );
                }
            }
        }
    }
    if current.is_some() {
        out.push_str("</text>");
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="210" height="297">
        <text x="20" y="40" font-family="Times" font-size="12">Clarinette si♭</text>
        <rect x="10" y="60" width="100" height="2"/></svg>"#;

    #[test]
    fn une_page_par_svg() {
        let pdf = export(&[PAGE.into(), PAGE.into(), PAGE.into()], Paper::A4, "Été").unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 3"));
    }

    #[test]
    fn page_a_la_taille_du_papier() {
        let size = |paper| {
            let pdf = export(&[PAGE.into()], paper, "").unwrap();
            let text = String::from_utf8_lossy(&pdf);
            let start = text.find("/MediaBox [").unwrap() + 11;
            text[start..].split(']').next().unwrap().to_owned()
        };
        assert_eq!(size(Paper::A4), "0 0 595.28 841.89");
        assert_eq!(size(Paper::Letter), "0 0 612 792");
    }

    #[test]
    fn refuse_les_entrees_invalides() {
        assert!(export(&[], Paper::A4, "").is_err());
        assert!(export(&["<html>".into()], Paper::A5, "").is_err());
    }

    #[test]
    fn n_ouvre_aucun_fichier_local() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
            width="210" height="297"><rect width="5" height="5"/>
            <image xlink:href="/etc/passwd.png" width="100" height="100"/></svg>"#;
        assert!(export(&[svg.into()], Paper::A4, "").is_ok());
    }

    #[test]
    fn aplatit_les_textes_de_verovio() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="210" height="297"><g class="tempo">
            <text x="37" y="11" font-size="0px"><tspan class="rend"><tspan><tspan font-family="Leipzig"
            font-size="72px">q</tspan></tspan></tspan><tspan><tspan font-size="40px"> = 118 &lt;</tspan></tspan></text></g>
            <text font-size="0px"><tspan x="100" y="39" text-anchor="middle"><title>titre</title>
            <tspan><tspan font-size="60px">Air</tspan></tspan></tspan></text></svg>"#;
        let flat = flatten_text(svg).unwrap();
        assert_eq!(flat.matches("<text").count(), 2);
        assert!(flat.contains(r#"x="37" y="11" text-anchor="start" font-weight="bold""#));
        assert!(flat.contains(r#"x="100" y="39" text-anchor="middle" font-weight="normal""#));
        assert!(flat.contains("> = 118 &lt;</tspan>") && !flat.contains("titre"));
        roxmltree::Document::parse(&flat).unwrap();
    }
}
