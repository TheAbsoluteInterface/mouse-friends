//! Native cursor pixels remain premultiplied ARGB throughout the pipeline.
use crate::geometry::Rect;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}
impl Image {
    pub fn valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= 1024
            && self.height <= 1024
            && self.pixels.len() == self.width as usize * self.height as usize
    }
    pub fn opaque_bounds(&self, threshold: u8) -> Option<Rect> {
        if !self.valid() {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        let mut found = false;
        for (y, row) in self.pixels.chunks_exact(self.width as usize).enumerate() {
            if let Some(first) = row.iter().position(|p| p >> 24 >= u32::from(threshold)) {
                let last = row
                    .iter()
                    .rposition(|p| p >> 24 >= u32::from(threshold))
                    .unwrap();
                found = true;
                left = left.min(first as u32);
                right = right.max(last as u32);
                top = top.min(y as u32);
                bottom = y as u32;
            }
        }
        found.then(|| {
            Rect::new(
                left as f64,
                top as f64,
                (right - left + 1) as f64,
                (bottom - top + 1) as f64,
            )
        })
    }
    pub fn bee(&self, body: [u8; 3], dark: [u8; 3], stripes: bool) -> Self {
        let Some(bounds) = self.opaque_bounds(81) else {
            return Self::default();
        };
        let span = (bounds.height - 1.).max(1.);
        let mut pixels = Vec::with_capacity(self.pixels.len());
        let dark = dark.map(f64::from);
        for (y, row) in self.pixels.chunks_exact(self.width as usize).enumerate() {
            let band = (y as f64 - bounds.y) / span;
            let stripe = stripes && ((0.44 < band && band < 0.57) || (0.75 < band && band < 0.86));
            let bright = [
                f64::from(body[0]),
                (f64::from(body[1]) - 40. * band).round_ties_even().max(0.),
                (f64::from(body[2]) - 52. * band).round_ties_even().max(0.),
            ];
            pixels.extend(row.iter().map(|pixel| {
                let alpha = pixel >> 24;
                if alpha == 0 {
                    return 0;
                }
                let (r, g, b) = ((pixel >> 16) & 255, (pixel >> 8) & 255, pixel & 255);
                let light = (r as f64 * 0.2126 + g as f64 * 0.7152 + b as f64 * 0.0722) * 255.
                    / alpha as f64;
                let rgb = if stripe || light < 115. { dark } else { bright };
                let rgb = rgb.map(|v| (v * alpha as f64 / 255.).round_ties_even() as u32);
                (alpha << 24) | (rgb[0] << 16) | (rgb[1] << 8) | rgb[2]
            }));
        }
        Self {
            width: self.width,
            height: self.height,
            pixels,
        }
    }
}

pub fn spider_pixel(pixel: u32, x: u32, y: u32, size: u32) -> u32 {
    let alpha = pixel >> 24;
    if alpha == 0 {
        return 0;
    }
    let (r, g, b) = ((pixel >> 16) & 255, (pixel >> 8) & 255, pixel & 255);
    let light = r.max(g).max(b) as f64 * 255. / alpha as f64;
    let rgb = if light < 115. {
        [10, 6, 17]
    } else if (x + y * 2) % 7.max((size as f64 / 3.).round_ties_even() as u32) == 0 {
        [29, 13, 43]
    } else if (y as f64) < size as f64 * 0.55 {
        [185, 117, 245]
    } else {
        [157, 96, 223]
    };
    let rgb = rgb.map(|v| (v as f64 * alpha as f64 / 255.).round_ties_even() as u32);
    (alpha << 24) | (rgb[0] << 16) | (rgb[1] << 8) | rgb[2]
}
