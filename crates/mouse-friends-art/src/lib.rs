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

const REFRESHMENTS: [&str; 16] = [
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

struct HouseRaster {
    scale: f32,
    palette: Palette,
    floor: Pixmap,
}

pub struct Art {
    house: Option<HouseRaster>,
    trees: HashMap<(String, Palette), usvg::Tree>,
    slots: Value,
}
impl Default for Art {
    fn default() -> Self {
        Self {
            house: None,
            trees: HashMap::new(),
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
            });
        }
        let mut picture = self.house.as_ref().unwrap().floor.clone();
        // Each named group is a transparent layer in the same 260 × 820
        // coordinate space. render_node normalizes its bounds to (0,0),
        // so translate back before scaling, including at fractional sizes.
        let layers = self.tree("mansion-details", palette)?;
        let mut draw = |id: &str| -> Result<()> {
            let node = layers
                .node_by_id(id)
                .with_context(|| format!("Missing mansion layer {id}"))?;
            let bounds = node
                .abs_layer_bounding_box()
                .context("Empty mansion layer")?;
            let transform =
                Transform::from_scale(scale, scale).pre_translate(bounds.x(), bounds.y());
            resvg::render_node(node, transform, &mut picture.as_mut());
            Ok(())
        };
        for key in ["cinema", "cooling", "arcade", "reading", "garden"] {
            if state[key].as_bool().unwrap_or(false) {
                draw(key)?;
            }
        }
        let round = state["game_round"].as_u64().unwrap_or(0) % 4;
        if round > 0 {
            draw(&format!("game-{round}"))?;
        }
        if let Some(index) = state["refreshment"]
            .as_str()
            .and_then(|value| REFRESHMENTS.iter().position(|&choice| choice == value))
        {
            draw(&format!("refreshment-{index}"))?;
        }
        if let Some(hover) = state["hovered"].as_str() {
            let id = format!("hover-{hover}");
            if layers.node_by_id(&id).is_some() {
                draw(&id)?;
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mansion_layers_fit_the_original_floor_plan() -> Result<()> {
        let mut art = Art::default();
        let palette = Palette::default();
        for scale in [0.62, 1.0] {
            let base = art.mansion(&json!({}), scale, palette)?;
            assert_eq!(base.width(), (260.0 * scale).ceil() as u32);
            assert_eq!(base.height(), (820.0 * scale).ceil() as u32);
            for (name, y) in [
                ("arcade", 50),
                ("cinema", 387),
                ("reading", 518),
                ("cooling", 566),
                ("garden", 706),
            ] {
                let active = art.mansion(&json!({(name): true}), scale, palette)?;
                let row = (y as f32 * scale) as usize * base.width() as usize;
                let range = row..row + base.width() as usize;
                assert_ne!(
                    &base.pixels()[range.clone()],
                    &active.pixels()[range],
                    "{name}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn interactive_variants_are_visible_and_do_not_stick() -> Result<()> {
        let mut art = Art::default();
        let mut render = |state| art.mansion(&state, 1., Palette::default());
        let base = render(json!({}))?;
        for hover in [
            "lounge",
            "snacks",
            "drinks",
            "bar",
            "cinema",
            "bedroom",
            "spa",
            "portal",
            "lobby",
            "entrance",
            "nostalgia",
            "coffee",
            "arcade",
            "library",
            "games",
            "garden",
        ] {
            let image = render(json!({"hovered":hover}))?;
            assert!(image.data() != base.data(), "{hover}");
        }
        for round in 1..=3 {
            let image = render(json!({"game_round":round}))?;
            assert!(image.data() != base.data());
        }
        let mut orders = std::collections::HashSet::new();
        for item in REFRESHMENTS {
            let image = render(json!({"refreshment":item}))?;
            let region = tiny_skia::IntRect::from_xywh(91, 210, 42, 37).unwrap();
            assert!(
                orders.insert(image.clone_rect(region).unwrap().take()),
                "{item}"
            );
        }
        assert!(base.data() == render(json!({}))?.data());
        Ok(())
    }
}
