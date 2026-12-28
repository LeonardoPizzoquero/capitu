//! Finds the page in a photo: the corner marks, the label beside them, and where each cell is.
use rayon::prelude::*;

use crate::algebra::{fit, perspective};
use crate::error::Error;
use crate::layout::{DOT, DOTS, Grid, Kind, Label, RINGS, TILE, pilot};
use crate::picture::Plane;

type Spot = (f64, f64);
/// The known cells of a pilot tile.
type Pattern<'a> = &'a (dyn Fn(usize, usize) -> Vec<bool> + Sync);

fn plus(a: Spot, b: Spot) -> Spot {
    (a.0 + b.0, a.1 + b.1)
}

fn times(a: Spot, k: f64) -> Spot {
    (a.0 * k, a.1 * k)
}

fn toward(a: Spot, b: Spot) -> Spot {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let long = x.hypot(y).max(1e-9);
    (x / long, y / long)
}

/// A dark patch: middle, size and how much of its box it fills.
struct Patch {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    full: f64,
}

fn patches(dark: &[bool], width: usize) -> Vec<Patch> {
    fn root(up: &mut [u32], mut k: u32) -> u32 {
        while up[k as usize] != k {
            up[k as usize] = up[up[k as usize] as usize];
            k = up[k as usize];
        }
        k
    }
    let mut up: Vec<u32> = (0..dark.len() as u32).collect();
    for k in 0..dark.len() {
        if dark[k] {
            for near in [(k % width > 0).then(|| k - 1), (k >= width).then(|| k - width)].into_iter().flatten() {
                if dark[near] {
                    let (a, b) = (root(&mut up, k as u32), root(&mut up, near as u32));
                    up[a.max(b) as usize] = a.min(b);
                }
            }
        }
    }
    let mut boxes = std::collections::HashMap::new();
    for k in (0..dark.len()).filter(|&k| dark[k]) {
        let (x, y) = (k % width, k / width);
        let b = boxes.entry(root(&mut up, k as u32)).or_insert((x, x, y, y, 0usize));
        *b = (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y), b.4 + 1);
    }
    let mut out: Vec<Patch> = boxes
        .into_values()
        .map(|(x0, x1, y0, y1, n)| {
            let (w, h) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
            Patch { x: (x0 + x1) as f64 / 2.0, y: (y0 + y1) as f64 / 2.0, w, h, full: n as f64 / (w * h) }
        })
        .filter(|p| p.w >= 5.0 && p.h >= 5.0 && p.w / p.h < 1.7 && p.h / p.w < 1.7)
        .collect();
    out.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The four corner marks, clockwise from the top left of the photo.
fn corners(grey: &Plane) -> Result<[Spot; 4], Error> {
    let mut most = 0;
    for side in [1600, 2600] {
        let k = (grey.width.max(grey.height) as f64 / f64::from(side)).round().max(1.0) as usize;
        let small = grey.smaller(k);
        for reach in [30, 60, 120, 15] {
            let mean = small.around(reach);
            let dark: Vec<bool> = small.at.iter().zip(&mean.at).map(|(v, m)| *v < m * 0.85).collect();
            let found = patches(&dark, small.width);
            let limit = small.width.max(small.height) as f64 / 8.0;
            let mut marks: Vec<(f64, f64, f64)> = Vec::new();
            for ring in found.iter().filter(|p| p.w >= 11.0 && p.w < limit && p.full < 0.8) {
                for eye in found.iter().filter(|p| p.full > 0.65) {
                    let inside =
                        (eye.x - ring.x).abs() < ring.w * 0.12 + 1.0 && (eye.y - ring.y).abs() < ring.h * 0.12 + 1.0;
                    if inside && (0.25..0.52).contains(&(eye.w / ring.w)) && (0.25..0.52).contains(&(eye.h / ring.h)) {
                        marks.push((eye.x, eye.y, ring.w.max(ring.h)));
                    }
                }
            }
            most = most.max(marks.len());
            if marks.len() < 4 {
                continue;
            }
            // Of many, the four of one size that make the largest page.
            let mut sizes: Vec<f64> = marks.iter().map(|m| m.2).collect();
            sizes.sort_by(f64::total_cmp);
            let middle = sizes[sizes.len() / 2];
            marks.retain(|m| (m.2 / middle - 1.0).abs() < 0.4);
            if marks.len() < 4 {
                continue;
            }
            let pick = |sx: f64, sy: f64| {
                let far = |m: &&(f64, f64, f64)| m.0 * sx + m.1 * sy;
                let best = marks.iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(&marks[0]);
                let half = (k as f64 - 1.0) / 2.0;
                (best.0 * k as f64 + half, best.1 * k as f64 + half)
            };
            let four = [pick(-1.0, -1.0), pick(1.0, -1.0), pick(1.0, 1.0), pick(-1.0, 1.0)];
            let apart = |a: Spot, b: Spot| (a.0 - b.0).hypot(a.1 - b.1);
            if (0..4).all(|c| apart(four[c], four[(c + 1) % 4]) > middle * k as f64 * 2.0) {
                return Ok(four);
            }
        }
    }
    Err(Error::NoCorners(most.min(3)))
}

/// Where cells near a corner mark are: the step of one cell to the right and one down.
#[derive(Clone, Copy)]
struct Steps {
    right: Spot,
    down: Spot,
}

impl Steps {
    fn at(&self, middle: Spot, x: f64, y: f64) -> Spot {
        plus(middle, plus(times(self.right, x), times(self.down, y)))
    }
}

/// Measures a cell on the mark itself: tries small turns and stretches and keeps what looks most like a mark.
fn measure(grey: &Plane, middle: Spot, right: Spot, down: Spot) -> (Steps, f64) {
    let ring = |x: f64, y: f64| {
        let far = x.abs().max(y.abs());
        match far {
            f if f < RINGS[2] as f64 => -1.0,
            f if f < RINGS[1] as f64 => 1.0,
            f if f < RINGS[0] as f64 => -1.0,
            _ => 1.0,
        }
    };
    let places: Vec<(f64, f64, f64)> = (-15..15)
        .flat_map(|j| (-15..15).map(move |i| (f64::from(i) * 2.0 + 1.0, f64::from(j) * 2.0 + 1.0)))
        .map(|(x, y)| (x, y, ring(x, y)))
        .collect();
    let like = |s: &Steps| {
        let seen: Vec<f64> = places
            .iter()
            .map(|&(x, y, _)| {
                let p = s.at(middle, x, y);
                f64::from(grey.sample(p.0, p.1))
            })
            .collect();
        let n = seen.len() as f64;
        let (mean, ideal) = (seen.iter().sum::<f64>() / n, places.iter().map(|p| p.2).sum::<f64>() / n);
        let (mut both, mut a, mut b) = (0.0, 0.0, 0.0);
        for (v, p) in seen.iter().zip(&places) {
            both += (v - mean) * (p.2 - ideal);
            a += (v - mean).powi(2);
            b += (p.2 - ideal).powi(2);
        }
        both / (a * b).sqrt().max(1e-9)
    };
    // First the size alone, then all four numbers.
    let mut best = Steps { right, down };
    let mut score = -1.0;
    let mut size = 0.4;
    while size < 24.0 {
        let s = Steps { right: times(right, size), down: times(down, size) };
        let now = like(&s);
        if now > score {
            (best, score) = (s, now);
        }
        size *= 1.04;
    }
    let cell = best.right.0.hypot(best.right.1);
    let mut by = 0.06 * cell;
    while by > 0.001 * cell {
        let mut better = false;
        for n in 0..8 {
            let mut s = best;
            let d = if n % 2 == 0 { by } else { -by };
            match n / 2 {
                0 => s.right.0 += d,
                1 => s.right.1 += d,
                2 => s.down.0 += d,
                _ => s.down.1 += d,
            }
            let now = like(&s);
            if now > score {
                (best, score, better) = (s, now, true);
            }
        }
        if !better {
            by /= 2.0;
        }
    }
    (best, score)
}

fn read_label(grey: &Plane, middle: Spot, steps: &Steps, corner: usize) -> Option<Label> {
    // The label tiles seen from the mark, whatever the size of the page.
    let sample = Grid { wide: 9, high: 9 };
    let mark = sample.marks()[corner];
    let mut dots = Vec::with_capacity(2 * DOTS * DOTS);
    for (i, j) in sample.labels()[corner] {
        let first = dots.len();
        for y in 0..DOTS {
            for x in 0..DOTS {
                let mut sum = 0.0;
                for (dx, dy) in [(1.2, 1.2), (2.8, 1.2), (1.2, 2.8), (2.8, 2.8)] {
                    let at = |tile: usize, dot: usize, d: f64, m: f64| (tile * TILE + dot * DOT) as f64 + d - m;
                    let p = steps.at(middle, at(i, x, dx, mark.0), at(j, y, dy, mark.1));
                    sum += grey.sample(p.0, p.1);
                }
                dots.push(sum);
            }
        }
        let mean = dots[first..].iter().sum::<f32>() / (DOTS * DOTS) as f32;
        dots[first..].iter_mut().for_each(|d| *d -= mean);
    }
    Label::read(&dots)
}

/// From cells to points of the photo: a perspective, bent by a smooth curve.
pub struct Map {
    flat: [f64; 9],
    bend: [Vec<f64>; 2],
    /// Highest powers of the curve, across and down.
    order: (i32, i32),
    half: Spot,
    /// Points of the photo on the side of a cell.
    pub cell: f64,
}

const BEND: i32 = 5;

/// Products of powers of `x` and `y`, the powers of `y` first, up to these orders and `most` in total.
fn powers(x: f64, y: f64, order: (i32, i32), most: i32) -> Vec<f64> {
    (0..=order.0).flat_map(|i| (0..=order.1.min(most - i)).map(move |j| x.powi(i) * y.powi(j))).collect()
}

impl Map {
    fn flat(&self, x: f64, y: f64) -> Spot {
        let h = &self.flat;
        let w = h[6] * x + h[7] * y + h[8];
        ((h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w)
    }

    fn bent(&self, x: f64, y: f64) -> Spot {
        if self.bend[0].is_empty() {
            return (0.0, 0.0);
        }
        let p = powers(x / self.half.0 - 1.0, y / self.half.1 - 1.0, self.order, BEND);
        let sum = |c: &[f64]| c.iter().zip(&p).map(|(a, b)| a * b).sum();
        (sum(&self.bend[0]), sum(&self.bend[1]))
    }

    /// The point of the photo at a place on the page, in cells.
    pub fn at(&self, x: f64, y: f64) -> Spot {
        let d = self.bent(x, y);
        self.flat(x + d.0, y + d.1)
    }
}

struct Pilots {
    tiles: Vec<(usize, usize)>,
    middles: Vec<Spot>,
}

/// How a tile lies: its shift from the flat page, and how that changes for each cell to the right and down.
#[derive(Clone, Copy, Default)]
struct Lie {
    shift: Spot,
    right: Spot,
    down: Spot,
}

impl Lie {
    /// The shift this many cells from the middle of the tile.
    fn at(&self, x: f64, y: f64) -> Spot {
        plus(self.shift, plus(times(self.right, x), times(self.down, y)))
    }
}

/// Where a pilot is best seen, near where it should be: the shift in cells and how alike it is.
struct Look<'a> {
    pattern: Pattern<'a>,
    photo: &'a Plane,
    map: &'a Map,
    reach: f64,
    step: f64,
    blur: f64,
}

impl Look<'_> {
    fn one(&self, tile: (usize, usize), lie: &Lie) -> (Spot, f64) {
        let pattern = (self.pattern)(tile.0, tile.1);
        let plane =
            Plane { width: TILE, height: TILE, at: pattern.iter().map(|&w| if w { 1.0 } else { -1.0 }).collect() }
                .blurred(self.blur);
        // The blur is not right at the edge, where the neighbours are unknown.
        let inner = 2..TILE - 2;
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let mut ideal: Vec<f32> =
            inner.clone().flat_map(|y| plane.at[y * TILE + 2..(y + 1) * TILE - 2].to_vec()).collect();
        let m = mean(&ideal);
        ideal.iter_mut().for_each(|v| *v -= m);
        let power: f32 = ideal.iter().map(|v| v * v).sum();
        let k = (1.0 / self.step).round() as usize;
        let n = (2.0 * self.reach / self.step).round() as usize + 1;
        let side = (inner.len() - 1) * k + n;
        let half = (TILE / 2) as f64;
        let start = 2.5 - self.reach - half;
        let middle = ((tile.0 * TILE) as f64 + half, (tile.1 * TILE) as f64 + half);
        let mut seen = vec![0f32; side * side];
        for (j, row) in seen.chunks_mut(side).enumerate() {
            for (i, v) in row.iter_mut().enumerate() {
                let (x, y) = (start + i as f64 * self.step, start + j as f64 * self.step);
                let shift = lie.at(x, y);
                let p = self.map.flat(middle.0 + x + shift.0, middle.1 + y + shift.1);
                *v = self.photo.sample(p.0, p.1);
            }
        }
        let mut likes = vec![0f32; n * n];
        for (at, like) in likes.iter_mut().enumerate() {
            let (dx, dy) = (at % n, at / n);
            let (mut both, mut sum, mut squares) = (0f32, 0f32, 0f32);
            for (r, row) in ideal.chunks(inner.len()).enumerate() {
                let line = &seen[(dy + r * k) * side + dx..];
                for (c, v) in row.iter().enumerate() {
                    let s = line[c * k];
                    both += s * v;
                    sum += s;
                    squares += s * s;
                }
            }
            let spread = squares - sum * sum / ideal.len() as f32;
            *like = both / (spread * power).max(1e-6).sqrt();
        }
        let best = (0..n * n).max_by(|&a, &b| likes[a].total_cmp(&likes[b])).unwrap_or(0);
        let (dx, dy) = (best % n, best / n);
        let between = |a: f32, b: f32, c: f32| {
            let curve = a - 2.0 * b + c;
            if curve < 0.0 { f64::from((0.5 * (a - c) / curve).clamp(-0.5, 0.5)) } else { 0.0 }
        };
        let fine_x = if dx > 0 && dx + 1 < n { between(likes[best - 1], likes[best], likes[best + 1]) } else { 0.0 };
        let fine_y = if dy > 0 && dy + 1 < n { between(likes[best - n], likes[best], likes[best + n]) } else { 0.0 };
        let off = |d: usize, fine: f64| (d as f64 + fine) * self.step - self.reach;
        let d = (off(dx, fine_x), off(dy, fine_y));
        (plus(lie.at(d.0, d.1), d), f64::from(likes[best]))
    }

    fn all(&self, wanted: &[((usize, usize), Lie)]) -> Vec<(Spot, f64)> {
        wanted.par_iter().map(|(tile, lie)| self.one(*tile, lie)).collect()
    }
}

const ALIKE: f64 = 0.4;

/// Follows a page that is not flat: starts at the pilots that are where they should be and walks to their neighbours.
fn walk(look: &Look, pilots: &Pilots, seen: &mut [(Spot, f64)]) {
    let apart = |a: usize, b: usize| {
        let (p, q) = (pilots.middles[a], pilots.middles[b]);
        (p.0 - q.0).hypot(p.1 - q.1) / (3 * TILE) as f64
    };
    loop {
        let good: Vec<usize> = (0..seen.len()).filter(|&k| seen[k].1 > ALIKE).collect();
        let next: Vec<(usize, Lie)> = (0..seen.len())
            .filter(|&k| seen[k].1 <= ALIKE && good.iter().filter(|&&g| apart(k, g) < 1.6).count() >= 2)
            .map(|k| {
                let mut near = good.clone();
                near.sort_by(|&a, &b| apart(k, a).total_cmp(&apart(k, b)));
                near.truncate(12);
                let order = if near.len() >= 9 { 2 } else { 1 };
                let here = pilots.middles[k];
                let scale = (3 * TILE) as f64;
                let rows: Vec<Vec<f64>> = near
                    .iter()
                    .map(|&g| {
                        powers(
                            (pilots.middles[g].0 - here.0) / scale,
                            (pilots.middles[g].1 - here.1) / scale,
                            (order, order),
                            order,
                        )
                    })
                    .collect();
                let weights: Vec<f64> = near.iter().map(|&g| apart(k, g).powi(-3)).collect();
                let shifts: Vec<Spot> = near.iter().map(|&g| seen[g].0).collect();
                let [x, y] = fit(&rows, &weights, &shifts, 0.0025);
                // `powers` puts the powers of y first.
                let slope = |c: usize| (x[c] / scale, y[c] / scale);
                (k, Lie { shift: (x[0], y[0]), right: slope(order as usize + 1), down: slope(1) })
            })
            .collect();
        let wanted: Vec<_> = next.iter().map(|&(k, lie)| (pilots.tiles[k], lie)).collect();
        let mut moved = false;
        for (&(k, _), found) in next.iter().zip(look.all(&wanted)) {
            if found.1 > ALIKE {
                seen[k] = found;
                moved = true;
            }
        }
        if !moved {
            return;
        }
    }
}

/// Fits the smooth curve to the shifts of the pilots, leaving out the ones that do not agree.
fn smooth(map: &Map, pilots: &Pilots, corners: &[Spot; 4], shifts: &[Spot], good: &[bool]) -> [Vec<f64>; 2] {
    let row = |m: &Spot| powers(m.0 / map.half.0 - 1.0, m.1 / map.half.1 - 1.0, map.order, BEND);
    // The corner marks hold the corners, where there are no pilots.
    let rows: Vec<Vec<f64>> = pilots.middles.iter().chain(corners).map(row).collect();
    let shifts: Vec<Spot> = shifts.iter().copied().chain(corners.iter().map(|_| (0.0, 0.0))).collect();
    let mut weights: Vec<f64> =
        good.iter().map(|&g| f64::from(u8::from(g))).chain(corners.iter().map(|_| 0.2)).collect();
    let mut bend = fit(&rows, &weights, &shifts, 1e-4);
    for _ in 0..4 {
        let sum = |c: &[f64], row: &[f64]| c.iter().zip(row).map(|(a, b)| a * b).sum::<f64>();
        let off: Vec<f64> =
            rows.iter().zip(&shifts).map(|(r, s)| (sum(&bend[0], r) - s.0).hypot(sum(&bend[1], r) - s.1)).collect();
        let mut sorted: Vec<f64> = off.iter().zip(good).filter(|(_, g)| **g).map(|(o, _)| *o).collect();
        sorted.sort_by(f64::total_cmp);
        let limit = (5.0 * sorted[sorted.len() / 2]).max(0.9);
        for ((w, o), &g) in weights.iter_mut().zip(&off).zip(good) {
            *w = f64::from(u8::from(g && *o < limit));
        }
        bend = fit(&rows, &weights, &shifts, 1e-4);
    }
    bend
}

fn place(grey: &Plane, grid: Grid, marks: [Spot; 4], pattern: Pattern) -> Result<Map, Error> {
    let (w, h) = grid.cells();
    let from = grid.marks();
    let long = |a: Spot, b: Spot| (a.0 - b.0).hypot(a.1 - b.1);
    let cell =
        (long(marks[0], marks[1]) / (from[1].0 - from[0].0) + long(marks[1], marks[2]) / (from[2].1 - from[1].1)) / 2.0;
    let order = (((grid.wide as i32 + 1) / 3 - 1).min(BEND), ((grid.high as i32 + 1) / 3 - 1).min(BEND));
    let mut map = Map {
        flat: perspective(from, marks),
        bend: [vec![], vec![]],
        order,
        half: (w as f64 / 2.0, h as f64 / 2.0),
        cell,
    };
    let tiles = grid.tiles(Kind::Pilot);
    let middle = |k: usize| (k * TILE + TILE / 2) as f64;
    let pilots = Pilots { middles: tiles.iter().map(|&(i, j)| (middle(i), middle(j))).collect(), tiles };
    let from_map = |map: &Map| -> Vec<((usize, usize), Lie)> {
        let lie = |m: &Spot| {
            let shift = map.bent(m.0, m.1);
            let slope = |x: f64, y: f64| times(plus(map.bent(m.0 + 8.0 * x, m.1 + 8.0 * y), times(shift, -1.0)), 0.125);
            Lie { shift, right: slope(1.0, 0.0), down: slope(0.0, 1.0) }
        };
        pilots.tiles.iter().zip(&pilots.middles).map(|(&t, m)| (t, lie(m))).collect()
    };
    let mut seen;
    {
        let soft = grey.blurred(1.2 * cell);
        let look = Look { pattern, photo: &soft, map: &map, reach: 8.0, step: 1.0, blur: 1.5 };
        seen = look.all(&from_map(&map));
        walk(&look, &pilots, &mut seen);
    }
    for (reach, step, blur) in [(3.0, 0.5, 1.2), (2.0, 0.5, 0.8), (1.0, 0.25, 0.6), (1.0, 0.25, 0.6)] {
        let limit = if reach > 2.5 { ALIKE } else { 0.15 };
        let good: Vec<bool> = seen.iter().map(|s| s.1 > limit).collect();
        if good.iter().filter(|g| **g).count() * 2 < seen.len() {
            return Err(Error::NoGrid);
        }
        let shifts: Vec<Spot> = seen.iter().map(|s| s.0).collect();
        map.bend = smooth(&map, &pilots, &from, &shifts, &good);
        let soft = grey.blurred((blur * cell * 0.7).max(0.3));
        seen = Look { pattern, photo: &soft, map: &map, reach, step, blur }.all(&from_map(&map));
    }
    let good: Vec<bool> = seen.iter().map(|s| s.1 > 0.15).collect();
    if good.iter().filter(|g| **g).count() * 2 < seen.len() {
        return Err(Error::NoGrid);
    }
    let shifts: Vec<Spot> = seen.iter().map(|s| s.0).collect();
    map.bend = smooth(&map, &pilots, &from, &shifts, &good);
    Ok(map)
}

/// Finds the page in a photo.
pub fn find(grey: &Plane) -> Result<(Label, Map), Error> {
    let seen = corners(grey)?;
    for turn in 0..4 {
        let marks: [Spot; 4] = std::array::from_fn(|k| seen[(k + turn) % 4]);
        let read = (0..4).into_par_iter().find_map_first(|c| {
            let right = if c < 2 { toward(marks[0], marks[1]) } else { toward(marks[3], marks[2]) };
            let down = if c % 3 == 0 { toward(marks[0], marks[3]) } else { toward(marks[1], marks[2]) };
            let (steps, _) = measure(grey, marks[c], right, down);
            let tries = [0.0, 0.015, -0.015, 0.03, -0.03];
            tries
                .iter()
                .flat_map(|a| tries.iter().map(move |b| (a, b)))
                .flat_map(|p| tries.iter().map(move |c| (p, c)))
                .find_map(|((a, b), t)| {
                    let s = Steps {
                        right: plus(times(steps.right, 1.0 + a), times(steps.down, *t)),
                        down: plus(times(steps.down, 1.0 + b), times(steps.right, -t)),
                    };
                    read_label(grey, marks[c], &s, c)
                })
        });
        if let Some(label) = read {
            return Ok((label, place(grey, label.grid, marks, &pilot)?));
        }
    }
    Err(Error::NoLabel)
}

/// For the checks against real photos taken before the format was final.
#[cfg(test)]
pub fn place_known(grey: &Plane, grid: Grid, pattern: Pattern) -> Result<Map, Error> {
    place(grey, grid, corners(grey)?, pattern)
}
