//! Existing vector artwork rendered by Rust, with runtime furniture colors.
use anyhow::{Context, Result};
pub use resvg::tiny_skia as canvas;
use resvg::{
    tiny_skia::{self, Pixmap, Transform},
    usvg,
};
use serde_json::Value;
use std::collections::HashMap;
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    pub body: [u8; 3],
    pub accent: [u8; 3],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            body: [230, 0, 0],
            accent: [244, 255, 244],
        }
    }
}
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let color = mouse_friends_core::settings::color(text)?;
    Some([
        u8::from_str_radix(&color[1..3], 16).ok()?,
        u8::from_str_radix(&color[3..5], 16).ok()?,
        u8::from_str_radix(&color[5..7], 16).ok()?,
    ])
}
fn shade(color: [u8; 3], factor: f64, light: bool) -> String {
    let rgb = color.map(|v| v as f64 / 255.);
    let maximum = rgb.into_iter().fold(0_f64, f64::max);
    let minimum = rgb.into_iter().fold(1_f64, f64::min);
    let saturation = if maximum > 0. {
        1. - minimum / maximum
    } else {
        0.
    };
    let value = if light {
        maximum * factor / 100.
    } else {
        maximum * 100. / factor
    };
    let s = if light {
        (saturation - (value - 1.).max(0.)).max(0.)
    } else {
        saturation
    };
    let value = value.min(1.);
    let output = rgb.map(|channel| {
        let relative = if maximum > minimum {
            (channel - minimum) / (maximum - minimum)
        } else {
            1.
        };
        ((1. - s + s * relative) * value * 255.)
            .round()
            .clamp(0., 255.) as u8
    });
    format!("#{:02x}{:02x}{:02x}", output[0], output[1], output[2])
}
pub fn color_shade(color: [u8; 3], factor: f64, light: bool) -> String {
    shade(color, factor, light)
}
pub fn render_svg(svg: &str, width: u32, height: u32) -> Result<Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
    let mut picture = Pixmap::new(width, height).context("Invalid drawing dimensions")?;
    resvg::render(
        &tree,
        Transform::from_scale(
            width as f32 / tree.size().width(),
            height as f32 / tree.size().height(),
        ),
        &mut picture.as_mut(),
    );
    Ok(picture)
}

struct HouseRaster {
    scale: f32,
    palette: Palette,
    floor: Pixmap,
    patches: HashMap<String, Vec<(tiny_skia::IntRect, Pixmap)>>,
}

pub struct Art {
    house: Option<HouseRaster>,
    trees: HashMap<(String, Palette), usvg::Tree>,
    manifest: Value,
    slots: Value,
}
impl Default for Art {
    fn default() -> Self {
        Self {
            house: None,
            trees: HashMap::new(),
            manifest: serde_json::from_str(include_str!("../assets/manifest.json")).unwrap(),
            slots: serde_json::from_str(include_str!("../assets/palette.json")).unwrap(),
        }
    }
}
impl Art {
    fn tree(&mut self, name: &str, palette: Palette) -> Result<&usvg::Tree> {
        let key = (name.to_owned(), palette);
        if !self.trees.contains_key(&key) {
            let mut svg = source(name).context("Unknown vector asset")?.to_owned();
            // Replace original marker colors simultaneously: a resulting user
            // color must never be mistaken for a second source palette slot.
            for (index, (color, slot)) in self.slots.as_object().unwrap().iter().enumerate() {
                let marker = format!("BEE_COLOR_{index}_");
                svg = svg.replace(color, &marker);
                let _ = slot;
            }
            for (index, (_, slot)) in self.slots.as_object().unwrap().iter().enumerate() {
                let base = if slot["role"] == "body" {
                    palette.body
                } else {
                    palette.accent
                };
                let value = shade(
                    base,
                    slot["factor"].as_f64().unwrap(),
                    slot["light"].as_bool().unwrap(),
                );
                svg = svg.replace(&format!("BEE_COLOR_{index}_"), &value);
            }
            let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
            if self.trees.len() >= 64 {
                self.trees.clear();
            }
            self.trees.insert(key.clone(), tree);
        }
        Ok(self.trees.get(&key).unwrap())
    }
    pub fn render(&mut self, name: &str, scale: f32, palette: Palette) -> Result<Pixmap> {
        anyhow::ensure!(
            scale.is_finite() && scale > 0. && scale <= 8.,
            "Invalid artwork scale"
        );
        let tree = self.tree(name, palette)?;
        let size = tree.size();
        let mut canvas = Pixmap::new(
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        )
        .context("Artwork too large")?;
        resvg::render(
            tree,
            Transform::from_scale(scale, scale),
            &mut canvas.as_mut(),
        );
        Ok(canvas)
    }
    fn patch(
        &mut self,
        target: &mut Pixmap,
        name: &str,
        scale: f32,
        palette: Palette,
    ) -> Result<()> {
        if !self.house.as_ref().unwrap().patches.contains_key(name) {
            let source = self.render(name, scale, palette)?;
            // Each variant SVG describes a whole house. Keep only the rooms or
            // objects that this variant paints into the finished floor plan.
            self.trees.remove(&(name.to_owned(), palette));
            let mut patches = Vec::new();
            for clip in self.manifest[name]["clips"]
                .as_array()
                .context("Missing patch bounds")?
            {
                let scaled = |index: usize| clip[index].as_f64().unwrap() as f32 * scale;
                let left = scaled(0).floor().max(0.) as u32;
                let top = scaled(1).floor().max(0.) as u32;
                let right = ((scaled(0) + scaled(2)).ceil() as u32).min(target.width());
                let bottom = ((scaled(1) + scaled(3)).ceil() as u32).min(target.height());
                if let Some(rect) = tiny_skia::IntRect::from_ltrb(
                    left as i32,
                    top as i32,
                    right as i32,
                    bottom as i32,
                ) {
                    if let Some(pixels) = source.clone_rect(rect) {
                        patches.push((rect, pixels));
                    }
                }
            }
            self.house
                .as_mut()
                .unwrap()
                .patches
                .insert(name.to_owned(), patches);
        }
        let stride = target.width() as usize * 4;
        for (rect, pixels) in &self.house.as_ref().unwrap().patches[name] {
            let left = rect.left() as usize * 4;
            for (row, bytes) in pixels
                .data()
                .chunks_exact(rect.width() as usize * 4)
                .enumerate()
            {
                let start = (row + rect.top() as usize) * stride + left;
                target.data_mut()[start..start + bytes.len()].copy_from_slice(bytes);
            }
        }
        Ok(())
    }
    pub fn mansion(&mut self, state: &Value, scale: f32, palette: Palette) -> Result<Pixmap> {
        if self
            .house
            .as_ref()
            .is_none_or(|house| house.scale != scale || house.palette != palette)
        {
            let floor = self.render("mansion-base", scale, palette)?;
            self.trees.remove(&("mansion-base".to_owned(), palette));
            self.house = Some(HouseRaster {
                scale,
                palette,
                floor,
                patches: HashMap::new(),
            });
        }
        let mut picture = self.house.as_ref().unwrap().floor.clone();
        if let Some(hover) = state["hovered"].as_str() {
            let name = format!("mansion-hover-{hover}");
            if source(&name).is_some() {
                self.patch(&mut picture, &name, scale, palette)?;
            }
        }
        for key in ["cinema", "cooling", "arcade", "reading", "garden"] {
            if state[key].as_bool().unwrap_or(false) {
                self.patch(&mut picture, &format!("mansion-{key}"), scale, palette)?;
            }
        }
        let round = state["game_round"].as_u64().unwrap_or(0) % 4;
        if round > 0 {
            self.patch(
                &mut picture,
                &format!("mansion-game-{round}"),
                scale,
                palette,
            )?;
        }
        let choices = [
            "Honey cake",
            "Strawberries",
            "Tiny croissant",
            "Popcorn",
            "Iced lemonade",
            "Peach iced tea",
            "Sparkling water",
            "Berry smoothie",
            "Mint cooler",
            "Sunset spritz",
            "Cherry fizz",
            "Coconut cooler",
            "Honey latte",
            "Hot chocolate",
            "Chamomile tea",
            "Iced coffee",
        ];
        if let Some(index) = state["refreshment"]
            .as_str()
            .and_then(|value| choices.iter().position(|&choice| choice == value))
        {
            self.patch(
                &mut picture,
                &format!("mansion-refreshment-{index}"),
                scale,
                palette,
            )?;
        }
        Ok(picture)
    }
}

pub fn native_image(image: &mouse_friends_core::image::Image) -> Option<Pixmap> {
    if !image.valid() {
        return None;
    }
    let data = image
        .pixels
        .iter()
        .flat_map(|&p| {
            [
                ((p >> 16) & 255) as u8,
                ((p >> 8) & 255) as u8,
                (p & 255) as u8,
                (p >> 24) as u8,
            ]
        })
        .collect();
    Pixmap::from_vec(
        data,
        tiny_skia::IntSize::from_wh(image.width, image.height)?,
    )
}
