//! The Python-era visual design, rendered by the Rust UI.
use eframe::egui::{self, Color32, FontFamily, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use serde_json::{Map, Value};
pub fn color(hex: &str) -> Color32 {
    let rgb = mouse_friends_art::parse_color(hex).unwrap();
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}
pub fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [
        ("bee-sans", "/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        ("bee-bold", "/usr/share/fonts/noto/NotoSans-Bold.ttf"),
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(data).into());
            if name == "bee-sans" {
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, name.into());
            }
            fonts
                .families
                .insert(FontFamily::Name(name.into()), vec![name.into()]);
        }
    }
    ctx.set_fonts(fonts);
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(color("#e5edef"));
    visuals.panel_fill = color("#141b20");
    visuals.window_fill = color("#1c262d");
    visuals.extreme_bg_color = color("#111b22");
    visuals.faint_bg_color = color("#182229");
    visuals.selection.bg_fill = color("#d4ae4c");
    visuals.selection.stroke = Stroke::new(1., color("#fff0bc"));
    for widget in [&mut visuals.widgets.inactive, &mut visuals.widgets.open] {
        widget.bg_fill = color("#111b22");
        widget.weak_bg_fill = color("#27363f");
        widget.bg_stroke = Stroke::new(1., color("#465964"));
        widget.fg_stroke = Stroke::new(1., color("#e5edef"));
        widget.corner_radius = 6.into();
        widget.expansion = 0.;
    }
    visuals.widgets.hovered = visuals.widgets.inactive;
    visuals.widgets.hovered.weak_bg_fill = color("#344650");
    visuals.widgets.hovered.bg_stroke = Stroke::new(1., color("#a48f59"));
    visuals.widgets.active = visuals.widgets.hovered;
    visuals.widgets.active.weak_bg_fill = color("#18242b");
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., color("#33434d"));
    ctx.set_visuals(visuals);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.));
        style.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(16., FontFamily::Name("bee-bold".into())),
        );
        style.spacing.item_spacing = Vec2::new(12., 15.);
        style.spacing.button_padding = Vec2::new(12., 7.);
        style.spacing.interact_size = Vec2::new(30., 33.);
        style.spacing.icon_width = 17.;
        style.spacing.icon_spacing = 9.;
        style.spacing.slider_rail_height = 5.;
    });
}
pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.).color(color("#99abb5")));
}
pub fn page_title(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(FontId::new(16., FontFamily::Name("bee-bold".into())))
            .color(color("#fff0bc")),
    );
}
#[derive(Default)]
pub struct Look {
    logo: Option<egui::TextureHandle>,
    pointer: Option<(bool, egui::TextureHandle)>,
    bee: Option<(String, egui::TextureHandle)>,
}
fn source() -> mouse_friends_core::image::Image {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path d="M4 3 L4 25 L10 20 L15 29 L19 27 L14 18 L23 18 Z" fill="#f7fafb" stroke="#293137" stroke-width="1.3"/></svg>"##;
    let image = mouse_friends_art::render_svg(svg, 32, 32).unwrap();
    mouse_friends_core::image::Image {
        width: 32,
        height: 32,
        pixels: image
            .data()
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes([p[2], p[1], p[0], p[3]]))
            .collect(),
    }
}
fn texture(
    ctx: &egui::Context,
    name: &str,
    image: &mouse_friends_core::image::Image,
) -> egui::TextureHandle {
    let image = mouse_friends_art::native_image(image).unwrap();
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_premultiplied(
            [image.width() as usize, image.height() as usize],
            image.data(),
        ),
        egui::TextureOptions::LINEAR,
    )
}
impl Look {
    pub fn header(&mut self, ui: &mut egui::Ui) {
        if self.logo.is_none() {
            if let Ok(image) = mouse_friends_art::canvas::Pixmap::decode_png(include_bytes!(
                "../../../assets/mouse-friends.png"
            )) {
                self.logo = Some(ui.ctx().load_texture(
                    "bee-logo",
                    egui::ColorImage::from_rgba_premultiplied(
                        [image.width() as usize, image.height() as usize],
                        image.data(),
                    ),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.), egui::Sense::hover());
        let p = ui.painter();
        if let Some(icon) = &self.logo {
            p.image(
                icon.id(),
                Rect::from_min_size(rect.min + Vec2::new(0., 4.), Vec2::splat(48.)),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
        p.text(
            rect.min + Vec2::new(64., 2.),
            egui::Align2::LEFT_TOP,
            "Mouse Friends",
            FontId::new(25., FontFamily::Name("bee-bold".into())),
            color("#edf3f5"),
        );
        p.text(
            rect.min + Vec2::new(64., 39.),
            egui::Align2::LEFT_TOP,
            mouse_friends_core::EDITION_NAME,
            FontId::proportional(13.),
            color("#99abb5"),
        );
        let badge = Rect::from_min_size(
            Pos2::new(rect.right() - 55., rect.top() + 14.),
            Vec2::new(55., 28.),
        );
        p.rect_filled(badge, 10., color("#3b3420"));
        p.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            "LIVE",
            FontId::new(11., FontFamily::Name("bee-bold".into())),
            color("#ffda63"),
        );
    }
    pub fn images(
        &mut self,
        ctx: &egui::Context,
        options: &Map<String, Value>,
    ) -> (egui::TextureHandle, egui::TextureHandle) {
        let spider = options["spider_mode"] == true;
        if self.pointer.as_ref().is_none_or(|(old, _)| *old != spider) {
            let mut image = source();
            if spider {
                for (i, pixel) in image.pixels.iter_mut().enumerate() {
                    *pixel = mouse_friends_core::image::spider_pixel(
                        *pixel,
                        i as u32 % 32,
                        i as u32 / 32,
                        32,
                    );
                }
            }
            self.pointer = Some((spider, texture(ctx, "preview-main", &image)));
        }
        let key = format!(
            "{}{}{}",
            options["body_color"], options["stripe_color"], options["stripes"]
        );
        if self.bee.as_ref().is_none_or(|(old, _)| *old != key) {
            let rgb =
                |key: &str| mouse_friends_art::parse_color(options[key].as_str().unwrap()).unwrap();
            let image = source().bee(
                rgb("body_color"),
                rgb("stripe_color"),
                options["stripes"] == true,
            );
            self.bee = Some((key, texture(ctx, "preview-bee", &image)));
        }
        (
            self.pointer.as_ref().unwrap().1.clone(),
            self.bee.as_ref().unwrap().1.clone(),
        )
    }
}
pub fn sections(ui: &mut egui::Ui, selected: &mut super::Section) {
    use super::Section::*;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let width = (ui.available_width() - 18.) / 4.;
        for (section, label, accent, fill) in [
            (Companion, "Companion", "#ffe08a", "#393324"),
            (Spider, "Spider legs", "#dfc7ff", "#332b40"),
            (Rest, "Resting place", "#ffe08a", "#393324"),
            (Desktop, "Desktop", "#ffe08a", "#393324"),
        ] {
            let active = section == *selected;
            let text =
                RichText::new(label)
                    .strong()
                    .color(color(if active { accent } else { "#c5d1d7" }));
            let mut button = egui::Button::new(text).selected(active);
            if active {
                button = button
                    .fill(color(fill))
                    .stroke(Stroke::new(1., color(accent)));
            }
            if ui.add_sized([width, 36.], button).clicked() {
                *selected = section;
            }
        }
    });
}

pub fn companion_pages(ui: &mut egui::Ui, selected: &mut super::CompanionPage) {
    use super::CompanionPage::*;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (page, label) in [
            (Position, "Position"),
            (Motion, "Motion & orbit"),
            (Appearance, "Appearance"),
            (Wings, "Wings"),
            (Behavior, "Behavior"),
        ] {
            let active = page == *selected;
            let mut button = egui::Button::selectable(active, label);
            if active {
                button = button
                    .fill(color("#3b3420"))
                    .stroke(Stroke::new(1., color("#806f46")));
            }
            if ui.add(button).clicked() {
                *selected = page;
            }
        }
    });
}

pub fn slider(ui: &mut egui::Ui, value: &mut f64, limits: [f64; 2], width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(30.), 33.),
        egui::Sense::click_and_drag(),
    );
    let mut changed = false;
    let left = rect.left() + 7.5;
    let right = rect.right() - 7.5;
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let next = (limits[0]
                + ((pointer.x - left) / (right - left)).clamp(0., 1.) as f64
                    * (limits[1] - limits[0]))
                .round();
            changed = next != *value;
            *value = next;
            response.request_focus();
        }
    }
    if response.has_focus() {
        for (key, step) in [(egui::Key::ArrowLeft, -1.), (egui::Key::ArrowRight, 1.)] {
            if ui.input(|i| i.key_pressed(key)) {
                *value = (*value + step).clamp(limits[0], limits[1]);
                changed = true;
            }
        }
    }
    let t = ((*value - limits[0]) / (limits[1] - limits[0])).clamp(0., 1.) as f32;
    let y = rect.center().y;
    let x = left + t * (right - left);
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(Pos2::new(left, y - 2.5), Pos2::new(right, y + 2.5)),
        2.,
        color("#0e171d"),
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(left, y - 2.5), Pos2::new(x, y + 2.5)),
        2.,
        color("#d4ae4c"),
    );
    p.circle(
        Pos2::new(x, y),
        7.5,
        color("#ffdb6e"),
        Stroke::new(1., color("#ffeaae")),
    );
    changed
}
pub fn draw_cursor(
    p: &egui::Painter,
    texture: &egui::TextureHandle,
    hotspot: Pos2,
    scale: f32,
    angle: f32,
) {
    let (s, c) = angle.sin_cos();
    let mut mesh = egui::epaint::Mesh::with_texture(texture.id());
    for (pos, uv) in [
        (Vec2::new(-4., -3.), Pos2::new(0., 0.)),
        (Vec2::new(28., -3.), Pos2::new(1., 0.)),
        (Vec2::new(28., 29.), Pos2::new(1., 1.)),
        (Vec2::new(-4., 29.), Pos2::new(0., 1.)),
    ] {
        let pos = pos * scale;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: hotspot + Vec2::new(c * pos.x - s * pos.y, s * pos.x + c * pos.y),
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(egui::Shape::mesh(mesh));
}
pub fn spin(ui: &mut egui::Ui, value: &mut f64, limits: [f64; 2], suffix: &str) -> bool {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        for widget in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            widget.weak_bg_fill = color("#111b22");
            widget.bg_stroke = Stroke::new(1., color("#465964"));
        }
        ui.add_sized(
            [106., 33.],
            egui::DragValue::new(value)
                .range(limits[0]..=limits[1])
                .speed(1.)
                .fixed_decimals(0)
                .suffix(suffix),
        )
        .changed()
    })
    .inner
}
