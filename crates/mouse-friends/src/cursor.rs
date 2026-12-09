use crate::*;
use desktop::Event;
use mouse_friends_art::canvas::IntRect;
use mouse_friends_core::{
    gait::{GaitOptions, Leg},
    geometry::Rect,
    motion::OrbitOptions,
};
use x11rb::protocol::xproto::Rectangle;

// A nearby companion can share the spider's click-through window. Both sprites
// still use their original raster coordinates and stack in the same order.
struct CompanionFrame {
    origin: Point,
    pixels: Pixmap,
    ink: IntRect,
}

#[derive(Default)]
pub struct SpiderCache {
    pub settled: bool,
    pub carries_companion: bool,
    last_motion: f64,
    surface: SpiderSurface,
    valid: bool,
    serial: u64,
    width: u32,
    height: u32,
    hotspot: Point,
    source: Point,
    origin: Point,
    pad: f64,
    software_head: bool,
    hide_legs: bool,
    geometry: Vec<Leg>,
}

/// Retain the native spider canvas and its last painted bounds. Only those
/// pixels need clearing and only their union with the new bounds needs upload.
#[derive(Default)]
struct SpiderSurface {
    canvas: Option<Pixmap>,
    ink: Option<IntRect>,
}
impl SpiderSurface {
    fn present(
        &mut self,
        renderer: &mut Renderer,
        side: u32,
        pad: f64,
        origin: Point,
        source: Point,
        sample: &Sample,
        geometry: &[Leg],
        hide_legs: bool,
        companion: Option<CompanionFrame>,
    ) -> Result<()> {
        let old_ink = self.ink;
        let mut picture = match self.canvas.take() {
            Some(mut canvas) if canvas.width() == side => {
                if let Some(old) = old_ink {
                    let stride = side as usize * 4;
                    let x0 = old.left() as usize * 4;
                    let x1 = old.right() as usize * 4;
                    for y in old.top() as usize..old.bottom() as usize {
                        canvas.data_mut()[y * stride + x0..y * stride + x1].fill(0);
                    }
                }
                canvas
            }
            _ => graphics::blank(side, side)?,
        };
        let mut left = pad.floor() as i32;
        let mut top = left;
        let mut right = left + 1;
        let mut bottom = top + 1;
        let mut include = |x: f64, y: f64, w: f64, h: f64| {
            left = left.min(x.floor() as i32);
            top = top.min(y.floor() as i32);
            right = right.max((x + w).ceil() as i32);
            bottom = bottom.max((y + h).ceil() as i32);
        };
        if !hide_legs {
            graphics::legs(&mut picture, geometry, origin);
            for leg in geometry {
                for p in &leg.points {
                    // Covers the 4.8 px foot, its outline, AA and raised knees.
                    include(
                        p.x - origin.x - 4.,
                        p.y - origin.y - 4. - leg.lift.abs(),
                        8.,
                        8. + 2. * leg.lift.abs(),
                    );
                }
            }
        }
        if sample.software_head {
            if let Some(image) = sample.native_pixmap() {
                include(
                    source.x - sample.hotspot.x - origin.x - 1.,
                    source.y - sample.hotspot.y - origin.y - 1.,
                    f64::from(image.width()) + 2.,
                    f64::from(image.height()) + 2.,
                );
                graphics::draw_bitmap(
                    &mut picture,
                    image,
                    Rect::new(
                        source.x - sample.hotspot.x - origin.x,
                        source.y - sample.hotspot.y - origin.y,
                        sample.image.width as f64,
                        sample.image.height as f64,
                    ),
                    1.,
                    None,
                );
            }
        }
        if let Some(bee) = companion {
            let delta = bee.origin - origin;
            let dest = bee.ink.translate(delta.x as i32, delta.y as i32).unwrap();
            include(
                dest.x().into(),
                dest.y().into(),
                dest.width().into(),
                dest.height().into(),
            );
            graphics::stamp(
                &mut picture,
                &bee.pixels,
                dest,
                delta.x as i32,
                delta.y as i32,
            );
        }
        let ink = IntRect::from_ltrb(
            left.max(0),
            top.max(0),
            right.min(side as i32),
            bottom.min(side as i32),
        )
        .unwrap();
        let mut damage = ink;
        if let Some(old) = old_ink {
            damage = IntRect::from_ltrb(
                old.left().min(ink.left()),
                old.top().min(ink.top()),
                old.right().max(ink.right()).min(side as i32),
                old.bottom().max(ink.bottom()).min(side as i32),
            )
            .unwrap();
        }
        renderer.present_rgba_damage(
            "spider",
            (origin.x as i32, origin.y as i32),
            side as u16,
            side as u16,
            picture.data(),
            Rectangle {
                x: damage.x() as i16,
                y: damage.y() as i16,
                width: damage.width() as u16,
                height: damage.height() as u16,
            },
        )?;
        self.canvas = Some(picture);
        self.ink = Some(ink);
        Ok(())
    }
}

impl SpiderCache {
    fn invalidate(&mut self) {
        self.valid = false;
        self.settled = false;
        self.carries_companion = false;
        self.geometry.clear();
    }

    fn matches(
        &self,
        sample: &Sample,
        source: Point,
        origin: Point,
        pad: f64,
        hide_legs: bool,
        geometry: &[Leg],
    ) -> bool {
        self.valid
            && self.serial == sample.serial
            && self.width == sample.image.width
            && self.height == sample.image.height
            && self.hotspot == sample.hotspot
            && self.source == source
            && self.origin == origin
            && self.pad == pad
            && self.software_head == sample.software_head
            && self.hide_legs == hide_legs
            && self.geometry == geometry
    }

    fn remember(
        &mut self,
        sample: &Sample,
        source: Point,
        origin: Point,
        pad: f64,
        hide_legs: bool,
        geometry: Vec<Leg>,
    ) {
        self.valid = true;
        self.serial = sample.serial;
        self.width = sample.image.width;
        self.height = sample.image.height;
        self.hotspot = sample.hotspot;
        self.source = source;
        self.origin = origin;
        self.pad = pad;
        self.software_head = sample.software_head;
        self.hide_legs = hide_legs;
        self.geometry = geometry;
    }
}

impl App {
    fn native_events(&mut self) {
        while let Ok(event) = self.desktop.events.try_recv() {
            match event {
                Event::Cursor(sample) => {
                    if !sample.hidden && sample.opaque {
                        self.last_visible = Some(sample.clone());
                    }
                    self.sample = Some(sample);
                }
                Event::Metadata(mut value) => match value["event"].as_str().unwrap_or("") {
                    "position" => {
                        self.point = Point::new(
                            n(&value, "x").round_ties_even(),
                            n(&value, "y").round_ties_even(),
                        );
                        self.pointer_ready = true;
                    }
                    "state" => {
                        self.locked = b(&value, "locked");
                        self.platform_state = value;
                    }
                    "windows" => {
                        self.windows = value["windows"]
                            .as_array_mut()
                            .into_iter()
                            .flat_map(std::mem::take)
                            .map(Arc::new)
                            .collect();
                        self.active_id = value["active"]["id"].as_str().unwrap_or("").into();
                    }
                    "shortcut" => self.shortcut(),
                    "input" => {
                        if self.home.mode.active() {
                            self.stop_mode(value["kind"] == "escape");
                            self.home.pending = None;
                        }
                    }
                    _ => {}
                },
                Event::Error(error) => self.error = error,
            }
        }
    }
    fn mouse_events(&mut self) -> Result<()> {
        use x11rb::protocol::Event;
        for event in self.renderer.events()? {
            match event {
                Event::MotionNotify(event) => {
                    if Some(event.event) == self.renderer.window_id("mansion") {
                        self.home.state["hovered"] = json!(home::hit(Point::new(
                            event.event_x as f64 / self.home.scale,
                            event.event_y as f64 / self.home.scale
                        )));
                    }
                }
                Event::LeaveNotify(event) => {
                    if Some(event.event) == self.renderer.window_id("mansion") {
                        self.home.state["hovered"] = Value::Null;
                    }
                }
                Event::ButtonPress(event) => {
                    if event.detail == 1 {
                        self.home.pressed =
                            if Some(event.event) == self.renderer.window_id("mansion") {
                                home::hit(Point::new(
                                    event.event_x as f64 / self.home.scale,
                                    event.event_y as f64 / self.home.scale,
                                ))
                            } else if Some(event.event) == self.renderer.window_id("rest") {
                                Some("rest".into())
                            } else {
                                None
                            };
                    }
                }
                Event::ButtonRelease(event) => {
                    if event.detail == 1 {
                        let hit = if Some(event.event) == self.renderer.window_id("mansion") {
                            home::hit(Point::new(
                                event.event_x as f64 / self.home.scale,
                                event.event_y as f64 / self.home.scale,
                            ))
                        } else if Some(event.event) == self.renderer.window_id("rest") {
                            Some("rest".into())
                        } else {
                            None
                        };
                        if let Some(hit) = hit.filter(|h| Some(h) == self.home.pressed.as_ref()) {
                            if hit == "rest" {
                                if self.now() >= self.home.block_click {
                                    let _ = self.toggle_cozy();
                                }
                            } else {
                                let _ = self.visit(&hit);
                            }
                        }
                        self.home.pressed = None;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn resident_sample(&self) -> Option<Sample> {
        if self.at_home() || self.game.is_some() {
            Some(
                self.sample
                    .as_ref()
                    .filter(|s| s.opaque)
                    .or(self.last_visible.as_ref())
                    .unwrap_or(&self.fallback)
                    .clone(),
            )
        } else {
            self.sample.clone()
        }
    }
    pub fn tick(&mut self) -> Result<()> {
        self.native_events();
        self.control();
        self.mouse_events()?;
        let now = self.now();
        let elapsed = self.last_time.elapsed().as_secs_f64();
        let dt = if self.playback.active && !self.animation_active() {
            elapsed.min(self.x11.interval(self.point).as_secs_f64())
        } else {
            elapsed
        }
        .clamp(0.001, 0.1);
        self.last_time = Instant::now();
        let display_changed = self.x11.drain_events();
        if display_changed || now - self.last_game >= 0.1 {
            self.game = if b(&self.options, "game_companion") {
                self.x11.game(self.point)
            } else {
                None
            };
            self.last_game = now;
        }
        if display_changed || now - self.last_screen > 2. {
            self.x11.refresh_screens();
            self.last_screen = now;
        }
        self.update_home(now, dt)?;
        let at_home = self.at_home();
        let native_hidden = self.sample.as_ref().is_none_or(|s| s.hidden || !s.opaque);
        let cursor_visible = !self.locked
            && self.pointer_ready
            && (!native_hidden || at_home || self.game.is_some());
        let companion_visible = b(&self.options, "enabled") && cursor_visible;
        let cozy = matches!(self.home.mode, Mode::Cozy(_));
        let playing = matches!(self.home.mode, Mode::Play(_));
        self.reason = if self.locked {
            "locked"
        } else if !self.pointer_ready {
            "waiting-for-wayland-pointer"
        } else if !b(&self.options, "enabled") {
            "paused"
        } else if cozy {
            "cozy"
        } else if native_hidden && !at_home && self.game.is_none() {
            "native-cursor-hidden"
        } else {
            "visible"
        }
        .into();
        let spider = b(&self.options, "spider_mode");
        let spider_visible = spider && cursor_visible && !cozy && !playing;
        let head = spider_visible && b(&self.options, "pointer_velocity_movement");
        let config = json!({"op":"configure","head":head,"motion":spider&&!cozy&&!playing,"response_ms":self.options["spider_response_ms"]});
        if config != self.native_config {
            self.desktop.send(config.clone());
            self.native_config = config;
            self.last_aim = None;
        }
        if now - self.last_pulse > 0.4 {
            self.desktop.send(json!({"op":"pulse"}));
            self.last_pulse = now;
        }
        let orbit = self.orbit.tick(
            OrbitOptions {
                enabled: b(&self.options, "orbit_enabled"),
                radius: Point::new(
                    n(&self.options, "orbit_radius_x"),
                    n(&self.options, "orbit_radius_y"),
                ),
                speed: n(&self.options, "orbit_speed"),
                clockwise: b(&self.options, "orbit_clockwise"),
            },
            if self.playback.active { elapsed } else { dt },
            companion_visible
                && !cozy
                && !playing
                && !(self.home.rest_visible && self.home.resting),
        );
        let mut try_loop = false;
        let mut spider_drawn = false;
        let mut live_count = 0;
        let sample = self.resident_sample();
        if !companion_visible {
            self.position = None;
        }
        if (companion_visible && !cozy) || spider_visible {
            if let Some(sample) = sample.filter(|s| s.image.valid()) {
                let source = if playing {
                    match &self.home.mode {
                        Mode::Play(play) => play.expected,
                        _ => self.point,
                    }
                } else {
                    self.point
                };
                if let Some(screen) = self.x11.screen(source) {
                    let mut companion = None;
                    if companion_visible {
                        let scale = n(&self.options, "scale").min(
                            n(&self.options, "max_size")
                                / sample.image.width.max(sample.image.height) as f64,
                        );
                        let mut target = source
                            + Point::new(
                                n(&self.options, "offset_x"),
                                n(&self.options, "offset_y"),
                            );
                        if playing {
                            target = self.play_bee.unwrap_or(target);
                        }
                        let minimum = Point::new(
                            screen.x + sample.hotspot.x * scale + 4.,
                            screen.y + sample.hotspot.y * scale + 5.,
                        );
                        let maximum = Point::new(
                            screen.right()
                                - 1.
                                - (sample.image.width as f64 - sample.hotspot.x) * scale
                                - 4.,
                            screen.bottom()
                                - 1.
                                - (sample.image.height as f64 - sample.hotspot.y) * scale
                                - 3.,
                        );
                        if b(&self.options, "keep_on_screen") {
                            if b(&self.options, "mirror_edges") {
                                if target.x < minimum.x || target.x > maximum.x {
                                    target.x = source.x - n(&self.options, "offset_x");
                                }
                                if target.y < minimum.y || target.y > maximum.y {
                                    target.y = source.y - n(&self.options, "offset_y");
                                }
                            }
                            target.x = target.x.clamp(minimum.x, maximum.x);
                            target.y = target.y.clamp(minimum.y, maximum.y);
                        }
                        let amount = if playing
                            || self.position.is_none()
                            || !b(&self.options, "smooth_movement")
                        {
                            1.
                        } else {
                            -(-dt / (n(&self.options, "response_ms").max(15.) / 1000.)).exp_m1()
                        };
                        let mut follow = self.follow.unwrap_or(target).lerp(target, amount);
                        if b(&self.options, "lock_y") {
                            follow.y = target.y;
                        }
                        self.follow = Some(follow);
                        let mut position = follow + orbit;
                        if b(&self.options, "keep_on_screen") {
                            position.x = position.x.clamp(minimum.x, maximum.x);
                            position.y = position.y.clamp(minimum.y, maximum.y);
                        }
                        self.position = Some(position);
                        let pad = 32_f64.max(
                            (sample.image.width.max(sample.image.height) as f64 * scale).ceil()
                                + 10.,
                        );
                        let enabled = b(&self.options, "orbit_enabled")
                            && !playing
                            && !(self.home.rest_visible && self.home.resting)
                            && (n(&self.options, "orbit_radius_x") > 0.
                                || n(&self.options, "orbit_radius_y") > 0.);
                        let count = if enabled {
                            self.options["orbit_count"]
                                .as_u64()
                                .unwrap_or(1)
                                .clamp(1, 5) as usize
                        } else {
                            1
                        };
                        let radius = self.orbit.radius.unwrap_or_default();
                        let fits = !b(&self.options, "keep_on_screen")
                            || (target.x - radius.x >= minimum.x
                                && target.x + radius.x <= maximum.x
                                && target.y - radius.y >= minimum.y
                                && target.y + radius.y <= maximum.y);
                        try_loop = enabled
                            && fits
                            && (follow - target).length() < 1e-7
                            && self.orbit.amount > 0.99999
                            && self.home.pending.is_none();
                        if try_loop {
                            self.update_orbit_loop(now, target, &sample, count, scale, pad);
                        } else {
                            self.stop_orbit_loop();
                        }
                        if !self.playback.active {
                            live_count = count;
                            for (index, name) in solar::LAYERS.iter().take(count).enumerate() {
                                let mut pos = if index == 0 {
                                    position
                                } else {
                                    follow + self.orbit.companion_offset(index, count)
                                };
                                if b(&self.options, "keep_on_screen") {
                                    pos.x = pos.x.clamp(minimum.x, maximum.x);
                                    pos.y = pos.y.clamp(minimum.y, maximum.y);
                                }
                                let pixel = Point::new(pos.x.floor(), pos.y.floor());
                                let fraction = pos - pixel;
                                let origin = pixel - Point::new(pad, pad);
                                let key = (!b(&self.options, "wings")
                                    || n(&self.options, "wing_speed") == 0.)
                                    .then_some((sample.serial, sample.hotspot, fraction));
                                if key.is_some()
                                    && key == self.static_bee[index]
                                    && self.renderer.mapped(name)
                                {
                                    self.reuse_layer(name, origin)?;
                                } else {
                                    let picture = graphics::bee(
                                        &mut self.bee_cache,
                                        &sample.image,
                                        sample.hotspot,
                                        &self.options,
                                        scale,
                                        (now * n(&self.options, "wing_speed")) % 1.,
                                        fraction,
                                        pad,
                                    )?;
                                    if count == 1 && spider_visible {
                                        companion = Some(CompanionFrame {
                                            origin,
                                            ink: graphics::bee_ink(
                                                &sample.image,
                                                sample.hotspot,
                                                &self.options,
                                                scale,
                                                fraction,
                                                pad,
                                                &picture,
                                            ),
                                            pixels: picture,
                                        });
                                    } else {
                                        self.present_layer(name, origin, &picture)?;
                                    }
                                    self.static_bee[index] = key;
                                }
                            }
                        }
                    }
                    if spider_visible {
                        self.draw_spider(&sample, source, dt, companion)?;
                        spider_drawn = true;
                    } else {
                        self.hide_layer("spider")?;
                        self.spider_cache.invalidate();
                        self.velocity.reset(Some(source));
                        self.gait = Gait::default();
                    }
                    if at_home && native_hidden && !sample.software_head {
                        if let Some(image) = sample.native_pixmap() {
                            self.present_layer("mansion-pointer", source - sample.hotspot, image)?;
                        }
                    } else {
                        self.hide_layer("mansion-pointer")?;
                    }
                }
            }
        } else {
            self.hide_layer("bee")?;
            self.hide_layer("spider")?;
            self.spider_cache.invalidate();
            self.hide_layer("mansion-pointer")?;
            self.position = None;
            self.velocity.reset(Some(self.point));
            self.gait = Gait::default();
        }
        // A screen can disappear during input handling. Retire any shared
        // surface if neither renderer found a valid screen for this tick.
        if !spider_drawn && self.renderer.mapped("spider") {
            self.hide_layer("spider")?;
            self.spider_cache.invalidate();
        }
        if !try_loop {
            self.stop_orbit_loop();
        }
        for name in &solar::LAYERS[live_count..] {
            self.hide_layer(name)?;
        }
        if now - self.last_raise > 0.8 {
            for name in [
                "mansion",
                "rest",
                "play",
                "spider",
                "bee",
                "satellite-2",
                "satellite-3",
                "satellite-4",
                "satellite-5",
                "orbit-loop",
                "mansion-pointer",
            ] {
                if name == "orbit-loop" {
                    if let Some(timed) = &self.playback.timed {
                        self.renderer.raise_window(timed.window_id())?;
                    }
                } else if self.renderer.mapped(name) {
                    self.renderer.raise(name)?;
                }
            }
            self.last_raise = now;
        }
        if self.save_pending.is_some_and(|deadline| now >= deadline) {
            settings::save(&self.config, self.options.as_object().unwrap())?;
            self.save_pending = None;
        }
        if now - self.last_status > 0.2 {
            let status = serde_json::to_vec(&self.status())?;
            if status != self.last_status_bytes {
                let temporary = self.state_path.with_extension("tmp");
                fs::write(&temporary, &status)?;
                fs::rename(temporary, &self.state_path)?;
                self.last_status_bytes = status;
            }
            self.last_status = now;
        }
        Ok(())
    }
    fn draw_spider(
        &mut self,
        sample: &Sample,
        source: Point,
        dt: f64,
        mut companion: Option<CompanionFrame>,
    ) -> Result<()> {
        let offset = sample.center - sample.hotspot;
        let center = source + offset;
        let motion = &self.platform_state["motion"];
        let intent = if b(motion, "enabled") {
            Some(Point::new(n(motion, "target_x"), n(motion, "target_y")))
        } else {
            None
        };
        let experimental = b(&self.options, "pointer_velocity_movement");
        if experimental {
            self.velocity.tick(source, dt, intent);
            if let Some(heading) = self.velocity.heading {
                if self
                    .last_aim
                    .is_none_or(|last| (last - heading).abs() > 0.012)
                {
                    self.desktop.send(json!({"op":"aim","heading":heading}));
                    self.last_aim = Some(heading);
                }
            }
        }
        let span = 42. * n(&self.options, "spider_leg_scale");
        let geometry = self.gait.tick(
            center,
            dt,
            GaitOptions {
                span,
                bend: n(&self.options, "spider_joint_bend"),
                joints: n(&self.options, "spider_joints") as usize,
            },
            if experimental {
                self.velocity.prediction.map(|p| p + offset)
            } else {
                intent.map(|p| p + offset)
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
        let pad = (span * 2.5 + 12.)
            .ceil()
            .max(sample.image.width.max(sample.image.height) as f64 + 4.);
        let origin = Point::new(center.x.floor() - pad, center.y.floor() - pad);

        let settled = self.spider_cache.matches(
            sample,
            source,
            origin,
            pad,
            self.diagnostic_hide_legs,
            &geometry,
        );
        self.spider_cache.settled = settled
            && self.gait.feet.iter().all(|foot| foot.progress >= 1.)
            && self.velocity.velocity.length() < 0.5;
        let now = self.now();
        if self.spider_cache.source != source {
            self.spider_cache.last_motion = now;
        }
        let side = (2. * pad) as u32;
        let nearby = companion.as_ref().is_some_and(|bee| {
            let delta = bee.origin - origin;
            now - self.spider_cache.last_motion < 0.35
                && delta.x + f64::from(bee.ink.left()) >= 0.
                && delta.y + f64::from(bee.ink.top()) >= 0.
                && delta.x + f64::from(bee.ink.right()) <= f64::from(side)
                && delta.y + f64::from(bee.ink.bottom()) <= f64::from(side)
        });
        if !nearby {
            if let Some(bee) = companion.take() {
                self.present_layer("bee", bee.origin, &bee.pixels)?;
            }
        }
        let was_combined = self.spider_cache.carries_companion;
        self.spider_cache.carries_companion = nearby;
        if settled && !nearby && !was_combined && self.renderer.mapped("spider") {
            self.reuse_layer("spider", origin)?;
            return Ok(());
        }
        self.spider_cache.surface.present(
            &mut self.renderer,
            side,
            pad,
            origin,
            source,
            sample,
            &geometry,
            self.diagnostic_hide_legs,
            companion,
        )?;
        if nearby {
            self.hide_layer("bee")?;
        }
        let layer = self
            .layers
            .entry("spider".into())
            .or_insert_with(|| Layer::new(origin));
        layer.width = side as u16;
        layer.position = origin;
        layer.frames += 1;
        self.spider_cache.remember(
            sample,
            source,
            origin,
            pad,
            self.diagnostic_hide_legs,
            geometry,
        );
        Ok(())
    }
}
