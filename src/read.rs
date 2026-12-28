//! Reads the cells of a page: how sure it is that each one is white.
//!
//! The camera mixes each cell with its neighbours. The pilots, whose pattern is known, teach how to take them apart: a weight for
//! each of the points around a cell, learned again for each part of the page.
use rayon::prelude::*;

use crate::algebra::solve;
use crate::find::Map;
use crate::layout::{Grid, Kind, TILE, pilot};
use crate::picture::Plane;

const CELLS: usize = TILE * TILE;
/// Places looked at around a cell, in cells, in each direction.
const AROUND: [f64; 7] = [-1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5];
/// The noise of real photos is not a perfect bell curve; without this the reader would trust its cells too much.
const CAUTION: f32 = 0.7;
/// How far a pilot teaches, in tiles.
const FAR: f64 = 6.0;

/// The inputs of all cells of a tile: one row per cell, the last input is always one.
fn inputs(planes: &[Plane], map: &Map, (i, j): (usize, usize)) -> Vec<f32> {
    let (x0, y0) = ((i * TILE) as f64 + 0.5, (j * TILE) as f64 + 0.5);
    let half = TILE as f64 / 2.0;
    let (a, b, c) =
        (map.at(x0 + half, y0 + half), map.at(x0 + half + 1.0, y0 + half), map.at(x0 + half, y0 + half + 1.0));
    let (right, down) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
    let places: Vec<(f64, f64)> = AROUND
        .iter()
        .flat_map(|dy| AROUND.iter().map(move |dx| (dx * right.0 + dy * down.0, dx * right.1 + dy * down.1)))
        .collect();
    let mut out = Vec::with_capacity(CELLS * (places.len() * planes.len() + 1));
    for y in 0..TILE {
        for x in 0..TILE {
            let p = map.at(x0 + x as f64, y0 + y as f64);
            for plane in planes {
                out.extend(places.iter().map(|d| plane.sample(p.0 + d.0, p.1 + d.1)));
            }
            out.push(1.0);
        }
    }
    out
}

/// What one pilot teaches: the products of its inputs with each other and with its pattern.
struct Lesson {
    products: Vec<f32>,
    answers: Vec<f32>,
}

fn learn(rows: &[f32], n: usize, white: &[bool]) -> Lesson {
    let mut products = vec![0f32; n * n];
    let mut answers = vec![0f32; n];
    for (row, &white) in rows.chunks_exact(n).zip(white) {
        for i in 0..n {
            let v = row[i];
            for (out, r) in products[i * n..=i * n + i].iter_mut().zip(row) {
                *out += v * r;
            }
            answers[i] += if white { v } else { -v };
        }
    }
    Lesson { products, answers }
}

/// How sure each data cell is, in the order of the tiles: above zero is white.
pub fn read(planes: &[Plane], map: &Map, grid: Grid, pattern: impl Fn(usize, usize) -> Vec<bool> + Sync) -> Vec<f32> {
    let n = AROUND.len() * AROUND.len() * planes.len() + 1;
    let pilots = grid.tiles(Kind::Pilot);
    let lessons: Vec<Lesson> =
        pilots.par_iter().map(|&t| learn(&inputs(planes, map, t), n, &pattern(t.0, t.1))).collect();
    // One set of weights for each block of nine tiles.
    let blocks_wide = grid.wide.div_ceil(3);
    let weights: Vec<Vec<f32>> = (0..blocks_wide * grid.high.div_ceil(3))
        .into_par_iter()
        .map(|block| {
            let (x, y) = ((block % blocks_wide * 3 + 1) as f64, (block / blocks_wide * 3 + 1) as f64);
            let mut products = vec![0f64; n * n];
            let mut answers = vec![0f64; n];
            for (&(i, j), lesson) in pilots.iter().zip(&lessons) {
                let far = (i as f64 - x).powi(2) + (j as f64 - y).powi(2);
                let w = (-far / (2.0 * FAR * FAR)).exp() + 0.02;
                products.iter_mut().zip(&lesson.products).for_each(|(a, b)| *a += w * f64::from(*b));
                answers.iter_mut().zip(&lesson.answers).for_each(|(a, b)| *a += w * f64::from(*b));
            }
            for i in 0..n {
                products[i * n + i] += 3.0;
            }
            solve(products, vec![answers]).remove(0).into_iter().map(|w| w as f32).collect()
        })
        .collect();
    grid.tiles(Kind::Data)
        .into_par_iter()
        .flat_map_iter(|(i, j)| {
            let weights = &weights[j / 3 * blocks_wide + i / 3];
            let mut cells: Vec<f32> = inputs(planes, map, (i, j))
                .chunks_exact(n)
                .map(|row| row.iter().zip(weights).map(|(a, b)| a * b).sum())
                .collect();
            trust(&mut cells);
            cells
        })
        .collect()
}

/// Turns the values of a tile into how sure they are, from how well they fall into two groups.
fn trust(cells: &mut [f32]) {
    let n = cells.len() as f32;
    let power = cells.iter().map(|z| z * z).sum::<f32>() / n;
    let mut centre = cells.iter().map(|z| z.abs()).sum::<f32>() / n;
    let mut noise = (power - centre * centre).max(1e-3);
    for _ in 0..25 {
        centre = cells.iter().map(|z| z * (centre * z / noise).clamp(-20.0, 20.0).tanh()).sum::<f32>() / n;
        noise = (power - centre * centre).max(1e-3);
    }
    cells.iter_mut().for_each(|z| *z *= CAUTION * 2.0 * centre / noise);
}

/// The patterns of the format.
pub fn known(i: usize, j: usize) -> Vec<bool> {
    pilot(i, j)
}
