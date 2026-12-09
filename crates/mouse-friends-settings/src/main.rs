//! On-demand Rust settings process; the companion continues while this exits.
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use mouse_friends_core::{paths, settings};
use serde_json::{Map, Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
mod look;
mod notice;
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
    last_sync: Option<Instant>,
    notice_path: PathBuf,
    show_notice: bool,
    hide_notice: bool,
    notice_error: Option<String>,
    confirm_reset: bool,
    capture: Option<Instant>,
    shortcut: String,
}
impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>, demo: bool) -> Self {
        look::configure(&cc.egui_ctx);
        let (options, notice_path, hide_notice, preset) = if demo {
            (
                settings::defaults(),
                PathBuf::new(),
                false,
                Err("No saved arrangement in demo mode".into()),
            )
        } else {
            let config = paths::config();
            let options = settings::load(&config);
            let notice_path = config.with_file_name("interface.json");
            let hide_notice = notice::is_hidden(&notice_path);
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
            (options, notice_path, hide_notice, preset)
        };
        let (sender, receive) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let worker = (!demo).then(|| {
            thread::spawn(move || {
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
            })
        });
        let startup = !demo
            && std::process::Command::new("systemctl")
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
            worker,
            status: "Changes apply instantly · Saved automatically".into(),
            error: false,
            startup,
            last_sync: (!demo).then(Instant::now),
            notice_path,
            show_notice: !hide_notice,
            hide_notice,
            notice_error: None,
            confirm_reset: false,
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
            "rest_top" => "On the Firefox toolbar",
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
        look::page_title(ui, "Position");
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
        let placement_width = 55.;
        ui.horizontal_wrapped(|ui| {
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
                .add_sized([100., 34.], egui::Button::new("Same height"))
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
        look::page_title(ui, "Motion & orbit");
        look::hint(
            ui,
            "Keep a soft trailing motion, or make the companion follow immediately.",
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
            self.numeric(ui, "orbit_count", "Orbiting companions", [1., 5.], 1., "");
            self.check(ui, "orbit_clockwise", "Clockwise orbit", "");
        });
    }
    fn spider(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Spider legs");
        look::hint(
            ui,
            "Adjust the reach, joints, and glide of your main pointer.",
        );
        self.companion_toggle(ui);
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
        look::page_title(ui, "Appearance");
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
        look::page_title(ui, "Wings");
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
        look::page_title(ui, "Resting place");
        look::hint(
            ui,
            "In Firefox, the mansion appears to the right of a YouTube video in Theater mode when there is enough room. Choose Sofa only for toolbar furniture without the mansion.",
        );
        self.check(ui, "rest_enabled", "Show my resting place in Firefox", "");
        self.choice(
            ui,
            "home_mode",
            "Home",
            &[("mansion", "Mansion mode"), ("nostalgia", "Sofa only")],
        );
        self.choice(
            ui,
            "rest_style",
            "Toolbar furniture",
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
                "Move onto the Firefox toolbar · saving in {}…",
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
    fn companion_toggle(&mut self, ui: &mut egui::Ui) {
        self.check(
            ui,
            "enabled",
            "Show companion",
            "Turn this off for spider legs only. It does not change Spider mode.",
        );
    }
    fn behavior(&mut self, ui: &mut egui::Ui) {
        look::page_title(ui, "Behavior");
        look::hint(
            ui,
            "Control when the companion is enabled and what happens near the edges of your screen.",
        );
        self.companion_toggle(ui);
        self.check(
            ui,
            "keep_on_screen",
            "Keep the companion inside the current screen",
            "",
        );
        ui.add_enabled_ui(self.boolean("keep_on_screen"), |ui| {
            self.check(ui, "mirror_edges", "Switch sides near screen edges", "")
        });
        self.check(ui,"game_companion","Stay beside me in Steam games","Keep the companion visible beside a game’s own cursor. Videos and terminals still hide normally.");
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
        ui.separator();
        look::page_title(ui, "Compatibility");
        if ui
            .button("Read compatibility & calibration notice")
            .clicked()
        {
            self.hide_notice = notice::is_hidden(&self.notice_path);
            self.show_notice = true;
        }
        ui.separator();
        look::page_title(ui, "Reset settings");
        if self.confirm_reset {
            ui.label("Replace your current cursor settings with the defaults?");
            ui.horizontal(|ui| {
                if ui.button("Reset to defaults").clicked() {
                    self.options = settings::defaults();
                    self.shortcut = self.text("rest_shortcut").to_owned();
                    self.confirm_reset = false;
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_reset = false;
                }
            });
        } else if ui.button("Reset defaults…").clicked() {
            self.confirm_reset = true;
        }
    }
    fn navigation(&mut self, ui: &mut egui::Ui) {
        use CompanionPage::*;
        ui.spacing_mut().item_spacing.y = 4.;
        look::nav_label(ui, "COMPANION");
        for (page, label) in [
            (Position, "Position"),
            (Motion, "Motion & orbit"),
            (Appearance, "Appearance"),
            (Wings, "Wings"),
            (Behavior, "Behavior"),
        ] {
            let selected = self.section == Section::Companion && self.companion_page == page;
            if look::nav_item(ui, label, selected) {
                self.section = Section::Companion;
                self.companion_page = page;
                self.confirm_reset = false;
            }
        }
        ui.add_space(14.);
        look::nav_label(ui, "DESKTOP");
        for (section, label) in [
            (Section::Spider, "Spider legs"),
            (Section::Rest, "Resting place"),
            (Section::Desktop, "General"),
        ] {
            if look::nav_item(ui, label, self.section == section) {
                self.section = section;
                self.confirm_reset = false;
            }
        }
    }

    fn compatibility(&mut self, ui: &mut egui::Ui) {
        ui.set_max_width(580.);
        look::nav_label(ui, "BEFORE YOU BEGIN");
        ui.label(
            RichText::new("Compatibility & calibration")
                .size(28.)
                .strong(),
        );
        ui.label("Mouse Friends has only been tested on Linux, with KDE Plasma 6 on Wayland. It is untested on Windows, macOS, and other non-Linux systems.");
        ui.label("Getting the intended behavior on your system can require substantial AI-assisted calibration and manual tuning. Mouse Friends does not perform that calibration automatically or use AI at runtime.");
        ui.separator();
        ui.checkbox(&mut self.hide_notice, "Don't show again");
        if let Some(error) = &self.notice_error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        if ui.add(look::primary("Continue to Settings")).clicked() {
            if self.hide_notice != notice::is_hidden(&self.notice_path)
                && let Err(error) = notice::set_hidden(&self.notice_path, self.hide_notice)
            {
                self.notice_error = Some(format!("Couldn't save this choice: {error}"));
            } else {
                self.notice_error = None;
                self.show_notice = false;
            }
        }
    }
}
impl eframe::App for SettingsApp {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        if self
            .last_sync
            .is_some_and(|last| last.elapsed() > Duration::from_millis(500))
        {
            self.last_sync = Some(Instant::now());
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
                            if options.get("rest_shortcut") != self.options.get("rest_shortcut") {
                                self.shortcut =
                                    options["rest_shortcut"].as_str().unwrap_or("").to_owned();
                            }
                            self.options = options.clone();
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
        egui::Panel::top("settings-header")
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(look::color("#202823"))
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(root, |ui| self.look.header(ui));
        if self.show_notice {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(look::color("#151b19"))
                        .inner_margin(egui::Margin::symmetric(32, 24)),
                )
                .show(root, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.compatibility(ui));
                });
        } else {
            egui::Panel::bottom("settings-footer")
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(look::color("#202823"))
                        .inner_margin(egui::Margin::symmetric(20, 8)),
                )
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        let color = if self.error {
                            Color32::LIGHT_RED
                        } else {
                            look::color("#b9c9b6")
                        };
                        ui.add(
                            egui::Label::new(RichText::new(&self.status).small().color(color))
                                .truncate(),
                        )
                        .on_hover_text(&self.status);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_sized([78., 32.], egui::Button::new("Done"))
                                .clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    });
                });
            egui::Panel::left("settings-nav")
                .resizable(false)
                .exact_size(162.)
                .frame(
                    egui::Frame::new()
                        .fill(look::color("#1c2520"))
                        .inner_margin(egui::Margin::symmetric(12, 18)),
                )
                .show(root, |ui| self.navigation(ui));
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(look::color("#151b19"))
                        .inner_margin(egui::Margin::symmetric(24, 22)),
                )
                .show(root, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt((self.section, self.companion_page))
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
        }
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
        ctx.request_repaint_after(if self.capture.is_some() {
            Duration::from_millis(200)
        } else {
            Duration::from_millis(500)
        });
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
            .with_inner_size([780., 650.])
            .with_min_inner_size([680., 560.])
            .with_app_id("local.mouse-friends"),
        ..Default::default()
    };
    eframe::run_native(
        "Mouse Friends Settings",
        options,
        Box::new(|cc| Ok(Box::new(SettingsApp::new(cc, false)))),
    )
}
