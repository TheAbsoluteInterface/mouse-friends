//! On-demand Rust settings process; the companion continues while this exits.
use eframe::egui::{self, Color32, Pos2, RichText, Stroke, Vec2};
use mouse_friends_art::{Art, Palette, parse_color};
use mouse_friends_core::{
    gait::{Gait, GaitOptions},
    motion::{Orbit, OrbitOptions, Point, PointerVelocity},
    paths, settings,
};
use serde_json::{Map, Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
mod look;
mod render_checks;

fn command(payload: &Value) -> anyhow::Result<Value> {
    let socket = paths::socket()?;
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{payload}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let response: Value = serde_json::from_str(&line)?;
    anyhow::ensure!(
        response["ok"].as_bool().unwrap_or(false),
        "{}",
        response["error"]
            .as_str()
            .unwrap_or("The companion could not apply this change.")
    );
    Ok(response)
}
struct Reply {
    revision: u64,
    result: Result<Value, String>,
    close: bool,
}
enum Work {
    Command(u64, Value, bool),
    Startup(bool),
    Stop,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Section {
    Companion,
    Spider,
    Rest,
    Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum CompanionPage {
    Position,
    Motion,
    Appearance,
    Wings,
    Behavior,
}

struct SettingsApp {
    look: look::Look,
    options: Map<String, Value>,
    section: Section,
    companion_page: CompanionPage,
    preset: Result<Map<String, Value>, String>,
    revision: u64,
    sender: Sender<Work>,
    replies: Receiver<Reply>,
    worker: Option<thread::JoinHandle<()>>,
    status: String,
    error: bool,
    startup: bool,
    started: Instant,
    last_tick: Instant,
    last_sync: Instant,
    orbit: Orbit,
    velocity: PointerVelocity,
    gait: Gait,
    follow: Option<Point>,
    art: Art,
    texture: Option<egui::TextureHandle>,
    texture_key: String,
    capture: Option<Instant>,
    shortcut: String,
}
impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        look::configure(&cc.egui_ctx);
        let config = paths::config();
        let options = settings::load(&config);
        let preset = (|| -> anyhow::Result<_> {
            let file = std::fs::File::open(
                config
                    .with_file_name("presets")
                    .join("saved-arrangement.json"),
            )?;
            let values: Map<String, Value> = serde_json::from_reader(file)?;
            anyhow::ensure!(!values.is_empty(), "The saved arrangement is empty");
            Ok(settings::normalize(&Value::Object(values)))
        })()
        .map_err(|err| err.to_string());
        let (sender, receive) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let worker = thread::spawn(move || {
            while let Ok(work) = receive.recv() {
                let reply = match work {
                    Work::Stop => break,
                    Work::Command(revision, payload, close) => Reply {
                        revision,
                        result: command(&payload).map_err(|e| e.to_string()),
                        close,
                    },
                    Work::Startup(enabled) => {
                        let result = std::process::Command::new("systemctl")
                            .args([
                                "--user",
                                if enabled { "enable" } else { "disable" },
                                paths::SERVICE,
                            ])
                            .output();
                        Reply {
                            revision: 0,
                            close: false,
                            result: result.map_err(|e| e.to_string()).and_then(|out| {
                                if out.status.success() {
                                    Ok(json!({"ok":true}))
                                } else {
                                    Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
                                }
                            }),
                        }
                    }
                };
                if tx.send(reply).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        let startup = std::process::Command::new("systemctl")
            .args(["--user", "is-enabled", paths::SERVICE])
            .output()
            .is_ok_and(|o| o.status.success());
        let shortcut = options["rest_shortcut"].as_str().unwrap_or("").to_owned();
        Self {
            look: look::Look::default(),
            options,
            preset,
            companion_page: CompanionPage::Position,
            section: if std::env::args().any(|a| a == "--rest") {
                Section::Rest
            } else {
                Section::Companion
            },
            revision: 0,
            sender,
            replies,
            worker: Some(worker),
            status: "Changes apply instantly · Saved automatically".into(),
            error: false,
            startup,
            started: Instant::now(),
            last_tick: Instant::now(),
            last_sync: Instant::now(),
            orbit: Orbit::default(),
            velocity: PointerVelocity::default(),
            gait: Gait::default(),
            follow: None,
            art: Art::default(),
            texture: None,
            texture_key: String::new(),
            capture: None,
            shortcut,
        }
    }
    fn boolean(&self, key: &str) -> bool {
        self.options[key].as_bool().unwrap_or(false)
    }
    fn number(&self, key: &str) -> f64 {
        self.options[key].as_f64().unwrap_or(0.)
    }
    fn text(&self, key: &str) -> &str {
        self.options[key].as_str().unwrap_or("")
    }
    fn check(&mut self, ui: &mut egui::Ui, key: &str, label: &str, hint: &str) {
        let mut value = self.boolean(key);
        let changed = ui
            .scope(|ui| {
                ui.spacing_mut().interact_size.y = 27.;
                let visuals = ui.visuals_mut();
                for widget in [
                    &mut visuals.widgets.inactive,
                    &mut visuals.widgets.hovered,
                    &mut visuals.widgets.active,
                ] {
                    widget.bg_fill = look::color(if value { "#e6bb4f" } else { "#111b22" });
                    widget.bg_stroke =
                        Stroke::new(1., look::color(if value { "#ffe292" } else { "#657a87" }));
                    widget.corner_radius = 5.into();
                    widget.fg_stroke =
                        Stroke::new(1.5, look::color(if value { "#2d2716" } else { "#e5edef" }));
                }
                ui.checkbox(
                    &mut value,
                    RichText::new(label).color(look::color("#e5edef")),
                )
                .changed()
            })
            .inner;
        if changed {
            self.options.insert(key.into(), Value::Bool(value));
        }
        if !hint.is_empty() {
            look::hint(ui, hint);
        }
    }
    fn numeric(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        label: &str,
        limits: [f64; 2],
        factor: f64,
        suffix: &str,
    ) {
        let mut value = self.number(key) * factor;
        let width = ui.available_width();
        let mut changed = false;
        let hint = match key {
            "offset_x" => "Negative = left · positive = right",
            "offset_y" => "Negative = above · positive = below",
            "response_ms" => "Lower = snappier · higher = floatier",
            "scale" => "Relative to your main pointer",
            "max_size" => "Caps the cursor image dimensions",
            "opacity" => "Soft and subtle, or fully visible",
            "orbit_radius_x" => "Horizontal radius around your offset position",
            "orbit_radius_y" => "Vertical radius · 0 keeps your chosen height",
            "orbit_speed" => "Revolutions per minute",
            "spider_leg_scale" => "Size of the walking legs",
            "spider_joints" => "One, two, or three hinges per leg",
            "spider_joint_bend" => "0% straight · 100% original",
            "spider_response_ms" => "Softer main pointer · 0 is immediate",
            "wing_speed" => "Zero holds the wings still",
            "wing_scale" => "Relative to the original wings",
            "play_speed" => "Gentle bouncing or lively pillow fights",
            "mansion_width" => "Maximum width; shrinks to fit",
            "mansion_margin" => "Breathing room around the house",
            "rest_right" => "From Firefox’s right edge",
            "rest_top" => "On the yellow Firefox toolbar",
            "rest_scale" => "Relative to the original furniture",
            "rest_opacity" => "Soft and subtle, or fully visible",
            _ => "",
        };
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(170., 48.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(170.);
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(label);
                    if !hint.is_empty() {
                        look::hint(ui, hint);
                    }
                },
            );
            changed |= look::slider(ui, &mut value, limits, (width - 170. - 106. - 24.).max(30.));
            changed |= look::spin(ui, &mut value, limits, suffix);
        });
        if changed {
            self.options.insert(key.into(), Value::from(value / factor));
        }
    }
    fn color(&mut self, ui: &mut egui::Ui, key: &str, label: &str) {
        let mut value = look::color(self.text(key));
        let hex = self.text(key).to_uppercase();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let [r, g, b, _] = value.to_array();
                let ink = if (u16::from(r) + u16::from(g) + u16::from(b)) / 3 > 130 {
                    look::color("#162027")
                } else {
                    Color32::WHITE
                };
                let response = ui.add_sized(
                    [150., 34.],
                    egui::Button::new(RichText::new(&hex).strong().color(ink))
                        .fill(value)
                        .stroke(Stroke::new(1., look::color("#8a9aa0"))),
                );
                egui::Popup::menu(&response)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        changed = egui::color_picker::color_picker_color32(
                            ui,
                            &mut value,
                            egui::color_picker::Alpha::Opaque,
                        );
                    });
            });
        });
        if changed {
            self.options.insert(
                key.into(),
                Value::from(format!(
                    "#{:02x}{:02x}{:02x}",
                    value.r(),
                    value.g(),
                    value.b()
                )),
            );
        }
    }
    fn choice(&mut self, ui: &mut egui::Ui, key: &str, label: &str, choices: &[(&str, &str)]) {
        let mut value = self.text(key).to_owned();
        ui.horizontal(|ui| {
            ui.add_sized([170., 24.], egui::Label::new(label));
            egui::ComboBox::new(key, "")
                .selected_text(
                    choices
                        .iter()
                        .find(|(v, _)| *v == value)
                        .map(|(_, label)| *label)
                        .unwrap_or(&value),
                )
                .show_ui(ui, |ui| {
                    for (key, label) in choices {
                        ui.selectable_value(&mut value, (*key).to_owned(), *label);
                    }
                });
        });
        self.options.insert(key.into(), Value::from(value));
    }
    fn action(&mut self, op: &str, close: bool) {
        self.status = "Applying…".into();
        self.error = false;
        let _ = self
            .sender
            .send(Work::Command(self.revision, json!({"op":op}), close));
    }
    fn position(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "A spot beside your pointer");
        look::hint(
            ui,
            "Use exact offsets or a quick placement. Zero Y keeps both pointers at the same resting height.",
        );
        self.numeric(
            ui,
            "offset_x",
            "Horizontal offset",
            [-400., 400.],
            1.,
            " px",
        );
        self.numeric(ui, "offset_y", "Vertical offset", [-400., 400.], 1., " px");
        let placement_width = (ui.available_width() - 48.) / 5.;
        ui.horizontal(|ui| {
            for (label, x, y) in [
                ("Left", -23, 0),
                ("Right", 23, 0),
                ("Above", 0, -23),
                ("Below", 0, 23),
            ] {
                if ui
                    .add_sized([placement_width, 34.], egui::Button::new(label))
                    .clicked()
                {
                    self.options.insert("offset_x".into(), json!(x));
                    self.options.insert("offset_y".into(), json!(y));
                }
            }
            if ui
                .add_sized([placement_width, 34.], egui::Button::new("Same height"))
                .clicked()
            {
                self.options.insert("offset_y".into(), json!(0));
            }
        });
        look::hint(
            ui,
            "Tip: keep the horizontal offset close to zero to make a tiny shadow pointer, or spread it out for a little companion.",
        );
    }
    fn motion(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Give it your kind of glide");
        look::hint(
            ui,
            "Keep a soft trailing motion, or make the bee follow immediately.",
        );
        self.check(ui, "smooth_movement", "Smooth movement", "");
        ui.add_enabled_ui(self.boolean("smooth_movement"), |ui| {
            self.numeric(ui, "response_ms", "Catch-up time", [15., 500.], 1., " ms")
        });
        ui.horizontal(|ui| {
            for (label, value) in [("Responsive", 55), ("Smooth", 95), ("Floaty", 150)] {
                if ui.button(label).clicked() {
                    self.options.insert("response_ms".into(), json!(value));
                    self.options.insert("smooth_movement".into(), json!(true));
                }
            }
        });
        self.check(
            ui,
            "lock_y",
            "Keep Y aligned while moving",
            "Orbit height is added separately.",
        );
        self.check(ui,"orbit_enabled","Orbit around the pointer","Your X/Y offsets locate the orbit’s center. Add up to five companions for a small solar system. Pauses while resting, tucked in, or playing.");
        ui.add_enabled_ui(self.boolean("orbit_enabled"), |ui| {
            self.numeric(ui, "orbit_radius_x", "Orbit width", [0., 160.], 1., " px");
            self.numeric(ui, "orbit_radius_y", "Orbit height", [0., 160.], 1., " px");
            self.numeric(ui, "orbit_speed", "Orbit speed", [1., 60.], 1., " rpm");
            self.numeric(
                ui,
                "orbit_count",
                "Orbiting companions",
                [1., 5.],
                1.,
                " bee(s)",
            );
            self.check(ui, "orbit_clockwise", "Clockwise orbit", "");
        });
    }
    fn spider(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Walking legs");
        look::hint(
            ui,
            "Adjust the reach, joints, and glide of your main pointer.",
        );
        self.check(
            ui,
            "spider_mode",
            "Spider mode · walking legs and purple cursor",
            "Switch off to restore your previous cursor theme.",
        );
        ui.add_enabled_ui(self.boolean("spider_mode"), |ui| {
            self.check(
                ui,
                "pointer_velocity_movement",
                "Pointer velocity head and leg movement",
                "Experimental · predict foot placement and turn the arrow toward motion.",
            );
            self.numeric(
                ui,
                "spider_leg_scale",
                "Spider leg span",
                [60., 160.],
                100.,
                "%",
            );
            self.numeric(ui, "spider_joints", "Leg joints", [1., 3.], 1., "");
            self.numeric(
                ui,
                "spider_joint_bend",
                "Leg joint bend",
                [0., 300.],
                100.,
                "%",
            );
            self.numeric(
                ui,
                "spider_response_ms",
                "Cursor glide",
                [0., 180.],
                1.,
                " ms",
            );
        });
    }
    fn appearance(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Give your companion a look");
        look::hint(
            ui,
            "Start with a style, then adjust the details. Your companion mirrors your pointer’s shapes.",
        );
        egui::ComboBox::new("palettes", "")
            .width(ui.available_width())
            .selected_text("Choose a style…")
            .show_ui(ui, |ui| {
                for (name, body, dark, wing, stripes, wings) in [
                    ("Honey Bee", "#ffdc4c", "#2d230f", "#e2fafa", true, true),
                    ("Amber Bee", "#ffba64", "#522c13", "#fff1cd", true, true),
                    ("Moon Moth", "#bddcff", "#23314b", "#e0f3ff", false, true),
                    ("Mint Glider", "#b4f0bd", "#1c3b30", "#edfff6", false, false),
                    ("Rose Pixel", "#ffaac9", "#6b2948", "#ffdef0", false, false),
                ] {
                    if ui.button(name).clicked() {
                        for (key, value) in [
                            ("body_color", body),
                            ("stripe_color", dark),
                            ("wing_color", wing),
                        ] {
                            self.options.insert(key.into(), json!(value));
                        }
                        self.options.insert("stripes".into(), json!(stripes));
                        self.options.insert("wings".into(), json!(wings));
                        ui.close();
                    }
                }
            });
        self.numeric(ui, "scale", "Size", [20., 150.], 100., "%");
        self.numeric(ui, "max_size", "Size limit", [8., 96.], 1., " px");
        self.numeric(ui, "opacity", "Opacity", [10., 100.], 1., "%");
        self.color(ui, "body_color", "Body color");
        self.color(ui, "stripe_color", "Stripes and outline");
        self.check(ui, "stripes", "Body stripes", "");
    }
    fn wings(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "A tiny flutter");
        look::hint(
            ui,
            "Keep the little wings, make them gentler, or switch them off.",
        );
        self.check(ui, "wings", "Show wings", "");
        ui.add_enabled_ui(self.boolean("wings"), |ui| {
            self.numeric(ui, "wing_speed", "Flutter speed", [0., 20.], 1., " Hz");
            self.numeric(ui, "wing_scale", "Wing size", [50., 200.], 100., "%");
            self.color(ui, "wing_color", "Wing color");
        });
    }
    fn rest(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "A little home beside your pointer");
        look::hint(
            ui,
            "Choose a full mansion for YouTube theater mode, or keep the familiar toolbar furniture in Nostalgia mode.",
        );
        self.check(ui, "rest_enabled", "Show my resting place in Firefox", "");
        self.choice(
            ui,
            "home_mode",
            "Home",
            &[("mansion", "Mansion mode"), ("nostalgia", "Nostalgia mode")],
        );
        self.choice(
            ui,
            "rest_style",
            "Nostalgia furniture",
            &[
                ("sofa", "Cozy sofa"),
                ("bed", "Cozy bed"),
                ("extended_sofa", "Extended cozy sofa"),
                ("extended_bed", "Extended cozy bed"),
            ],
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Visit lounge / settle in").clicked() {
                self.action("lounge", true);
            }
            if ui.button("Play together").clicked() {
                self.action("play", true);
            }
            if ui.button("Tuck in / wake up").clicked() {
                self.action("cozy", true);
            }
        });
        ui.label(RichText::new("Double-tap your shortcut within 450 ms for pillow fights, jumping, and chasing. Move, click, or press Escape to stop.").small());
        ui.horizontal(|ui| {
            ui.label("Parking shortcut");
            ui.text_edit_singleline(&mut self.shortcut);
            if ui.button("Apply shortcut").clicked() {
                self.options
                    .insert("rest_shortcut".into(), json!(self.shortcut));
            }
        });
        ui.label(
            RichText::new("Example: Ctrl+Alt+Home. Clear the field to turn the shortcut off.")
                .small(),
        );
        if ui
            .add_enabled(
                self.capture.is_none(),
                egui::Button::new("Use my pointer position…"),
            )
            .clicked()
        {
            self.capture = Some(Instant::now());
        }
        if let Some(start) = self.capture {
            ui.label(format!(
                "Move onto the yellow Firefox toolbar · saving in {}…",
                3_u64.saturating_sub(start.elapsed().as_secs())
            ));
        }
        self.numeric(ui, "play_speed", "Play speed", [50., 200.], 100., "%");
        self.numeric(
            ui,
            "mansion_width",
            "Mansion width",
            [180., 420.],
            1.,
            " px",
        );
        self.numeric(ui, "mansion_margin", "Mansion margin", [6., 40.], 1., " px");
        self.numeric(
            ui,
            "rest_right",
            "Distance from right",
            [0., 1600.],
            1.,
            " px",
        );
        self.numeric(ui, "rest_top", "Distance from top", [0., 220.], 1., " px");
        self.numeric(ui, "rest_scale", "Furniture size", [50., 160.], 100., "%");
        self.numeric(
            ui,
            "rest_opacity",
            "Furniture opacity",
            [10., 100.],
            1.,
            "%",
        );
        self.color(ui, "rest_color", "Furniture color");
        self.color(ui, "rest_accent_color", "Pillows and accents");
        self.check(ui, "rest_glow", "Gentle glow while we rest", "");
    }
    fn behavior(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Make it at home on your desktop");
        look::hint(
            ui,
            "Control when the bee is enabled and what happens near the edges of your screen.",
        );
        self.check(ui, "enabled", "Companion follows cursor", "");
        self.check(
            ui,
            "keep_on_screen",
            "Keep the bee inside the current screen",
            "",
        );
        ui.add_enabled_ui(self.boolean("keep_on_screen"), |ui| {
            self.check(ui, "mirror_edges", "Switch sides near screen edges", "")
        });
        self.check(ui,"game_companion","Stay beside me in Steam games","Keep the bee visible beside a game’s own cursor. Videos and terminals still hide normally.");
    }
    fn desktop(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Startup");
        if ui
            .checkbox(&mut self.startup, "Start automatically when I log in")
            .changed()
        {
            let _ = self.sender.send(Work::Startup(self.startup));
        }
        ui.separator();
        look::page_title(ui, "Saved arrangement");
        look::hint(
            ui,
            "Restore the companion, spider legs, and resting place together.",
        );
        let restore = ui.add_enabled(
            self.preset.is_ok(),
            egui::Button::new("Restore saved arrangement"),
        );
        match &self.preset {
            Ok(preset) if restore.clicked() => {
                self.options = preset.clone();
                self.shortcut = self.text("rest_shortcut").to_owned();
            }
            Err(error) => {
                restore.on_disabled_hover_text(error);
            }
            _ => {}
        }
    }
    fn preview(&mut self, ui: &mut egui::Ui) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 154.), egui::Sense::hover());
        let p = ui.painter().with_clip_rect(rect);
        p.rect(
            rect,
            12.,
            look::color("#182329"),
            Stroke::new(1., look::color("#33454f")),
            egui::StrokeKind::Inside,
        );
        let title = if self.section == Section::Rest {
            "REST & RECHARGE"
        } else {
            "LIVE PREVIEW"
        };
        p.text(
            rect.min + Vec2::new(16., 13.),
            egui::Align2::LEFT_TOP,
            title,
            egui::FontId::new(11., egui::FontFamily::Name("bee-bold".into())),
            look::color("#ffdc79"),
        );
        p.text(
            Pos2::new(rect.right() - 20., rect.top() + 13.),
            egui::Align2::RIGHT_TOP,
            if self.section == Section::Rest {
                "A little place for you and the bee"
            } else {
                "Pointer + your bee · scaled to fit"
            },
            egui::FontId::proportional(11.),
            look::color("#92a6af"),
        );
        let (main_image, bee_image) = self.look.images(ui.ctx(), &self.options);
        if self.section == Section::Rest {
            let palette = Palette {
                body: parse_color(self.text("rest_color")).unwrap_or([230, 0, 0]),
                accent: parse_color(self.text("rest_accent_color")).unwrap_or([244, 255, 244]),
            };
            let name = format!("nostalgia-{}", self.text("rest_style"));
            let key = format!("{name}{palette:?}");
            if key != self.texture_key {
                if let Ok(picture) = self.art.render(&name, 3., palette) {
                    let image = egui::ColorImage::from_rgba_premultiplied(
                        [picture.width() as usize, picture.height() as usize],
                        picture.data(),
                    );
                    self.texture = Some(ui.ctx().load_texture(
                        "furniture-preview",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.texture_key = key;
                }
            }
            let width = if self.text("rest_style").starts_with("extended_") {
                160.
            } else {
                96.
            };
            let zoom = (1.8 * self.number("rest_scale"))
                .min(2.1)
                .min((rect.width() as f64 - 60.) / width) as f32;
            let origin = Pos2::new(rect.center().x - width as f32 * zoom / 2., rect.top() + 36.);
            if let Some(texture) = &self.texture {
                p.image(
                    texture.id(),
                    egui::Rect::from_min_size(origin, Vec2::new(width as f32 * zoom, 48. * zoom)),
                    egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    Color32::WHITE,
                );
            }
            let middle = (width as f32 - 96.) / 2.;
            look::draw_cursor(
                &p,
                &main_image,
                origin + Vec2::new(40. + middle, 12.) * zoom,
                zoom,
                0.,
            );
            let scale = self.number("scale").min(self.number("max_size") / 32.) as f32;
            look::draw_cursor(
                &p,
                &bee_image,
                origin + Vec2::new(53. + middle, 18.) * zoom,
                scale * zoom,
                0.,
            );
            let style = match self.text("rest_style") {
                "sofa" => "Cozy sofa",
                "bed" => "Cozy bed",
                "extended_sofa" => "Extended cozy sofa",
                _ => "Extended cozy bed",
            };
            p.text(
                Pos2::new(rect.center().x, rect.bottom() - 18.),
                egui::Align2::CENTER_CENTER,
                format!("{style}     ·     {}", self.text("rest_shortcut")),
                egui::FontId::proportional(12.),
                look::color("#b7c6cd"),
            );
            return;
        }
        for x in (20..rect.width() as i32).step_by(20) {
            for y in (40..134).step_by(20) {
                p.circle_filled(
                    rect.min + Vec2::new(x as f32, y as f32),
                    0.45,
                    look::color("#304149"),
                );
            }
        }
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().clamp(0.001, 0.1);
        self.last_tick = now;
        let elapsed = self.started.elapsed().as_secs_f64();
        let (rx, ry) = if self.boolean("orbit_enabled") {
            (self.number("orbit_radius_x"), self.number("orbit_radius_y"))
        } else {
            (0., 0.)
        };
        let orbit_count = if self.boolean("orbit_enabled") && (rx != 0. || ry != 0.) {
            self.number("orbit_count").round().clamp(1., 5.) as usize
        } else {
            1
        };
        let mut zoom = 1.8_f64
            .min((rect.width() as f64 - 140.) / (self.number("offset_x").abs() + 2. * rx + 90.))
            .min((154. - 65.) / (self.number("offset_y").abs() + 2. * ry + 48.));
        if self.boolean("spider_mode") {
            zoom = zoom.min(1. / self.number("spider_leg_scale"));
        }
        let pointer = Point::new(
            rect.width() as f64 / 2. - self.number("offset_x") * zoom / 2.
                + (elapsed * 0.8).sin() * 22.,
            79. - self.number("offset_y") * zoom / 2. + (elapsed * 1.2).cos() * 5.,
        );
        let target = pointer
            + Point::new(
                self.number("offset_x") * zoom,
                self.number("offset_y") * zoom,
            );
        let amount = if self.boolean("smooth_movement") {
            -(-dt / (self.number("response_ms") / 1000.)).exp_m1()
        } else {
            1.
        };
        let mut follow = self.follow.unwrap_or(target).lerp(target, amount);
        if self.boolean("lock_y") {
            follow.y = target.y;
        }
        self.follow = Some(follow);
        self.orbit.tick(
            OrbitOptions {
                enabled: self.boolean("orbit_enabled"),
                radius: Point::new(rx, ry),
                speed: self.number("orbit_speed"),
                clockwise: self.boolean("orbit_clockwise"),
            },
            dt,
            true,
        );
        let point = |v: Point| rect.min + Vec2::new(v.x as f32, v.y as f32);
        let mut rotation = 0.;
        if self.boolean("spider_mode") {
            let experimental = self.boolean("pointer_velocity_movement");
            if experimental {
                self.velocity.tick(pointer, dt, Some(pointer));
                rotation = self
                    .velocity
                    .heading
                    .map(|h| h - (-10_f64).atan2(-9.))
                    .unwrap_or(0.);
            } else {
                self.velocity.reset(None);
            }
            let (s, c) = rotation.sin_cos();
            let offset = Point::new(zoom * (9. * c - 10. * s), zoom * (9. * s + 10. * c));
            let legs = self.gait.tick(
                pointer + offset,
                dt,
                GaitOptions {
                    span: 42. * self.number("spider_leg_scale") * zoom,
                    bend: self.number("spider_joint_bend"),
                    joints: self.number("spider_joints") as usize,
                },
                if experimental {
                    self.velocity.prediction.map(|v| v + offset)
                } else {
                    Some(pointer + offset)
                },
                if experimental {
                    Some(self.velocity.velocity)
                } else {
                    None
                },
                if experimental {
                    self.velocity.heading
                } else {
                    None
                },
            );
            for leg in legs {
                let points: Vec<_> = leg
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        point(Point::new(
                            v.x,
                            v.y - leg.lift
                                * (std::f64::consts::PI * i as f64 / (leg.points.len() - 1) as f64)
                                    .sin(),
                        ))
                    })
                    .collect();
                for (color, width) in [("#100919", 3.1), ("#a268e4", 1.25)] {
                    for pair in points.windows(2) {
                        p.line_segment([pair[0], pair[1]], Stroke::new(width, look::color(color)));
                    }
                }
                for joint in &points[1..points.len() - 1] {
                    p.rect(
                        egui::Rect::from_center_size(*joint, Vec2::splat(3.2)),
                        0.,
                        look::color("#170d25"),
                        Stroke::new(0.8, look::color("#be90ef")),
                        egui::StrokeKind::Middle,
                    );
                }
                let foot = *points.last().unwrap();
                p.rect_stroke(
                    egui::Rect::from_center_size(foot, Vec2::splat(4.8)),
                    0.,
                    Stroke::new(0.8, look::color("#be90ef")),
                    egui::StrokeKind::Middle,
                );
                p.circle_filled(foot, 0.9, look::color("#d5acf9"));
            }
        }
        look::draw_cursor(
            &p,
            &main_image,
            point(pointer),
            zoom as f32,
            rotation as f32,
        );
        if self.boolean("enabled") {
            let scale = self.number("scale").min(self.number("max_size") / 32.) * zoom;
            let wing = parse_color(self.text("wing_color")).unwrap_or([226, 250, 250]);
            let flap =
                0.75 + 0.25 * (elapsed * self.number("wing_speed") * std::f64::consts::TAU).sin();
            for index in 0..orbit_count {
                let companion = follow + self.orbit.companion_offset(index, orbit_count) * zoom;
                if self.boolean("wings") {
                    let center =
                        point(companion) + Vec2::new((11.36 * scale) as f32, (9.8 * scale) as f32);
                    for dx in [-1.8, 1.8] {
                        p.add(egui::epaint::EllipseShape::filled(
                            center + Vec2::new((dx * zoom) as f32, -2.5 * zoom as f32),
                            Vec2::new(
                                1.8 * zoom as f32 * self.number("wing_scale") as f32,
                                (2.5 * zoom * flap * self.number("wing_scale")) as f32,
                            ),
                            Color32::from_rgba_unmultiplied(wing[0], wing[1], wing[2], 205),
                        ));
                    }
                }
                look::draw_cursor(&p, &bee_image, point(companion), scale as f32, 0.);
            }
        }
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 18.),
            egui::Align2::CENTER_CENTER,
            format!(
                "X {:+} px     Y {:+} px     Size {}%{}",
                self.number("offset_x").round() as i64,
                self.number("offset_y").round() as i64,
                (self.number("scale") * 100.).round() as i64,
                if self.boolean("enabled") {
                    ""
                } else {
                    "     · Paused"
                }
            ),
            egui::FontId::proportional(12.),
            look::color("#b7c6cd"),
        );
    }
}
impl eframe::App for SettingsApp {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.last_sync.elapsed() > Duration::from_millis(500) {
            self.last_sync = Instant::now();
            let _ = self.sender.send(Work::Command(
                self.revision,
                json!({"op":"get-settings"}),
                false,
            ));
        }
        let ctx = root.ctx().clone();
        while let Ok(reply) = self.replies.try_recv() {
            match reply.result {
                Ok(response) => {
                    if reply.revision == self.revision {
                        if let Some(options) = response["settings"].as_object() {
                            self.options = options.clone();
                            self.shortcut = self.text("rest_shortcut").to_owned();
                        }
                        self.status = "Changes apply instantly · Saved".into();
                        self.error = false;
                    }
                    if reply.close {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Err(error) => {
                    self.status = error;
                    self.error = true;
                }
            }
        }
        if self
            .capture
            .is_some_and(|start| start.elapsed() >= Duration::from_secs(3))
        {
            self.capture = None;
            self.action("capture-position", false);
        }
        let before = self.options.clone();
        egui::Frame::central_panel(root.style())
            .inner_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 21,
                bottom: 20,
            })
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                self.look.header(ui);
                ui.add_space(16.);
                look::sections(ui, &mut self.section);
                ui.add_space(12.);
                self.preview(ui);
                ui.add_space(16.);
                let height = (ui.available_height() - 52.).max(100.);
                egui::Frame::new()
                    .fill(look::color("#182229"))
                    .stroke(Stroke::new(1., look::color("#33434d")))
                    .corner_radius(10)
                    .inner_margin(18.)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(height - 36.);
                        ui.spacing_mut().item_spacing.y = 15.;
                        let mut content_height = height - 36.;
                        if self.section == Section::Companion {
                            let start = ui.next_widget_position().y;
                            look::companion_pages(ui, &mut self.companion_page);
                            content_height -= ui.next_widget_position().y - start;
                        }
                        egui::ScrollArea::vertical()
                            .id_salt((self.section, self.companion_page))
                            .max_height(content_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.section {
                                Section::Companion => match self.companion_page {
                                    CompanionPage::Position => self.position(ui),
                                    CompanionPage::Motion => self.motion(ui),
                                    CompanionPage::Appearance => self.appearance(ui),
                                    CompanionPage::Wings => self.wings(ui),
                                    CompanionPage::Behavior => self.behavior(ui),
                                },
                                Section::Spider => self.spider(ui),
                                Section::Rest => self.rest(ui),
                                Section::Desktop => self.desktop(ui),
                            });
                    });
                ui.add_space(16.);
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 36.),
                    egui::Sense::hover(),
                );
                let reset =
                    egui::Rect::from_min_size(rect.min + Vec2::new(0., 1.5), Vec2::new(112., 33.));
                ui.scope_builder(egui::UiBuilder::new().max_rect(reset), |ui| {
                    if ui
                        .add_sized(
                            reset.size(),
                            egui::Button::new(
                                RichText::new("Reset defaults").color(look::color("#aabac3")),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::new(1., look::color("#374650"))),
                        )
                        .clicked()
                    {
                        self.options = settings::defaults();
                        self.shortcut = self.text("rest_shortcut").to_owned();
                    }
                });
                let done = egui::Rect::from_min_size(
                    Pos2::new(rect.right() - 86., rect.top()),
                    Vec2::new(86., 36.),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(done), |ui| {
                    if ui
                        .add_sized(
                            done.size(),
                            egui::Button::new(
                                RichText::new("Done").strong().color(look::color("#2d2716")),
                            )
                            .fill(look::color("#ffda63"))
                            .stroke(Stroke::new(1., look::color("#ffda63"))),
                        )
                        .clicked()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                let status_rect = egui::Rect::from_min_max(
                    Pos2::new(reset.right() + 12., rect.top()),
                    Pos2::new(done.left() - 12., rect.bottom()),
                );
                ui.painter().with_clip_rect(status_rect).text(
                    status_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &self.status,
                    egui::FontId::proportional(11.),
                    if self.error {
                        Color32::LIGHT_RED
                    } else {
                        look::color("#b9c9b6")
                    },
                );
            });
        if before != self.options {
            self.revision += 1;
            self.status = "Saving…".into();
            self.error = false;
            let _ = self.sender.send(Work::Command(
                self.revision,
                json!({"op":"set","values":self.options}),
                false,
            ));
        }
        let interval = if self.section == Section::Rest {
            500
        } else {
            33
        };
        ctx.request_repaint_after(Duration::from_millis(interval));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let _ = self.sender.send(Work::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn main() -> eframe::Result {
    if let Some(index) = std::env::args().position(|argument| argument == "--render-checks") {
        let directory = std::env::args()
            .nth(index + 1)
            .expect("render-checks needs an output directory");
        render_checks::run(std::path::Path::new(&directory)).expect("Rust UI render checks failed");
        return Ok(());
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([730., 810.])
            .with_min_inner_size([650., 660.])
            .with_app_id("local.mouse-friends"),
        ..Default::default()
    };
    eframe::run_native(
        "Mouse Friends Settings",
        options,
        Box::new(|cc| Ok(Box::new(SettingsApp::new(cc)))),
    )
}
