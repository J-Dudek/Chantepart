//! Prépare chaque page pour la lecture : ombres effacées, feuille remise à plat, portées
//! horizontales et à la bonne taille.

use std::ops::Range;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};

use chantepart_core::progress::{Job, Stage};
use chantepart_core::{Error, Result, text};
use image::codecs::jpeg::JpegEncoder;
use image::{GrayImage, Luma, imageops};

use crate::engine::unprepared;
use crate::pixels::{Mesh, Plane, blur, histogram, otsu, reduce, remap, spread, workers};
use crate::staves::{self, PITCH, Staff};

/// Interligne (en points) que le moteur de lecture accepte, et celui qu'il préfère.
const PITCH_RANGE: std::ops::RangeInclusive<f32> = 19.0..=40.0;
const BEST_PITCH: f32 = 22.0;
/// Au-delà, le moteur de lecture refuse la page.
const MAX_PIXELS: f32 = 20_000_000.0;
/// Un papier uni et granuleux doit rester blanc.
const MAX_THRESHOLD: f32 = 200.0;
const MIN_INK: f32 = 0.001;
const PREVIEW_WIDTH: u32 = 1400;

/// Page (ou partie de page) prête à lire.
#[derive(Debug, Clone)]
pub struct Page {
    /// Photo ou scan déformé, remis à plat : la lecture en est moins sûre.
    pub bent: bool,
    /// Rang de la page dans le fichier.
    pub index: usize,
    pub image: GrayImage,
    /// La même, un peu différente, pour une seconde lecture.
    pub other: GrayImage,
    /// La même en JPEG, réduite, à montrer à côté de la partition.
    pub preview: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Cleaned {
    pub pages: Vec<Page>,
    /// Pages sans portée (couverture, texte…).
    pub skipped: Vec<usize>,
    /// Pages qui ont résisté à la lecture.
    pub unread: Vec<usize>,
}

impl Cleaned {
    /// Met de côté les pages qui n'ont pas été lues. `read` donne le rang des autres.
    pub fn set_aside(&mut self, read: &[usize]) {
        let mut rank = 0..;
        let unread = &mut self.unread;
        self.pages.retain(|page| {
            let kept = rank.next().is_some_and(|i| read.contains(&i));
            if !kept {
                unread.push(page.index);
            }
            kept
        });
    }
}

pub fn clean(pages: &[GrayImage], job: &Job) -> Result<Cleaned> {
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // Chaque fil prend la page suivante dès qu'il est libre.
    let work = || -> Result<Vec<(usize, Vec<Page>)>> {
        let mut flat = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(page) = pages.get(index) else {
                return Ok(flat);
            };
            let ratio = done.load(Ordering::Relaxed) as f32 / pages.len() as f32;
            job.step(Stage::Clean, 0.2 + ratio * 0.8)?;
            flat.push((index, flatten(index, page)?));
            done.fetch_add(1, Ordering::Relaxed);
        }
    };
    let mut flat = std::thread::scope(|threads| {
        let workers: Vec<_> = (0..workers().min(pages.len()))
            .map(|_| threads.spawn(work))
            .collect();
        let mut all = Vec::new();
        for worker in workers {
            let part = worker.join().unwrap_or_else(|e| resume_unwind(e))?;
            all.extend(part);
        }
        Ok::<_, Error>(all)
    })?;
    flat.sort_by_key(|(index, _)| *index);
    let mut out = Cleaned::default();
    for (index, parts) in flat {
        if parts.is_empty() {
            out.skipped.push(index);
        }
        out.pages.extend(parts);
    }
    if out.pages.is_empty() {
        return Err(Error::Sheet(text!(
            "Aucune portée n'a été trouvée. Vérifiez que l'image est nette, bien éclairée et prise \
             de face.",
            "No staff was found. Check that the image is sharp, well lit and taken straight on."
        )));
    }
    job.step(Stage::Clean, 1.0)?;
    Ok(out)
}

/// Parties imprimées d'une page, remises à plat. Aucune si elle n'a pas de portée.
fn flatten(index: usize, page: &GrayImage) -> Result<Vec<Page>> {
    let Some((bent, parts)) = straighten(page) else {
        return Ok(Vec::new());
    };
    parts
        .into_iter()
        .map(|(image, plain)| {
            Ok(Page {
                bent,
                index,
                preview: preview(&plain)?,
                other: sharpen(&plain),
                image,
            })
        })
        .collect()
}

/// Remet une page à plat. Rend, pour chaque partie imprimée l'une sous l'autre, l'image à lire et
/// la même sans retouche des lignes ; ou rien si la page n'a pas de portée. Dit aussi si la page
/// était déformée.
fn straighten(page: &GrayImage) -> Option<(bool, Vec<(GrayImage, GrayImage)>)> {
    let gray = light(page);
    if ink_share(&ink(&gray)) < MIN_INK {
        return None;
    }
    let mut gray = upright(gray);
    let mut view = View::new(&gray)?;
    if view.upside_down() {
        gray = imageops::rotate180(&gray);
        view = View::new(&gray)?;
    }
    let mut flat = Flat::new(&view);
    // Une photo de biais penche aussi ce qui est vertical, et resserre un côté de la page. On
    // le voit mieux une fois les portées à plat ; chaque passe affine la précédente, sur une
    // image réduite. Les bords alignés, chaque portée est redressée sur place.
    let small = view.picture();
    let mut draft = flat.draft(&small);
    for pass in 0..6 {
        let fix = match pass {
            0 | 1 => Lean::of(&draft, &flat).map(Fix::Lean),
            2 => Edges::of(&draft, &flat).map(Fix::Edges),
            _ => Lean::of(&draft, &flat).map(|lean| Fix::Staves(Staves::new(lean, &flat))),
        };
        if let Some(fix) = fix {
            flat.fixes.push(fix);
            draft = flat.draft(&small);
        }
    }
    let plain = flat.apply(&gray);
    let mut sheet = plain.clone();
    for top in &flat.tops {
        firm(&mut sheet, *top, flat.pitch);
    }
    let dark = ink(&sheet);
    Some((
        !flat.straight,
        flat.sections(&dark)
            .into_iter()
            .map(|(top, bottom)| {
                let (x, y, width, height) = printed(&dark, top, bottom);
                let cut = |image| imageops::crop_imm(image, x, y, width, height).to_image();
                (cut(&sheet), cut(&plain))
            })
            .collect(),
    ))
}

/// Fonce les lignes d'une portée trop pâles pour être suivies : sur une photo, elles sont plus
/// fines que ce que l'appareil distingue. Rien n'est tracé : seul ce qui est là est renforcé.
fn firm(sheet: &mut GrayImage, top: f32, pitch: f32) {
    /// Écart au papier voulu au milieu d'une ligne, et écart minimal pour y voir une ligne.
    const WANTED: f32 = 120.0;
    const LEAST: f32 = 12.0;
    const REACH: i64 = 9;
    let (width, height) = (i64::from(sheet.width()), i64::from(sheet.height()));
    let source = sheet.clone();
    // Valeur la plus courante d'un bout de ligne : ni le grain ni les hampes ne comptent.
    let usual = |y: i64| -> Vec<f32> {
        let row: Vec<u8> = (0..width)
            .map(|x| source.get_pixel(x as u32, y as u32).0[0])
            .collect();
        let mut near: Vec<u8> = Vec::with_capacity(2 * REACH as usize + 1);
        (0..width)
            .map(|x| {
                near.clear();
                near.extend(
                    &row[(x - REACH).max(0) as usize..((x + REACH + 1).min(width)) as usize],
                );
                let middle = near.len() / 2;
                f32::from(*near.select_nth_unstable(middle).1)
            })
            .collect()
    };
    /// Une ligne de la portée : le papier autour, et ses rangées de points.
    struct Trace {
        centre: i64,
        paper: Vec<f32>,
        rows: Vec<Vec<f32>>,
    }
    impl Trace {
        fn gap(&self, x: usize) -> f32 {
            let darkest = self.rows.iter().map(|r| r[x]).fold(f32::MAX, f32::min);
            self.paper[x] - darkest
        }
    }
    let half = (pitch / 2.0) as i64;
    let mut traces = Vec::new();
    for line in 0..5 {
        let centre = (top + line as f32 * pitch).round() as i64;
        if centre < half.max(2) || centre + half.max(2) >= height {
            return;
        }
        let (above, below) = (usual(centre - half), usual(centre + half));
        traces.push(Trace {
            centre,
            paper: above.iter().zip(&below).map(|(a, b)| a.max(*b)).collect(),
            rows: (centre - 2..=centre + 2).map(&usual).collect(),
        });
    }
    // La portée va d'un bord à l'autre de ses cinq lignes ; un nom d'instrument à côté n'a pas
    // cette allure.
    let lined: Vec<bool> = (0..width as usize)
        .map(|x| traces.iter().filter(|t| t.gap(x) > LEAST).count() >= 4)
        .collect();
    let window = 2 * pitch as usize;
    let solid = |part: &[bool]| part.iter().filter(|l| **l).count() * 10 >= part.len() * 8;
    let Some(first) = lined.windows(window).position(solid) else {
        return;
    };
    let last = lined.windows(window).rposition(solid).unwrap_or(first) + window;
    for trace in &traces {
        let mut gaps: Vec<f32> = (first..last)
            .map(|x| trace.gap(x))
            .filter(|g| *g > LEAST)
            .collect();
        let Some(middle) = gaps.len().checked_sub(1).map(|n| n / 2) else {
            continue;
        };
        let gain = WANTED / *gaps.select_nth_unstable_by(middle, f32::total_cmp).1;
        if gain <= 1.1 {
            continue;
        }
        for x in (first..last).filter(|x| trace.gap(*x) > LEAST) {
            for (row, y) in trace.rows.iter().zip(trace.centre - 2..) {
                let pixel = sheet.get_pixel_mut(x as u32, y as u32);
                let paper = trace.paper[x];
                let wanted = paper - (paper - row[x]).max(0.0) * gain;
                pixel.0[0] = pixel.0[0].min(wanted.max(0.0) as u8);
            }
        }
    }
}

/// Partie imprimée entre deux hauteurs, avec un peu de blanc autour : abscisse, ordonnée,
/// largeur et hauteur.
fn printed(ink: &GrayImage, top: u32, bottom: u32) -> (u32, u32, u32, u32) {
    const MARGIN: u32 = 4 * BEST_PITCH as u32;
    /// Quelques points isolés ne sont pas de la musique.
    const SPECKS: u32 = 4;
    let mut columns = vec![0u32; ink.width() as usize];
    let mut rows = vec![0u32; (bottom - top) as usize];
    for y in top..bottom {
        for x in 0..ink.width() {
            if ink.get_pixel(x, y).0[0] < 128 {
                columns[x as usize] += 1;
                rows[(y - top) as usize] += 1;
            }
        }
    }
    let span = |counts: &[u32]| {
        let first = counts.iter().position(|c| *c > SPECKS).unwrap_or(0) as u32;
        let last = counts.iter().rposition(|c| *c > SPECKS);
        let last = last.map_or(counts.len(), |l| l + 1) as u32;
        let start = first.saturating_sub(MARGIN);
        (start, (last + MARGIN).min(counts.len() as u32) - start)
    };
    let ((x, width), (y, height)) = (span(&columns), span(&rows));
    (x, top + y, width, height)
}

// --- Lumière -------------------------------------------------------------------

/// Efface ombres et dégradés, et ce qui entoure la feuille.
fn light(page: &GrayImage) -> GrayImage {
    const REDUCTION: f32 = 0.25;
    let small = reduce(page, REDUCTION);
    let side = small.width.min(small.height);
    // Le fond, sans les traits : plus large qu'une note, plus étroit qu'une ombre.
    let radius = (side / 80).max(2);
    let paper = spread(&spread(&small, radius, f32::max), radius, f32::min);
    let paper = blur(&paper, 3);
    let around = surroundings(&small);
    let scale = (
        paper.width as f32 / page.width() as f32,
        paper.height as f32 / page.height() as f32,
    );
    GrayImage::from_fn(page.width(), page.height(), |x, y| {
        let (sx, sy) = (x as f32 * scale.0, y as f32 * scale.1);
        if around.as_ref().is_some_and(|a| {
            a.at(
                sx * a.width as f32 / paper.width as f32,
                sy * a.height as f32 / paper.height as f32,
            ) > 0.5
        }) {
            return Luma([255]);
        }
        let value = f32::from(page.get_pixel(x, y).0[0]);
        Luma([(value / paper.at(sx, sy).max(1.0) * 255.0).min(255.0) as u8])
    })
}

/// Ce qui n'est pas la feuille (table, pupitre, mur) : 1 dehors, 0 dessus. Rien si la feuille
/// remplit l'image.
fn surroundings(small: &Plane) -> Option<Plane> {
    // Sur une image réduite, sans son encre.
    let factor = (240.0 / small.width.max(small.height) as f32).min(1.0);
    let image = GrayImage::from_fn(small.width as u32, small.height as u32, |x, y| {
        Luma([small.data[y as usize * small.width + x as usize] as u8])
    });
    let tiny = reduce(&image, factor);
    let radius = 3;
    let bare = spread(&tiny, radius, f32::max);
    let (w, h) = (bare.width, bare.height);
    let threshold = f32::from(otsu(&histogram(bare.data.iter().map(|v| *v as u8))));
    // La feuille est la grande zone claire ; on part du bord pour trouver ce qui l'entoure.
    let mut outside = vec![false; w * h];
    let mut queue: Vec<usize> = (0..w * h)
        .filter(|i| {
            let (x, y) = (i % w, i / w);
            (x == 0 || y == 0 || x == w - 1 || y == h - 1) && bare.data[*i] <= threshold
        })
        .collect();
    while let Some(i) = queue.pop() {
        if std::mem::replace(&mut outside[i], true) {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let near = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        queue.extend(
            near.into_iter()
                .flatten()
                .filter(|k| !outside[*k] && bare.data[*k] <= threshold),
        );
    }
    let mean = |wanted: bool| {
        let (mut sum, mut count) = (0.0, 0usize);
        for (value, out) in bare.data.iter().zip(&outside) {
            if *out == wanted {
                sum += value;
                count += 1;
            }
        }
        (sum / count.max(1) as f32, count)
    };
    let (dark, count) = mean(true);
    let (bright, _) = mean(false);
    let share = count as f32 / (w * h) as f32;
    if !(0.02..0.75).contains(&share) || bright - dark < 40.0 {
        return None;
    }
    // Le bord de la feuille lui-même est écarté.
    let mask = Plane {
        width: w,
        height: h,
        data: outside.iter().map(|o| f32::from(u8::from(*o))).collect(),
    };
    Some(spread(&mask, radius + 1, f32::max))
}

/// Encre à 0, papier à 255.
///
/// Le seuil suit les alentours (méthode de Sauvola) : une ligne de portée un peu floue est bien
/// plus pâle qu'une tête de note, et un seul seuil pour la page la perdrait.
fn ink(gray: &GrayImage) -> GrayImage {
    const BLOCK: u32 = 4;
    const SOFTNESS: f32 = 0.2;
    let (width, height) = gray.dimensions();
    let (w, h) = (
        width.div_ceil(BLOCK) as usize,
        height.div_ceil(BLOCK) as usize,
    );
    let (mut means, mut squares) = (Plane::new(w, h), Plane::new(w, h));
    let mut counts = vec![0.0f32; w * h];
    for (x, y, value) in gray.enumerate_pixels() {
        let i = (y / BLOCK) as usize * w + (x / BLOCK) as usize;
        let v = f32::from(value.0[0]);
        means.data[i] += v;
        squares.data[i] += v * v;
        counts[i] += 1.0;
    }
    for ((mean, square), count) in means.data.iter_mut().zip(&mut squares.data).zip(&counts) {
        *mean /= count;
        *square /= count;
    }
    let radius = (w.min(h) / 100).max(4);
    let (means, squares) = (blur(&means, radius), blur(&squares, radius));
    let mut threshold = Plane::new(w, h);
    for ((t, mean), square) in threshold
        .data
        .iter_mut()
        .zip(&means.data)
        .zip(&squares.data)
    {
        let spread = (square - mean * mean).max(0.0).sqrt();
        *t = (mean * (1.0 + SOFTNESS * (spread / 128.0 - 1.0))).min(MAX_THRESHOLD);
    }
    GrayImage::from_fn(width, height, |x, y| {
        let place = |v: u32| (v as f32 + 0.5) / BLOCK as f32 - 0.5;
        let dark = f32::from(gray.get_pixel(x, y).0[0]) <= threshold.at(place(x), place(y));
        Luma([if dark { 0 } else { 255 }])
    })
}

/// Accentue les contours. Une page douteuse, relue ainsi, n'est pas lue avec les mêmes fautes.
fn sharpen(gray: &GrayImage) -> GrayImage {
    let plane = Plane {
        width: gray.width() as usize,
        height: gray.height() as usize,
        data: gray.as_raw().iter().map(|v| f32::from(*v)).collect(),
    };
    let soft = blur(&blur(&plane, 1), 1);
    let mut out = gray.clone();
    for ((value, own), around) in out.iter_mut().zip(&plane.data).zip(&soft.data) {
        *value = (own * 2.0 - around).clamp(0.0, 255.0) as u8;
    }
    out
}

fn ink_share(ink: &GrayImage) -> f32 {
    let dark = ink.as_raw().iter().filter(|v| **v == 0).count();
    dark as f32 / ink.as_raw().len().max(1) as f32
}

// --- Orientation ----------------------------------------------------------------

/// Redresse grossièrement la page, au quart de tour près.
fn upright(gray: GrayImage) -> GrayImage {
    let factor = (1000.0 / gray.width().max(gray.height()) as f32).min(1.0);
    let small = reduce(&ink(&gray), factor);
    let dots: Vec<(f32, f32, f32)> = small
        .data
        .iter()
        .enumerate()
        .filter(|(_, v)| **v < 200.0)
        .map(|(i, v)| {
            let (x, y) = (i % small.width, i / small.width);
            (x as f32, y as f32, 1.0 - v / 255.0)
        })
        .collect();
    let turned: Vec<_> = dots.iter().map(|(x, y, v)| (*y, *x, *v)).collect();
    let (across, slope) = best_slope(&dots);
    let (down, _) = best_slope(&turned);
    if down > across * 1.4 {
        // Photo prise de côté. Le sens exact se voit ensuite aux clés.
        return upright(imageops::rotate90(&gray));
    }
    if slope.abs() < 0.0015 {
        return gray;
    }
    rotate(&gray, slope)
}

/// Pente qui range le mieux l'encre en lignes horizontales, et à quel point elle y arrive.
fn best_slope(dots: &[(f32, f32, f32)]) -> (f32, f32) {
    let score = |slope: f32| -> f32 {
        let mut rows = vec![0.0f32; 2200];
        for (x, y, v) in dots {
            let row = y - slope * x + 500.0;
            if (0.0..2198.0).contains(&row) {
                let part = row.fract();
                rows[row as usize] += v * (1.0 - part);
                rows[row as usize + 1] += v * part;
            }
        }
        rows.iter().map(|r| r * r).sum()
    };
    let search = |centre: f32, step: f32, count: i32| {
        (-count..=count)
            .map(|k| centre + k as f32 * step)
            .map(|s| (score(s), s))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0.0))
    };
    // Jusqu'à 17 degrés de part et d'autre.
    let (_, coarse) = search(0.0, 0.01, 30);
    search(coarse, 0.001, 12)
}

/// Rend horizontales des lignes de pente `slope`, sans rien rogner.
fn rotate(gray: &GrayImage, slope: f32) -> GrayImage {
    let angle = slope.atan();
    let (sin, cos) = angle.sin_cos();
    let (w, h) = (gray.width() as f32, gray.height() as f32);
    let width = (w * cos + h * sin.abs()).ceil() as u32;
    let height = (w * sin.abs() + h * cos).ceil() as u32;
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let mesh = Mesh::new(width, height, |u, v| {
        let (u, v) = (u - cx, v - cy);
        (u * cos - v * sin + w / 2.0, u * sin + v * cos + h / 2.0)
    });
    remap(gray, width, height, &mesh)
}

// --- Portées --------------------------------------------------------------------

/// Page réduite à un interligne connu, et ses portées.
struct View {
    ink: Plane,
    staves: Vec<Staff>,
    /// Points de la page pour un point de la vue.
    zoom: f32,
}

impl View {
    fn new(gray: &GrayImage) -> Option<Self> {
        let pitch = pitch(&ink(gray))?;
        // Une photo de biais a des portées plus grandes en bas qu'en haut : on corrige
        // l'échelle d'après les portées trouvées.
        let mut view = Self::at(gray, pitch);
        if let Some(real) = view.pitch()
            && (real / PITCH - 1.0).abs() > 0.05
        {
            let better = Self::at(gray, view.zoom * real);
            if better.staves.len() >= view.staves.len() {
                view = better;
            }
        }
        (!view.staves.is_empty()).then_some(view)
    }

    fn at(gray: &GrayImage, pitch: f32) -> Self {
        let factor = (PITCH / pitch).min(1.0);
        let mut small = reduce(gray, factor);
        // Les gris gardent la finesse des lignes ; le papier et son grain sont mis à zéro.
        let mut sorted = small.data.clone();
        let rank = |share: f32| (small.data.len() as f32 * share) as usize;
        let (dark, paper) = (rank(0.01), rank(0.5));
        let dark = *sorted.select_nth_unstable_by(dark, f32::total_cmp).1;
        let paper = *sorted.select_nth_unstable_by(paper, f32::total_cmp).1;
        let contrast = (paper - dark).max(40.0);
        for value in &mut small.data {
            *value = ((paper - contrast * 0.07 - *value) / (contrast * 0.45)).clamp(0.0, 1.0);
        }
        // Une petite image est agrandie d'autant.
        let ink = if pitch < PITCH {
            enlarge(&small, PITCH / pitch)
        } else {
            small
        };
        Self {
            staves: staves::find(&ink),
            zoom: gray.width() as f32 / ink.width as f32,
            ink,
        }
    }

    /// La vue en image : encre sombre sur papier blanc.
    fn picture(&self) -> GrayImage {
        GrayImage::from_fn(self.ink.width as u32, self.ink.height as u32, |x, y| {
            let ink = self.ink.data[y as usize * self.ink.width + x as usize];
            Luma([(255.0 * (1.0 - ink)) as u8])
        })
    }

    /// Interligne médian des portées, en points de la vue.
    fn pitch(&self) -> Option<f32> {
        let mut all: Vec<f32> = self
            .staves
            .iter()
            .map(|s| s.pitch((s.left + s.right) / 2.0))
            .collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied()
    }

    /// Toutes les portées commencent par la même clé et la même armure, et finissent chacune à
    /// sa façon. Si elles se ressemblent plus à droite qu'à gauche, la page est à l'envers.
    fn upside_down(&self) -> bool {
        let long: Vec<&Staff> = self
            .staves
            .iter()
            .filter(|s| s.width() > PITCH * 20.0)
            .collect();
        if long.len() < 2 {
            return false;
        }
        let alike = |side: f32| {
            let ends: Vec<Vec<f32>> = long.iter().map(|s| self.end(s, side)).collect();
            let pairs: Vec<f32> = ends.windows(2).map(|p| likeness(&p[0], &p[1])).collect();
            pairs.iter().sum::<f32>() / pairs.len() as f32
        };
        alike(1.0) > alike(-1.0) + 0.2
    }

    /// Encre entre les lignes au bout d'une portée (`side` : -1 à gauche, 1 à droite), colonne
    /// par colonne à partir du bord.
    fn end(&self, staff: &Staff, side: f32) -> Vec<f32> {
        // Le bord exact, là où les lignes s'arrêtent.
        let start = if side < 0.0 { staff.left } else { staff.right } + side * PITCH * 2.5;
        let edge = (0..(PITCH * 6.0) as usize)
            .map(|k| start - side * k as f32)
            .find(|x| {
                (-2..=2).all(|line| {
                    let y = staff.y(*x) + line as f32 * staff.pitch(*x);
                    [-1.0, 0.0, 1.0]
                        .iter()
                        .any(|d| self.ink.at(*x, y + d) > 0.3)
                })
            })
            .unwrap_or(start);
        let mut out = Vec::with_capacity(END_COLUMNS * END_ROWS);
        for column in 0..END_COLUMNS {
            // La barre du bord est la même partout : on part juste après.
            let x = edge - side * (PITCH * 0.7 + column as f32 * 2.0);
            for row in 0..END_ROWS {
                // Vue du bon côté, pour comparer une clé retournée à une autre.
                let line = (row / 3) as f32 - 2.5 + ((row % 3) as f32 - 1.0) * 0.22;
                out.push(self.ink.at(x, staff.y(x) + line * staff.pitch(x)));
            }
        }
        out
    }
}

/// Colonnes (tous les deux points) et rangées relevées au bout des portées.
const END_COLUMNS: usize = 36;
const END_ROWS: usize = 18;

/// Ressemblance de deux bouts de portée, de 0 à 1, à un petit décalage près.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    const SLACK: usize = 6;
    let compare = |a: &[f32], b: &[f32]| {
        let n = a.len().min(b.len());
        let (a, b) = (&a[..n], &b[..n]);
        let mean = |v: &[f32]| v.iter().sum::<f32>() / n as f32;
        let (ma, mb) = (mean(a), mean(b));
        let (mut both, mut va, mut vb) = (0.0, 1e-3, 1e-3);
        for (x, y) in a.iter().zip(b) {
            both += (x - ma) * (y - mb);
            va += (x - ma) * (x - ma);
            vb += (y - mb) * (y - mb);
        }
        both / (va * vb).sqrt()
    };
    (0..=SLACK)
        .flat_map(|k| {
            let cut = k * END_ROWS;
            [compare(&a[cut..], b), compare(a, &b[cut..])]
        })
        .fold(0.0, f32::max)
}

fn enlarge(plane: &Plane, factor: f32) -> Plane {
    let mut out = Plane::new(
        (plane.width as f32 * factor) as usize,
        (plane.height as f32 * factor) as usize,
    );
    let width = out.width;
    for (i, value) in out.data.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        *value = plane.at(
            (x as f32 + 0.5) / factor - 0.5,
            (y as f32 + 0.5) / factor - 0.5,
        );
    }
    out
}

/// Interligne de la page, d'après l'alternance d'encre et de papier : partout où une colonne
/// traverse cinq traits fins à égale distance, elle vote pour cette distance.
fn pitch(ink: &GrayImage) -> Option<f32> {
    const MIN_VOTES: u32 = 30;
    let (w, h) = (ink.width() as usize, ink.height() as usize);
    let raw = ink.as_raw();
    let mut votes: Vec<u32> = Vec::new();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for x in (0..w).step_by((w / 1200).max(1)) {
        runs.clear();
        let mut start = None;
        for y in 0..=h {
            let dark = y < h && raw[y * w + x] == 0;
            match (dark, start) {
                (true, None) => start = Some(y),
                (false, Some(from)) => {
                    runs.push((from, y - from));
                    start = None;
                }
                _ => {}
            }
        }
        for lines in runs.windows(5) {
            let pitch = (lines[4].0 - lines[0].0) as f32 / 4.0;
            let regular = lines.windows(2).all(|p| {
                let gap = (p[1].0 - p[0].0) as f32;
                (gap - pitch).abs() <= (pitch * 0.12).max(1.0)
            });
            let thin = lines.iter().all(|l| l.1 as f32 <= (pitch * 0.35).max(1.0));
            if pitch >= 4.0 && regular && thin {
                let place = pitch.round() as usize;
                if place >= votes.len() {
                    votes.resize(place + 1, 0);
                }
                votes[place] += 1;
            }
        }
    }
    let mode = (0..votes.len()).max_by_key(|i| votes[*i])?;
    let near = mode.saturating_sub(1)..(mode + 2).min(votes.len());
    let total: u32 = votes[near.clone()].iter().sum();
    if total < MIN_VOTES {
        return None;
    }
    let sum: f32 = near.map(|i| i as f32 * votes[i] as f32).sum();
    Some(sum / total as f32)
}

// --- Mise à plat ------------------------------------------------------------------

/// Correspondance entre la page à plat et la photo.
struct Flat {
    /// Interligne de la page à plat.
    pitch: f32,
    width: u32,
    height: u32,
    rails: Vec<Rail>,
    /// Coin de la page à plat, en interlignes à partir de l'origine des rails.
    corner: (f32, f32),
    zoom: f32,
    /// Interligne de la vue.
    unit: f32,
    /// Un scan, pas une photo de biais : les portées sont droites et de la même largeur.
    straight: bool,
    /// Et toutes de la même hauteur : il suffit d'agrandir ou de réduire.
    plain: bool,
    fixes: Vec<Fix>,
    /// Haut de chaque portée sur la page à plat.
    tops: Vec<f32>,
}

/// Portée mise à plat : `xs[k]` est l'abscisse, sur la photo, du point `k * GRID` interlignes
/// après l'origine.
struct Rail {
    staff: Staff,
    origin: f32,
    xs: Vec<f32>,
    top: f32,
}

/// Finesse et étendue des rails, en interlignes.
const GRID: f32 = 0.5;
const REACH: f32 = 400.0;

/// Taille du papier à chaque endroit de la vue, en points par interligne : plus loin de
/// l'appareil photo, tout est plus petit.
///
/// Elle varie doucement d'un bout à l'autre de la page. Une portée plus haute que ses voisines
/// n'est pas plus près : le scanner a entraîné la feuille par à-coups, et sa largeur n'a pas
/// changé.
struct Scale {
    surface: [f32; 4],
    centre: (f32, f32),
}

impl Scale {
    fn of(view: &View) -> Self {
        let centre = (view.ink.width as f32 / 2.0, view.ink.height as f32 / 2.0);
        let seen: Vec<_> = view
            .staves
            .iter()
            .flat_map(|s| {
                [s.left, (s.left + s.right) / 2.0, s.right].map(|x| {
                    (
                        x - centre.0,
                        s.y(x) - centre.1,
                        s.pitch(x) / PITCH - 1.0,
                        1.0,
                    )
                })
            })
            .collect();
        Self {
            surface: surface(&seen),
            centre,
        }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let (u, v) = (x - self.centre.0, y - self.centre.1);
        let [base, across, down, both] = self.surface;
        PITCH * (1.0 + base + across * u + down * v + both * u * v).clamp(0.5, 2.0)
    }
}

impl Rail {
    /// Suit la portée à pas constant sur le papier : là où il est plus loin, le pas raccourcit.
    fn new(staff: &Staff, origin: f32, scale: &Scale) -> Self {
        let half = (REACH / GRID) as usize;
        let mut xs = vec![origin; 2 * half + 1];
        let step = |x: f32| scale.at(x, staff.y(x)) * GRID;
        for k in 1..=half {
            xs[half + k] = xs[half + k - 1] + step(xs[half + k - 1]);
            xs[half - k] = xs[half - k + 1] - step(xs[half - k + 1]);
        }
        Self {
            staff: staff.clone(),
            origin,
            xs,
            top: 0.0,
        }
    }

    /// Vrai si la portée est droite et horizontale, à tant d'interlignes près.
    fn is_level(&self, tolerance: f32) -> bool {
        let staff = &self.staff;
        let middle = staff.y(self.origin);
        (0..=10).all(|k| {
            let x = staff.left + staff.width() * k as f32 / 10.0;
            (staff.y(x) - middle).abs() < PITCH * tolerance
        })
    }

    /// Abscisse sur la photo, `u` en interlignes depuis l'origine.
    fn x(&self, u: f32) -> f32 {
        let place = ((u + REACH) / GRID).clamp(0.0, (self.xs.len() - 2) as f32);
        let k = place as usize;
        self.xs[k] + (self.xs[k + 1] - self.xs[k]) * (place - k as f32)
    }

    /// Point de la photo, à `line` interlignes de la ligne du milieu.
    fn point(&self, u: f32, line: f32) -> (f32, f32) {
        let x = self.x(u);
        // Le papier est perpendiculaire à ses lignes.
        let tilt = self.staff.slope(x);
        let reach = line * self.staff.pitch(x);
        (x - tilt * reach, self.staff.y(x) + reach)
    }
}

impl Flat {
    fn new(view: &View) -> Self {
        let (w, h) = (view.ink.width as f32, view.ink.height as f32);
        let scale = Scale::of(view);

        // Une origine par portée, à la verticale l'une de l'autre sur le papier.
        let mut rails: Vec<Rail> = Vec::new();
        for staff in &view.staves {
            let origin = rails.last().map_or(w / 2.0, |above| {
                let from = above.origin;
                let drop = staff.y(from) - above.staff.y(from);
                let tilt = (staff.slope(from) + above.staff.slope(from)) / 2.0;
                from - tilt * drop
            });
            let mut rail = Rail::new(staff, origin, &scale);
            rail.top = rails.last().map_or(0.0, |above| {
                let samples = [-20.0, -10.0, 0.0, 10.0, 20.0];
                let gap: f32 = samples
                    .iter()
                    .map(|u| {
                        let (_, y0) = above.point(*u, 2.0);
                        let (_, y1) = rail.point(*u, -2.0);
                        (y1 - y0) / scale.at((above.x(*u) + rail.x(*u)) / 2.0, (y0 + y1) / 2.0)
                    })
                    .sum::<f32>()
                    / samples.len() as f32;
                above.top + 4.0 + gap.max(0.5)
            });
            rails.push(rail);
        }

        // Étendue de la page à plat, en interlignes.
        let (first, last) = (&rails[0], &rails[rails.len() - 1]);
        let above = first.staff.y(first.origin) / first.staff.pitch(first.origin) - 2.0;
        let below = (h - last.staff.y(last.origin)) / last.staff.pitch(last.origin) - 2.0;
        let bounds = |edge: f32, sign: f32| {
            rails
                .iter()
                .map(|r| {
                    let at = r.xs.partition_point(|x| *x < edge) as f32 * GRID - REACH;
                    at * sign
                })
                .fold(0.0f32, f32::max)
                * sign
        };
        let (left, right) = (bounds(0.0, -1.0), bounds(w, 1.0));
        let above = above.max(0.0);
        let height = above + last.top + 4.0 + below.max(0.0);

        let unit = view.pitch().unwrap_or(PITCH);
        let spread = |sizes: &mut dyn Iterator<Item = f32>| {
            let (low, high) = sizes.fold((f32::MAX, 0.0f32), |(l, h), p| (l.min(p), h.max(p)));
            high / low
        };
        let sizes = rails
            .iter()
            .flat_map(|r| [r.staff.left, r.staff.right].map(|x| scale.at(x, r.staff.y(x))));
        let straight = spread(&mut { sizes }) < 1.03 && rails.iter().all(|r| r.is_level(0.3));
        let plain = straight
            && spread(&mut rails.iter().map(|r| r.staff.pitch(r.origin))) < 1.012
            && rails.iter().all(|r| r.is_level(0.12));
        // Une page droite garde ses points, à l'échelle près.
        let (corner, width, height, tops): (_, _, _, Vec<f32>) = if plain {
            let top = |r: &Rail| r.staff.y(r.origin) / unit - 2.0;
            (
                (0.0, 0.0),
                w / unit,
                h / unit,
                rails.iter().map(top).collect(),
            )
        } else {
            let tops = rails.iter().map(|r| above + r.top).collect();
            ((left, above), right - left, height, tops)
        };

        let native = unit * view.zoom;
        let wanted = if PITCH_RANGE.contains(&native) {
            native
        } else {
            BEST_PITCH
        };
        // Le moteur limite la taille de chaque partie imprimée, pas celle de toute la page.
        let tallest = Self::groups(&tops)
            .map(|g| {
                let top = g.start.checked_sub(1).map_or(0.0, |i| tops[i] + 4.0);
                tops.get(g.end).copied().unwrap_or(height) - top
            })
            .fold(0.0, f32::max);
        let pitch = wanted.min((MAX_PIXELS * 0.9 / (width * tallest).max(1.0)).sqrt());
        Self {
            pitch,
            width: (width * pitch).ceil().max(1.0) as u32,
            height: (height * pitch).ceil().max(1.0) as u32,
            tops: tops.into_iter().map(|t| t * pitch).collect(),
            rails,
            corner,
            zoom: view.zoom,
            unit,
            straight,
            plain,
            fixes: Vec::new(),
        }
    }

    /// Met la photo à plat.
    fn apply(&self, gray: &GrayImage) -> GrayImage {
        let same = (self.pitch - self.unit * self.zoom).abs() < 0.01;
        if self.plain && same && self.fixes.is_empty() {
            return gray.clone();
        }
        self.render(gray, self.width, self.height, PITCH / self.pitch, self.zoom)
    }

    /// Met à plat la vue réduite, à [`PITCH`] points par interligne.
    fn draft(&self, small: &GrayImage) -> GrayImage {
        let scale = PITCH / self.pitch;
        let size = |v: u32| ((v as f32 * scale) as u32).max(1);
        self.render(small, size(self.width), size(self.height), 1.0, 1.0)
    }

    /// `scale` : points de l'ébauche par point de l'image produite ; `zoom` : points de la source
    /// par point de la vue.
    fn render(
        &self,
        source: &GrayImage,
        width: u32,
        height: u32,
        scale: f32,
        zoom: f32,
    ) -> GrayImage {
        let mesh = Mesh::new(width, height, |u, v| {
            let (u, v) = (u * scale, v * scale);
            // La dernière correction s'applique en premier : on remonte vers la photo.
            let u = self.fixes.iter().rev().fold(u, |u, fix| fix.back(u, v));
            let (x, y) = if self.plain {
                let own = self.unit / PITCH;
                (u * own, v * own)
            } else {
                locate(
                    &self.rails,
                    u / PITCH + self.corner.0,
                    v / PITCH - self.corner.1,
                )
            };
            ((x + 0.5) * zoom - 0.5, (y + 0.5) * zoom - 0.5)
        });
        remap(source, width, height, &mesh)
    }

    /// Haut de chaque portée sur l'ébauche.
    fn draft_tops(&self) -> impl Iterator<Item = f32> {
        self.tops.iter().map(|t| t * PITCH / self.pitch)
    }

    /// Bandes [haut, bas) de chaque partie imprimée sur la page : une seule, le plus souvent.
    ///
    /// Deux parties l'une sous l'autre (deux A5 sur un A4) sont séparées par l'en-tête de la
    /// seconde : leurs portées sont bien plus éloignées que toutes les autres. On coupe au
    /// milieu de la plus grande bande de papier, ce qui laisse l'en-tête à sa partie.
    fn sections(&self, ink: &GrayImage) -> Vec<(u32, u32)> {
        let tops: Vec<f32> = self.tops.iter().map(|t| t / self.pitch).collect();
        let mut cuts = vec![0];
        for group in Self::groups(&tops).skip(1) {
            let (above, below) = (self.tops[group.start - 1], self.tops[group.start]);
            cuts.push(paper_between(ink, above + 4.0 * self.pitch, below));
        }
        cuts.push(ink.height());
        cuts.windows(2).map(|c| (c[0], c[1])).collect()
    }

    /// Portées de chaque partie imprimée, d'après le haut de chacune, en interlignes.
    fn groups(tops: &[f32]) -> impl Iterator<Item = Range<usize>> {
        const MIN_GAP: f32 = 20.0;
        const RATIO: f32 = 2.5;
        let gaps: Vec<f32> = tops.windows(2).map(|t| t[1] - t[0] - 4.0).collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        let threshold = MIN_GAP.max(RATIO * median);
        let far = gaps.into_iter().enumerate();
        let mut ends: Vec<usize> = far
            .filter(|(_, gap)| *gap > threshold)
            .map(|(i, _)| i + 1)
            .collect();
        ends.push(tops.len());
        let mut start = 0;
        ends.into_iter()
            .map(move |end| std::mem::replace(&mut start, end)..end)
    }
}

/// Retouche horizontale de la page à plat.
enum Fix {
    Lean(Lean),
    Edges(Edges),
    Staves(Staves),
}

impl Fix {
    /// Abscisse d'avant la retouche, à la même hauteur.
    fn back(&self, u: f32, v: f32) -> f32 {
        match self {
            Self::Lean(lean) => lean.back(u, v),
            Self::Edges(edges) => edges.back(u, v),
            Self::Staves(staves) => staves.back(u, v),
        }
    }
}

/// Bords gauche et droit de la musique, qui doivent être verticaux.
#[derive(Debug, Clone, Copy)]
struct Edges {
    /// Abscisse à mi-hauteur, et pente.
    left: (f32, f32),
    right: (f32, f32),
    middle: f32,
}

impl Edges {
    /// Rien si les bords sont déjà droits, ou s'ils ne se voient pas clairement.
    fn of(draft: &GrayImage, flat: &Flat) -> Option<Self> {
        let draft = reduce(draft, 1.0);
        let ends: Vec<(f32, f32, f32)> = flat
            .draft_tops()
            .filter_map(|top| {
                let (left, right) = extent(&draft, top)?;
                Some((top + 2.0 * PITCH, left, right))
            })
            .collect();
        if ends.len() < 4 {
            return None;
        }
        let middle = ends.iter().map(|e| e.0).sum::<f32>() / ends.len() as f32;
        let left = edge(ends.iter().map(|e| (e.0 - middle, e.1)))?;
        let right = edge(ends.iter().map(|e| (e.0 - middle, e.2)))?;
        let height = ends[ends.len() - 1].0 - ends[0].0;
        let drift = left.1.abs().max(right.1.abs()) * height;
        (drift > PITCH && right.0 - left.0 > 20.0 * PITCH).then_some(Self {
            left,
            right,
            middle,
        })
    }

    fn back(&self, u: f32, v: f32) -> f32 {
        let v = v - self.middle;
        let left = self.left.0 + self.left.1 * v;
        let right = self.right.0 + self.right.1 * v;
        let place = (u - self.left.0) / (self.right.0 - self.left.0);
        left + (right - left) * place
    }
}

/// Début et fin des cinq lignes d'une portée à plat.
fn extent(small: &Plane, top: f32) -> Option<(f32, f32)> {
    let lined = |x: usize| {
        let seen = (0..5).filter(|line| {
            let y = top + *line as f32 * PITCH;
            [-1.0, 0.0, 1.0]
                .iter()
                .any(|d| small.at(x as f32, y + d) < 215.0)
        });
        seen.count() >= 4
    };
    // Les lignes couvrent presque toute la largeur : on élague les bords mal couverts.
    let columns: Vec<bool> = (0..small.width).map(lined).collect();
    let window = PITCH as usize * 2;
    let solid =
        |x: &usize| columns[*x..*x + window].iter().filter(|c| **c).count() * 10 >= window * 8;
    let left = (0..small.width.saturating_sub(window)).find(solid)?;
    let right = (0..small.width.saturating_sub(window)).rev().find(solid)? + window;
    (right > left + window * 5).then_some((left as f32, right as f32))
}

/// Droite suivie par la plupart des points (un retrait ou une ligne courte n'y changent rien) :
/// valeur en 0 et pente. Rien si trop peu de points s'accordent.
fn edge(points: impl Iterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
    let points: Vec<(f32, f32)> = points.collect();
    let near = |line: (f32, f32)| {
        let kept = points
            .iter()
            .filter(move |(v, u)| (line.0 + line.1 * v - u).abs() < PITCH * 0.6);
        kept.copied().collect::<Vec<_>>()
    };
    let mut best: Vec<(f32, f32)> = Vec::new();
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            let slope = (b.1 - a.1) / (b.0 - a.0).max(1.0);
            let kept = near((a.1 - slope * a.0, slope));
            if kept.len() > best.len() {
                best = kept;
            }
        }
    }
    if best.len() < 3 || best.len() * 5 < points.len() * 3 {
        return None;
    }
    let n = best.len() as f32;
    let (mv, mu) = best
        .iter()
        .fold((0.0, 0.0), |(v, u), p| (v + p.0 / n, u + p.1 / n));
    let (top, bottom) = best.iter().fold((0.0, 1e-6), |(t, b), p| {
        (t + (p.0 - mv) * (p.1 - mu), b + (p.0 - mv) * (p.0 - mv))
    });
    let slope = top / bottom;
    Some((mu - slope * mv, slope))
}

/// Inclinaison des traits verticaux d'une page à plat : elle varie d'un bord à l'autre et de
/// haut en bas.
#[derive(Debug, Clone, Copy)]
struct Lean {
    /// Décalage horizontal par point de hauteur : au centre, puis selon `u`, `v` et leur produit.
    base: f32,
    across: f32,
    down: f32,
    both: f32,
    centre: (f32, f32),
}

impl Lean {
    /// Rien si les traits sont déjà verticaux.
    fn of(draft: &GrayImage, flat: &Flat) -> Option<Self> {
        const PIECES: usize = 4;
        let draft = reduce(draft, 1.0);
        let centre = (draft.width as f32 / 2.0, draft.height as f32 / 2.0);
        let span = draft.width / PIECES;
        let mut seen: Vec<(f32, f32, f32, f32)> = Vec::new();
        for top in flat.draft_tops() {
            let middle = top + 2.0 * PITCH;
            for piece in 0..PIECES {
                if let Some((slope, trust)) = stems(&draft, piece * span, span, middle) {
                    let u = (piece as f32 + 0.5) * span as f32;
                    seen.push((u - centre.0, middle - centre.1, slope, trust));
                }
            }
        }
        if seen.len() < 2 {
            return None;
        }
        let [base, across, down, both] = surface(&seen);
        let lean = Self {
            base,
            across,
            down,
            both,
            centre,
        };
        // Une page déjà plate ne vient pas d'une photo de biais : on n'y touche pas pour si peu.
        let tolerance = if flat.straight { 0.04 } else { 0.012 };
        (!lean.is_straight(tolerance)).then_some(lean)
    }

    fn slope(&self, u: f32, v: f32) -> f32 {
        let (u, v) = (u - self.centre.0, v - self.centre.1);
        (self.base + self.across * u + self.down * v + self.both * u * v).clamp(-0.4, 0.4)
    }

    fn is_straight(&self, tolerance: f32) -> bool {
        let (u, v) = self.centre;
        [(0.2, 0.2), (1.8, 0.2), (1.0, 1.0), (0.2, 1.8), (1.8, 1.8)]
            .iter()
            .all(|(a, b)| self.slope(u * a, v * b).abs() < tolerance)
    }

    /// Point d'avant la correction, à la même hauteur : on suit la verticale depuis le milieu
    /// de la page.
    fn back(&self, u: f32, v: f32) -> f32 {
        const STEPS: usize = 8;
        let step = (v - self.centre.1) / STEPS as f32;
        (0..STEPS).fold(u, |u, k| {
            let at = self.centre.1 + (k as f32 + 0.5) * step;
            u + self.slope(u, at) * step
        })
    }
}

/// Redresse chaque portée autour de sa ligne du milieu, sans déplacer ses bords.
struct Staves {
    lean: Lean,
    /// Ligne du milieu de chaque portée, et hauteur redressée de part et d'autre.
    bands: Vec<(f32, f32)>,
}

impl Staves {
    fn new(lean: Lean, flat: &Flat) -> Self {
        const REACH: f32 = 6.0 * PITCH;
        let middles: Vec<f32> = flat.draft_tops().map(|top| top + 2.0 * PITCH).collect();
        let bands = (0..middles.len())
            .map(|i| {
                let gap = |other: Option<&f32>| other.map_or(f32::MAX, |m| (m - middles[i]).abs());
                let above = gap(i.checked_sub(1).and_then(|k| middles.get(k)));
                let near = above.min(gap(middles.get(i + 1)));
                (middles[i], REACH.min(near * 0.45))
            })
            .collect();
        Self { lean, bands }
    }

    fn back(&self, u: f32, v: f32) -> f32 {
        let slope = |i: usize| self.lean.slope(u, self.bands[i].0);
        let next = self.bands.partition_point(|(middle, _)| *middle <= v);
        let below = next.checked_sub(1).map(|i| {
            let (middle, reach) = self.bands[i];
            (middle + reach, slope(i) * (v - middle).min(reach))
        });
        let above = self
            .bands
            .get(next)
            .map(|(middle, reach)| (middle - reach, slope(next) * (v - middle).max(-reach)));
        u + match (below, above) {
            (Some((end, shift)), _) if v <= end => shift,
            (_, Some((start, shift))) if v >= start => shift,
            // Entre deux portées, on passe de l'une à l'autre.
            (Some((end, a)), Some((start, b))) => a + (b - a) * (v - end) / (start - end),
            (Some((_, shift)), None) | (None, Some((_, shift))) => shift,
            (None, None) => 0.0,
        }
    }
}

/// Inclinaison des hampes et des barres d'un morceau de portée, et la confiance qu'on lui fait.
fn stems(small: &Plane, from: usize, width: usize, middle: f32) -> Option<(f32, f32)> {
    let reach = PITCH * 3.5;
    let rows = (middle - reach).max(0.0) as usize..((middle + reach) as usize).min(small.height);
    // Bords verticaux des signes : les lignes de portée n'en ont pas.
    let mut edges: Vec<(f32, f32, f32)> = Vec::new();
    for y in rows {
        let row = &small.row(y)[from..from + width];
        // Chaque bord est situé à une fraction de point près : un trait peu penché ne se
        // décale même pas d'un point sur la hauteur d'une portée.
        for (x, near) in row.windows(5).enumerate() {
            let change = |i: usize| (near[i + 1] - near[i - 1]).abs() / 255.0;
            let (before, edge, after) = (change(1), change(2), change(3));
            if edge > 0.25 && edge >= before && edge > after {
                let shift = 0.5 * (before - after) / (before - 2.0 * edge + after);
                edges.push((x as f32 + 2.0 + shift, y as f32 - middle, edge));
            }
        }
    }
    if edges.len() < 80 {
        return None;
    }
    let score = |slope: f32| -> f32 {
        let mut columns = vec![0.0f32; width + 80];
        for (x, y, edge) in &edges {
            let place = x - slope * y + 40.0;
            if place >= 0.0 && place < (width + 78) as f32 {
                let part = place.fract();
                columns[place as usize] += edge * (1.0 - part);
                columns[place as usize + 1] += edge * part;
            }
        }
        // Lissées, les colonnes ne favorisent pas les abscisses entières.
        columns
            .windows(3)
            .map(|c| (c[0] + 2.0 * c[1] + c[2]) / 4.0)
            .map(|c| c * c)
            .sum()
    };
    let scores: Vec<f32> = (-40..=40).map(|k| score(k as f32 * 0.0075)).collect();
    let mean = scores.iter().sum::<f32>() / scores.len() as f32;
    let best = (0..scores.len()).max_by(|a, b| scores[*a].total_cmp(&scores[*b]))?;
    // Un pic franc : beaucoup de traits penchés pareil.
    let trust = scores[best] / mean - 1.0;
    (trust > 0.12 && best > 0 && best < 80).then_some(((best as f32 - 40.0) * 0.0075, trust))
}

/// Surface `a + b·u + c·v + d·u·v` au plus près des inclinaisons relevées.
fn surface(seen: &[(f32, f32, f32, f32)]) -> [f32; 4] {
    let powers = |u: f32, v: f32| {
        let (u, v) = (f64::from(u) / 500.0, f64::from(v) / 500.0);
        [1.0, u, v, u * v]
    };
    let mut weights: Vec<f64> = seen.iter().map(|s| f64::from(s.3)).collect();
    let mut out = [0.0f64; 4];
    for _ in 0..6 {
        let mut system = [[0.0f64; 5]; 4];
        for ((u, v, slope, _), w) in seen.iter().zip(&weights) {
            let powers = powers(*u, *v);
            for (row, p) in system.iter_mut().zip(powers) {
                for (cell, q) in row.iter_mut().zip(powers) {
                    *cell += w * p * q;
                }
                row[4] += w * p * f64::from(*slope);
            }
        }
        // Avec peu de relevés, on préfère une inclinaison uniforme.
        for (i, stiffness) in [(1, 0.25), (2, 0.25), (3, 0.5)] {
            system[i][i] += stiffness;
        }
        for i in 0..4 {
            let pivot = system[i];
            if pivot[i].abs() < 1e-9 {
                return [0.0; 4];
            }
            for (k, row) in system.iter_mut().enumerate() {
                if k != i {
                    let ratio = row[i] / pivot[i];
                    for (cell, value) in row.iter_mut().zip(pivot) {
                        *cell -= ratio * value;
                    }
                }
            }
        }
        out = std::array::from_fn(|i| system[i][4] / system[i][i]);
        for ((u, v, slope, trust), w) in seen.iter().zip(&mut weights) {
            let expected: f64 = out.iter().zip(powers(*u, *v)).map(|(a, p)| a * p).sum();
            let miss = (f64::from(*slope) - expected) / 0.02;
            *w = f64::from(*trust) / (1.0 + miss * miss);
        }
    }
    [
        out[0] as f32,
        (out[1] / 500.0) as f32,
        (out[2] / 500.0) as f32,
        (out[3] / 250_000.0) as f32,
    ]
}

/// Endroit de la photo d'un point de la page à plat, `v` à partir du haut de la première portée.
fn locate(rails: &[Rail], u: f32, v: f32) -> (f32, f32) {
    let inside = |rail: &Rail| rail.point(u, v - rail.top - 2.0);
    let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    // Portée juste au-dessus du point.
    let next = rails.partition_point(|r| r.top <= v);
    if next == 0 {
        return inside(&rails[0]);
    }
    let above = &rails[next - 1];
    let bottom = above.top + 4.0;
    match rails.get(next) {
        Some(below) if v > bottom => mix(
            above.point(u, 2.0),
            below.point(u, -2.0),
            (v - bottom) / (below.top - bottom),
        ),
        _ => inside(above),
    }
}

/// Milieu de la plus grande bande sans encre entre deux hauteurs.
fn paper_between(ink: &GrayImage, top: f32, bottom: f32) -> u32 {
    let (first, last) = (top.ceil() as u32 + 1, (bottom as u32).min(ink.height()));
    let bare = |y: u32| {
        let row = (0..ink.width()).filter(|x| ink.get_pixel(*x, y).0[0] == 0);
        row.count() as f32 <= 0.002 * ink.width() as f32
    };
    let (mut best, mut start) = ((first, first), None);
    for y in first..=last {
        if y < last && bare(y) {
            start = start.or(Some(y));
        } else if let Some(from) = start.take()
            && y - from > best.1 - best.0
        {
            best = (from, y);
        }
    }
    if best.0 == best.1 {
        first.midpoint(last)
    } else {
        best.0.midpoint(best.1)
    }
}

fn preview(gray: &GrayImage) -> Result<Vec<u8>> {
    let small;
    let image = if gray.width() > PREVIEW_WIDTH {
        let plane = reduce(gray, PREVIEW_WIDTH as f32 / gray.width() as f32);
        small = GrayImage::from_fn(plane.width as u32, plane.height as u32, |x, y| {
            Luma([plane.data[y as usize * plane.width + x as usize] as u8])
        });
        &small
    } else {
        gray
    };
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, 80)
        .encode_image(image)
        .map_err(|e| unprepared(&e))?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 12.0;
    const LEFT: u32 = 120;
    const RIGHT: u32 = 1400;

    /// Page de portées (haut et interligne de chacune), avec une barre de mesure à chaque bout.
    fn page(staves: &[(f32, f32)], height: u32) -> GrayImage {
        let mut page = GrayImage::from_pixel(1600, height, Luma([255]));
        for (top, pitch) in staves {
            let last = (top + 4.0 * pitch) as u32;
            for line in 0..5 {
                let y = (top + line as f32 * pitch) as u32;
                for (x, y) in (LEFT..RIGHT).flat_map(|x| [(x, y), (x, y + 1)]) {
                    page.put_pixel(x, y, Luma([0]));
                }
            }
            for y in *top as u32..last {
                for x in [LEFT, LEFT + 1, RIGHT - 2, RIGHT - 1] {
                    page.put_pixel(x, y, Luma([0]));
                }
            }
        }
        page
    }

    fn flat(page: &GrayImage) -> Flat {
        Flat::new(&View::new(page).unwrap())
    }

    /// Le scanner a entraîné la feuille par à-coups : une portée est plus haute que les autres,
    /// mais pas plus large.
    #[test]
    fn un_scan_etire_par_endroits_garde_sa_largeur() {
        let heights = [GAP, GAP, 1.12 * GAP, GAP, GAP, 0.95 * GAP];
        let staves: Vec<(f32, f32)> = (1u8..)
            .zip(heights)
            .map(|(i, pitch)| (160.0 * f32::from(i), pitch))
            .collect();
        let flat = flat(&page(&staves, 1250));
        assert!(flat.straight && !flat.plain);
        let ends = |rail: &Rail| [-50.0, 50.0].map(|u| rail.x(u));
        let [left, right] = ends(&flat.rails[0]);
        for rail in &flat.rails {
            let [l, r] = ends(rail);
            assert!((l - left).abs() < GAP && (r - right).abs() < GAP, "{l} {r}");
        }
    }

    /// Deux demi-pages sur une feuille : chacune est lue à la taille que le moteur préfère.
    #[test]
    fn la_taille_maximale_vaut_pour_chaque_partie_imprimee() {
        let small = 0.7 * GAP;
        let staves: Vec<(f32, f32)> = (0..10u8)
            .map(|i| {
                let lower = if i < 5 { 0.0 } else { 300.0 };
                (100.0 + 110.0 * f32::from(i) + lower, small)
            })
            .collect();
        let page = page(&staves, 1700);
        let flat = flat(&page);
        assert!((flat.pitch - BEST_PITCH).abs() < 1e-3, "{}", flat.pitch);
        let (bent, parts) = straighten(&page).unwrap();
        assert!(!bent && parts.len() == 2);
        for (image, _) in parts {
            assert!((image.width() * image.height()) as f32 <= MAX_PIXELS);
        }
    }

    #[test]
    fn met_de_cote_les_pages_qui_n_ont_pas_ete_lues() {
        let page = |index| Page {
            bent: false,
            index,
            image: GrayImage::new(1, 1),
            other: GrayImage::new(1, 1),
            preview: Vec::new(),
        };
        let mut cleaned = Cleaned {
            pages: vec![page(0), page(0), page(2)],
            ..Cleaned::default()
        };
        cleaned.set_aside(&[0, 2]);
        assert_eq!(cleaned.pages.len(), 2);
        assert_eq!(cleaned.unread, [0]);
    }
}
