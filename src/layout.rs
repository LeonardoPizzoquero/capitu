//! What is where on a page. Everything here is part of the format.
//!
//! A page is a grid of tiles of 48 × 48 cells. The four corner tiles hold a mark, the two tiles beside each mark a label with the
//! size of the page and its number, one tile in nine is a pilot with a known pattern, and the rest is data.
use crate::error::Error;
use crate::random::Random;

/// Cells on the side of a tile.
pub const TILE: usize = 48;
/// Distance from the edge of the page to the middle of a corner mark, in cells.
pub const MARK: f64 = 15.0;
/// Half sides of the three squares of a corner mark, in cells: black, white, black.
pub const RINGS: [usize; 3] = [27, 18, 10];
/// Free cells around the page that the marks need.
pub const MARGIN: usize = 20;
/// Cells on the side of a dot of the label.
pub const DOT: usize = 4;
/// Dots on the side of a label tile.
pub const DOTS: usize = TILE / DOT;
const LABEL_BITS: usize = 96;
const VERSION: u64 = 1;
/// Even a small file fills the page with at least this part of message, the rest is protection.
const LEAST: f64 = 0.4;
const MOST: f64 = 0.9;
/// Bytes of the checksum of each page.
pub const SUM: usize = 4;

/// What a tile holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mark,
    Label,
    Pilot,
    Data,
}

/// The size of a page, in tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub wide: usize,
    pub high: usize,
}

impl Grid {
    /// The largest page that fits in this many cells, margins included.
    pub fn fit(cells_wide: usize, cells_high: usize) -> Result<Self, Error> {
        let side = |cells: usize| {
            let tiles = (cells.saturating_sub(2 * MARGIN) / TILE).min(255);
            // With one tile too many, the last pilot would be far from the edge.
            if tiles % 3 == 1 { tiles - 1 } else { tiles }
        };
        let grid = Self { wide: side(cells_wide), high: side(cells_high) };
        if grid.wide < 6 || grid.high < 6 { Err(Error::PageTooSmall) } else { Ok(grid) }
    }

    pub fn cells(self) -> (usize, usize) {
        (self.wide * TILE, self.high * TILE)
    }

    pub fn kind(self, i: usize, j: usize) -> Kind {
        let edge = |k: usize, size: usize| k.min(size - 1 - k);
        match (edge(i, self.wide), edge(j, self.high)) {
            (0, 0) => Kind::Mark,
            (0, 1) | (1, 0) => Kind::Label,
            _ if i % 3 == 1 && j % 3 == 1 => Kind::Pilot,
            _ => Kind::Data,
        }
    }

    pub fn tiles(self, kind: Kind) -> Vec<(usize, usize)> {
        (0..self.high)
            .flat_map(|j| (0..self.wide).map(move |i| (i, j)))
            .filter(|&(i, j)| self.kind(i, j) == kind)
            .collect()
    }

    /// Middles of the corner marks, clockwise from the top left.
    pub fn marks(self) -> [(f64, f64); 4] {
        let (w, h) = self.cells();
        let (right, low) = (w as f64 - MARK, h as f64 - MARK);
        [(MARK, MARK), (right, MARK), (right, low), (MARK, low)]
    }

    /// The label tiles beside each mark, in the order of `marks`: first the one beside it, then the one above or below.
    pub fn labels(self) -> [[(usize, usize); 2]; 4] {
        let (r, b) = (self.wide - 1, self.high - 1);
        [[(1, 0), (0, 1)], [(r - 1, 0), (r, 1)], [(r - 1, b), (r, b - 1)], [(1, b), (0, b - 1)]]
    }

    /// Data cells.
    pub fn room(self) -> usize {
        self.tiles(Kind::Data).len() * TILE * TILE
    }

    /// Bytes that fit when `strength` of the page is protection.
    pub fn bytes(self, protection: f64) -> usize {
        ((self.room() as f64 * (1.0 - protection.clamp(1.0 - MOST, 0.8))) as usize / 8).saturating_sub(SUM)
    }

    /// Message bits on a page with this many bytes, free ones included.
    pub fn message(self, bytes: usize) -> usize {
        ((bytes + SUM) * 8).max((self.room() as f64 * LEAST) as usize)
    }

    /// Where each bit goes among the data cells.
    pub fn order(self) -> Vec<u32> {
        let mut order: Vec<u32> = (0..self.room() as u32).collect();
        Random::new(0x0DDE_55ED).shuffle(&mut order);
        order
    }
}

/// The known pattern of a pilot tile, by rows. True is white.
pub fn pilot(i: usize, j: usize) -> Vec<bool> {
    let mut random = Random::new(0x0091_1070 ^ ((i as u64) << 40) ^ ((j as u64) << 52));
    (0..TILE * TILE).map(|_| random.bit()).collect()
}

/// Hides the regular parts of a message, so that a page never has large black or white areas.
pub fn scramble(bits: &mut [bool]) {
    let mut random = Random::new(0x005C_AB1E);
    for bit in bits {
        *bit ^= random.bit();
    }
}

/// What the label says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label {
    pub grid: Grid,
    /// Bytes on this page.
    pub bytes: usize,
    /// Number of this page, from 0.
    pub page: usize,
    pub pages: usize,
    /// Tells the pages of one file from those of another.
    pub file: u16,
}

pub const MOST_PAGES: usize = 4096;

fn check(value: u128) -> u16 {
    let mut crc = 0xFFFFu16;
    for k in (0..LABEL_BITS - 16).rev() {
        let top = (crc >> 15 == 1) ^ (value >> k & 1 == 1);
        crc = (crc << 1) ^ if top { 0x1021 } else { 0 };
    }
    crc
}

impl Label {
    fn number(self) -> u128 {
        let mut value = 0u128;
        for (part, bits) in [
            (VERSION, 4),
            (self.grid.wide as u64, 8),
            (self.grid.high as u64, 8),
            (self.bytes as u64, 20),
            (self.page as u64, 12),
            (self.pages as u64 - 1, 12),
            (u64::from(self.file), 16),
        ] {
            value = value << bits | u128::from(part);
        }
        value << 16 | u128::from(check(value))
    }

    /// The dots of the two label tiles, by rows. True is white.
    pub fn dots(self) -> Vec<bool> {
        let value = self.number();
        let mut random = Random::new(0x001A_BE11);
        (0..2 * DOTS * DOTS).map(|k| (value >> (k % LABEL_BITS) & 1 == 1) ^ random.bit()).collect()
    }

    /// Reads the label from how white each dot is, around zero.
    pub fn read(dots: &[f32]) -> Option<Self> {
        let mut random = Random::new(0x001A_BE11);
        let mut sums = [0f32; LABEL_BITS];
        for (k, &dot) in dots.iter().enumerate() {
            sums[k % LABEL_BITS] += if random.bit() { -dot } else { dot };
        }
        let mut value = 0u128;
        for (k, &sum) in sums.iter().enumerate() {
            value |= u128::from(sum > 0.0) << k;
        }
        if check(value >> 16) != value as u16 {
            return None;
        }
        let mut left = value >> 16;
        let mut take = |bits: u32| {
            let part = left & ((1 << bits) - 1);
            left >>= bits;
            part as usize
        };
        let (file, last, page, bytes, high, wide, version) =
            (take(16), take(12), take(12), take(20), take(8), take(8), take(4));
        let label = Self { grid: Grid { wide, high }, bytes, page, pages: last + 1, file: file as u16 };
        let fits = wide >= 6
            && high >= 6
            && page <= last
            && label.grid.message(bytes) as f64 <= label.grid.room() as f64 * 0.95;
        (version as u64 == VERSION && fits).then_some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_survives_a_third_of_the_dots_being_wiped() {
        let label = Label { grid: Grid { wide: 21, high: 33 }, bytes: 100_000, page: 2, pages: 7, file: 0xBEEF };
        let mut dots: Vec<f32> = label.dots().iter().map(|&white| if white { 1.0 } else { -1.0 }).collect();
        assert_eq!(Label::read(&dots), Some(label));
        dots[..LABEL_BITS].fill(0.0);
        assert_eq!(Label::read(&dots), Some(label));
        assert_eq!(Label::read(&vec![1.0; dots.len()]), None);
    }

    #[test]
    fn every_tile_has_one_use() {
        for (wide, high) in [(6, 6), (8, 9), (39, 21)] {
            let grid = Grid { wide, high };
            let count = |kind| grid.tiles(kind).len();
            assert_eq!((count(Kind::Mark), count(Kind::Label)), (4, 8));
            assert_eq!(4 + 8 + count(Kind::Pilot) + count(Kind::Data), wide * high);
            assert!(grid.labels().iter().flatten().all(|&(i, j)| grid.kind(i, j) == Kind::Label));
        }
        assert_eq!(Grid::fit(100, 100), Err(Error::PageTooSmall));
        assert_eq!(Grid::fit(1920, 1080), Ok(Grid { wide: 39, high: 21 }));
    }
}
