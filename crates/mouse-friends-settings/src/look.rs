//! Visual styles and navigation for Mouse Friends Settings.
use eframe::egui::{self, Color32, FontFamily, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use std::{f32::consts::TAU, time::Duration};

const DONATE_URL: &str = "https://github.com/sponsors/TheAbsoluteInterface";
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
    visuals.panel_fill = color("#151b19");
    visuals.window_fill = color("#222b26");
    visuals.extreme_bg_color = color("#111b22");
    visuals.faint_bg_color = color("#1e2622");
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
    ctx.set_theme(egui::ThemePreference::Dark);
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
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(18.));
        style.spacing.item_spacing = Vec2::new(12., 15.);
        style.spacing.button_padding = Vec2::new(12., 7.);
        style.spacing.interact_size = Vec2::new(30., 33.);
        style.spacing.icon_width = 17.;
        style.spacing.icon_spacing = 9.;
        style.spacing.slider_rail_height = 5.;
    });
}
pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.).color(color("#a6b6ae")));
}
pub fn page_title(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(FontId::proportional(18.))
            .strong()
            .color(color("#f0f2eb")),
    );
}
#[derive(Default)]
pub struct Look {
    logo: Option<egui::TextureHandle>,
    donate_hover_start: Option<f64>,
}

pub fn primary(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label.to_owned())
            .strong()
            .color(color("#25291b")),
    )
    .fill(color("#e9d784"))
    .stroke(Stroke::new(1., color("#e9d784")))
}

impl Look {
    pub fn header(&mut self, ui: &mut egui::Ui) {
        if self.logo.is_none() {
            if let Ok(image) = mouse_friends_art::canvas::Pixmap::decode_png(include_bytes!(
                "../../../assets/mouse-friends.png"
            )) {
                self.logo = Some(ui.ctx().load_texture(
                    "mouse-friends-logo",
                    egui::ColorImage::from_rgba_premultiplied(
                        [image.width() as usize, image.height() as usize],
                        image.data(),
                    ),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        ui.horizontal(|ui| {
            ui.set_min_height(46.);
            if let Some(icon) = &self.logo {
                ui.image((icon.id(), Vec2::splat(42.)));
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.label(RichText::new("Mouse Friends").size(23.).strong());
                hint(ui, "Settings");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.donate(ui);
            });
        });
    }

    fn donate(&mut self, ui: &mut egui::Ui) -> egui::Response {
        // The spiral occupies the space to the left of the text, not a separate hit target.
        let response = ui
            .add_sized([110., 34.], primary("    Donate"))
            .on_hover_text("Open GitHub Sponsors");
        if response.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE_URL));
        }
        let mut angle = 0.;
        if (response.hovered() || response.has_focus()) && ui.style().animation_time > 0. {
            let now = ui.input(|input| input.time);
            let start = *self.donate_hover_start.get_or_insert(now);
            let progress = ((now - start) / 1.2).clamp(0., 1.) as f32;
            angle = TAU * (1. - (1. - progress).powi(2));
            if progress < 1. {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
        } else {
            self.donate_hover_start = None;
        }
        let center = Pos2::new(response.rect.left() + 17., response.rect.center().y);
        let points = (0..=32)
            .map(|step| {
                let t = step as f32 / 32.;
                let a = angle + TAU * 1.6 * t;
                center + Vec2::new(a.cos(), a.sin()) * (0.7 + 5.7 * t)
            })
            .collect();
        ui.painter().add(egui::Shape::line(
            points,
            Stroke::new(1.3, color("#3d492a")),
        ));
        response
    }
}

pub fn nav_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .size(11.)
            .strong()
            .color(color("#a6b6ae")),
    );
}

pub fn nav_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let text = RichText::new(label).color(color(if selected { "#f4e5a4" } else { "#d3ded7" }));
    let mut button = egui::Button::new(text).frame(selected).selected(selected);
    if selected {
        button = button
            .fill(color("#35392c"))
            .stroke(Stroke::new(1., color("#656140")));
    }
    ui.add_sized([ui.available_width(), 34.], button).clicked()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn donate_click_opens_github_sponsors() {
        let ctx = egui::Context::default();
        let mut look = Look::default();
        let mut position = Pos2::ZERO;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            position = look.donate(ui).rect.center();
        });
        // This headless click test has no renderer to consume texture updates.
        initial.textures_delta.clear();
        let press = |pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |events| egui::RawInput {
            events,
            ..Default::default()
        };
        let mut pressed = ctx.run_ui(
            frame(vec![egui::Event::PointerMoved(position), press(true)]),
            |ui| {
                look.donate(ui);
            },
        );
        pressed.textures_delta.clear();
        let mut opened = ctx.run_ui(frame(vec![press(false)]), |ui| {
            look.donate(ui);
        });
        opened.textures_delta.clear();
        assert!(opened.platform_output.commands.iter().any(|command| matches!(
            command,
            egui::OutputCommand::OpenUrl(url) if url.url == "https://github.com/sponsors/TheAbsoluteInterface"
        )));
    }
}
