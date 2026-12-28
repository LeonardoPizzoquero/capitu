//! Pages as pictures: from bytes to cells, and to PNG or PDF.
use std::fmt::Write as _;

use crate::error::Error;
use crate::layout::{DOT, DOTS, Grid, Kind, Label, MARGIN, MARK, MOST_PAGES, RINGS, TILE, pilot, scramble};
use crate::repair::protect;

/// One page: a grid of black and white cells with a free margin around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Cells from left to right, margins included.
    pub width: usize,
    /// Cells from top to bottom, margins included.
    pub height: usize,
    /// Rows of cells. True is white.
    pub cells: Vec<bool>,
    /// Number of this page, from 1.
    pub number: usize,
    /// How many pages the file has.
    pub of: usize,
}

fn sum(bytes: &[u8]) -> [u8; 4] {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xEDB8_8320 } else { 0 };
        }
    }
    (!crc).to_le_bytes()
}

/// The bytes of a page from its repaired message, if the checksum is right.
pub fn message_bytes(mut bits: Vec<bool>, size: usize) -> Option<Vec<u8>> {
    scramble(&mut bits);
    let all: Vec<u8> =
        bits[..(size + 4) * 8].chunks(8).map(|b| b.iter().fold(0, |n, &bit| n << 1 | u8::from(bit))).collect();
    let (bytes, tail) = all.split_at(size);
    (sum(bytes) == tail).then(|| bytes.to_vec())
}

fn draw(label: Label, bytes: &[u8], width: usize, height: usize) -> Page {
    let grid = label.grid;
    let mut bits: Vec<bool> =
        bytes.iter().chain(&sum(bytes)).flat_map(|&byte| (0..8).rev().map(move |k| byte >> k & 1 == 1)).collect();
    bits.resize(grid.message(bytes.len()), false);
    scramble(&mut bits);
    let checks = protect(&bits, grid.room() - bits.len());
    let mut data = vec![false; grid.room()];
    for (&place, bit) in grid.order().iter().zip(bits.into_iter().chain(checks)) {
        data[place as usize] = bit;
    }
    let (w, h) = grid.cells();
    let (left, top) = ((width - w) / 2, (height - h) / 2);
    let mut cells = vec![true; width * height];
    let mut tile = |(i, j): (usize, usize), white: &dyn Fn(usize, usize) -> bool| {
        for y in 0..TILE {
            for x in 0..TILE {
                cells[(top + j * TILE + y) * width + left + i * TILE + x] = white(x, y);
            }
        }
    };
    for (k, &place) in grid.tiles(Kind::Data).iter().enumerate() {
        tile(place, &|x, y| data[(k * TILE + y) * TILE + x]);
    }
    for place in grid.tiles(Kind::Pilot) {
        let pattern = pilot(place.0, place.1);
        tile(place, &|x, y| pattern[y * TILE + x]);
    }
    let dots = label.dots();
    for [first, second] in grid.labels() {
        tile(first, &|x, y| dots[y / DOT * DOTS + x / DOT]);
        tile(second, &|x, y| dots[DOTS * DOTS + y / DOT * DOTS + x / DOT]);
    }
    for (x, y) in grid.marks() {
        for (half, white) in RINGS.into_iter().zip([false, true, false]) {
            for dy in 0..2 * half {
                let start = (top + y as usize + dy - half) * width + left + x as usize - half;
                cells[start..start + 2 * half].fill(white);
            }
        }
    }
    Page { width, height, cells, number: label.page + 1, of: label.pages }
}

/// Spreads the bytes over as many pages as they need. Each page is `width` × `height` cells.
pub fn pages(bytes: &[u8], width: usize, height: usize, protection: f64) -> Result<Vec<Page>, Error> {
    const _: () = assert!(MARGIN as f64 >= RINGS[0] as f64 - MARK);
    let grid = Grid::fit(width, height)?;
    let most = grid.bytes(protection).min((1 << 20) - 1);
    let count = bytes.len().div_ceil(most).max(1);
    if count > MOST_PAGES {
        return Err(Error::FileTooBig);
    }
    let file = u16::from_le_bytes([sum(bytes)[0], sum(bytes)[1]]);
    let share = bytes.len().div_ceil(count).max(1);
    Ok((0..count)
        .map(|page| {
            let part = &bytes[(page * share).min(bytes.len())..((page + 1) * share).min(bytes.len())];
            draw(Label { grid, bytes: part.len(), page, pages: count, file }, part, width, height)
        })
        .collect())
}

impl Page {
    /// Rows of one bit per dot, one is white, with `scale` dots on the side of a cell.
    fn rows(&self, scale: usize) -> (usize, usize, Vec<u8>) {
        let (w, h) = (self.width * scale, self.height * scale);
        let mut out = Vec::with_capacity(w.div_ceil(8) * h);
        for row in self.cells.chunks(self.width) {
            let mut line = vec![0u8; w.div_ceil(8)];
            for x in (0..w).filter(|x| row[x / scale]) {
                line[x / 8] |= 0x80 >> (x % 8);
            }
            for _ in 0..scale {
                out.extend(&line);
            }
        }
        (w, h, out)
    }

    /// A PNG with `scale` dots on the side of a cell. With `dpi` it knows its size on paper.
    pub fn png(&self, scale: usize, dpi: Option<u32>) -> Vec<u8> {
        let (w, h, rows) = self.rows(scale.max(1));
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_pixel_dims(dpi.map(|dpi| {
            let meter = (f64::from(dpi) / 0.0254).round() as u32;
            png::PixelDimensions { xppu: meter, yppu: meter, unit: png::Unit::Meter }
        }));
        let mut writer = encoder.write_header().expect("the size of a page is valid");
        writer.write_image_data(&rows).expect("the rows fill the page");
        writer.finish().expect("writing to memory does not fail");
        out
    }
}

/// From the edge of the picture to the first cell, in printer dots.
fn layout_margin(dots: usize) -> f64 {
    (MARGIN * dots) as f64
}

/// A PDF with one page per sheet of paper. `paper` is in millimetres; each cell is `dots` printer dots at `dpi`.
pub fn pdf(pages: &[Page], paper: (f64, f64), dots: usize, dpi: u32, footer: &str) -> Vec<u8> {
    // Everything is a whole number of printer dots from the corner, so that no dot falls between two.
    let dot = 72.0 / f64::from(dpi);
    let whole = |mm: f64| (mm / 25.4 * f64::from(dpi)).round();
    let (dots_w, dots_h) = (whole(paper.0), whole(paper.1));
    let (paper_w, paper_h) = (dots_w * dot, dots_h * dot);
    // A hair less, or a reader that rounds up would add a dot and stretch the page.
    let (box_w, box_h) = (paper_w - 0.001, paper_h - 0.001);
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut places = Vec::new();
    let mut object = |head: &str, stream: Option<&[u8]>| {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n{head}\n", places.len()).as_bytes());
        if let Some(stream) = stream {
            out.extend(b"stream\n");
            out.extend(stream);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    let kids: Vec<String> = (0..pages.len()).map(|k| format!("{} 0 R", 4 + 3 * k)).collect();
    object("<< /Type /Catalog /Pages 2 0 R >>", None);
    object(&format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()), None);
    object("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>", None);
    for (k, page) in pages.iter().enumerate() {
        let (w, h, rows) = page.rows(dots);
        let (wide, high) = (w as f64 * dot, h as f64 * dot);
        let (x, y) = (((dots_w - w as f64) / 2.0).floor() * dot, ((dots_h - h as f64) / 2.0).floor() * dot);
        let text: String = format!("{footer}   {}/{}", page.number, page.of)
            .chars()
            .map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' })
            .flat_map(|c| if "()\\".contains(c) { vec!['\\', c] } else { vec![c] })
            .collect();
        let mut content = format!("q {wide:.4} 0 0 {high:.4} {x:.4} {y:.4} cm /P Do Q\n");
        let _ = write!(
            content,
            "BT /F 7 Tf {:.2} {:.2} Td ({text}) Tj ET",
            x + layout_margin(dots) * dot,
            (y - 2.0).max(9.0)
        );
        let first = 4 + 3 * k;
        object(
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {box_w:.4} {box_h:.4}] /Contents {} 0 R /Resources << /Font << /F 3 0 R >> /XObject << /P {} 0 R >> >> >>",
                first + 1,
                first + 2
            ),
            None,
        );
        object(&format!("<< /Length {} >>", content.len()), Some(content.as_bytes()));
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&rows, 9);
        object(
            &format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 1 /Interpolate false /Filter /FlateDecode /Length {} >>",
                packed.len()
            ),
            Some(&packed),
        );
    }
    let table = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1);
    for place in &places {
        let _ = writeln!(tail, "{place:010} 00000 n ");
    }
    let _ = write!(tail, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", places.len() + 1);
    out.extend(tail.as_bytes());
    out
}
