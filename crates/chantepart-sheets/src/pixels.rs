//! Opérations de base sur les images en niveaux de gris.

use image::GrayImage;

/// Image de nombres réels, ligne par ligne.
#[derive(Debug, Clone)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

impl Plane {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0.0; width * height],
        }
    }

    pub fn row(&self, y: usize) -> &[f32] {
        &self.data[y * self.width..(y + 1) * self.width]
    }

    /// Valeur entre quatre points ; les bords se prolongent.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let v = |x: usize, y: usize| self.data[y * self.width + x];
        let top = v(x0, y0) * (1.0 - fx) + v(x1, y0) * fx;
        let bottom = v(x0, y1) * (1.0 - fx) + v(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

/// Réduit une image en faisant la moyenne des surfaces. `factor` ≤ 1.
pub fn reduce(image: &GrayImage, factor: f32) -> Plane {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let width = ((w as f32 * factor) as usize).max(1);
    let height = ((h as f32 * factor) as usize).max(1);
    let spans = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                let first = a as usize;
                let last = (b.ceil() as usize).min(from).max(first + 1);
                let weights = (first..last)
                    .map(|k| ((k + 1) as f32).min(b) - (k as f32).max(a))
                    .map(|s| s.max(1e-6) / step)
                    .collect();
                (first, weights)
            })
            .collect()
    };
    let columns = spans(w, width);
    let rows = spans(h, height);
    let raw = image.as_raw();
    let mut out = Plane::new(width, height);
    let mut line = vec![0.0f32; w];
    for (y, (first, weights)) in rows.iter().enumerate() {
        line.fill(0.0);
        for (k, weight) in weights.iter().enumerate() {
            let source = &raw[(first + k) * w..(first + k + 1) * w];
            for (sum, value) in line.iter_mut().zip(source) {
                *sum += f32::from(*value) * weight;
            }
        }
        for (x, (first, weights)) in columns.iter().enumerate() {
            out.data[y * width + x] = weights
                .iter()
                .enumerate()
                .map(|(k, weight)| line[first + k] * weight)
                .sum();
        }
    }
    out
}

/// Maximum (ou minimum) dans un carré de côté `2 * radius + 1`.
pub fn spread(plane: &Plane, radius: usize, pick: fn(f32, f32) -> f32) -> Plane {
    let (w, h) = (plane.width, plane.height);
    // Un filtre séparable : les lignes, puis les colonnes.
    let mut across = Plane::new(w, h);
    for y in 0..h {
        let row = plane.row(y);
        for x in 0..w {
            let range = x.saturating_sub(radius)..(x + radius + 1).min(w);
            across.data[y * w + x] = row[range].iter().copied().reduce(pick).unwrap_or(0.0);
        }
    }
    let mut out = Plane::new(w, h);
    for y in 0..h {
        let rows = y.saturating_sub(radius)..(y + radius + 1).min(h);
        let (first, rest) = (rows.start, rows.start + 1..rows.end);
        let mut line = across.row(first).to_vec();
        for k in rest {
            for (best, value) in line.iter_mut().zip(across.row(k)) {
                *best = pick(*best, *value);
            }
        }
        out.data[y * w..(y + 1) * w].copy_from_slice(&line);
    }
    out
}

/// Moyenne dans un carré de côté `2 * radius + 1`.
pub fn blur(plane: &Plane, radius: usize) -> Plane {
    let (w, h) = (plane.width, plane.height);
    // Sommes cumulées : le coût ne dépend pas du rayon.
    let mut sums = vec![0.0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut line = 0.0;
        for x in 0..w {
            line += f64::from(plane.data[y * w + x]);
            sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + line;
        }
    }
    let mut out = Plane::new(w, h);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(radius), (y + radius + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(radius), (x + radius + 1).min(w));
            let s = |x: usize, y: usize| sums[y * (w + 1) + x];
            let total = s(x1, y1) - s(x0, y1) - s(x1, y0) + s(x0, y0);
            out.data[y * w + x] = (total / ((x1 - x0) * (y1 - y0)) as f64) as f32;
        }
    }
    out
}

/// Seuil qui sépare au mieux deux familles de valeurs (méthode d'Otsu).
pub fn otsu(histogram: &[u64; 256]) -> u8 {
    let total: u64 = histogram.iter().sum();
    let sum: f64 = (0..256).map(|i| i as f64 * histogram[i] as f64).sum();
    let (mut below, mut sum_below) = (0u64, 0.0);
    let (mut best, mut threshold) = (0.0, 127);
    for (i, count) in histogram.iter().enumerate() {
        below += count;
        sum_below += i as f64 * *count as f64;
        let above = total - below;
        if below == 0 || above == 0 {
            continue;
        }
        let gap = sum_below / below as f64 - (sum - sum_below) / above as f64;
        let score = below as f64 * above as f64 * gap * gap;
        if score > best {
            (best, threshold) = (score, i);
        }
    }
    threshold as u8
}

pub fn histogram(values: impl IntoIterator<Item = u8>) -> [u64; 256] {
    let mut out = [0; 256];
    for v in values {
        out[usize::from(v)] += 1;
    }
    out
}

/// Déformation d'une image : pour un point sur `step` de l'image produite, l'endroit de
/// l'image d'origine d'où il vient.
#[derive(Debug, Clone)]
pub struct Mesh {
    step: u32,
    columns: usize,
    points: Vec<(f32, f32)>,
}

impl Mesh {
    /// Relève la déformation `place` pour une image de cette taille.
    pub fn new(width: u32, height: u32, place: impl Fn(f32, f32) -> (f32, f32)) -> Self {
        const STEP: u32 = 16;
        let columns = (width / STEP + 2) as usize;
        let rows = (height / STEP + 2) as usize;
        let points = (0..rows * columns)
            .map(|i| {
                let (u, v) = (i % columns, i / columns);
                place((u as u32 * STEP) as f32, (v as u32 * STEP) as f32)
            })
            .collect();
        Self {
            step: STEP,
            columns,
            points,
        }
    }
}

/// Applique une déformation. L'interpolation est cubique : les traits fins restent nets.
pub fn remap(source: &GrayImage, width: u32, height: u32, mesh: &Mesh) -> GrayImage {
    let (w, h) = (source.width() as i64, source.height() as i64);
    let raw = source.as_raw();
    let value = |x: i64, y: i64| -> f32 {
        if x < 0 || y < 0 || x >= w || y >= h {
            255.0
        } else {
            f32::from(raw[(y * w + x) as usize])
        }
    };
    let cubic = |a: f32, b: f32, c: f32, d: f32, t: f32| {
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
        let c3 = 0.5 * (d - a) + 1.5 * (b - c);
        ((c3 * t + c2) * t + c1) * t + b
    };
    let step = mesh.step as f32;
    let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let draw = |v: u32, out: &mut [u8], line: &mut [(f32, f32)]| {
        let top = (v / mesh.step) as usize * mesh.columns;
        let part = (v % mesh.step) as f32 / step;
        for (k, point) in line.iter_mut().enumerate() {
            *point = mix(
                mesh.points[top + k],
                mesh.points[top + mesh.columns + k],
                part,
            );
        }
        for (u, pixel) in (0..width).zip(out) {
            let k = (u / mesh.step) as usize;
            let (x, y) = mix(line[k], line[k + 1], (u % mesh.step) as f32 / step);
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (x - x0, y - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            if x0 < -2 || y0 < -2 || x0 > w + 1 || y0 > h + 1 {
                *pixel = 255;
                continue;
            }
            let inside = x0 > 0 && y0 > 0 && x0 + 2 < w && y0 + 2 < h;
            let row = |dy: i64| {
                let y = y0 + dy;
                if inside {
                    // Loin des bords, quatre points voisins se lisent d'un coup.
                    let start = (y * w + x0 - 1) as usize;
                    let [a, b, c, d] = [0, 1, 2, 3].map(|k| f32::from(raw[start..start + 4][k]));
                    return cubic(a, b, c, d, fx);
                }
                cubic(
                    value(x0 - 1, y),
                    value(x0, y),
                    value(x0 + 1, y),
                    value(x0 + 2, y),
                    fx,
                )
            };
            let mixed = cubic(row(-1), row(0), row(1), row(2), fy);
            *pixel = (mixed + 0.5).clamp(0.0, 255.0) as u8;
        }
    };
    let mut out = GrayImage::new(width, height);
    // Chaque cœur dessine une bande de la page.
    let band = height.div_ceil(workers() as u32).max(1);
    std::thread::scope(|threads| {
        let size = (width * band).max(1) as usize;
        for (first, rows) in (0..).step_by(band as usize).zip(out.chunks_mut(size)) {
            let draw = &draw;
            threads.spawn(move || {
                let mut line = vec![(0.0, 0.0); mesh.columns];
                for (v, row) in (first..).zip(rows.chunks_mut(width.max(1) as usize)) {
                    draw(v, row, &mut line);
                }
            });
        }
    });
    out
}

/// Nombre de fils à employer. Au-delà de huit, le gain ne vaut plus la mémoire.
pub fn workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn reduit_sans_perdre_d_encre() {
        let image = GrayImage::from_fn(90, 60, |x, y| Luma([((x * 7 + y * 13) % 256) as u8]));
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let whole = reduce(&image, 1.0);
        let half = reduce(&image, 0.37);
        assert_eq!((half.width, half.height), (33, 22));
        assert!((mean(&whole.data) - mean(&half.data)).abs() < 1.5);
    }

    #[test]
    fn filtres() {
        let mut plane = Plane::new(9, 9);
        plane.data[4 * 9 + 4] = 9.0;
        let grown = spread(&plane, 1, f32::max);
        assert_eq!(grown.data.iter().filter(|v| **v == 9.0).count(), 9);
        assert_eq!(spread(&grown, 1, f32::min).data, plane.data);
        assert!((blur(&plane, 1).data[4 * 9 + 4] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn seuil_entre_encre_et_papier() {
        let values = (0..100).map(|i| if i < 20 { 30 + i } else { 220 });
        let threshold = otsu(&histogram(values));
        assert!((49..220).contains(&threshold));
    }

    #[test]
    fn deplacement_exact() {
        let image = GrayImage::from_fn(20, 20, |x, y| Luma([(x * 5 + y * 3) as u8]));
        let mesh = Mesh::new(10, 10, |u, v| (u + 4.5, v + 2.0));
        let moved = remap(&image, 10, 10, &mesh);
        // Sur un dégradé, l'interpolation est exacte.
        assert_eq!(moved.get_pixel(3, 4), &Luma([56]));
    }
}
