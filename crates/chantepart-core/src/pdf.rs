//! Assemblage des pages gravées (SVG) en un PDF vectoriel.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, TextStr};
use svg2pdf::usvg::{self, ImageHrefResolver, fontdb};

use crate::{Error, Result};

const MAX_PAGES: usize = 200;
const MAX_SVG: usize = 20 * 1024 * 1024;

/// Format de papier, en points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Paper {
    A4,
    A5,
}

impl Paper {
    fn size(self) -> (f32, f32) {
        match self {
            Self::A4 => (595.28, 841.89),
            Self::A5 => (419.53, 595.28),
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
    let bad = |e: &dyn std::fmt::Display| Error::Export(e.to_string());
    if pages.is_empty() || pages.len() > MAX_PAGES || pages.iter().any(|p| p.len() > MAX_SVG) {
        return Err(Error::Export("nombre ou taille de pages inattendus".into()));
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
        let tree = usvg::Tree::from_str(svg, &options).map_err(|e| bad(&e))?;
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
}
