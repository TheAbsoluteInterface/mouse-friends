use crate::graphics::{self, b, n};
use crate::{App, desktop::Sample};
use anyhow::{Result, ensure};
use mouse_friends_core::{
    detection::Bay,
    geometry::Rect,
    motion::Point,
    rest::{CozyLayout, CozyOptions, choreography, cozy_layout},
};
use serde_json::{Value, json};

pub struct Cozy {
    pub sample: Sample,
    pub layout: CozyLayout,
    pub expected: Point,
    pub window: String,
}
pub struct Play {
    pub elapsed: f64,
    pub main: Point,
    pub bee: Point,
    pub start_main: Point,
    pub start_bee: Point,
    pub expected: Point,
    pub window: String,
}
pub enum Mode {
    Idle,
    Play(Play),
    Cozy(Cozy),
}
impl Mode {
    pub fn active(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}
pub struct Pending {
    pub kind: String,
    pub window: String,
    pub deadline: f64,
    pub warped: Option<f64>,
}
pub struct Home {
    pub room: String,
    pub state: Value,
    pub bay: Option<Bay>,
    pub key: String,
    pub scan_pending: bool,
    pub next_scan: f64,
    pub origin: Point,
    pub scale: f64,
    pub visible: bool,
    pub point: Option<Point>,
    pub rest_origin: Point,
    pub rest_scale: f64,
    pub rest_visible: bool,
    pub resting: bool,
    pub mode: Mode,
    pub pending: Option<Pending>,
    pub preferred: String,
    pub window: Option<std::sync::Arc<Value>>,
    // Cleared on settings edits and when the tucked-in cursor changes.
    pub rest_pixels: Option<(f64, bool, bool)>,
    pub house_pixels: Option<(Value, String, f64)>,
    pub last_shortcut: f64,
    pub block_click: f64,
    pub pressed: Option<String>,
    pub indices: [usize; 4],
    pub message: String,
    pub capture_error: String,
}
impl Default for Home {
    fn default() -> Self {
        Self {
            room: "lounge".into(),
            state: json!({"hovered":null,"cinema":false,"cooling":false,"arcade":false,"reading":false,"game_round":0,"garden":false,"refreshment":null}),
            bay: None,
            key: String::new(),
            scan_pending: false,
            next_scan: 0.,
            origin: Point::default(),
            scale: 1.,
            visible: false,
            point: None,
            rest_origin: Point::default(),
            rest_scale: 2. / 3.,
            rest_visible: false,
            resting: false,
            mode: Mode::Idle,
            pending: None,
            preferred: String::new(),
            window: None,
            rest_pixels: None,
            house_pixels: None,
            last_shortcut: -1.,
            block_click: 0.,
            pressed: None,
            indices: [3; 4],
            message: String::new(),
            capture_error: String::new(),
        }
    }
}
pub fn id(window: &Value) -> String {
    window["id"].as_str().unwrap_or("").to_owned()
}
pub fn rect(window: &Value) -> Rect {
    Rect::new(
        n(window, "x"),
        n(window, "y"),
        n(window, "width"),
        n(window, "height"),
    )
}
const HOTSPOTS: [(&str, [f64; 4]); 18] = [
    ("lounge", [16., 20., 198., 171.]),
    ("snacks", [43., 248., 21., 26.]),
    ("drinks", [66., 248., 22., 26.]),
    ("bar", [125., 246., 70., 34.]),
    ("cinema", [16., 348., 198., 118.]),
    ("bedroom", [16., 490., 153., 154.]),
    ("spa", [174., 490., 40., 154.]),
    ("portal", [174., 20., 40., 64.]),
    ("lobby", [16., 678., 198., 68.]),
    ("entrance", [96., 762., 68., 45.]),
    ("nostalgia", [185., 684., 23., 24.]),
    ("coffee", [90., 246., 28., 31.]),
    ("arcade", [143., 36., 27., 33.]),
    ("library", [30., 502., 69., 26.]),
    ("games", [169., 137., 43., 27.]),
    ("garden", [112., 698., 38., 34.]),
    ("unused1", [0., 0., 0., 0.]),
    ("unused2", [0., 0., 0., 0.]),
];
pub fn hit(point: Point) -> Option<String> {
    HOTSPOTS
        .iter()
        .rev()
        .find(|(_, r)| r[2] > 0. && Rect::new(r[0], r[1], r[2], r[3]).contains(point))
        .map(|(name, _)| (*name).to_owned())
}
impl App {
    pub fn mansion_mode(&self) -> bool {
        self.options["home_mode"] == "mansion"
    }
    fn rest_style(&self) -> &str {
        if self.mansion_mode() {
            if self.home.room == "bedroom" {
                "extended_bed"
            } else {
                "extended_sofa"
            }
        } else {
            self.options["rest_style"].as_str().unwrap_or("sofa")
        }
    }
    fn rest_scale_setting(&self) -> f64 {
        if self.mansion_mode() {
            1.5 * 0.9 * self.home.scale
        } else {
            n(&self.options, "rest_scale")
        }
    }
    pub fn rest_settings(&self) -> Value {
        let mut options = self.options.clone();
        if self.mansion_mode() {
            options["rest_style"] = json!(self.rest_style());
            options["rest_scale"] = json!(self.rest_scale_setting());
            options["rest_glow"] = json!(false);
        }
        options
    }
    pub fn firefox(&self, active: bool) -> Option<std::sync::Arc<Value>> {
        let valid = |w: &&std::sync::Arc<Value>| {
            w["firefox"] == true
                && w["mapped"] == true
                && n(w, "width") >= 280.
                && n(w, "height") >= 160.
        };
        if let Some(window) = self
            .windows
            .iter()
            .filter(valid)
            .find(|w| w["active"] == true)
        {
            return Some(window.clone());
        }
        if active {
            return None;
        }
        self.windows
            .iter()
            .filter(valid)
            .find(|w| id(w) == self.home.preferred)
            .or_else(|| self.windows.iter().rev().find(valid))
            .cloned()
    }
    pub fn at_home(&self) -> bool {
        if !self.home.visible || !b(&self.options, "enabled") || !b(&self.options, "rest_enabled") {
            return false;
        }
        let local = (self.point - self.home.origin) * (1. / self.home.scale);
        Rect::new(8., 8., 244., 804.).contains(local)
            && self
                .home
                .window
                .as_ref()
                .is_some_and(|w| w["id"].as_str() == Some(self.active_id.as_str()))
    }
    pub fn stop_mode(&mut self, settle: bool) {
        let was = std::mem::replace(&mut self.home.mode, Mode::Idle);
        if matches!(was, Mode::Cozy(_)) {
            self.home.rest_pixels = None;
            self.desktop.send(json!({"op":"hide","hidden":false}));
            self.home.block_click = self.now() + 0.3;
        }
        if was.active() {
            self.desktop.watch(false, false);
            self.velocity.reset(Some(self.point));
            self.home.message = "Settled in.".into();
            self.sync_tray();
        }
        if settle {
            if let Some(point) = self.home.point {
                self.desktop.warp(point);
            }
        }
    }
    pub fn park(&mut self, kind: &str) -> Result<()> {
        self.stop_mode(false);
        ensure!(
            b(&self.options, "rest_enabled"),
            "Enable the resting place first"
        );
        if kind == "cozy" {
            ensure!(
                b(&self.options, "enabled"),
                "Enable the bee companion first"
            );
            if self.mansion_mode() {
                self.home.room = "bedroom".into();
            }
        }
        if kind == "play" || kind == "lounge" {
            if self.mansion_mode() {
                self.home.room = "lounge".into();
            }
            ensure!(
                b(&self.options, "enabled"),
                "Enable the bee companion first"
            );
        }
        if kind == "cozy" {
            ensure!(
                self.rest_settings()["rest_style"]
                    .as_str()
                    .unwrap_or("")
                    .ends_with("bed"),
                "Choose a cozy bed first"
            );
        }
        let window = self
            .firefox(false)
            .ok_or_else(|| anyhow::anyhow!("Open your Firefox window to use the resting place"))?;
        ensure!(
            window["fullscreen"] != true,
            "Leave Firefox fullscreen to use the resting place"
        );
        self.home.preferred = id(&window);
        self.home.pending = Some(Pending {
            kind: kind.into(),
            window: id(&window),
            deadline: self.now() + 4.,
            warped: None,
        });
        self.desktop
            .send(json!({"op":"activate","handle":window["handle"]}));
        self.home.message = "Settling in…".into();
        Ok(())
    }
    pub fn toggle_play(&mut self) -> Result<()> {
        if matches!(self.home.mode, Mode::Play(_))
            || self.home.pending.as_ref().is_some_and(|p| p.kind == "play")
        {
            self.home.pending = None;
            self.stop_mode(true);
            Ok(())
        } else {
            self.park("play")
        }
    }
    pub fn toggle_cozy(&mut self) -> Result<()> {
        if matches!(self.home.mode, Mode::Cozy(_))
            || self.home.pending.as_ref().is_some_and(|p| p.kind == "cozy")
        {
            self.home.pending = None;
            self.stop_mode(false);
            Ok(())
        } else {
            self.park("cozy")
        }
    }
    pub fn shortcut(&mut self) {
        let now = self.now();
        if self.home.last_shortcut >= 0. && now - self.home.last_shortcut <= 0.45 {
            self.home.last_shortcut = -1.;
            let _ = self.toggle_play();
        } else {
            self.home.last_shortcut = now;
            if !matches!(self.home.mode, Mode::Play(_)) {
                let _ = self.park("park");
            }
        }
    }
    pub fn capture_position(&mut self) -> Result<()> {
        let window = self.firefox(false).ok_or_else(|| {
            anyhow::anyhow!("Show Firefox, then position your pointer on its toolbar")
        })?;
        let bounds = rect(&window);
        ensure!(
            window["fullscreen"] != true
                && Rect::new(bounds.x, bounds.y, bounds.width, 220.).contains(self.point),
            "Place the pointer on Firefox’s top toolbar"
        );
        self.set_options(
            json!({"rest_right":bounds.right()-self.point.x,"rest_top":self.point.y-bounds.y}),
        )?;
        self.home.message = "Resting spot saved.".into();
        Ok(())
    }
    pub fn visit(&mut self, name: &str) -> Result<()> {
        match name {
            "nostalgia" => {
                self.set_options(json!({"home_mode":"nostalgia"}))?;
                self.park("park")?;
            }
            "lounge" | "bedroom" => {
                self.home.room = name.into();
                self.park(if name == "bedroom" { "cozy" } else { "lounge" })?;
            }
            "snacks" | "drinks" | "bar" | "coffee" => {
                let index = match name {
                    "snacks" => 0,
                    "drinks" => 1,
                    "bar" => 2,
                    _ => 3,
                };
                let choices = [
                    ["Honey cake", "Strawberries", "Tiny croissant", "Popcorn"],
                    [
                        "Iced lemonade",
                        "Peach iced tea",
                        "Sparkling water",
                        "Berry smoothie",
                    ],
                    [
                        "Mint cooler",
                        "Sunset spritz",
                        "Cherry fizz",
                        "Coconut cooler",
                    ],
                    [
                        "Honey latte",
                        "Hot chocolate",
                        "Chamomile tea",
                        "Iced coffee",
                    ],
                ];
                self.home.indices[index] = (self.home.indices[index] + 1) % 4;
                self.home.state["refreshment"] = json!(choices[index][self.home.indices[index]]);
            }
            "cinema" | "spa" | "arcade" | "library" | "garden" => {
                let key = match name {
                    "spa" => "cooling",
                    "library" => "reading",
                    _ => name,
                };
                self.home.state[key] = json!(!b(&self.home.state, key));
            }
            "games" => {
                self.home.state["game_round"] =
                    json!((self.home.state["game_round"].as_u64().unwrap_or(0) + 1) % 4)
            }
            _ => {}
        }
        Ok(())
    }
    fn parking_point(&self, window: &Value, width: f64, options: &Value) -> Point {
        let anchor = 40. + (width - 96.) / 2.;
        if self.mansion_mode() {
            let (x, y) = if self.home.room == "bedroom" {
                (19., 542.)
            } else {
                (22., 77.)
            };
            return Point::new(
                (self.home.origin.x + (x + anchor * 0.9) * self.home.scale).round_ties_even(),
                (self.home.origin.y + (y + 10.8) * self.home.scale).round_ties_even(),
            );
        }
        let bounds = rect(window);
        let scale = 2. / 3. * n(options, "rest_scale");
        let left = 45_f64.max((anchor * scale + 4.).ceil());
        let right = 45_f64.max(((width - anchor) * scale + 4.).ceil());
        Point::new(
            (bounds.right() - n(options, "rest_right"))
                .clamp(bounds.x + left, bounds.right() - right)
                .round_ties_even(),
            (bounds.y + n(options, "rest_top"))
                .clamp(bounds.y + 12., bounds.bottom() - 35.)
                .round_ties_even(),
        )
    }
    pub fn update_home(&mut self, now: f64, dt: f64) -> Result<()> {
        while let Ok(result) = self.capture.results.try_recv() {
            self.home.scan_pending = false;
            if result.key == self.home.key {
                let lost = self.home.bay.is_some() && result.bay.is_none();
                self.home.bay = result.bay;
                self.home.capture_error = result.error;
                self.home.next_scan = now + if lost { 0.18 } else { 1.5 };
            }
        }
        let window = self.firefox(true);
        let safe = !self.locked
            && b(&self.options, "rest_enabled")
            && window.as_ref().is_some_and(|w| w["fullscreen"] != true);
        self.home.visible = false;
        self.home.rest_visible = false;
        if let Some(window) = window.filter(|_| safe) {
            let window_changed = self
                .home
                .window
                .as_ref()
                .is_none_or(|previous| !std::sync::Arc::ptr_eq(previous, &window));
            if window_changed {
                self.home.preferred = id(&window);
                self.home.window = Some(window.clone());
            }
            if self.mansion_mode() {
                if b(&self.options, "enabled")
                    && window["title"]
                        .as_str()
                        .unwrap_or("")
                        .contains(" - YouTube")
                {
                    if window_changed || self.home.key.is_empty() {
                        let key = json!([
                            window["id"],
                            window["x"],
                            window["y"],
                            window["width"],
                            window["height"],
                            window["title"]
                        ])
                        .to_string();
                        if key != self.home.key {
                            self.stop_mode(false);
                            self.home.key = key;
                            self.home.bay = None;
                            self.home.next_scan = now + 0.18;
                        }
                    }
                    if !self.home.scan_pending && now >= self.home.next_scan {
                        self.home.scan_pending = true;
                        let _ = self.capture.jobs.send(crate::desktop::Scan {
                            key: self.home.key.clone(),
                            area: rect(&window),
                            bay: self.home.bay,
                        });
                    }
                    if let Some([x, y, w, h]) = self.home.bay {
                        let margin = n(&self.options, "mansion_margin");
                        let scale = ((w as f64 - 2. * margin) / 260.)
                            .min((h as f64 - 2. * margin - 40.) / 820.)
                            .min(n(&self.options, "mansion_width") / 260.);
                        if scale >= 0.62 {
                            if (self.home.scale - scale).abs() > 0.001
                                && matches!(self.home.mode, Mode::Cozy(_))
                            {
                                self.stop_mode(false);
                            }
                            self.home.scale = scale;
                            self.home.origin = Point::new(
                                n(&window, "x")
                                    + x as f64
                                    + ((w as f64 - (260. * scale).ceil()) / 2.).round_ties_even(),
                                n(&window, "y") + y as f64 + margin,
                            );
                            self.home.visible = true;
                        }
                    }
                } else {
                    self.home.key.clear();
                    self.home.bay = None;
                }
                self.home.rest_visible = self.home.visible;
            } else {
                self.home.rest_visible =
                    self.sample.as_ref().is_some_and(|s| !s.hidden && s.opaque)
                        || matches!(self.home.mode, Mode::Cozy(_));
            }
            if self.home.rest_visible {
                let width = match &self.home.mode {
                    Mode::Cozy(cozy) => cozy.layout.width as f64,
                    _ => {
                        if self.rest_style().starts_with("extended_") {
                            160.
                        } else {
                            96.
                        }
                    }
                };
                let point = self.parking_point(&window, width, &self.options);
                self.home.rest_scale = 2. / 3. * self.rest_scale_setting();
                self.home.point = Some(point);
                let anchor = 40. + (width - 96.) / 2.;
                self.home.rest_origin = Point::new(
                    (point.x - anchor * self.home.rest_scale - 4.).round_ties_even(),
                    (point.y - 12. * self.home.rest_scale - 4.).round_ties_even(),
                );
                self.home.resting = self.home.mode.active() || (self.point - point).length() < 18.;
            }
        }
        if !self.home.rest_visible {
            self.stop_mode(false);
            self.home.point = None;
            self.home.resting = false;
            self.hide_layer("rest")?;
            self.hide_layer("play")?;
            if self.home.pending.as_ref().is_some_and(|p| now > p.deadline) {
                self.home.pending = None;
                self.home.message=if self.mansion_mode(){"Show a YouTube theater video with a wide black space on the right, or choose Nostalgia mode."}else{"Firefox could not be brought forward."}.into();
            }
        }
        if !self.home.visible {
            self.hide_layer("mansion")?;
        }
        if self.home.rest_visible {
            let mut pending = self.home.pending.take();
            if let Some(request) = &mut pending {
                if now > request.deadline {
                    self.home.message = "Could not reach the resting place.".into();
                    pending = None;
                } else if self.active_id == request.window {
                    let target = self.home.point.unwrap();
                    if request.warped.is_none() {
                        self.desktop.warp(target);
                        request.warped = Some(now);
                    } else if now - request.warped.unwrap() > 0.10
                        && (self.point - target).length() < 1.5
                    {
                        let kind = request.kind.clone();
                        pending = None;
                        self.home.message = "Settled in.".into();
                        if kind == "play" {
                            self.desktop.watch(true, self.mansion_mode());
                            self.home.mode = Mode::Play(Play {
                                elapsed: 0.,
                                main: Point::default(),
                                bee: Point::default(),
                                start_main: self.point,
                                start_bee: self
                                    .position
                                    .unwrap_or(self.point + Point::new(11., 0.)),
                                expected: self.point,
                                window: self.active_id.clone(),
                            });
                            self.sync_tray();
                        } else if kind == "cozy" {
                            if let Some(sample) = self.resident_sample() {
                                if let Some(bounds) = sample.image.opaque_bounds(80) {
                                    let settings = self.rest_settings();
                                    let layout = cozy_layout(
                                        bounds,
                                        Point::new(
                                            sample.image.width as f64,
                                            sample.image.height as f64,
                                        ),
                                        sample.hotspot,
                                        CozyOptions {
                                            rest_scale: n(&settings, "rest_scale"),
                                            scale: n(&settings, "scale"),
                                            max_size: n(&settings, "max_size"),
                                            extended: settings["rest_style"]
                                                .as_str()
                                                .unwrap_or("")
                                                .starts_with("extended_"),
                                        },
                                    );
                                    self.desktop.watch(true, self.mansion_mode());
                                    self.desktop.send(json!({"op":"hide","hidden":true}));
                                    self.home.mode = Mode::Cozy(Cozy {
                                        sample,
                                        layout,
                                        expected: self.point,
                                        window: self.active_id.clone(),
                                    });
                                    self.sync_tray();
                                }
                            }
                        }
                    }
                }
            }
            self.home.pending = pending;
        }
        let mode = std::mem::replace(&mut self.home.mode, Mode::Idle);
        self.home.mode = match mode {
            Mode::Play(mut play) => {
                if !self.home.rest_visible
                    || self.active_id != play.window
                    || !b(&self.options, "enabled")
                {
                    self.desktop.watch(false, false);
                    Mode::Idle
                } else {
                    play.elapsed += dt.clamp(0., 0.1) * n(&self.options, "play_speed");
                    let width = if self.rest_style().starts_with("extended_") {
                        160.
                    } else {
                        96.
                    };
                    let path = choreography(play.elapsed, width);
                    let blend = (play.elapsed / 0.65).min(1.);
                    let blend = blend * blend * (3. - 2. * blend);
                    let origin = self.home.rest_origin + Point::new(4., 4.);
                    let main = play
                        .start_main
                        .lerp(origin + path.main * self.home.rest_scale, blend);
                    let bee = play
                        .start_bee
                        .lerp(origin + path.bee * self.home.rest_scale, blend);
                    play.main = (main - origin) * (1. / self.home.rest_scale);
                    play.bee = (bee - origin) * (1. / self.home.rest_scale);
                    play.expected = Point::new(main.x.round_ties_even(), main.y.round_ties_even());
                    self.desktop.warp(play.expected);
                    let picture = graphics::play(
                        &self.rest_settings(),
                        width,
                        play.main,
                        play.bee,
                        path.throw,
                        self.home.rest_scale,
                    )?;
                    self.present_layer(
                        "play",
                        Point::new(
                            self.home.rest_origin.x - 4.,
                            self.home.rest_origin.y - 32. * self.home.rest_scale,
                        ),
                        &picture,
                    )?;
                    self.play_bee = Some(bee);
                    Mode::Play(play)
                }
            }
            Mode::Cozy(mut cozy) => {
                if !self.home.rest_visible
                    || self.active_id != cozy.window
                    || !b(&self.options, "enabled")
                {
                    self.desktop.send(json!({"op":"hide","hidden":false}));
                    self.desktop.watch(false, false);
                    Mode::Idle
                } else {
                    let target = self.home.rest_origin
                        + Point::new(4., 4.)
                        + cozy.layout.hotspot * self.home.rest_scale;
                    let target = Point::new(target.x.round_ties_even(), target.y.round_ties_even());
                    if target != cozy.expected {
                        self.desktop.warp(target);
                        cozy.expected = target;
                    }
                    Mode::Cozy(cozy)
                }
            }
            Mode::Idle => {
                self.play_bee = None;
                Mode::Idle
            }
        };
        if !matches!(self.home.mode, Mode::Play(_)) {
            self.hide_layer("play")?;
        }
        if self.home.rest_visible {
            let cozy = matches!(self.home.mode, Mode::Cozy(_));
            let bed = self.rest_style().ends_with("bed");
            let overhead = self.mansion_mode();
            let animated_glow =
                !cozy && !overhead && self.home.resting && b(&self.options, "rest_glow");
            let key = (self.home.rest_scale, bed, cozy);
            if !animated_glow && self.home.rest_pixels == Some(key) && self.renderer.mapped("rest")
            {
                self.reuse_layer("rest", self.home.rest_origin)?;
            } else {
                let settings = self.rest_settings();
                let picture = match &self.home.mode {
                    Mode::Cozy(cozy) => graphics::cozy(
                        &settings,
                        &cozy.sample.image,
                        &cozy.layout,
                        self.home.rest_scale,
                    )?,
                    _ => graphics::furniture(
                        &mut self.art,
                        &settings,
                        self.home.rest_scale,
                        overhead,
                        self.home.resting,
                        now * 0.5,
                    )?,
                };
                self.present_layer("rest", self.home.rest_origin, &picture)?;
                if bed {
                    self.set_mask_input("rest", &picture)?;
                } else {
                    self.set_input("rest", None)?;
                }
                self.home.rest_pixels = (!animated_glow).then_some(key);
            }
        }
        if self.home.visible {
            let matches = self
                .home
                .house_pixels
                .as_ref()
                .is_some_and(|(state, room, scale)| {
                    state == &self.home.state
                        && room == &self.home.room
                        && *scale == self.home.scale
                });
            if !matches || !self.renderer.mapped("mansion") {
                let mut picture = self.art.mansion(
                    &self.home.state,
                    self.home.scale as f32,
                    graphics::palette(&self.options),
                )?;
                let (name, x, y) = if self.home.room == "lounge" {
                    ("overhead-extended_bed", 19., 542.)
                } else {
                    ("overhead-extended_sofa", 22., 77.)
                };
                let source = self.art.render(
                    name,
                    (0.9 * self.home.scale) as f32,
                    graphics::palette(&self.options),
                )?;
                graphics::draw_bitmap(
                    &mut picture,
                    &source,
                    Rect::new(
                        x * self.home.scale,
                        y * self.home.scale,
                        source.width() as f64,
                        source.height() as f64,
                    ),
                    1.,
                    None,
                );
                self.present_layer("mansion", self.home.origin, &picture)?;
                self.home.house_pixels = Some((
                    self.home.state.clone(),
                    self.home.room.clone(),
                    self.home.scale,
                ));
                self.set_input(
                    "mansion",
                    Some((
                        8. * self.home.scale,
                        8. * self.home.scale,
                        244. * self.home.scale,
                        804. * self.home.scale,
                    )),
                )?;
            } else {
                self.reuse_layer("mansion", self.home.origin)?;
            }
        }
        Ok(())
    }
}
