//! Repère les portées d'une page et la façon dont elle est déformée.
//!
//! Une photo prise de biais, ou une feuille gondolée, penche et courbe chaque portée à sa
//! façon. On suit donc chacune de gauche à droite, bande après bande, puis on lisse le tracé.

use crate::pixels::Plane;

/// Interligne de l'image de travail, en points.
pub const PITCH: f32 = 12.0;
/// Largeur d'une bande, en interlignes.
const STRIP: f32 = 2.0;
/// Netteté minimale des cinq lignes dans une bande (0 à 1).
const CLEAR: f32 = 0.42;

/// Portée suivie sur la page. Les coordonnées sont celles de l'image de travail.
#[derive(Debug, Clone)]
pub struct Staff {
    pub left: f32,
    pub right: f32,
    /// Hauteur de la ligne du milieu, tous les `step` points à partir de `first`.
    middle: Vec<f32>,
    first: f32,
    step: f32,
    /// Interligne : à gauche et à droite de la portée.
    pitch: [f32; 2],
}

impl Staff {
    /// Hauteur de la ligne du milieu. Hors de la portée, elle se prolonge tout droit.
    pub fn y(&self, x: f32) -> f32 {
        let place = (x - self.first) / self.step;
        let last = self.middle.len() - 1;
        if place <= 0.0 || place >= last as f32 {
            let end = if place <= 0.0 { 0 } else { last };
            return self.middle[end] + self.slope(x) * (x - self.first - end as f32 * self.step);
        }
        let k = place as usize;
        self.middle[k] + (self.middle[k + 1] - self.middle[k]) * (place - k as f32)
    }

    /// Pente, moyennée sur quelques interlignes.
    pub fn slope(&self, x: f32) -> f32 {
        const AROUND: usize = 3;
        let last = self.middle.len() - 1;
        let centre = ((x - self.first) / self.step).clamp(0.0, last as f32) as usize;
        let from = centre
            .saturating_sub(AROUND)
            .min(last.saturating_sub(AROUND));
        let to = (centre + AROUND).max(AROUND).min(last);
        if to == from {
            return 0.0;
        }
        (self.middle[to] - self.middle[from]) / ((to - from) as f32 * self.step)
    }

    pub fn pitch(&self, x: f32) -> f32 {
        let t = ((x - self.left) / (self.right - self.left).max(1.0)).clamp(0.0, 1.0);
        self.pitch[0] + (self.pitch[1] - self.pitch[0]) * t
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }
}

/// Cinq lignes vues dans une bande.
#[derive(Debug, Clone, Copy)]
struct Sight {
    y: f32,
    pitch: f32,
    clarity: f32,
}

#[derive(Debug)]
struct Track {
    points: Vec<(f32, Sight)>,
    slope: f32,
    strip: usize,
}

/// Portées de la page, de haut en bas. `ink` va de 0 (papier) à 1 (encre), à l'échelle où
/// l'interligne vaut à peu près [`PITCH`].
pub fn find(ink: &Plane) -> Vec<Staff> {
    let step = (PITCH * STRIP) as usize;
    let views: Vec<Vec<Sight>> = (0..ink.width / step)
        .map(|strip| look(ink, strip * step, step))
        .collect();
    let mut tracks: Vec<Track> = Vec::new();
    for (strip, sights) in views.iter().enumerate() {
        let x = (strip as f32 + 0.5) * step as f32;
        let mut taken = vec![false; sights.len()];
        // Les portées les mieux établies choisissent d'abord.
        let mut order: Vec<usize> = (0..tracks.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(tracks[*i].points.len()));
        for i in order {
            let track = &mut tracks[i];
            let Some((from, last)) = track.points.last().copied() else {
                continue;
            };
            if strip - track.strip > 10 {
                continue;
            }
            let expected = last.y + track.slope * (x - from);
            let reach = PITCH * if track.points.len() < 4 { 0.45 } else { 0.35 };
            let found = sights
                .iter()
                .enumerate()
                .filter(|(k, s)| {
                    !taken[*k]
                        && (s.y - expected).abs() < reach
                        && (s.pitch / last.pitch - 1.0).abs() < 0.13
                })
                .min_by(|a, b| {
                    let gap = |s: &Sight| (s.y - expected).abs();
                    gap(a.1).total_cmp(&gap(b.1))
                });
            if let Some((k, sight)) = found {
                taken[k] = true;
                track.points.push((x, *sight));
                track.strip = strip;
                track.slope = recent_slope(&track.points);
            }
        }
        for (sight, taken) in sights.iter().zip(taken) {
            if !taken {
                tracks.push(Track {
                    points: vec![(x, *sight)],
                    slope: 0.0,
                    strip,
                });
            }
        }
    }
    let pieces = join(tracks);
    let longest = pieces.iter().map(|p| p.len()).max().unwrap_or(0);
    let kept: Vec<_> = pieces
        .into_iter()
        .filter(|p| p.len() >= 5 && p.len() * 8 >= longest)
        .map(|p| extend(p, &views, step as f32))
        .collect();
    fit(kept, ink.width as f32, step as f32)
}

/// Reprend le suivi vers la gauche : une portée peut n'avoir été reconnue qu'après sa clé.
fn extend(mut points: Vec<(f32, Sight)>, views: &[Vec<Sight>], step: f32) -> Vec<(f32, Sight)> {
    points.reverse();
    let mut missed = 0;
    let first = (points[points.len() - 1].0 / step) as usize;
    for strip in (0..first).rev() {
        let x = (strip as f32 + 0.5) * step;
        let (from, last) = points[points.len() - 1];
        let expected = last.y + recent_slope(&points) * (x - from);
        let near = views[strip]
            .iter()
            .filter(|s| (s.y - expected).abs() < PITCH * 0.45)
            .min_by(|a, b| (a.y - expected).abs().total_cmp(&(b.y - expected).abs()));
        match near {
            Some(sight) => {
                points.push((x, *sight));
                missed = 0;
            }
            None => missed += 1,
        }
        if missed > 12 {
            break;
        }
    }
    points.reverse();
    points
}

/// Pente sur les dernières bandes.
fn recent_slope(points: &[(f32, Sight)]) -> f32 {
    let recent = &points[points.len().saturating_sub(10)..];
    if recent.len() < 3 {
        return 0.0;
    }
    line(recent.iter().map(|(x, s)| (*x, s.y))).1
}

/// Droite des moindres carrés : valeur moyenne et pente.
fn line(points: impl Iterator<Item = (f32, f32)> + Clone) -> (f32, f32) {
    let n = points.clone().count().max(1) as f32;
    let mx = points.clone().map(|p| p.0).sum::<f32>() / n;
    let my = points.clone().map(|p| p.1).sum::<f32>() / n;
    let (mut top, mut bottom) = (0.0, 1e-6);
    for (x, y) in points {
        top += (x - mx) * (y - my);
        bottom += (x - mx) * (x - mx);
    }
    (my, top / bottom)
}

/// Cherche les groupes de cinq lignes régulières dans une bande verticale.
fn look(ink: &Plane, from: usize, width: usize) -> Vec<Sight> {
    let profile: Vec<f32> = (0..ink.height)
        .map(|y| ink.row(y)[from..from + width].iter().sum::<f32>() / width as f32)
        .collect();
    let at = |y: f32| -> f32 {
        let i = y as usize;
        let f = y - i as f32;
        profile[i] * (1.0 - f) + profile[i + 1] * f
    };
    // Une ligne fine peut tomber entre deux rangées : on les réunit.
    let stroke = |y: f32| (at(y - 0.5) + at(y + 0.5)).min(1.0);
    let mut found: Vec<Sight> = Vec::new();
    let margin = PITCH * 3.0;
    let mut y = margin;
    while y < ink.height as f32 - margin - 1.0 {
        let mut best: Option<Sight> = None;
        for k in 0..13 {
            let pitch = PITCH * (0.7 + 0.05 * k as f32);
            let lines: [f32; 5] = std::array::from_fn(|i| stroke(y + (i as f32 - 2.0) * pitch));
            let faint = lines.iter().fold(1.0f32, |m, v| m.min(*v));
            if faint < 0.2 {
                continue;
            }
            let gaps: f32 = (0..4)
                .map(|i| at(y + (i as f32 - 1.5) * pitch))
                .sum::<f32>()
                / 4.0;
            let clarity = lines.iter().sum::<f32>() / 5.0 * 0.6 + faint * 0.4 - gaps;
            if clarity > CLEAR && best.is_none_or(|b| clarity > b.clarity) {
                best = Some(Sight { y, pitch, clarity });
            }
        }
        if let Some(sight) = best {
            match found.last_mut() {
                // Une seule portée tous les trois interlignes : la plus nette.
                Some(last) if sight.y - last.y < PITCH * 3.0 => {
                    if sight.clarity > last.clarity {
                        *last = sight;
                    }
                }
                _ => found.push(sight),
            }
        }
        y += 0.5;
    }
    found
}

/// Réunit les morceaux d'une même portée, interrompue par une tache ou un accord serré.
fn join(tracks: Vec<Track>) -> Vec<Vec<(f32, Sight)>> {
    let mut pieces: Vec<Vec<(f32, Sight)>> = tracks
        .into_iter()
        .map(|t| t.points)
        .filter(|p| p.len() >= 2)
        .collect();
    pieces.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    let mut out: Vec<Vec<(f32, Sight)>> = Vec::new();
    for piece in pieces {
        let (x, first) = piece[0];
        let host = out.iter_mut().find(|p| {
            let (end, last) = p[p.len() - 1];
            let expected = last.y + recent_slope(p) * (x - end);
            x > end && (first.y - expected).abs() < PITCH * 0.8
        });
        match host {
            Some(host) => host.extend(piece),
            None => out.push(piece),
        }
    }
    out
}

/// Lisse le tracé de chaque portée.
fn fit(pieces: Vec<Vec<(f32, Sight)>>, width: f32, step: f32) -> Vec<Staff> {
    let mut staves: Vec<Staff> = pieces
        .iter()
        .map(|points| {
            let (first, last) = (points[0].0, points[points.len() - 1].0);
            let count = ((last - first) / step).round() as usize + 1;
            let mut heights = vec![None; count];
            for (x, sight) in points {
                heights[((x - first) / step).round() as usize] = Some(sight.y);
            }
            // L'interligne varie peu : une droite suffit, et une constante si on en voit peu.
            let (mean, slope) = line(points.iter().map(|(x, s)| (*x, s.pitch)));
            let centre = points.iter().map(|p| p.0).sum::<f32>() / points.len() as f32;
            let slope = if last - first > width * 0.4 {
                slope
            } else {
                0.0
            };
            Staff {
                left: first - step / 2.0,
                right: last + step / 2.0,
                middle: smooth(&heights),
                first,
                step,
                pitch: [first, last].map(|x| mean + slope * (x - centre)),
            }
        })
        .collect();
    let centre = |s: &Staff| s.y(width / 2.0);
    staves.sort_by(|a, b| centre(a).total_cmp(&centre(b)));
    // Deux tracés qui se recouvrent n'en font qu'un : des barres de croches sous une portée
    // passent parfois pour ses lignes.
    staves.dedup_by(|b, a| {
        let (from, to) = (a.left.max(b.left), a.right.min(b.right));
        let x = (from + to) / 2.0;
        let same = from < to && (a.y(x) - b.y(x)).abs() < PITCH * 4.5;
        if same && b.width() > a.width() {
            *a = b.clone();
        }
        same
    });
    staves
}

/// Courbe souple au plus près des hauteurs relevées : elle suit une feuille gondolée, comble
/// les trous et ignore les valeurs aberrantes.
fn smooth(heights: &[Option<f32>]) -> Vec<f32> {
    /// Raideur de la courbe.
    const STIFFNESS: f64 = 12.0;
    let n = heights.len();
    let known = || {
        heights
            .iter()
            .enumerate()
            .filter_map(|(i, h)| Some((i, (*h)?)))
    };
    if known().count() < 3 || n < 3 {
        let (mean, slope) = line(
            known()
                .map(|(i, h)| (i as f32, h))
                .collect::<Vec<_>>()
                .into_iter(),
        );
        let centre = known().map(|p| p.0 as f32).sum::<f32>() / known().count().max(1) as f32;
        return (0..n).map(|i| mean + slope * (i as f32 - centre)).collect();
    }
    let mut weights = vec![1.0f64; n];
    let mut out = vec![0.0f64; n];
    for _ in 0..5 {
        // Système à cinq diagonales : attache aux points, et courbure la plus faible possible.
        let mut bands = vec![[0.0f64; 3]; n];
        let mut wanted = vec![0.0f64; n];
        for (i, height) in known() {
            bands[i][0] += weights[i];
            wanted[i] += weights[i] * f64::from(height);
        }
        for i in 0..n - 2 {
            // (a - 2b + c)²
            bands[i][0] += STIFFNESS;
            bands[i][1] -= 2.0 * STIFFNESS;
            bands[i][2] += STIFFNESS;
            bands[i + 1][0] += 4.0 * STIFFNESS;
            bands[i + 1][1] -= 2.0 * STIFFNESS;
            bands[i + 2][0] += STIFFNESS;
        }
        out = solve(bands, wanted);
        for (i, height) in known() {
            let miss = (out[i] - f64::from(height)) / 0.8;
            weights[i] = 1.0 / (1.0 + miss * miss);
        }
    }
    out.into_iter().map(|v| v as f32).collect()
}

/// Résout un système symétrique à cinq diagonales, dont on donne la moitié supérieure.
fn solve(mut bands: Vec<[f64; 3]>, mut wanted: Vec<f64>) -> Vec<f64> {
    let n = bands.len();
    for i in 0..n {
        let [pivot, near, far] = bands[i];
        for (k, value) in [(1, near), (2, far)] {
            if i + k >= n {
                continue;
            }
            let ratio = value / pivot;
            bands[i + k][0] -= ratio * value;
            if k == 1 && i + 2 < n {
                bands[i + 1][1] -= ratio * far;
            }
            wanted[i + k] -= ratio * wanted[i];
        }
    }
    for i in (0..n).rev() {
        let [pivot, near, far] = bands[i];
        let mut value = wanted[i];
        if i + 1 < n {
            value -= near * wanted[i + 1];
        }
        if i + 2 < n {
            value -= far * wanted[i + 2];
        }
        wanted[i] = value / pivot;
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::Range;

    /// Page de portées dont la ligne du milieu suit `shape`.
    fn page(count: usize, shape: impl Fn(usize, f32) -> f32, right: f32) -> Plane {
        let mut plane = Plane::new(900, 120 * count + 80);
        for staff in 0..count {
            for x in 40..(900.0 * right) as usize {
                for line in 0..5 {
                    let y = shape(staff, x as f32) + (line as f32 - 2.0) * PITCH;
                    let (row, part) = (y as usize, y.fract());
                    plane.data[row * 900 + x] = 1.0 - part;
                    plane.data[(row + 1) * 900 + x] = part;
                }
            }
        }
        plane
    }

    #[test]
    fn suit_des_portees_courbes() {
        let shape = |s: usize, x: f32| {
            let t = (x - 450.0) / 450.0;
            100.0 + s as f32 * 120.0 + 14.0 * t + 9.0 * t * t
        };
        let staves = find(&page(4, shape, 0.95));
        assert_eq!(staves.len(), 4);
        for (i, staff) in staves.iter().enumerate() {
            for x in [60.0, 300.0, 600.0, 840.0] {
                assert!((staff.y(x) - shape(i, x)).abs() < 0.5, "{i} en {x}");
                assert!((staff.pitch(x) - PITCH).abs() < 0.4);
            }
            assert!(staff.left < 60.0 && staff.right > 830.0);
        }
    }

    #[test]
    fn rien_sur_une_page_sans_portee() {
        let mut plane = Plane::new(900, 500);
        assert!(find(&plane).is_empty());
        // Des lignes de texte ou un cadre ne sont pas des portées.
        for y in [100, 130, 160, 260] {
            plane.data[y * 900..y * 900 + 800].fill(1.0);
        }
        assert!(find(&plane).is_empty());
    }

    /// Des barres de croches sous une portée ont pu passer pour une autre portée.
    #[test]
    fn deux_portees_ne_se_recouvrent_pas() {
        let track = |y: f32, strips: Range<u8>| -> Vec<(f32, Sight)> {
            let sight = Sight {
                y,
                pitch: PITCH,
                clarity: 0.6,
            };
            strips.map(|k| (24.0 * f32::from(k), sight)).collect()
        };
        let pieces = vec![
            track(100.0, 1..36),
            track(139.0, 8..20),
            track(260.0, 1..36),
        ];
        let staves = fit(pieces, 900.0, 24.0);
        let middles: Vec<f32> = staves.iter().map(|s| s.y(400.0).round()).collect();
        assert_eq!(middles, [100.0, 260.0]);
    }

    #[test]
    fn la_courbe_ignore_les_valeurs_aberrantes() {
        let wave = |i: usize| 50.0 + 6.0 * (i as f32 / 14.0).sin();
        let mut heights: Vec<Option<f32>> = (0..60).map(|i| Some(wave(i))).collect();
        heights[20] = Some(90.0);
        heights[30..36].fill(None);
        for (i, y) in smooth(&heights).iter().enumerate() {
            assert!(
                (y - wave(i)).abs() < 0.35,
                "{i} : {y} au lieu de {}",
                wave(i)
            );
        }
        assert_eq!(smooth(&[Some(3.0)]), [3.0]);
    }
}
