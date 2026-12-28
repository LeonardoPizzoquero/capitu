//! A photo as numbers, and the few operations that reading needs.
use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader};
use rayon::prelude::*;

use crate::error::Error;

/// One number per point, by rows.
#[derive(Clone)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub at: Vec<f32>,
}

impl Plane {
    fn rows(width: usize, height: usize, row: impl Fn(usize, &mut [f32]) + Sync) -> Self {
        let mut at = vec![0f32; width * height];
        at.par_chunks_mut(width).enumerate().for_each(|(y, out)| row(y, out));
        Self { width, height, at }
    }

    /// The value at a place between points; the edge goes on outside the picture.
    pub fn sample(&self, x: f64, y: f64) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f64);
        let y = y.clamp(0.0, (self.height - 1) as f64);
        let (x0, y0) =
            ((x as usize).min(self.width.saturating_sub(2)), (y as usize).min(self.height.saturating_sub(2)));
        let (dx, dy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let k = y0 * self.width + x0;
        let (right, below) = (usize::from(self.width > 1), if self.height > 1 { self.width } else { 0 });
        let top = self.at[k] * (1.0 - dx) + self.at[k + right] * dx;
        let low = self.at[k + below] * (1.0 - dx) + self.at[k + below + right] * dx;
        top * (1.0 - dy) + low * dy
    }

    fn turned(&self) -> Self {
        Self::rows(self.height, self.width, |x, out| {
            for (y, out) in out.iter_mut().enumerate() {
                *out = self.at[y * self.width + x];
            }
        })
    }

    /// Blurred with a bell curve this wide.
    pub fn blurred(&self, sigma: f64) -> Self {
        let reach = (sigma * 3.5).ceil() as usize;
        let mut bell: Vec<f32> =
            (0..=2 * reach).map(|k| (-0.5 * ((k as f64 - reach as f64) / sigma).powi(2)).exp() as f32).collect();
        let all: f32 = bell.iter().sum();
        bell.iter_mut().for_each(|b| *b /= all);
        let across = |p: &Self| {
            Self::rows(p.width, p.height, |y, out| {
                let row = &p.at[y * p.width..(y + 1) * p.width];
                let mut wide = vec![row[0]; reach];
                wide.extend(row);
                wide.resize(p.width + 2 * reach, row[p.width - 1]);
                for (out, near) in out.iter_mut().zip(wide.windows(bell.len())) {
                    *out = near.iter().zip(&bell).map(|(a, b)| a * b).sum();
                }
            })
        };
        across(&across(self).turned()).turned()
    }

    /// The mean of each `k` × `k` block.
    pub fn smaller(&self, k: usize) -> Self {
        let (width, height) = ((self.width / k).max(1), (self.height / k).max(1));
        Self::rows(width, height, |y, out| {
            for (x, out) in out.iter_mut().enumerate() {
                let mut sum = 0.0;
                let mut n = 0.0;
                for row in (y * k..(y + 1) * k).take_while(|&r| r < self.height) {
                    for &v in &self.at[row * self.width + x * k..row * self.width + ((x + 1) * k).min(self.width)] {
                        sum += v;
                        n += 1.0;
                    }
                }
                *out = sum / n;
            }
        })
    }

    /// The mean around each point, `2 * reach + 1` points wide.
    pub fn around(&self, reach: usize) -> Self {
        let across = |p: &Self| {
            Self::rows(p.width, p.height, |y, out| {
                let mut sums = vec![0f64; p.width + 1];
                for x in 0..p.width {
                    sums[x + 1] = sums[x] + f64::from(p.at[y * p.width + x]);
                }
                for (x, out) in out.iter_mut().enumerate() {
                    let (a, b) = (x.saturating_sub(reach), (x + reach + 1).min(p.width));
                    *out = ((sums[b] - sums[a]) / (b - a) as f64) as f32;
                }
            })
        };
        across(&across(self).turned()).turned()
    }

    /// The slow changes of light, worked out on a small copy.
    fn light(&self, sigma: f64) -> (Self, usize) {
        let k = ((sigma / 5.0) as usize).clamp(1, 16);
        (self.smaller(k).blurred(sigma / k as f64), k)
    }
}

/// A photo: how light it is, and its colours.
pub struct Photo {
    pub grey: Plane,
    pub colours: Vec<Plane>,
}

impl Photo {
    /// Opens a JPEG or PNG and turns it the right way up.
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        let bad = |e: &dyn std::fmt::Display| Error::BadPicture(e.to_string());
        let mut decoder = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| bad(&e))?
            .into_decoder()
            .map_err(|e| bad(&e))?;
        let orientation = decoder.orientation().map_err(|e| bad(&e))?;
        let mut picture = DynamicImage::from_decoder(decoder).map_err(|e| bad(&e))?;
        picture.apply_orientation(orientation);
        let rgb = picture.into_rgb8();
        let (width, height) = (rgb.width() as usize, rgb.height() as usize);
        if width < 200 || height < 200 {
            return Err(Error::BadPicture("it is too small".into()));
        }
        Ok(Self::from_rgb(width, height, rgb.as_raw()))
    }

    /// From three bytes per point, by rows.
    pub fn from_rgb(width: usize, height: usize, rgb: &[u8]) -> Self {
        let plane = |c: usize| {
            Plane::rows(width, height, |y, out| {
                for (out, p) in out.iter_mut().zip(rgb[y * width * 3..].as_chunks::<3>().0) {
                    *out = f32::from(p[c]);
                }
            })
        };
        let colours: Vec<Plane> = (0..3).map(plane).collect();
        let grey = Plane::rows(width, height, |y, out| {
            for (x, out) in out.iter_mut().enumerate() {
                let k = y * width + x;
                *out = (colours[0].at[k] + colours[1].at[k] + colours[2].at[k]) / 3.0;
            }
        });
        Self { grey, colours }
    }

    /// The colours with shadows and changes of contrast taken out. `sigma` is how far a change of light reaches.
    pub fn even(&self, sigma: f64) -> Vec<Plane> {
        let (width, height) = (self.grey.width, self.grey.height);
        let level = |p: &Plane| {
            let (light, k) = p.light(sigma);
            let half = (k as f64 - 1.0) / 2.0;
            Plane::rows(width, height, |y, out| {
                for (x, out) in out.iter_mut().enumerate() {
                    *out =
                        p.at[y * width + x] - light.sample((x as f64 - half) / k as f64, (y as f64 - half) / k as f64);
                }
            })
        };
        let mut out: Vec<Plane> = self.colours.iter().map(level).collect();
        let power = Plane::rows(width, height, |y, row| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = out.iter().map(|p| p.at[y * width + x].powi(2)).sum::<f32>() / 3.0;
            }
        });
        let (power, k) = power.light(sigma);
        let half = (k as f64 - 1.0) / 2.0;
        for plane in &mut out {
            plane.at.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
                for (x, v) in row.iter_mut().enumerate() {
                    *v /=
                        power.sample((x as f64 - half) / k as f64, (y as f64 - half) / k as f64).max(0.0).sqrt() + 3.0;
                }
            });
        }
        out
    }
}
