//! Whole journeys: a file becomes pages, a made-up camera takes photos of them, and the file comes back.
use std::io::Cursor;

use capitu::{Error, File, Page, pages, read};
use image::{DynamicImage, ImageFormat, Luma};

/// A made-up camera.
#[derive(Clone, Copy)]
struct Camera {
    /// Points of the photo per cell.
    zoom: f64,
    /// Turn in degrees.
    turn: f64,
    /// How much farther the right side is.
    lean: f64,
    /// How far the middle of the page is from where it would be if flat, in cells.
    curve: f64,
    /// Blur, in points of the photo.
    blur: f32,
    noise: f64,
    seed: u64,
}

const STEADY: Camera = Camera { zoom: 2.2, turn: 2.0, lean: 0.05, curve: 6.0, blur: 0.8, noise: 5.0, seed: 1 };

impl Camera {
    fn shoot(self, page: &Page) -> Vec<u8> {
        let (w, h) = (page.width as f64, page.height as f64);
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let (wide, high) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
        let (pw, ph) = ((wide * self.zoom * 1.12) as u32, (high * self.zoom * 1.12) as u32);
        let mut seed = self.seed;
        let mut random = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f64 / f64::from(1 << 24)
        };
        let photo = image::ImageBuffer::from_fn(pw, ph, |px, py| {
            let mut light = 0.0;
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (x, y) = (
                    (f64::from(px) + sx - f64::from(pw) / 2.0) / self.zoom,
                    (f64::from(py) + sy - f64::from(ph) / 2.0) / self.zoom,
                );
                let far = 1.0 + self.lean * x / w;
                let (x, y) = (x * far, y * far);
                let (x, y) = (x * cos + y * sin, y * cos - x * sin);
                let bend = self.curve * (1.0 - (2.0 * x / w).powi(2)) * (2.0 * y / h);
                let (x, y) = ((x + w / 2.0).floor(), (y + bend + h / 2.0).floor());
                light += if x < 0.0 || y < 0.0 || x >= w || y >= h {
                    30.0
                } else if page.cells[y as usize * page.width + x as usize] {
                    205.0
                } else {
                    45.0
                } / 4.0;
            }
            Luma([light * (1.0 - 0.3 * f64::from(px) / f64::from(pw))])
        });
        let soft = image::imageops::blur(
            &image::ImageBuffer::from_fn(pw, ph, |x, y| Luma([photo.get_pixel(x, y).0[0] as f32])),
            self.blur,
        );
        let grey = image::ImageBuffer::from_fn(pw, ph, |x, y| {
            let noise: f64 = (0..4).map(|_| random() - 0.5).sum::<f64>() * 1.7 * self.noise;
            Luma([(f64::from(soft.get_pixel(x, y).0[0]) + noise).clamp(0.0, 255.0) as u8])
        });
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageLuma8(grey).write_to(&mut out, ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }
}

/// Bytes that do not compress.
fn file(size: usize) -> File {
    let mut state = 7u32;
    let data = (0..size).map(|_| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    });
    File { name: "dados.bin".into(), data: data.collect() }
}

#[test]
fn a_photo_gives_the_file_back() {
    let file = file(14_000);
    let made = pages(&file, 700, 500, 0.4).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(read(&[STEADY.shoot(&made[0])]).unwrap(), file);
}

#[test]
fn the_photo_may_be_sideways_or_upside_down() {
    let file = file(9_000);
    let made = pages(&file, 700, 500, 0.4).unwrap();
    for turn in [90.0, 184.0, -88.0] {
        assert_eq!(read(&[Camera { turn, ..STEADY }.shoot(&made[0])]).unwrap(), file, "turned {turn}");
    }
}

#[test]
fn the_page_may_be_curved() {
    let file = file(14_000);
    let made = pages(&file, 1000, 500, 0.4).unwrap();
    assert_eq!(read(&[Camera { curve: 25.0, ..STEADY }.shoot(&made[0])]).unwrap(), file);
}

#[test]
fn pages_come_in_any_order_and_a_missing_one_is_named() {
    let file = file(40_000);
    let made = pages(&file, 700, 500, 0.4).unwrap();
    assert!(made.len() > 2);
    let mut photos: Vec<Vec<u8>> = made.iter().map(|p| STEADY.shoot(p)).collect();
    photos.reverse();
    assert_eq!(read(&photos).unwrap(), file);
    let missing = made.len() - 1;
    photos.remove(1);
    assert_eq!(read(&photos), Err(Error::MissingPages(vec![missing])));
}

#[test]
fn two_poor_photos_do_what_one_cannot() {
    let file = file(16_500);
    let made = pages(&file, 700, 500, 0.3).unwrap();
    assert_eq!(made.len(), 1);
    let poor = |seed| Camera { noise: 58.0, seed, ..STEADY }.shoot(&made[0]);
    assert!(matches!(read(&[poor(1)]), Err(Error::TooManyErrors { page: 1, .. })));
    assert_eq!(read(&[poor(1), poor(2), poor(3)]).unwrap(), file);
}

#[test]
fn says_what_is_wrong_with_the_photo() {
    let made = pages(&file(5_000), 700, 500, 0.4).unwrap();
    assert!(matches!(read(&[b"not a picture"]), Err(Error::BadPicture(_))));
    let mut half = made[0].clone();
    half.cells[..half.width * 80].fill(true);
    assert!(matches!(read(&[STEADY.shoot(&half)]), Err(Error::NoCorners(_))));
    let other = pages(&file(6_000), 700, 500, 0.4).unwrap();
    assert_eq!(read(&[STEADY.shoot(&made[0]), STEADY.shoot(&other[0])]), Err(Error::MixedFiles));
    assert_eq!(pages(&file(10), 100, 100, 0.4), Err(Error::PageTooSmall));
}
