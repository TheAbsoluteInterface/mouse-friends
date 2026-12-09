//! Headless visual checks use egui's actual tessellated geometry and textures.
//! No desktop window, focus change, synthetic input, or settings write is needed.
use super::*;
use eframe::{App, egui::Pos2};
use std::{collections::HashMap, path::Path};
type Textures = HashMap<egui::TextureId, egui::ColorImage>;

fn update_textures(textures: &mut Textures, mut delta: egui::TexturesDelta) {
    for (id, images) in delta.set.drain() {
        for image in images {
            let egui::ImageData::Color(data) = image.image;
            if let Some([x, y]) = image.pos {
                let destination = textures.get_mut(&id).unwrap();
                for row in 0..data.height() {
                    let start = (y + row) * destination.width() + x;
                    destination.pixels[start..start + data.width()].copy_from_slice(
                        &data.pixels[row * data.width()..(row + 1) * data.width()],
                    );
                }
            } else {
                textures.insert(id, (*data).clone());
            }
        }
    }
    // A freed texture may still be referenced by this frame's draw list.
    delta.free.clear();
}
fn sample(image: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let x = (u * image.width() as f32 - 0.5).clamp(0., (image.width() - 1) as f32);
    let y = (v * image.height() as f32 - 0.5).clamp(0., (image.height() - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let dx = x - x.floor();
    let dy = y - y.floor();
    let points = [
        (x0, y0, (1. - dx) * (1. - dy)),
        ((x0 + 1).min(image.width() - 1), y0, dx * (1. - dy)),
        (x0, (y0 + 1).min(image.height() - 1), (1. - dx) * dy),
        (
            (x0 + 1).min(image.width() - 1),
            (y0 + 1).min(image.height() - 1),
            dx * dy,
        ),
    ];
    let mut result = [0.; 4];
    for (x, y, weight) in points {
        for (index, color) in image.pixels[y * image.width() + x]
            .to_array()
            .iter()
            .enumerate()
        {
            result[index] += *color as f32 / 255. * weight;
        }
    }
    result
}
fn raster(
    primitives: Vec<egui::ClippedPrimitive>,
    textures: &Textures,
    width: usize,
    height: usize,
) -> mouse_friends_art::canvas::Pixmap {
    let mut pixels = vec![[20. / 255., 27. / 255., 32. / 255., 1.]; width * height];
    for primitive in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let image = &textures[&mesh.texture_id];
        let clip = primitive.clip_rect;
        for indices in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [
                mesh.vertices[indices[0] as usize],
                mesh.vertices[indices[1] as usize],
                mesh.vertices[indices[2] as usize],
            ];
            let area = (b.pos.x - a.pos.x) * (c.pos.y - a.pos.y)
                - (b.pos.y - a.pos.y) * (c.pos.x - a.pos.x);
            if area.abs() < 0.00001 {
                continue;
            }
            let x0 = a
                .pos
                .x
                .min(b.pos.x)
                .min(c.pos.x)
                .max(clip.min.x)
                .floor()
                .max(0.) as usize;
            let y0 = a
                .pos
                .y
                .min(b.pos.y)
                .min(c.pos.y)
                .max(clip.min.y)
                .floor()
                .max(0.) as usize;
            let x1 = a
                .pos
                .x
                .max(b.pos.x)
                .max(c.pos.x)
                .min(clip.max.x)
                .ceil()
                .min(width as f32) as usize;
            let y1 = a
                .pos
                .y
                .max(b.pos.y)
                .max(c.pos.y)
                .min(clip.max.y)
                .ceil()
                .min(height as f32) as usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let wa =
                        ((b.pos.x - px) * (c.pos.y - py) - (b.pos.y - py) * (c.pos.x - px)) / area;
                    let wb =
                        ((c.pos.x - px) * (a.pos.y - py) - (c.pos.y - py) * (a.pos.x - px)) / area;
                    let wc = 1. - wa - wb;
                    if wa < 0. || wb < 0. || wc < 0. {
                        continue;
                    }
                    let uv = a.uv.to_vec2() * wa + b.uv.to_vec2() * wb + c.uv.to_vec2() * wc;
                    let mut color = sample(image, uv.x, uv.y);
                    for (channel, value) in color.iter_mut().enumerate() {
                        *value *= a.color[channel] as f32 / 255. * wa
                            + b.color[channel] as f32 / 255. * wb
                            + c.color[channel] as f32 / 255. * wc;
                    }
                    let destination = &mut pixels[y * width + x];
                    let inverse = 1. - color[3];
                    for channel in 0..4 {
                        destination[channel] = color[channel] + destination[channel] * inverse;
                    }
                }
            }
        }
    }
    let bytes = pixels
        .into_iter()
        .flatten()
        .map(|value| (value * 255.).round().clamp(0., 255.) as u8)
        .collect();
    mouse_friends_art::canvas::Pixmap::from_vec(
        bytes,
        mouse_friends_art::canvas::IntSize::from_wh(width as u32, height as u32).unwrap(),
    )
    .unwrap()
}
pub fn run(directory: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(directory)?;
    let context = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(context.clone());
    let mut app = SettingsApp::new(&creation, true);
    let original = app.options.clone();
    let mut frame = eframe::Frame::_new_kittest();
    let mut textures = Textures::new();
    let mut checks = Map::new();
    use CompanionPage::*;
    for (tab, (section, page)) in [
        (Section::Companion, Position),
        (Section::Companion, Motion),
        (Section::Companion, Appearance),
        (Section::Companion, Wings),
        (Section::Rest, Position),
        (Section::Companion, Behavior),
        (Section::Spider, Position),
        (Section::Desktop, Position),
        (Section::Desktop, Position),
    ]
    .into_iter()
    .enumerate()
    {
        app.show_notice = tab == 8;
        app.section = section;
        app.companion_page = page;
        for iteration in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(780., 650.))),
                ..Default::default()
            };
            let output = context.run_ui(input, |ui| app.ui(ui, &mut frame));
            update_textures(&mut textures, output.textures_delta);
            if iteration == 2 {
                anyhow::ensure!(output.shapes.len() > 14, "Tab {tab} did not render");
                let primitives = context.tessellate(output.shapes, 1.);
                raster(primitives, &textures, 780, 650).save_png(directory.join(if tab == 8 {
                    "welcome.png".into()
                } else {
                    format!("tab-{tab}.png")
                }))?;
            }
        }
        checks.insert(
            if tab == 8 {
                "notice_renders".into()
            } else {
                format!("tab_{tab}_renders")
            },
            json!(true),
        );
    }
    anyhow::ensure!(app.options == original, "Rendering altered preferences");
    checks.insert("preferences_unchanged".into(), json!(true));
    app.on_exit(None);
    let report = serde_json::to_string_pretty(&checks)?;
    std::fs::write(directory.join("results.json"), format!("{report}\n"))?;
    println!("{report}");
    Ok(())
}
