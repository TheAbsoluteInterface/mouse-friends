//! All companion behavior in this plugin is Rust; bindings only dispatch Qt.
mod bindings;
use bindings::*;
use mouse_friends_core::{image::Image, motion::Point};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SERVICE: &CStr = c"local.MouseFriends.Platform";
const OBJECT: &CStr = c"/MouseFriendsPlatform";
struct Host {
    state: RefCell<State>,
    pending: Cell<u8>,
    applying: Cell<bool>,
}
struct Head {
    requested: bool,
    desired: Option<f64>,
    original: u64,
    source: u64,
    active: bool,
    eligible: bool,
    base: Image,
    hotspot: Point,
    base_heading: f64,
    frames: HashMap<usize, Rc<Raster>>,
    physical_size: (u32, u32),
    verified: Instant,
    index: usize,
    canvas: u32,
    directory: PathBuf,
    generation: u64,
}
impl Default for Head {
    fn default() -> Self {
        let root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            requested: false,
            desired: None,
            original: 0,
            source: 0,
            active: false,
            eligible: false,
            base: Image::default(),
            hotspot: Point::default(),
            base_heading: 0.,
            frames: HashMap::new(),
            physical_size: (0, 0),
            verified: Instant::now(),
            index: 0,
            canvas: 0,
            directory: root.join(format!("mouse-friends-head-{}-{nonce}", std::process::id())),
            generation: 0,
        }
    }
}
struct Glide {
    enabled: bool,
    response_ms: i32,
    pending: bool,
    target: Point,
    stage: Point,
    last_device: u64,
    last_frame: Instant,
    stamp_anchor: Instant,
    stamp: u64,
    devices: HashSet<u64>,
}
impl Default for Glide {
    fn default() -> Self {
        Self {
            enabled: false,
            response_ms: 70,
            pending: false,
            target: position(),
            stage: position(),
            last_device: 0,
            last_frame: Instant::now(),
            stamp_anchor: Instant::now(),
            stamp: 0,
            devices: HashSet::new(),
        }
    }
}
struct State {
    context: *mut c_void,
    registered: bool,
    closed: bool,
    head: Head,
    glide: Glide,
    lease: Instant,
    hidden_owned: bool,
    watch_input: bool,
    capture_escape: bool,
    escape_down: bool,
    last_state: String,
    last_position: Option<Point>,
    last_cursor: Option<(Rc<Raster>, bool, bool, (u32, u32))>,
    serial: u64,
    last_windows: Value,
}
impl State {
    fn new(context: *mut c_void) -> Self {
        Self {
            context,
            registered: false,
            closed: false,
            head: Head::default(),
            glide: Glide::default(),
            lease: Instant::now(),
            hidden_owned: false,
            watch_input: false,
            capture_escape: false,
            escape_down: false,
            last_state: String::new(),
            last_position: None,
            last_cursor: None,
            serial: 0,
            last_windows: Value::Null,
        }
    }
    fn emit(&self, value: Value) {
        if self.registered {
            if let Ok(text) = CString::new(value.to_string()) {
                unsafe { bee_bind_emit(self.context, text.as_ptr()) };
            }
        }
    }
    fn publish_position(&mut self) {
        let point = position();
        if self.last_position == Some(point) {
            return;
        }
        self.last_position = Some(point);
        self.emit(json!({"event":"position","x":point.x,"y":point.y}));
    }
    fn publish_windows(&mut self) {
        let mut windows = windows(self.context);
        let mut active = Value::Null;
        for window in &mut windows {
            let identity = format!(
                "{} {} {}",
                window["resource_class"].as_str().unwrap_or(""),
                window["resource_name"].as_str().unwrap_or(""),
                window["desktop_file_name"].as_str().unwrap_or("")
            )
            .to_lowercase();
            window["firefox"] = json!(identity.contains("firefox") || identity.contains("mozilla"));
            if window["active"] == true {
                active = window.clone();
            }
        }
        windows.retain(|window| window["firefox"] == true || window["active"] == true);
        let value = json!({"event":"windows","active":active,"windows":windows});
        if value != self.last_windows {
            self.last_windows = value.clone();
            self.emit(value);
        }
    }
    fn publish_state(&mut self) {
        let p = position();
        let state = json!({"event":"state","version":env!("CARGO_PKG_VERSION"),"locked":unsafe{bee_bind_locked()},
            "head":{"enabled":self.head.requested,"active":self.head.active,"arrow":self.head.eligible,"rotation_degrees":self.head.index*3,"heading":self.head.desired,"generation":self.head.generation,"canvas_size":self.head.canvas,"render_path":"overlay","native_pixels_transparent":true},
            "motion":{"enabled":self.glide.enabled,"pending":self.glide.pending,"target_x":self.glide.target.x,"target_y":self.glide.target.y,"actual_x":p.x,"actual_y":p.y,"response_ms":self.glide.response_ms,"devices":self.glide.devices.len()},"hidden_owned":self.hidden_owned});
        let text = state.to_string();
        if text != self.last_state {
            if self.registered {
                let message = CString::new(text.as_str()).unwrap();
                unsafe { bee_bind_emit(self.context, message.as_ptr()) };
            }
            self.last_state = text;
        }
    }
    fn restore_head(&mut self) {
        if self.head.source != 0 && unsafe { bee_bind_current_source() } == self.head.source {
            unsafe { bee_bind_source_set(self.context, self.head.original) };
        }
        self.head.active = false;
    }
    fn head_is_arrow(&self, image: &Raster) -> bool {
        if ["default", "left_ptr", "arrow", "top_left_arrow"].contains(&image.name.as_str()) {
            return true;
        }
        for index in 0..64 {
            let Some(theme) = read_theme(self.context, index) else {
                break;
            };
            if theme.hotspot != image.hotspot {
                continue;
            }
            let scaled = if theme.image.width != image.image.width
                || theme.image.height != image.image.height
            {
                bindings::scale(&theme.image, image.image.width, image.image.height)
            } else {
                theme.image
            };
            if scaled
                .pixels
                .iter()
                .zip(&image.image.pixels)
                .all(|(a, b)| a >> 24 == b >> 24)
            {
                return true;
            }
        }
        false
    }
    fn make_head_source(&mut self, image: &Raster) -> Result<(), String> {
        let (mut weight, mut x, mut y, mut radius) = (0., 0., 0., 0_f64);
        for (index, pixel) in image.image.pixels.iter().enumerate() {
            let px = (index as u32 % image.image.width) as f64;
            let py = (index as u32 / image.image.width) as f64;
            let alpha = pixel >> 24;
            if alpha > 0 {
                radius = radius.max((Point::new(px, py) - image.hotspot).length());
            }
            if alpha > 100 {
                weight += alpha as f64;
                x += px * alpha as f64;
                y += py * alpha as f64;
            }
        }
        if weight == 0. {
            return Err("Arrow has no visible body".into());
        }
        self.head.base_heading = (image.hotspot.y - y / weight).atan2(image.hotspot.x - x / weight);
        let canvas = (2. * (radius + 3.).ceil()).max(32.) as u32;
        let canvas = canvas.next_power_of_two();
        if self.head.source == 0 || canvas != self.head.canvas {
            self.head.generation += 1;
            let name = format!("MouseFriendsVelocity{}", self.head.generation);
            let directory = self.head.directory.join(&name).join("cursors");
            std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let mut data = Vec::new();
            for value in [
                0x72756358,
                16,
                0x10000,
                1,
                0xfffd0002,
                32,
                28,
                36,
                0xfffd0002,
                32,
                1,
                canvas,
                canvas,
                canvas / 2,
                canvas / 2,
                0,
            ] {
                data.extend_from_slice(&value.to_le_bytes());
            }
            data.resize(data.len() + (canvas * canvas * 4) as usize, 0);
            std::fs::write(directory.join("bee-software-head"), data).map_err(|e| e.to_string())?;
            let root = CString::new(self.head.directory.to_string_lossy().as_bytes()).unwrap();
            let name = CString::new(name).unwrap();
            let source = unsafe {
                bee_bind_shape_new(
                    self.context,
                    root.as_ptr(),
                    name.as_ptr(),
                    c"bee-software-head".as_ptr(),
                )
            };
            if source == 0 {
                return Err("KDE could not create the cursor source".into());
            }
            self.head.source = source;
            self.head.canvas = canvas;
        }
        self.head.base = image.image.clone();
        self.head.hotspot = image.hotspot;
        self.head.frames.clear();
        Ok(())
    }
    fn select_rotation(&mut self, heading: f64) {
        let index = (((heading - self.head.base_heading)
            .rem_euclid(std::f64::consts::TAU)
            .to_degrees()
            / 3.)
            .round() as usize)
            % 120;
        if !self.head.frames.contains_key(&index) {
            let mut frame = rotate(&self.head.base, self.head.hotspot, (index * 3) as f64);
            frame.hotspot = Point::new(
                frame
                    .hotspot
                    .x
                    .round()
                    .clamp(0., (frame.image.width - 1) as f64),
                frame
                    .hotspot
                    .y
                    .round()
                    .clamp(0., (frame.image.height - 1) as f64),
            );
            frame.source = self.head.source;
            frame.kind = 1;
            frame.name = format!(
                "bee-head-{index}-{}-{}-{}-{}",
                frame.image.width,
                frame.image.height,
                frame.hotspot.x as i32,
                frame.hotspot.y as i32
            );
            self.head.frames.insert(index, Rc::new(frame));
        }
        self.head.index = index;
    }
    fn aim(&mut self, heading: f64) {
        self.head.desired = Some(heading);
        // Source change, hide and lock notifications already refresh the base.
        // Periodically recheck client-owned buffers as well.
        if self.head.active
            && self.head.verified.elapsed() < Duration::from_millis(120)
            && unsafe {
                bee_bind_current_source() == self.head.source
                    && !bee_bind_hidden()
                    && !bee_bind_locked()
                    && !bee_bind_constrained()
            }
        {
            let last = self.head.index;
            self.select_rotation(heading);
            if self.head.index != last {
                let sample = self.head.frames[&self.head.index].clone();
                self.publish_raster(sample, self.head.physical_size);
            }
            self.publish_state();
        } else {
            self.refresh_cursor();
        }
    }
    fn refresh_cursor(&mut self) {
        self.head.verified = Instant::now();
        let current = read_cursor(self.context, 0);
        if current.source != self.head.source && current.source != self.head.original {
            self.head.original = current.source;
            unsafe { bee_bind_source_watch(self.context, current.source) };
        }
        let original = if current.source == self.head.source && self.head.source != 0 {
            read_cursor(self.context, self.head.original)
        } else {
            current.clone()
        };
        self.head.eligible = original.image.valid()
            && !original.blank
            && original.image.width <= 128
            && original.image.height <= 128
            && self.head_is_arrow(&original);
        let visible =
            !unsafe { bee_bind_hidden() } && !original.blank && !unsafe { bee_bind_locked() };
        let desired = self.head.desired;
        if !self.head.requested
            || desired.is_none()
            || !self.head.eligible
            || !visible
            || unsafe { bee_bind_constrained() }
        {
            self.restore_head();
        } else {
            let changed = self.head.base.width != original.image.width
                || self.head.base.height != original.image.height
                || self.head.base.pixels != original.image.pixels
                || self.head.hotspot != original.hotspot;
            if changed && self.make_head_source(&original).is_err() {
                self.restore_head();
                self.publish_cursor();
                return;
            }
            self.select_rotation(desired.unwrap());
            if current.source != self.head.source {
                unsafe { bee_bind_source_set(self.context, self.head.source) };
            }
            self.head.active = true;
        }
        self.publish_cursor();
        self.publish_state();
    }
    fn publish_cursor(&mut self) {
        let raw = read_cursor(self.context, 0);
        let size = (raw.image.width, raw.image.height);
        let sample = if self.head.active && raw.source == self.head.source {
            self.head.physical_size = size;
            self.head
                .frames
                .get(&self.head.index)
                .cloned()
                .unwrap_or_else(|| Rc::new(raw))
        } else {
            Rc::new(raw)
        };
        self.publish_raster(sample, size);
    }
    fn publish_raster(&mut self, sample: Rc<Raster>, physical: (u32, u32)) {
        let hidden = unsafe { bee_bind_hidden() } || sample.blank || unsafe { bee_bind_locked() };
        if self
            .last_cursor
            .as_ref()
            .is_some_and(|(last, was_hidden, was_head, size)| {
                *was_hidden == hidden
                    && *was_head == self.head.active
                    && *size == physical
                    && (Rc::ptr_eq(last, &sample)
                        || (last.image.width == sample.image.width
                            && last.image.height == sample.image.height
                            && last.hotspot == sample.hotspot
                            && last.name == sample.name
                            && last.image.pixels == sample.image.pixels))
            })
        {
            return;
        }
        self.serial += 1;
        let metadata = json!({"width":sample.image.width,"height":sample.image.height,"xhot":sample.hotspot.x.round(),"yhot":sample.hotspot.y.round(),"hidden":hidden,
            "name":sample.name,"serial":self.serial,"software_head":self.head.active,"physical_size":[physical.0,physical.1]});
        let text = CString::new(metadata.to_string()).unwrap();
        #[cfg(target_endian = "little")]
        let bytes = bytemuck::cast_slice::<u32, u8>(&sample.image.pixels);
        #[cfg(target_endian = "big")]
        let converted: Vec<_> = sample
            .image
            .pixels
            .iter()
            .flat_map(|p| p.to_le_bytes())
            .collect();
        #[cfg(target_endian = "big")]
        let bytes = converted.as_slice();
        unsafe {
            bee_bind_emit_cursor(self.context, bytes.as_ptr(), bytes.len(), text.as_ptr());
        }
        self.last_cursor = Some((sample, hidden, self.head.active, physical));
    }
    fn settle(&mut self) {
        self.glide.pending = false;
        self.glide.last_device = 0;
        self.glide.target = position();
        self.glide.stage = self.glide.target;
        unsafe { bee_bind_timer(self.context, 100, 8, false, false) };
        self.publish_state();
    }
    fn attach_devices(&mut self) {
        for (id, name, pointer) in devices(self.context) {
            if pointer
                && !name.contains("FakeInput")
                && self.glide.enabled
                && !self.glide.devices.contains(&id)
                && unsafe { bee_bind_intercept(self.context, id, true) }
            {
                self.glide.devices.insert(id);
            }
        }
    }
    fn configure_motion(&mut self, requested: bool, response: i32) {
        self.glide.response_ms = response.clamp(0, 180);
        let enabled = requested && self.glide.response_ms > 0;
        if enabled != self.glide.enabled {
            self.glide.enabled = enabled;
            self.settle();
            if enabled {
                self.attach_devices();
            } else {
                for id in self.glide.devices.drain() {
                    unsafe { bee_bind_intercept(self.context, id, false) };
                }
            }
        }
        self.publish_state();
    }
    fn release(&mut self) {
        self.head.requested = false;
        self.head.desired = None;
        self.restore_head();
        self.configure_motion(false, self.glide.response_ms);
        if self.hidden_owned {
            unsafe { bee_bind_hide(false) };
            self.hidden_owned = false;
        }
        self.watch_input = false;
        self.capture_escape = false;
        unsafe {
            bee_bind_shortcut(
                self.context,
                c"Mouse Friends resting place".as_ptr(),
                c"".as_ptr(),
            )
        };
    }
    fn request(&mut self, request: Value) -> Value {
        let op = request["op"].as_str().unwrap_or("");
        self.lease = Instant::now();
        match op {
            "pulse" => {}
            "refresh" => {
                self.last_cursor = None;
                self.last_position = None;
                self.last_state.clear();
                self.last_windows = Value::Null;
                self.refresh_cursor();
                self.publish_position();
                self.publish_windows();
            }
            "configure" => {
                self.head.requested = request["head"].as_bool().unwrap_or(false);
                if !self.head.requested {
                    self.head.desired = None;
                }
                self.configure_motion(
                    request["motion"].as_bool().unwrap_or(false),
                    request["response_ms"].as_i64().unwrap_or(70) as i32,
                );
                self.refresh_cursor();
            }
            "aim" => {
                if let Some(angle) = request["heading"].as_f64().filter(|v| v.is_finite()) {
                    self.aim(angle);
                }
            }
            "warp" => {
                let point = Point::new(
                    request["x"].as_f64().unwrap_or(f64::NAN),
                    request["y"].as_f64().unwrap_or(f64::NAN),
                );
                if !point.x.is_finite()
                    || !point.y.is_finite()
                    || point.x.abs() > 100000.
                    || point.y.abs() > 100000.
                    || unsafe { bee_bind_locked() }
                {
                    return json!({"ok":false,"error":"Invalid pointer target"});
                }
                unsafe { bee_bind_warp(point.x, point.y) };
                self.settle();
                self.publish_position();
            }
            "activate" => {
                let id = request["handle"].as_u64().unwrap_or(0);
                if unsafe { bee_bind_locked() }
                    || !unsafe { bee_bind_window_activate(self.context, id) }
                {
                    return json!({"ok":false,"error":"Window no longer available"});
                }
            }
            "hide" => {
                let hidden = request["hidden"].as_bool().unwrap_or(false);
                if self.hidden_owned != hidden {
                    unsafe { bee_bind_hide(hidden) };
                    self.hidden_owned = hidden;
                }
            }
            "watch-input" => {
                self.watch_input = request["active"].as_bool().unwrap_or(false);
                self.capture_escape = request["capture_escape"].as_bool().unwrap_or(false);
            }
            "activate-settings" => {
                if !unsafe { bee_bind_locked() } {
                    if let Some(window) = windows(self.context).into_iter().find(|w| {
                        w["title"] == "Customize your bee"
                            || w["resource_class"]
                                .as_str()
                                .is_some_and(|class| class.contains("local.mouse-friends"))
                    }) {
                        unsafe {
                            bee_bind_window_activate(
                                self.context,
                                window["handle"].as_u64().unwrap_or(0),
                            )
                        };
                    }
                }
            }
            "shortcut" => {
                let sequence = request["shortcut"].as_str().unwrap_or("");
                if !sequence.is_empty() {
                    let parts: Vec<_> = sequence
                        .split('+')
                        .map(|p| p.trim().to_ascii_lowercase())
                        .collect();
                    let modified = parts
                        .iter()
                        .any(|p| ["ctrl", "control", "alt", "meta", "super"].contains(&p.as_str()));
                    let key = parts.last().is_some_and(|p| {
                        !p.is_empty()
                            && !["ctrl", "control", "alt", "meta", "super", "shift"]
                                .contains(&p.as_str())
                    });
                    if !modified || !key || sequence.contains(',') {
                        return json!({"ok":false,"error":"Choose one shortcut including Ctrl, Alt, or Meta"});
                    }
                }
                let text =
                    CString::new(request["shortcut"].as_str().unwrap_or("")).unwrap_or_default();
                if !unsafe {
                    bee_bind_shortcut(
                        self.context,
                        c"Mouse Friends resting place".as_ptr(),
                        text.as_ptr(),
                    )
                } {
                    return json!({"ok":false,"error":"The shortcut is already in use"});
                }
            }
            "release" => self.release(),
            _ => return json!({"ok":false,"error":"Unknown platform request"}),
        }
        json!({"ok":true})
    }
}

fn guarded<T: Default>(call: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(call)).unwrap_or_default()
}
fn with_state<T: Default>(handle: *mut c_void, call: impl FnOnce(&mut State) -> T) -> T {
    if handle.is_null() {
        return T::default();
    }
    let host = unsafe { &*handle.cast::<Host>() };
    let Ok(mut state) = host.state.try_borrow_mut() else {
        return T::default();
    };
    let value = call(&mut state);
    drop(state);
    for _ in 0..4 {
        let pending = host.pending.replace(0);
        if pending == 0 {
            break;
        }
        if let Ok(mut state) = host.state.try_borrow_mut() {
            if pending & 1 != 0 {
                state.refresh_cursor();
            }
            if pending & 2 != 0 {
                state.publish_position();
                state.publish_state();
            }
        }
    }
    value
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_new(context: *mut c_void) -> *mut c_void {
    Box::into_raw(Box::new(Host {
        state: RefCell::new(State::new(context)),
        pending: Cell::new(0),
        applying: Cell::new(false),
    }))
    .cast()
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_start(handle: *mut c_void) {
    guarded(|| {
        with_state(handle, |state| {
            state.registered =
                unsafe { bee_bind_bus(state.context, true, SERVICE.as_ptr(), OBJECT.as_ptr()) };
            unsafe {
                bee_bind_timer(state.context, 101, 400, false, true);
                bee_bind_timer(state.context, 102, 120, false, true);
            }
            state.refresh_cursor();
            state.publish_position();
            state.publish_windows();
        })
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_free(handle: *mut c_void) {
    guarded(|| {
        if handle.is_null() {
            return;
        }
        let host = unsafe { Box::from_raw(handle.cast::<Host>()) };
        let mut state = host.state.borrow_mut();
        state.closed = true;
        state.release();
        if state.registered {
            unsafe { bee_bind_bus(state.context, false, SERVICE.as_ptr(), OBJECT.as_ptr()) };
        }
        let _ = std::fs::remove_dir_all(&state.head.directory);
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_event(handle: *mut c_void, kind: i32, id: u64, _x: f64, _y: f64) {
    guarded(|| {
        if handle.is_null() {
            return;
        }
        let host = unsafe { &*handle.cast::<Host>() };
        if host.state.try_borrow().is_err() {
            if kind == 1 {
                host.pending.set(host.pending.get() | 1);
            }
            if kind == 2 {
                host.pending.set(host.pending.get() | 2);
            }
            return;
        }
        with_state(handle, |state| {
            if state.closed {
                return;
            }
            match kind {
                1 => state.refresh_cursor(),
                2 => {
                    if !host.applying.get() {
                        state.settle();
                    }
                    state.publish_position();
                }
                3 => state.attach_devices(),
                4 => {
                    unsafe { bee_bind_intercept(state.context, id, false) };
                    state.glide.devices.remove(&id);
                    if state.glide.last_device == id {
                        state.settle();
                    }
                }
                5 | 6 => {
                    state.settle();
                    if state.watch_input {
                        state.emit(json!({"event":"input","kind":"button"}));
                    }
                }
                7 => state.emit(json!({"event":"shortcut"})),
                8 => {
                    if state.watch_input && id == 0 && !host.applying.get() {
                        state.emit(json!({"event":"input","kind":"motion"}));
                    }
                }
                100 => {
                    if !state.glide.enabled
                        || state.glide.last_device == 0
                        || unsafe { bee_bind_constrained() }
                    {
                        state.settle();
                        return;
                    }
                    let now = Instant::now();
                    let dt = (now - state.glide.last_frame)
                        .as_secs_f64()
                        .clamp(0.001, 0.04);
                    state.glide.last_frame = now;
                    let amount = -(-dt / (state.glide.response_ms as f64 / 2000.)).exp_m1();
                    let actual = position();
                    state.glide.stage = state.glide.stage.lerp(state.glide.target, amount);
                    let mut next = actual.lerp(state.glide.stage, amount);
                    if (state.glide.target - next).length() < 0.03
                        && (state.glide.target - state.glide.stage).length() < 0.03
                    {
                        next = state.glide.target;
                        state.glide.pending = false;
                        unsafe { bee_bind_timer(state.context, 100, 8, false, false) };
                    }
                    let delta = next - actual;
                    let stamp = state
                        .glide
                        .stamp
                        .saturating_add(state.glide.stamp_anchor.elapsed().as_micros() as u64);
                    host.applying.set(true);
                    unsafe {
                        bee_bind_motion(
                            state.context,
                            state.glide.last_device,
                            delta.x,
                            delta.y,
                            delta.x,
                            delta.y,
                            stamp,
                        )
                    };
                    host.applying.set(false);
                    state.publish_position();
                    state.publish_state();
                }
                101 => {
                    if state.lease.elapsed() > Duration::from_millis(1500) {
                        state.release();
                        state.refresh_cursor();
                    }
                }
                102 => state.publish_windows(),
                _ => {}
            }
        });
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_motion(
    handle: *mut c_void,
    device: u64,
    dx: f64,
    dy: f64,
    rx: f64,
    ry: f64,
    stamp: u64,
) -> bool {
    guarded(|| {
        if handle.is_null() {
            return false;
        }
        let host = unsafe { &*handle.cast::<Host>() };
        with_state(handle, |state| {
            if state.watch_input {
                state.emit(json!({"event":"input","kind":"motion"}));
            }
            state.glide.stamp = stamp;
            state.glide.stamp_anchor = Instant::now();
            if !state.glide.enabled || unsafe { bee_bind_constrained() } {
                state.settle();
                return false;
            }
            if unsafe { bee_bind_buttons() } != 0 {
                host.applying.set(true);
                unsafe {
                    bee_bind_motion(
                        state.context,
                        device,
                        dx * 0.9,
                        dy * 0.9,
                        rx * 0.9,
                        ry * 0.9,
                        stamp,
                    )
                };
                host.applying.set(false);
                state.settle();
                return true;
            }
            if !state.glide.pending {
                state.glide.target = position();
                state.glide.stage = state.glide.target;
                state.glide.last_frame = Instant::now();
                state.glide.pending = true;
                unsafe { bee_bind_timer(state.context, 100, 8, false, true) };
            }
            state.glide.target = state.glide.target + Point::new(dx * 0.9, dy * 0.9);
            state.glide.last_device = device;
            let output = output(state.glide.target);
            if output.width > 0. && output.height > 0. {
                state.glide.target.x = state.glide.target.x.clamp(output.x, output.right() - 1.);
                state.glide.target.y = state.glide.target.y.clamp(output.y, output.bottom() - 1.);
            }
            state.publish_state();
            true
        })
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_key(handle: *mut c_void, key: i32, pressed: bool) -> bool {
    guarded(|| {
        with_state(handle, |state| {
            if key != 0x01000000 {
                return false;
            }
            if pressed && state.watch_input {
                state.emit(json!({"event":"input","kind":"escape"}));
                state.escape_down = state.capture_escape;
            }
            let consume = if pressed {
                state.capture_escape && state.watch_input
            } else {
                state.escape_down
            };
            if !pressed {
                state.escape_down = false;
            }
            consume
        })
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_request(handle: *mut c_void, input: *const c_char) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if input.is_null() {
            return json!({"ok":false,"error":"Missing request"});
        }
        let text = unsafe { CStr::from_ptr(input) }.to_bytes();
        if text.len() > 65536 {
            return json!({"ok":false,"error":"Oversized request"});
        }
        match serde_json::from_slice(text) {
            Ok(request) => with_state(handle, |state| state.request(request)),
            Err(_) => json!({"ok":false,"error":"Invalid request"}),
        }
    }))
    .unwrap_or_else(|_| json!({"ok":false,"error":"Rust platform request failed"}));
    CString::new(result.to_string()).unwrap().into_raw()
}
#[unsafe(no_mangle)]
pub extern "C" fn bee_platform_string_free(text: *mut c_char) {
    if !text.is_null() {
        drop(unsafe { CString::from_raw(text) });
    }
}
