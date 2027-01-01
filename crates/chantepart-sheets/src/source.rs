//! Ouvre une photo, un scan ou un PDF et en rend les pages en niveaux de gris.

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use chantepart_core::{Error, Result, Text, text};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::metadata::Orientation;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits};

/// Fichiers que l'on sait lire comme des pages.
pub const EXTENSIONS: [&str; 9] = [
    "pdf", "jpg", "jpeg", "png", "tif", "tiff", "webp", "bmp", "gif",
];
pub const MAX_PAGES: usize = 40;
const MAX_FILE: u64 = 300 * 1024 * 1024;
const DPI: f32 = 300.0;
/// Une photo de 100 mégapixels suffit largement.
const MAX_PIXELS: f32 = 100_000_000.0;
/// Page de PDF : au-delà, elle est rendue moins finement.
const MAX_RENDER: f32 = 30_000_000.0;

#[derive(Debug, Default)]
pub struct Source {
    pub pages: Vec<GrayImage>,
    /// Titre inscrit dans les propriétés d'un PDF.
    pub title: Option<String>,
}

/// `fr` et `en` désignent ce qui n'a pas pu être lu.
fn unreadable(fr: &str, en: &str) -> Error {
    Error::Sheet(Text {
        fr: format!("{fr} est illisible ou abîmé."),
        en: format!("{en} is unreadable or damaged."),
    })
}

/// Ouvre un fichier, reconnu à son contenu et non à son extension.
pub fn open(path: &Path) -> Result<Source> {
    let size = std::fs::metadata(path)
        .map_err(|e| Error::file(path, e))?
        .len();
    if size > MAX_FILE {
        return Err(Error::Sheet(text!(
            "Ce fichier est trop volumineux.",
            "This file is too large."
        )));
    }
    read(std::fs::read(path).map_err(|e| Error::file(path, e))?)
}

pub fn read(data: Vec<u8>) -> Result<Source> {
    let source = if data.starts_with(b"%PDF-") {
        pdf(data)?
    } else if is_heic(&data) {
        return Err(Error::Sheet(text!(
            "Les photos HEIC (iPhone) ne sont pas lues. Exportez-les en JPEG, ou choisissez \
             « Le plus compatible » dans Réglages, Appareil photo, Formats.",
            "HEIC photos (iPhone) are not supported. Export them as JPEG, or choose “Most \
             Compatible” in Settings, Camera, Formats."
        )));
    } else {
        Source {
            pages: picture(data)?,
            title: None,
        }
    };
    if source.pages.len() > MAX_PAGES {
        return Err(too_long());
    }
    Ok(source)
}

fn too_long() -> Error {
    Error::Sheet(text!(
        "Ce fichier dépasse {MAX_PAGES} pages : découpez-le et ouvrez les morceaux l'un après l'autre.",
        "This file has more than {MAX_PAGES} pages: split it and open the pieces one by one."
    ))
}

fn is_heic(data: &[u8]) -> bool {
    const BRANDS: [&[u8]; 8] = [
        b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1",
    ];
    data.get(4..8) == Some(b"ftyp") && data.get(8..12).is_some_and(|b| BRANDS.contains(&b))
}

fn pdf(data: Vec<u8>) -> Result<Source> {
    let document = Pdf::new(Arc::new(data)).map_err(|e| match e {
        LoadPdfError::Decryption(_) => Error::Sheet(text!(
            "Ce PDF est protégé par un mot de passe : ouvrez une version sans protection.",
            "This PDF is password-protected: open an unprotected copy."
        )),
        LoadPdfError::Invalid => unreadable("Ce PDF", "This PDF"),
    })?;
    let pages = document.pages();
    if pages.is_empty() {
        return Err(unreadable("Ce PDF", "This PDF"));
    }
    if pages.len() > MAX_PAGES {
        return Err(too_long());
    }
    let cache = RenderCache::new();
    let mut out = Vec::with_capacity(pages.len());
    for page in pages.iter() {
        let (width, height) = page.render_dimensions();
        if !(width >= 1.0 && height >= 1.0) {
            return Err(unreadable("Une page de ce PDF", "A page of this PDF"));
        }
        let scale = (DPI / 72.0)
            .min((MAX_RENDER / (width * height)).sqrt())
            .min(f32::from(u16::MAX) / width.max(height));
        let pixels = hayro::render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let (width, height) = (u32::from(pixels.width()), u32::from(pixels.height()));
        let gray = pixels
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| luma(p[0], p[1], p[2]))
            .collect();
        out.push(
            GrayImage::from_raw(width, height, gray)
                .ok_or_else(|| unreadable("Ce PDF", "This PDF"))?,
        );
    }
    Ok(Source {
        pages: out,
        title: document
            .metadata()
            .title
            .as_deref()
            .map(pdf_text)
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty()),
    })
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000) as u8
}

/// Texte d'un PDF : UTF-16 ou UTF-8 annoncé, sinon proche du latin-1.
fn pdf_text(raw: &[u8]) -> String {
    match raw {
        [0xfe, 0xff, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(raw) {
            Ok(text) => text.to_owned(),
            Err(_) => raw.iter().map(|b| char::from(*b)).collect(),
        },
    }
}

fn picture(data: Vec<u8>) -> Result<Vec<GrayImage>> {
    let mut reader = ImageReader::new(Cursor::new(&data))
        .with_guessed_format()
        .map_err(|_| unreadable("Cette image", "This image"))?;
    let Some(format) = reader.format() else {
        return Err(Error::Sheet(text!(
            "Ce format n'est pas lu : choisissez un PDF ou une photo (JPEG, PNG, TIFF, WebP).",
            "This format is not supported: choose a PDF or a photo (JPEG, PNG, TIFF, WebP)."
        )));
    };
    if format == ImageFormat::Tiff && frames(&data) > 1 {
        return scans(&data);
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXELS as u64 * 8);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| unreadable("Cette image", "This image"))?;
    let (width, height) = decoder.dimensions();
    if width as f32 * height as f32 > MAX_PIXELS {
        return Err(Error::Sheet(text!(
            "Cette image est trop grande.",
            "This image is too large."
        )));
    }
    // Un téléphone note dans l'image dans quel sens il était tenu.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|_| unreadable("Cette image", "This image"))?;
    image.apply_orientation(orientation);
    Ok(vec![on_paper(&image)])
}

/// Niveaux de gris ; ce qui est transparent devient blanc.
fn on_paper(image: &DynamicImage) -> GrayImage {
    if !image.color().has_alpha() {
        return image.to_luma8();
    }
    let layered = image.to_luma_alpha8();
    GrayImage::from_fn(layered.width(), layered.height(), |x, y| {
        let [value, alpha] = layered.get_pixel(x, y).0;
        let mix = (u32::from(value) * u32::from(alpha) + 255 * (255 - u32::from(alpha))) / 255;
        image::Luma([mix as u8])
    })
}

/// Nombre d'images d'un TIFF.
fn frames(data: &[u8]) -> usize {
    let Ok(mut decoder) = tiff::decoder::Decoder::new(Cursor::new(data)) else {
        return 0;
    };
    let mut count = 1;
    while count <= MAX_PAGES && decoder.more_images() && decoder.next_image().is_ok() {
        count += 1;
    }
    count
}

/// TIFF de plusieurs pages, comme en produit un scanner.
fn scans(data: &[u8]) -> Result<Vec<GrayImage>> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult};

    let bad = |_| unreadable("Ce fichier TIFF", "This TIFF file");
    let mut decoder = Decoder::new(Cursor::new(data)).map_err(bad)?;
    let mut pages = Vec::new();
    loop {
        let (width, height) = decoder.dimensions().map_err(bad)?;
        if width as f32 * height as f32 > MAX_PIXELS || pages.len() == MAX_PAGES {
            return Err(too_long());
        }
        let kind = decoder.colortype().map_err(bad)?;
        let DecodingResult::U8(raw) = decoder.read_image().map_err(bad)? else {
            return Err(unreadable("Ce fichier TIFF", "This TIFF file"));
        };
        let gray: Vec<u8> = match kind {
            ColorType::Gray(8) => raw,
            // Un bit par point, chaque ligne commençant sur un nouvel octet.
            ColorType::Gray(1) => raw
                .chunks_exact((width as usize).div_ceil(8))
                .flat_map(|row| {
                    (0..width as usize).map(|x| ((row[x / 8] >> (7 - x % 8)) & 1) * 255)
                })
                .collect(),
            ColorType::RGB(8) => raw
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| luma(p[0], p[1], p[2]))
                .collect(),
            ColorType::RGBA(8) => raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| luma(p[0], p[1], p[2]))
                .collect(),
            _ => {
                return Err(Error::Sheet(text!(
                    "Ce fichier TIFF utilise un format de couleurs inhabituel : exportez-le en PDF.",
                    "This TIFF file uses an unusual color format: export it as PDF."
                )));
            }
        };
        pages.push(
            GrayImage::from_raw(width, height, gray)
                .ok_or_else(|| unreadable("Ce fichier TIFF", "This TIFF file"))?,
        );
        if !decoder.more_images() {
            return Ok(pages);
        }
        decoder.next_image().map_err(bad)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Luma, LumaA};

    fn message(data: &[u8]) -> String {
        read(data.to_vec()).unwrap_err().to_string()
    }

    #[test]
    fn explique_ce_qui_ne_se_lit_pas() {
        assert!(message(b"\0\0\0\x18ftypheic....").contains("JPEG"));
        assert!(message(b"%PDF-1.7 rien").contains("PDF"));
        assert!(message(b"du texte").contains("format"));
        assert!(message(b"").contains("format"));
        assert!(message(b"\x89PNG\r\n\x1a\nabc").contains("illisible"));
    }

    #[test]
    fn le_transparent_est_du_papier() {
        let image =
            image::GrayAlphaImage::from_fn(4, 2, |x, _| LumaA([0, if x == 0 { 255 } else { 0 }]));
        let mut data = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
            .unwrap();
        let page = &read(data).unwrap().pages[0];
        assert_eq!(page.get_pixel(0, 0), &Luma([0]));
        assert_eq!(page.get_pixel(3, 1), &Luma([255]));
    }

    #[test]
    fn redresse_les_photos_tournees() {
        // Orientation 6 : le téléphone était tenu debout.
        let exif =
            [&b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0"[..]].concat();
        let mut data = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut data);
        encoder.set_exif_metadata(exif).unwrap();
        encoder.encode_image(&GrayImage::new(40, 20)).unwrap();
        let page = &read(data).unwrap().pages[0];
        assert_eq!(page.dimensions(), (20, 40));
    }

    #[test]
    fn lit_toutes_les_pages_d_un_scan() {
        let mut data = Vec::new();
        let mut encoder = tiff::encoder::TiffEncoder::new(Cursor::new(&mut data)).unwrap();
        for shade in [10, 200] {
            encoder
                .write_image::<tiff::encoder::colortype::Gray8>(4, 3, &[shade; 12])
                .unwrap();
        }
        let pages = read(data).unwrap().pages;
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[1].get_pixel(0, 0), &Luma([200]));
    }

    #[test]
    fn titres_des_pdf() {
        assert_eq!(pdf_text(b"\xfe\xff\0\xc9\0t\0\xe9"), "Été");
        assert_eq!(pdf_text("Été".as_bytes()), "Été");
        assert_eq!(pdf_text(b"\xc9t\xe9"), "Été");
    }
}
