//! Puts a whole file on a printed page or a screen, and reads it back from a phone photo.
//!
//! ```
//! use capitu::{File, Paper, pages, read};
//!
//! let file = File { name: "note.txt".into(), data: b"hello".to_vec() };
//! let pages = pages(&file, 700, 500, 0.4)?;
//! let picture = pages[0].png(3, None);
//! assert_eq!(read(&[picture])?, file);
//! # Ok::<(), capitu::Error>(())
//! ```
mod algebra;
pub mod cli;
mod error;
mod find;
mod layout;
mod pack;
mod page;
mod picture;
mod random;
mod read;
mod repair;

use std::collections::BTreeMap;

pub use error::Error;
pub use pack::File;
pub use page::{Page, pdf};

use layout::Label;

/// A sheet of paper and a printer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    /// Width in millimetres.
    pub width: f64,
    /// Height in millimetres.
    pub height: f64,
    /// Free space on each side, in millimetres.
    pub margin: f64,
    /// Dots per inch of the printer.
    pub dpi: u32,
    /// Printer dots on the side of a cell.
    pub dots: usize,
}

impl Default for Paper {
    /// A4 with cells of 4 dots at 600 dpi, 0.17 mm.
    fn default() -> Self {
        Self { width: 210.0, height: 297.0, margin: 8.0, dpi: 600, dots: 4 }
    }
}

impl Paper {
    /// Cells that fit from left to right and from top to bottom.
    pub fn cells(&self) -> (usize, usize) {
        let cell = self.dots.max(1) as f64 * 25.4 / f64::from(self.dpi.max(1));
        let fit = |side: f64| ((side - 2.0 * self.margin) / cell).max(0.0) as usize + 2 * (layout::MARGIN - 12);
        (fit(self.width), fit(self.height))
    }
}

/// Turns a file into pages of `width` × `height` cells.
///
/// `protection` is the smallest part of a page that repairs errors, from 0.1 to 0.8. A file that does not fill its pages gets more.
pub fn pages(file: &File, width: usize, height: usize, protection: f64) -> Result<Vec<Page>, Error> {
    page::pages(&pack::pack(file), width, height, protection)
}

/// How well one photo was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Number of the page, from 1.
    pub page: usize,
    /// How many pages the file has.
    pub of: usize,
    /// Points of the photo on the side of a cell.
    pub cell: f64,
    /// Estimate of how many cells were read wrong, from 0 to 0.5.
    pub wrong: f32,
}

struct Seen {
    label: Label,
    sure: Vec<f32>,
    reading: Reading,
}

fn look(picture: &[u8]) -> Result<Seen, Error> {
    let photo = picture::Photo::open(picture)?;
    let (label, map) = find::find(&photo.grey)?;
    let planes = photo.even(20.0 * map.cell);
    let sure = read::read(&planes, &map, label.grid, read::known);
    let wrong = sure.iter().map(|s| 1.0 / (1.0 + s.abs().min(40.0).exp())).sum::<f32>() / sure.len() as f32;
    Ok(Seen { label, sure, reading: Reading { page: label.page + 1, of: label.pages, cell: map.cell, wrong } })
}

fn repair_page(label: Label, sure: &[f32]) -> Result<Vec<u8>, Error> {
    let grid = label.grid;
    let size = grid.message(label.bytes);
    let mut bits: Vec<f32> = grid.order().iter().map(|&k| sure[k as usize]).collect();
    // The free bits of a small file are known.
    let mut free = vec![false; size];
    layout::scramble(&mut free);
    for k in (label.bytes + layout::SUM) * 8..size {
        bits[k] = if free[k] { 30.0 } else { -30.0 };
    }
    repair::repair(&bits, size).and_then(|bits| page::message_bytes(bits, label.bytes)).ok_or_else(|| {
        let wrong =
            sure.iter().map(|s| 1.0 / (1.0 + f64::from(s.abs().min(40.0)).exp())).sum::<f64>() / sure.len() as f64;
        let legible = 1.0 + wrong * wrong.max(1e-12).log2() + (1.0 - wrong) * (1.0 - wrong).log2();
        let needed = ((label.bytes + layout::SUM) * 8) as f64 / grid.room() as f64 * 1.1;
        Error::TooManyErrors { page: label.page + 1, legible: legible as f32, needed: needed as f32 }
    })
}

/// Reads a file back from photos (JPEG or PNG) of its pages, in any order. Several photos of one page help each other.
pub fn read<P: AsRef<[u8]>>(photos: &[P]) -> Result<File, Error> {
    read_with(photos, |_, _| ())
}

/// Like [`read`], and tells how each photo went.
pub fn read_with<P: AsRef<[u8]>>(
    photos: &[P],
    mut tell: impl FnMut(usize, Result<&Reading, &Error>),
) -> Result<File, Error> {
    let mut done: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    let mut open: BTreeMap<usize, Vec<f32>> = BTreeMap::new();
    let mut first: Option<Label> = None;
    let mut failure = None;
    for (k, photo) in photos.iter().enumerate() {
        let seen = match look(photo.as_ref()) {
            Ok(seen) => seen,
            Err(error) => {
                tell(k, Err(&error));
                failure = Some(error);
                continue;
            }
        };
        let label = seen.label;
        let known = *first.get_or_insert(label);
        if (known.file, known.pages, known.grid) != (label.file, label.pages, label.grid) {
            return Err(Error::MixedFiles);
        }
        tell(k, Ok(&seen.reading));
        if done.contains_key(&label.page) {
            continue;
        }
        let sums = open.entry(label.page).or_insert_with(|| vec![0.0; seen.sure.len()]);
        sums.iter_mut().zip(&seen.sure).for_each(|(a, b)| *a += b);
        match repair_page(label, sums) {
            Ok(bytes) => {
                done.insert(label.page, bytes);
                open.remove(&label.page);
            }
            Err(error) => failure = Some(error),
        }
    }
    let Some(label) = first else {
        return Err(failure.unwrap_or_else(|| Error::BadPicture("there are no photos".into())));
    };
    if done.len() < label.pages {
        let missing = (0..label.pages)
            .filter(|p| !done.contains_key(p) && !open.contains_key(p))
            .map(|p| p + 1)
            .collect::<Vec<_>>();
        return Err(if missing.is_empty() {
            failure.unwrap_or(Error::BadChecksum)
        } else {
            Error::MissingPages(missing)
        });
    }
    pack::unpack(&done.into_values().flatten().collect::<Vec<u8>>())
}

#[cfg(test)]
mod real {
    use super::*;
    use layout::{Grid, Kind, TILE};

    /// Reads photos of a page made before the format was final. Set `OLD_CELLS` to its cells and `OLD_PHOTOS` to a list of files.
    #[test]
    #[ignore = "needs photos that are not in the repository"]
    fn old_photos() {
        let (Ok(cells), Ok(photos)) = (std::env::var("OLD_CELLS"), std::env::var("OLD_PHOTOS")) else { return };
        let cells = std::fs::read(cells).unwrap();
        let grid = Grid { wide: 39, high: 21 };
        let tile = |i: usize, j: usize| -> Vec<bool> {
            (0..TILE * TILE)
                .map(|k| cells[(j * TILE + k / TILE) * grid.wide * TILE + i * TILE + k % TILE] == 1)
                .collect()
        };
        let truth: Vec<bool> = grid.tiles(Kind::Data).into_iter().flat_map(|(i, j)| tile(i, j)).collect();
        for path in photos.split(';') {
            let start = std::time::Instant::now();
            let photo = picture::Photo::open(&std::fs::read(path).unwrap()).unwrap();
            let map = find::place_known(&photo.grey, grid, &tile).unwrap();
            let found = start.elapsed();
            let sure = read::read(&photo.even(20.0 * map.cell), &map, grid, tile);
            let wrong = sure.iter().zip(&truth).filter(|(s, t)| (**s > 0.0) != **t).count() as f64 / truth.len() as f64;
            let loss = |scale: f32| {
                let sum: f64 = sure
                    .iter()
                    .zip(&truth)
                    .map(|(s, &t)| f64::from((-scale * if t { *s } else { -*s }).clamp(-40.0, 40.0).exp()).ln_1p())
                    .sum();
                1.0 - sum / truth.len() as f64 / std::f64::consts::LN_2
            };
            println!(
                "{path}: wrong {:.2}%, information {:.3} (x0.5 {:.3}, x0.7 {:.3}), found in {found:.1?}, all in {:.1?}",
                wrong * 100.0,
                loss(1.0),
                loss(0.5),
                loss(0.7),
                start.elapsed()
            );
        }
    }
}
