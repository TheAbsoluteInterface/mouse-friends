//! Native companion lifecycle. All application behavior is Rust.
mod cursor;
mod desktop;
mod graphics;
mod home;
mod solar;
mod theme;
mod tray;
mod x11;
use anyhow::{Context, Result, ensure};
use desktop::{Capture, Desktop, Sample, Wake, visual_metrics};
use graphics::{b, n};
use home::{Home, Mode};
use mouse_friends_art::{Art, canvas::Pixmap};
use mouse_friends_core::{
    gait::Gait,
    motion::{Orbit, Point, PointerVelocity},
    paths, settings,
};
use mouse_friends_overlay::Renderer;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
    },
    path::PathBuf,
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

struct Layer {
    width: u16,
    pixels: Vec<u8>,
    position: Point,
    frames: u64,
    skipped: u64,
}
impl Layer {
    fn new(position: Point) -> Self {
        Self {
            width: 0,
            pixels: Vec::new(),
            position,
            frames: 0,
            skipped: 0,
        }
    }
}
pub struct App {
    root: PathBuf,
    config: PathBuf,
    state_path: PathBuf,
    socket_path: PathBuf,
    listener: UnixListener,
    wake: Wake,
    options: Value,
    desktop: Desktop,
    capture: Capture,
    renderer: Renderer,
    x11: x11::X11,
    art: Art,
    bee_cache: graphics::BeeCache,
    static_bee: [Option<(u64, Point, Point)>; 5],
    playback: solar::Playback,
    spider_cache: cursor::SpiderCache,
    cursors: theme::CursorTheme,
    layers: HashMap<String, Layer>,
    point: Point,
    pointer_ready: bool,
    sample: Option<Sample>,
    last_visible: Option<Sample>,
    fallback: Sample,
    position: Option<Point>,
    follow: Option<Point>,
    orbit: Orbit,
    velocity: PointerVelocity,
    gait: Gait,
    windows: Vec<Arc<Value>>,
    active_id: String,
    locked: bool,
    platform_state: Value,
    native_config: Value,
    last_aim: Option<f64>,
    home: Home,
    play_bee: Option<Point>,
    start: Instant,
    last_time: Instant,
    last_status: f64,
    last_status_bytes: Vec<u8>,
    last_raise: f64,
    last_pulse: f64,
    last_screen: f64,
    game: Option<Value>,
    last_game: f64,
    tray: Option<ksni::blocking::Handle<tray::FriendsTray>>,
    commands: Receiver<Value>,
    settings_child: Option<Child>,
    previous_theme: String,
    spider_applied: bool,
    theme_error: String,
    error: String,
    reason: String,
    save_pending: Option<f64>,
    quit: bool,
    diagnostic_hide_legs: bool,
}
impl App {
    fn new() -> Result<Self> {
        let root = std::env::current_exe()?
            .parent()
            .context("Cannot locate the Mouse Friends install directory")?
            .to_path_buf();
        let (config, state_path, socket_path) =
            (paths::config(), paths::state()?, paths::socket()?);
        let options = Value::Object(settings::load(&config));
        let wake = Wake::new()?;
        let desktop = Desktop::new(&root, wake.clone())?;
        if socket_path.exists() {
            fs::remove_file(&socket_path)?;
        }
        let listener = UnixListener::bind(&socket_path)?;
        fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let renderer = Renderer::new(false)?;
        let x11 = x11::X11::new()?;
        let cursors = theme::CursorTheme::new()?;
        let (tx, commands) = mpsc::channel();
        let tray = tray::spawn(
            tx,
            b(&options, "enabled"),
            options["rest_shortcut"].as_str().unwrap_or("").into(),
            wake.clone(),
        );
        let fallback = Sample {
            image: Arc::new(graphics::fallback()),
            native: Arc::default(),
            center: Point::default(),
            opaque: true,
            hotspot: Point::new(4., 3.),
            name: Arc::from("game-companion"),
            serial: 0,
            software_head: false,
            hidden: false,
        };
        let mut fallback = fallback;
        let (center, opaque) = visual_metrics(&fallback.image);
        fallback.center = center;
        fallback.opaque = opaque;
        let previous_theme = options["spider_previous_theme"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("Breeze_Light")
            .to_owned();
        let mut app = Self {
            root,
            config,
            state_path,
            socket_path,
            listener,
            wake: wake.clone(),
            options,
            desktop,
            capture: Capture::new(wake),
            renderer,
            x11,
            art: Art::default(),
            bee_cache: graphics::BeeCache::default(),
            static_bee: [None; 5],
            playback: solar::Playback::default(),
            spider_cache: cursor::SpiderCache::default(),
            cursors,
            layers: HashMap::new(),
            point: Point::default(),
            pointer_ready: false,
            sample: None,
            last_visible: None,
            fallback,
            position: None,
            follow: None,
            orbit: Orbit::default(),
            velocity: PointerVelocity::default(),
            gait: Gait::default(),
            windows: Vec::new(),
            active_id: String::new(),
            locked: false,
            platform_state: Value::Null,
            native_config: Value::Null,
            last_aim: None,
            home: Home::default(),
            play_bee: None,
            start: Instant::now(),
            last_time: Instant::now(),
            last_status: 0.,
            last_status_bytes: Vec::new(),
            last_raise: 0.,
            last_pulse: 0.,
            last_screen: 0.,
            game: None,
            last_game: -1.,
            tray,
            commands,
            settings_child: None,
            previous_theme,
            spider_applied: false,
            theme_error: String::new(),
            error: String::new(),
            reason: "starting".into(),
            save_pending: None,
            quit: false,
            diagnostic_hide_legs: false,
        };
        app.apply_theme()?;
        app.desktop
            .call(json!({"op":"shortcut","shortcut":app.options["rest_shortcut"]}))?;
        Ok(app)
    }
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
    fn apply_theme(&mut self) -> Result<()> {
        let enabled = b(&self.options, "spider_mode");
        if enabled && !self.spider_applied {
            let current = theme::current();
            if current != theme::NAME {
                self.previous_theme = current;
                self.options["spider_previous_theme"] = json!(self.previous_theme);
                self.save_pending = Some(self.now() + 0.2);
            }
            theme::build(&self.previous_theme)?;
            if theme::current() != theme::NAME {
                theme::apply(theme::NAME)?;
            }
            self.spider_applied = true;
        } else if !enabled && self.spider_applied {
            if theme::current() == theme::NAME {
                theme::apply(&self.previous_theme)?;
            }
            self.spider_applied = false;
        }
        self.cursors.update(if enabled {
            theme::NAME
        } else {
            &self.previous_theme
        })?;
        Ok(())
    }
    pub fn sync_tray(&self) {
        if let Some(tray) = &self.tray {
            let enabled = b(&self.options, "enabled");
            let playing = matches!(self.home.mode, Mode::Play(_));
            let cozy = matches!(self.home.mode, Mode::Cozy(_));
            let shortcut = self.options["rest_shortcut"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            tray.update(move |tray| {
                tray.enabled = enabled;
                tray.playing = playing;
                tray.cozy = cozy;
                tray.shortcut = shortcut;
            });
        }
    }
    pub fn set_options(&mut self, values: Value) -> Result<()> {
        let values = values.as_object().context("Expected settings values")?;
        let mut merged = self.options.as_object().unwrap().clone();
        for (key, value) in values {
            merged.insert(key.clone(), value.clone());
        }
        let options = Value::Object(settings::normalize(&Value::Object(merged)));
        if options["rest_shortcut"] != self.options["rest_shortcut"] {
            self.desktop
                .call(json!({"op":"shortcut","shortcut":options["rest_shortcut"]}))?;
        }
        if options == self.options {
            return Ok(());
        }
        let theme_changed = options["spider_mode"] != self.options["spider_mode"];
        let velocity_changed =
            options["pointer_velocity_movement"] != self.options["pointer_velocity_movement"];
        let home_changed = options["home_mode"] != self.options["home_mode"];
        self.stop_mode(false);
        self.home.pending = None;
        self.options = options;
        self.save_pending = Some(self.now() + 0.2);
        if home_changed {
            self.home.bay = None;
            self.home.key.clear();
            self.home.visible = false;
            self.hide_layer("mansion")?;
        }
        if theme_changed {
            self.apply_theme()?;
            self.gait = Gait::default();
            self.velocity.reset(Some(self.point));
        }
        if velocity_changed {
            self.velocity.reset(Some(self.point));
            self.last_aim = None;
        }
        self.static_bee = [None; 5];
        self.stop_orbit_loop();
        self.home.rest_pixels = None;
        self.home.house_pixels = None;
        self.sync_tray();
        Ok(())
    }
    fn show_settings(&mut self, rest: bool) -> Result<()> {
        if let Some(child) = &mut self.settings_child {
            if child.try_wait()?.is_none() {
                self.desktop.send(json!({"op":"activate-settings"}));
                return Ok(());
            }
        }
        let mut command = Command::new(self.root.join("mouse-friends-settings"));
        if rest {
            command.arg("--rest");
        }
        self.settings_child = Some(command.spawn()?);
        Ok(())
    }
    fn handle(&mut self, request: Value) -> Result<Value> {
        match request["op"].as_str().unwrap_or("") {
            "set" => self.set_options(request["values"].clone())?,
            "settings" => self.show_settings(false)?,
            "rest-settings" => self.show_settings(true)?,
            "park" => self.park("park")?,
            "lounge" => self.park("lounge")?,
            "play" => self.toggle_play()?,
            "cozy" => self.toggle_cozy()?,
            "capture-position" => self.capture_position()?,
            "diagnostic-hide-legs" => self.diagnostic_hide_legs = true,
            "diagnostic-show-legs" => self.diagnostic_hide_legs = false,
            "quit" => self.quit = true,
            "get-settings" | "status" => {}
            _ => anyhow::bail!("Unknown companion command"),
        }
        let mut response = json!({"ok":true,"settings":self.options,"message":self.home.message});
        if request["op"] == "status" {
            response["status"] = self.status();
        }
        Ok(response)
    }
    fn control(&mut self) {
        while let Ok((mut stream, _)) = self.listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));
            let mut text = String::new();
            let read = BufReader::new(&mut stream).take(16384).read_line(&mut text);
            if read.is_err() || !text.ends_with('\n') {
                continue;
            }
            let json = text.starts_with('{');
            let parsed = if json {
                serde_json::from_str(&text).map_err(Into::into)
            } else {
                Ok(json!({"op":text.trim()}))
            };
            let result = parsed.and_then(|value| self.handle(value));
            let text = match result {
                Ok(value) => {
                    if json {
                        format!("{value}\n")
                    } else {
                        "ok\n".into()
                    }
                }
                Err(error) => {
                    if json {
                        format!("{}\n", json!({"ok":false,"error":error.to_string()}))
                    } else {
                        format!("error: {error}\n")
                    }
                }
            };
            let _ = stream.write_all(text.as_bytes());
        }
        while let Ok(command) = self.commands.try_recv() {
            if let Err(error) = self.handle(command) {
                self.home.message = error.to_string();
            }
        }
    }
    pub fn present_layer(&mut self, name: &str, position: Point, picture: &Pixmap) -> Result<()> {
        let position = Point::new(position.x.floor(), position.y.floor());
        use x11rb::protocol::xproto::Rectangle;
        let width = picture.width() as u16;
        let height = picture.height() as u16;
        let pixels = picture.data();
        let stride = usize::from(width) * 4;
        let layer = self
            .layers
            .entry(name.into())
            .or_insert_with(|| Layer::new(position));
        let damage = if layer.width != width || layer.pixels.len() != pixels.len() {
            Some(Rectangle {
                x: 0,
                y: 0,
                width,
                height,
            })
        } else if layer.pixels == pixels {
            None
        } else {
            let (mut left, mut right, mut top, mut bottom) =
                (width as usize, 0, height as usize, 0);
            for (y, (old, new)) in layer
                .pixels
                .chunks_exact(stride)
                .zip(pixels.chunks_exact(stride))
                .enumerate()
            {
                if old == new {
                    continue;
                }
                let mut pairs = old.chunks_exact(4).zip(new.chunks_exact(4));
                let first = pairs.position(|(a, b)| a != b).unwrap();
                let last = pairs
                    .rposition(|(a, b)| a != b)
                    .map_or(first, |x| first + 1 + x);
                left = left.min(first);
                right = right.max(last);
                top = top.min(y);
                bottom = y;
            }
            Some(Rectangle {
                x: left as i16,
                y: top as i16,
                width: (right - left + 1) as u16,
                height: (bottom - top + 1) as u16,
            })
        };
        if let Some(damage) = damage {
            self.renderer.present_rgba_damage(
                name,
                (position.x as i32, position.y as i32),
                width,
                height,
                pixels,
                damage,
            )?;
            layer.width = width;
            layer.pixels.clear();
            layer.pixels.extend_from_slice(pixels);
            layer.position = position;
            layer.frames += 1;
        } else {
            self.reuse_layer(name, position)?;
        }
        Ok(())
    }

    /// Move the existing X11 surface without rebuilding or uploading its pixels.
    pub fn reuse_layer(&mut self, name: &str, position: Point) -> Result<()> {
        let layer = self
            .layers
            .get_mut(name)
            .context("Missing retained layer")?;
        let position = Point::new(position.x.floor(), position.y.floor());
        if layer.position != position {
            self.renderer
                .move_to(name, position.x as i32, position.y as i32)?;
            layer.position = position;
        }
        if !self.renderer.mapped(name) {
            self.renderer.show(name)?;
        }
        layer.skipped += 1;
        Ok(())
    }
    pub fn hide_layer(&mut self, name: &str) -> Result<()> {
        if self.renderer.mapped(name) {
            self.renderer.hide(name)?;
        }
        Ok(())
    }
    pub fn set_input(&self, name: &str, bounds: Option<(f64, f64, f64, f64)>) -> Result<()> {
        let rectangles = bounds
            .map(|(x, y, width, height)| {
                vec![x11rb::protocol::xproto::Rectangle {
                    x: x.floor() as i16,
                    y: y.floor() as i16,
                    width: width.ceil().max(0.) as u16,
                    height: height.ceil().max(0.) as u16,
                }]
            })
            .unwrap_or_default();
        self.renderer.set_input(name, &rectangles)?;
        if self.cursors.id != 0 {
            self.renderer.set_cursor(name, self.cursors.id)?;
        }
        Ok(())
    }
    pub fn set_mask_input(&self, name: &str, picture: &Pixmap) -> Result<()> {
        let mut rectangles = Vec::new();
        for y in 0..picture.height() {
            let mut start = None;
            for x in 0..=picture.width() {
                let opaque = x < picture.width()
                    && picture.data()[((y * picture.width() + x) * 4 + 3) as usize] > 0;
                if opaque && start.is_none() {
                    start = Some(x);
                } else if !opaque {
                    if let Some(left) = start.take() {
                        rectangles.push(x11rb::protocol::xproto::Rectangle {
                            x: left as i16,
                            y: y as i16,
                            width: (x - left) as u16,
                            height: 1,
                        });
                    }
                }
            }
        }
        self.renderer.set_input(name, &rectangles)?;
        if self.cursors.id != 0 {
            self.renderer.set_cursor(name, self.cursors.id)?;
        }
        Ok(())
    }
    fn animation_active(&self) -> bool {
        let cozy = matches!(self.home.mode, Mode::Cozy(_));
        let playing = matches!(self.home.mode, Mode::Play(_));
        if self.spider_cache.carries_companion
            || self.renderer.mapped("bee")
            || (self.renderer.mapped("spider") && !self.spider_cache.settled)
        {
            return true;
        }
        if playing || self.home.pending.is_some() {
            return true;
        }
        let glow = self.home.rest_visible
            && self.home.resting
            && b(&self.options, "rest_glow")
            && !cozy
            && !self.mansion_mode();
        glow
    }

    fn wait_for_activity(&self, timeout: Duration) {
        let mut descriptors = [
            libc::pollfd {
                fd: self.wake.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.listener.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.x11.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.renderer.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let millis = timeout.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32;
        unsafe {
            let _ = libc::poll(descriptors.as_mut_ptr(), descriptors.len() as _, millis);
        }
    }

    fn status(&self) -> Value {
        let layers=self.layers.iter().map(|(name,layer)|(name.clone(),json!({"window_id":self.renderer.window_id(name),"visible":self.renderer.mapped(name),"position":[layer.position.x,layer.position.y],"rendering":{"paint_events":layer.frames,"skipped_frames":layer.skipped,"uploaded_bytes":self.renderer.uploaded_bytes(name)}}))).collect::<serde_json::Map<_,_>>();
        json!({"pid":std::process::id(),"implementation":"rust","edition":mouse_friends_core::EDITION_NAME,"version":mouse_friends_core::VERSION,"visible":self.spider_cache.carries_companion || self.renderer.mapped("bee") || self.playback.active,"orbit_playback":{"active":self.playback.active,"window_id":self.playback.timed.as_ref().map(|orbit| orbit.window_id()),"error":self.playback.error},"reason":self.reason,"position":self.position.map(|p|[p.x,p.y]),"cursor_name":self.sample.as_ref().map(|s| s.name.as_ref()),"cursor_serial":self.sample.as_ref().map(|s|s.serial),"settings":self.options,"cursor_source":"kwin-native","position_source":"kwin-wayland","native_cursor":{"ready":self.sample.is_some(),"hidden":self.sample.as_ref().map(|s|s.hidden)},"platform":self.platform_state,"wayland_pointer":{"position":[self.point.x,self.point.y],"windows":self.windows.iter().map(Arc::as_ref).collect::<Vec<_>>(),"active_window_id":self.active_id},"game":self.game,"layers":layers,"resting_place":{"visible":self.home.rest_visible,"point":self.home.point.map(|p|[p.x,p.y]),"parked":self.home.resting,"message":self.home.message,"play":{"active":matches!(self.home.mode,Mode::Play(_))},"cozy":{"active":matches!(self.home.mode,Mode::Cozy(_))},"mansion":{"version":2,"visible":self.home.visible,"bay":self.home.bay,"room":self.home.room,"state":self.home.state,"capture_error":self.home.capture_error}},"error":self.error,"theme_error":self.theme_error})
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.stop_mode(false);
        for name in [
            "bee",
            "spider",
            "mansion-pointer",
            "mansion",
            "rest",
            "play",
        ] {
            let _ = self.renderer.hide(name);
        }
        let _ = self.desktop.call(json!({"op":"release"}));
        if self.spider_applied && theme::current() == theme::NAME {
            let _ = theme::apply(&self.previous_theme);
        }
        if self.save_pending.is_some() {
            let _ = settings::save(&self.config, self.options.as_object().unwrap());
        }
        if let Some(tray) = &self.tray {
            tray.shutdown();
        }
        let _ = fs::remove_file(&self.socket_path);
        let _ = fs::remove_file(&self.state_path);
    }
}
fn send_cli(op: &str) -> Result<()> {
    ensure!(
        Command::new("systemctl")
            .args(["--user", "start", paths::SERVICE])
            .status()?
            .success(),
        "Could not start companion service"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(mut stream) = UnixStream::connect(paths::socket()?) {
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            writeln!(stream, "{op}")?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line)?;
            ensure!(line.starts_with("ok"), "{}", line.trim());
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "Could not reach companion service"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
fn help() {
    println!(
        "Mouse Friends — animated cursor companions\n\nUsage: mouse-friends [COMMAND]\n\n  settings       Open Settings (the default)\n  rest-settings  Open the resting-place settings\n  start          Start the user service\n  stop           Stop and restore your normal pointer\n  restart        Restart the service\n  status         Show service status\n  park           Settle into the resting place\n  play           Toggle play mode\n  cozy           Toggle cozy mode\n  --version      Show version\n  --help         Show this help"
    );
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if matches!(
        args.get(1).map(String::as_str),
        Some("--version" | "-V" | "version")
    ) {
        println!(
            "Mouse Friends {} · {}",
            mouse_friends_core::VERSION,
            mouse_friends_core::EDITION_NAME
        );
        return Ok(());
    }
    match args.get(1).map(String::as_str).unwrap_or("settings") {
        "--help" | "-h" | "help" => {
            help();
            return Ok(());
        }
        action @ ("start" | "stop" | "restart" | "status") => {
            let status = Command::new("systemctl")
                .args(["--user", action, paths::SERVICE])
                .status()?;
            std::process::exit(status.code().unwrap_or(1));
        }
        "customize" | "--settings" => return send_cli("settings"),
        "--rest-settings" => return send_cli("rest-settings"),
        "--park" => return send_cli("park"),
        action @ ("settings" | "rest-settings" | "park" | "play" | "cozy") => {
            return send_cli(action);
        }
        "--daemon" => {}
        other => anyhow::bail!("Unknown command '{other}'. See mouse-friends --help."),
    }
    ensure!(
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        "Mouse Friends requires a KDE Plasma Wayland session with XWayland"
    );
    if Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "bee-cursor.service"])
        .status()?
        .success()
    {
        anyhow::bail!(
            "Bee Cursor Experimental is active. Stop it manually before starting Mouse Friends."
        );
    }
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(paths::state()?.with_extension("lock"))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Ok(());
    }
    let quit = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, quit.clone())?;
    }
    let mut app = App::new()?;
    while !quit.load(Ordering::Relaxed) && !app.quit {
        let idle_before = !app.animation_active();
        if idle_before {
            // Arm before draining the producer queues in tick. An event posted
            // during that tick stays readable in poll until the next iteration.
            app.wake.drain();
            app.wake.arm();
        }
        let frame = Instant::now();
        app.tick()?;
        if idle_before && !app.animation_active() {
            // The compositor lease expires after 1.5 s. Window/input events wake
            // us immediately; retain the shorter home scan and settings deadlines.
            let limit =
                if app.playback.active && app.home.key.is_empty() && app.save_pending.is_none() {
                    Duration::from_millis(650)
                } else {
                    Duration::from_millis(100)
                };
            let timeout = limit.saturating_sub(frame.elapsed());
            let timeout = app.playback.refill_at.map_or(timeout, |due| {
                timeout.min(due.saturating_duration_since(Instant::now()))
            });
            app.wait_for_activity(timeout);
        } else {
            if idle_before {
                app.wake.disarm();
            }
            std::thread::sleep(app.x11.interval(app.point).saturating_sub(frame.elapsed()));
        }
    }
    Ok(())
}
