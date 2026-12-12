//! A session-only, click-through companion. Never load the KDE plugin or change a pointer theme.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod pointer;
use eframe::egui::{
    self, Color32, Pos2, RichText, Stroke, ViewportBuilder, ViewportCommand, pos2, vec2,
};
use mouse_friends_core::{
    gait::{Gait, GaitOptions},
    motion::{Orbit, OrbitOptions, Point},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const HALF: f32 = 100.0;
const TRIAL: Duration = Duration::from_secs(10);
const GOLD: Color32 = Color32::from_rgb(255, 211, 75);
const INK: Color32 = Color32::from_rgb(34, 29, 43);
const LILAC: Color32 = Color32::from_rgb(199, 157, 255);

#[derive(Clone, Copy)]
struct Options {
    friends: bool,
    orbit: bool,
    count: usize,
    legs: bool,
    radius: f64,
    speed: f64,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            friends: true,
            orbit: true,
            count: 2,
            legs: false,
            radius: 44.,
            speed: 12.,
        }
    }
}
#[derive(Default)]
struct Animation {
    gait: Gait,
    orbit: Orbit,
    time: f64,
    last: Option<Instant>,
    origin: Option<Pos2>,
    failed: bool,
}

fn draw_friend(painter: &egui::Painter, center: Pos2, flap: f32) {
    let border = Stroke::new(1.25, INK);
    let at = |x, y| center + vec2(x, y);
    for side in [-1., 1.] {
        painter.circle(
            at(side * (4. + flap), -3.),
            3.4,
            Color32::from_rgb(203, 239, 255),
            border,
        );
    }
    painter.add(egui::Shape::convex_polygon(
        vec![at(-6., -9.), at(8., 3.), at(-6., 8.)],
        GOLD,
        border,
    ));
    for x in [0., 3.] {
        painter.line_segment(
            [at(-5. + x, 3. - x * 0.35), at(-4. + x, 6. - x * 0.35)],
            border,
        );
    }
    painter.circle_filled(at(-2., -1.), 1.1, INK);
}
impl Animation {
    fn draw(&mut self, ui: &mut egui::Ui, options: Options, deadline: Option<Instant>) {
        let ctx = ui.ctx();
        let now = Instant::now();
        let Some(pointer) = pointer::read(ctx.pixels_per_point() as f64) else {
            self.failed = true;
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            return;
        };
        if deadline.is_some_and(|t| now >= t) || ctx.input(|i| i.viewport().close_requested()) {
            self.failed = deadline.is_none_or(|t| now < t);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            return;
        }
        let dt = self
            .last
            .replace(now)
            .map_or(0.016, |old| (now - old).as_secs_f64().clamp(0.001, 0.1));
        self.time += dt;
        let origin = pos2(pointer.x as f32 - HALF, pointer.y as f32 - HALF);
        if self.origin != Some(origin) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(origin));
            self.origin = Some(origin);
        }
        let local = |point: Point| {
            pos2(
                (point.x - pointer.x) as f32 + HALF,
                (point.y - pointer.y) as f32 + HALF,
            )
        };
        let painter = ui.painter();
        if options.legs {
            let center = pointer + Point::new(4., 8.);
            let gait = GaitOptions {
                span: 31.,
                bend: 1.,
                joints: 2,
            };
            for leg in self.gait.tick(center, dt, gait, None, None, None) {
                let points: Vec<_> = leg.points.into_iter().map(local).collect();
                painter.add(egui::Shape::line(points.clone(), Stroke::new(3.8, INK)));
                painter.circle_filled(*points.last().unwrap(), 2.6, INK);
                painter.add(egui::Shape::line(points, Stroke::new(1.8, LILAC)));
            }
        }
        if options.friends {
            self.orbit.tick(
                OrbitOptions {
                    enabled: options.orbit,
                    radius: Point::new(options.radius, options.radius * 0.78),
                    speed: options.speed,
                    clockwise: true,
                },
                dt,
                true,
            );
            for i in 0..if options.orbit { options.count } else { 1 } {
                let offset = if options.orbit {
                    self.orbit.companion_offset(i, options.count)
                } else {
                    Point::new(options.radius, 7.)
                };
                draw_friend(
                    painter,
                    local(pointer + offset),
                    (self.time * 38.).sin() as f32,
                );
            }
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

#[derive(Default)]
struct Portable {
    options: Options,
    animation: Arc<Mutex<Animation>>,
    running: bool,
    deadline: Option<Instant>,
    tried: bool,
    message: &'static str,
}
impl Portable {
    fn start(&mut self, trial: bool) {
        self.animation = Arc::default();
        self.deadline = trial.then(|| Instant::now() + TRIAL);
        self.running = true;
        self.message = "";
    }
    fn stop(&mut self, message: &'static str) {
        self.running = false;
        self.deadline = None;
        self.message = message;
    }
    fn check_status(&mut self) {
        if self.running && self.animation.lock().unwrap().failed {
            self.stop("Overlay unavailable. Check the desktop session and compositor.");
        } else if self.deadline.is_some_and(|end| Instant::now() >= end) {
            self.tried = true;
            self.stop("Test finished. Did movement and clicks work?");
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(10., 12.);
        ui.heading(RichText::new("Mouse Friends").size(26.).strong());
        ui.label(RichText::new("Portable preview   /   Session only").color(LILAC));
        ui.label("Try moving and clicking outside this window. The test stops in 10 seconds. Only continue if clicks pass through and the background is clear.");
        ui.separator();
        let o = &mut self.options;
        ui.horizontal(|ui| {
            ui.checkbox(&mut o.friends, "Show companion");
            ui.checkbox(&mut o.legs, "Spider legs");
        });
        ui.add_enabled_ui(o.friends, |ui| {
            ui.checkbox(&mut o.orbit, "Orbit the pointer");
            ui.add(egui::Slider::new(&mut o.radius, 22.0..=74.0).text("Distance"));
            ui.add_enabled_ui(o.orbit, |ui| {
                ui.add(egui::Slider::new(&mut o.count, 1..=5).text("Friends"));
                ui.add(egui::Slider::new(&mut o.speed, 2.0..=45.0).text("Orbits / min"));
            });
        });
        ui.separator();
        let visible = o.friends || o.legs;
        if !visible {
            self.stop("Turn on a companion or spider legs to begin.");
        }
        if self.running {
            let remaining = self
                .deadline
                .map(|t| t.saturating_duration_since(Instant::now()));
            let label = remaining.map_or("Stop".to_string(), |d| {
                format!("Stop test  ·  {:.0}s", d.as_secs_f32().ceil())
            });
            if ui.button(label).clicked() {
                self.stop("Stopped.");
            }
        } else {
            ui.add_enabled_ui(visible, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Test for 10 seconds").color(INK))
                                .fill(GOLD),
                        )
                        .clicked()
                    {
                        self.start(true);
                    }
                    if self.tried && ui.button("Run until closed").clicked() {
                        self.start(false);
                    }
                });
            });
        }
        if !self.message.is_empty() {
            ui.label(self.message);
        }
        ui.horizontal(|ui| {
            if ui.button("Quit").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            ui.hyperlink_to("Donate", "https://github.com/sponsors/TheAbsoluteInterface");
        });
    }
}
impl eframe::App for Portable {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.check_status();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(INK).inner_margin(22))
            .show(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });
        if self.running {
            if self.deadline.is_some() {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
            let animation = self.animation.clone();
            let options = self.options;
            let deadline = self.deadline;
            ctx.show_viewport_deferred(
                egui::ViewportId::from_hash_of("overlay"),
                ViewportBuilder::default()
                    .with_title("Mouse Friends overlay")
                    .with_inner_size([HALF * 2.; 2])
                    .with_transparent(true)
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_has_shadow(false)
                    .with_always_on_top()
                    .with_mouse_passthrough(true)
                    .with_active(false)
                    .with_taskbar(false)
                    .with_override_redirect(true)
                    .with_window_type(egui::viewport::X11WindowType::Tooltip),
                move |ui, _| animation.lock().unwrap().draw(ui, options, deadline),
            );
        }
    }
}
fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s != "x11")
        || pointer::read(1.).is_none()
    {
        eprintln!(
            "Portable requires a composited X11 desktop. On KDE Plasma Wayland, use the full Mouse Friends installer instead."
        );
        std::process::exit(1);
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_transparent(true)
            .with_inner_size([430., 475.])
            .with_min_inner_size([355., 340.]),
        ..Default::default()
    };
    eframe::run_native(
        "Mouse Friends Portable",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Portable::default()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trial_is_explicit_and_stopping_clears_the_deadline() {
        let mut app = Portable::default();
        assert!(!app.running && !app.tried);
        let before = Instant::now();
        app.start(true);
        assert!(app.running);
        let end = app.deadline.unwrap();
        assert!(end >= before + TRIAL && end <= Instant::now() + TRIAL);
        app.stop("Stopped");
        assert!(!app.running && !app.tried && app.deadline.is_none());
    }
    #[test]
    fn trial_completion_does_not_start_an_unlimited_session() {
        let mut app = Portable::default();
        app.start(true);
        app.deadline = Some(Instant::now());
        app.check_status();
        assert!(app.tried && !app.running && app.deadline.is_none());
        app.start(false);
        assert!(app.running && app.deadline.is_none());
        app.animation.lock().unwrap().failed = true;
        app.check_status();
        assert!(!app.running);
    }
}
