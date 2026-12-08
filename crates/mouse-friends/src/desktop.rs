use anyhow::{Context, Result, ensure};
use mouse_friends_core::{
    detection::{Bay, Frame},
    geometry::Rect,
    image::Image,
    motion::Point,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    os::fd::{AsFd, AsRawFd, FromRawFd, RawFd},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator},
    message::Type,
};

const OBJECT: &str = "/MouseFriendsPlatform";
const SERVICE: &str = "local.MouseFriends.Platform";
#[derive(Clone, Debug)]
pub struct Sample {
    pub image: Arc<Image>,
    pub native: Arc<OnceLock<Option<mouse_friends_art::canvas::Pixmap>>>,
    /// Alpha-weighted visual center, computed once per compositor sample.
    pub center: Point,
    pub opaque: bool,
    pub hotspot: Point,
    pub name: Arc<str>,
    pub serial: u64,
    pub software_head: bool,
    pub hidden: bool,
}

impl Sample {
    pub fn native_pixmap(&self) -> Option<&mouse_friends_art::canvas::Pixmap> {
        self.native
            .get_or_init(|| mouse_friends_art::native_image(&self.image))
            .as_ref()
    }
}

pub fn visual_metrics(image: &Image) -> (Point, bool) {
    if image.width == 0 {
        return (Point::default(), false);
    }
    let (mut weight, mut x_sum, mut y_sum) = (0_u64, 0_u64, 0_u64);
    let mut opaque = false;
    for (y, row) in image.pixels.chunks_exact(image.width as usize).enumerate() {
        let mut row_weight = 0_u64;
        for (x, pixel) in row.iter().enumerate() {
            let alpha = u64::from(pixel >> 24);
            opaque |= alpha != 0;
            if alpha > 100 {
                row_weight += alpha;
                x_sum += x as u64 * alpha;
            }
        }
        weight += row_weight;
        y_sum += y as u64 * row_weight;
    }
    let center = if weight == 0 {
        Point::default()
    } else {
        Point::new(x_sum as f64 / weight as f64, y_sum as f64 / weight as f64)
    };
    (center, opaque)
}
#[derive(Debug)]
pub enum Event {
    Metadata(Value),
    Cursor(Sample),
    Error(String),
}

/// A process-local event counter used to wake the idle scheduler. The fd is
/// non-blocking so notifications remain safe from worker and D-Bus threads.
#[derive(Clone)]
pub struct Wake(Arc<WakeInner>);

struct WakeInner {
    fd: RawFd,
    armed: AtomicBool,
}

impl Wake {
    pub fn new() -> Result<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        ensure!(
            fd >= 0,
            "Could not create idle wake event: {}",
            std::io::Error::last_os_error()
        );
        Ok(Self(Arc::new(WakeInner {
            fd,
            armed: AtomicBool::new(false),
        })))
    }

    pub fn fd(&self) -> RawFd {
        self.0.fd
    }

    pub fn notify(&self) {
        if !self.0.armed.swap(false, Ordering::AcqRel) {
            return;
        }
        let value = 1_u64;
        unsafe {
            let _ = libc::write(
                self.0.fd,
                (&value as *const u64).cast::<libc::c_void>(),
                std::mem::size_of::<u64>(),
            );
        }
    }

    pub fn drain(&self) {
        let mut value = 0_u64;
        loop {
            let result = unsafe {
                libc::read(
                    self.0.fd,
                    (&mut value as *mut u64).cast::<libc::c_void>(),
                    std::mem::size_of::<u64>(),
                )
            };
            if result != std::mem::size_of::<u64>() as isize {
                break;
            }
        }
    }

    pub fn disarm(&self) {
        self.0.armed.store(false, Ordering::Release);
    }

    pub fn arm(&self) {
        self.0.armed.store(true, Ordering::Release);
    }
}

impl Drop for WakeInner {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.fd);
        }
    }
}

pub struct Desktop {
    connection: Connection,
    pub events: Receiver<Event>,
    sender: Sender<Value>,
    owned: bool,
}
fn relative(path: &Path, base: &Path) -> String {
    let a: Vec<_> = path.components().collect();
    let b: Vec<_> = base.components().collect();
    let common = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let mut result = PathBuf::new();
    for _ in common..b.len() {
        result.push("..");
    }
    for item in &a[common..] {
        result.push(item.as_os_str());
    }
    result.to_string_lossy().into_owned()
}
fn request(connection: &Connection, value: &Value) -> Result<Value> {
    let reply = connection.call_method(
        Some(SERVICE),
        OBJECT,
        Some(SERVICE),
        "request",
        &(value.to_string(),),
    )?;
    let text: String = reply.body().deserialize()?;
    let response: Value = serde_json::from_str(&text)?;
    ensure!(
        response["ok"] == true,
        "{}",
        response["error"].as_str().unwrap_or("KDE request failed")
    );
    Ok(response)
}
impl Desktop {
    pub fn new(root: &Path, wake: Wake) -> Result<Self> {
        let connection = zbus::blocking::connection::Builder::session()?
            .method_timeout(Duration::from_secs(2))
            .build()?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SERVICE)?
            .path(OBJECT)?
            .build();
        let iterator = MessageIterator::for_match_rule(rule, &connection, Some(1024))?;
        let (tx, events) = mpsc::channel();
        let event_sender = tx.clone();
        let event_wake = wake.clone();
        thread::spawn(move || {
            for message in iterator {
                let event = (|| -> Result<Event> {
                    let message = message?;
                    match message.header().member().map(|m| m.as_str()) {
                        Some("changed") => {
                            let body = message.body();
                            let text: &str = body.deserialize()?;
                            Ok(Event::Metadata(serde_json::from_str(text)?))
                        }
                        Some("cursor") => {
                            let body = message.body();
                            let (bytes, text): (&[u8], &str) = body.deserialize()?;
                            let meta: Value = serde_json::from_str(text)?;
                            let width = meta["width"].as_u64().unwrap_or(0) as u32;
                            let height = meta["height"].as_u64().unwrap_or(0) as u32;
                            ensure!(
                                width <= 1024
                                    && height <= 1024
                                    && bytes.len() == width as usize * height as usize * 4,
                                "Invalid compositor cursor image"
                            );
                            let image = Image {
                                width,
                                height,
                                pixels: bytes
                                    .chunks_exact(4)
                                    .map(|p| u32::from_le_bytes(p.try_into().unwrap()))
                                    .collect(),
                            };
                            let (center, opaque) = visual_metrics(&image);
                            Ok(Event::Cursor(Sample {
                                center,
                                opaque,
                                image: Arc::new(image),
                                native: Arc::default(),
                                hotspot: Point::new(
                                    meta["xhot"].as_f64().unwrap_or(0.),
                                    meta["yhot"].as_f64().unwrap_or(0.),
                                ),
                                name: Arc::from(meta["name"].as_str().unwrap_or("")),
                                serial: meta["serial"].as_u64().unwrap_or(0),
                                software_head: meta["software_head"].as_bool().unwrap_or(false),
                                hidden: meta["hidden"].as_bool().unwrap_or(false),
                            }))
                        }
                        _ => anyhow::bail!("Unknown platform signal"),
                    }
                })();
                let sent = event_sender.send(event.unwrap_or_else(|e| Event::Error(e.to_string())));
                event_wake.notify();
                if sent.is_err() {
                    break;
                }
            }
        });
        let name_has_owner = |name: &str| -> Result<bool> {
            Ok(connection
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    "NameHasOwner",
                    &(name,),
                )?
                .body()
                .deserialize()?)
        };
        ensure!(
            !name_has_owner("local.BeeCursor.Platform")?,
            "The experimental Bee Cursor plugin is active. Stop Bee Cursor before starting Mouse Friends."
        );
        let registered = name_has_owner(SERVICE)?;
        let mut desktop = Self {
            connection,
            events,
            sender: mpsc::channel().0,
            owned: false,
        };
        if !registered {
            let plugin = root.join("mouse_friends_platform.so");
            ensure!(
                plugin.exists(),
                "Missing {}. Run ./build.sh or scripts/install.sh.",
                plugin.display()
            );
            let base = std::env::var_os("MOUSE_FRIENDS_KWIN_PLUGIN_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/usr/lib/qt6/plugins/kwin/plugins"));
            let path = relative(&plugin, &base);
            let loaded: bool = desktop
                .connection
                .call_method(
                    Some("org.kde.KWin"),
                    "/Plugins",
                    Some("org.kde.KWin.Plugins"),
                    "LoadPlugin",
                    &(path,),
                )?
                .body()
                .deserialize()?;
            ensure!(loaded, "KDE could not load the Rust platform module");
            desktop.owned = true;
        }
        let (sender, queue) = mpsc::channel::<Value>();
        let worker = desktop.connection.clone();
        let worker_wake = wake;
        desktop.sender = sender;
        thread::spawn(move || {
            while let Ok(value) = queue.recv() {
                if let Err(error) = request(&worker, &value) {
                    let _ = tx.send(Event::Error(error.to_string()));
                    worker_wake.notify();
                }
            }
        });
        desktop.call(json!({"op":"refresh"}))?;
        Ok(desktop)
    }
    pub fn call(&self, value: Value) -> Result<Value> {
        request(&self.connection, &value)
    }
    pub fn send(&self, value: Value) {
        let _ = self.sender.send(value);
    }
    pub fn warp(&self, point: Point) {
        self.send(json!({"op":"warp","x":point.x.round_ties_even(),"y":point.y.round_ties_even()}));
    }
    pub fn watch(&self, active: bool, capture_escape: bool) {
        self.send(json!({"op":"watch-input","active":active,"capture_escape":capture_escape}));
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        let _ = self.call(json!({"op":"release"}));
        if self.owned {
            let _ = self.connection.call_method(
                Some("org.kde.KWin"),
                "/Plugins",
                Some("org.kde.KWin.Plugins"),
                "UnloadPlugin",
                &("mouse_friends_platform",),
            );
        }
        let _ = self.connection.clone().close();
    }
}

#[derive(Clone, Debug)]
pub struct Scan {
    pub key: String,
    pub area: Rect,
    pub bay: Option<Bay>,
}
pub struct ScanResult {
    pub key: String,
    pub bay: Option<Bay>,
    pub error: String,
}
pub struct Capture {
    pub jobs: Sender<Scan>,
    pub results: Receiver<ScanResult>,
}
impl Capture {
    pub fn new(wake: Wake) -> Self {
        let (tx, queue) = mpsc::channel::<Scan>();
        let (reply, results) = mpsc::channel();
        thread::spawn(move || {
            let connection = zbus::blocking::connection::Builder::session()
                .and_then(|b| b.method_timeout(Duration::from_millis(2500)).build());
            while let Ok(job) = queue.recv() {
                let result = (|| -> Result<Option<Bay>> {
                    let connection = connection
                        .as_ref()
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    if let Some([x, y, w, h]) = job.bay {
                        let strips = [
                            (x + 2, y + 12, 2, h.saturating_sub(70)),
                            (x + w - 4, y + 12, 2, h.saturating_sub(70)),
                            (x + 12, y + 2, w - 24, 2),
                            (x + 12, y + h - 4, w - 70, 2),
                        ];
                        for (index, (sx, sy, sw, sh)) in strips.into_iter().enumerate() {
                            let image = capture(
                                connection,
                                Rect::new(
                                    job.area.x + sx as f64,
                                    job.area.y + sy as f64,
                                    sw as f64,
                                    sh as f64,
                                ),
                            )?;
                            let (mut count, mut dark) = (0, 0);
                            for yy in (0..image.height).step_by(3) {
                                for xx in (0..image.width).step_by(3) {
                                    let i = yy * image.stride + xx * 4;
                                    let channels =
                                        [image.bytes[i], image.bytes[i + 1], image.bytes[i + 2]];
                                    let low = *channels.iter().min().unwrap();
                                    let high = *channels.iter().max().unwrap();
                                    count += 1;
                                    if high <= 8
                                        || (index == 1
                                            && low >= 32
                                            && high <= 180
                                            && high - low <= 2)
                                    {
                                        dark += 1;
                                    }
                                }
                            }
                            if count == 0 || dark as f64 / (count as f64) < 0.94 {
                                return Ok(None);
                            }
                        }
                        Ok(job.bay)
                    } else {
                        let image = capture(connection, job.area)?;
                        Ok(Frame {
                            width: image.width,
                            height: image.height,
                            stride: image.stride,
                            bytes: &image.bytes,
                        }
                        .detect())
                    }
                })();
                let (bay, error) = match result {
                    Ok(bay) => (bay, String::new()),
                    Err(error) => (None, error.to_string()),
                };
                if reply
                    .send(ScanResult {
                        key: job.key,
                        bay,
                        error,
                    })
                    .is_err()
                {
                    break;
                }
                wake.notify();
            }
        });
        Self { jobs: tx, results }
    }
}
struct Captured {
    width: usize,
    height: usize,
    stride: usize,
    bytes: Vec<u8>,
}
fn capture(connection: &Connection, area: Rect) -> Result<Captured> {
    let width = area.width.round() as u32;
    let height = area.height.round() as u32;
    ensure!(
        width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 64 * 1024 * 1024,
        "Invalid screenshot bounds"
    );
    let mut descriptors = [0; 2];
    ensure!(
        unsafe { libc::pipe2(descriptors.as_mut_ptr(), libc::O_CLOEXEC) } == 0,
        "Could not create capture pipe"
    );
    let mut read = unsafe { File::from_raw_fd(descriptors[0]) };
    let write = unsafe { File::from_raw_fd(descriptors[1]) };
    let reader = thread::spawn(move || -> Result<Vec<u8>> {
        // KWin returns four bytes per pixel for the supported screenshot formats.
        // Reserving once avoids expanding and copying a monitor-sized buffer.
        let mut bytes = Vec::with_capacity(width as usize * height as usize * 4);
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut chunk = [0_u8; 65536];
        loop {
            ensure!(Instant::now() < deadline, "Screenshot pipe timed out");
            let mut poll = libc::pollfd {
                fd: read.as_raw_fd(),
                events: libc::POLLIN | libc::POLLHUP,
                revents: 0,
            };
            if unsafe { libc::poll(&mut poll, 1, 100) } <= 0 {
                continue;
            }
            let n = read.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n]);
            ensure!(
                bytes.len() <= 256 * 1024 * 1024,
                "Screenshot buffer too large"
            );
        }
        Ok(bytes)
    });
    let options: HashMap<&str, zbus::zvariant::Value<'_>> = [
        ("native-resolution", false.into()),
        ("include-cursor", false.into()),
        ("include-decoration", false.into()),
    ]
    .into_iter()
    .collect();
    let reply = connection.call_method(
        Some("org.kde.KWin.ScreenShot2"),
        "/org/kde/KWin/ScreenShot2",
        Some("org.kde.KWin.ScreenShot2"),
        "CaptureArea",
        &(
            area.x.round() as i32,
            area.y.round() as i32,
            width,
            height,
            options,
            zbus::zvariant::Fd::from(write.as_fd()),
        ),
    );
    drop(write);
    let metadata: HashMap<String, zbus::zvariant::OwnedValue> = reply?.body().deserialize()?;
    let get = |key: &str| -> Result<u32> {
        u32::try_from(metadata.get(key).context("Screenshot metadata missing")?).map_err(Into::into)
    };
    let (w, h, stride, format) = (
        get("width")? as usize,
        get("height")? as usize,
        get("stride")? as usize,
        get("format")?,
    );
    ensure!(
        w == width as usize && h == height as usize && stride >= w * 4,
        "Invalid screenshot dimensions"
    );
    let mut bytes = reader
        .join()
        .map_err(|_| anyhow::anyhow!("Screenshot worker failed"))??;
    ensure!(bytes.len() == stride * h, "Incomplete screenshot");
    if [16, 17, 18].contains(&format) {
        for y in 0..h {
            for x in 0..w {
                bytes.swap(y * stride + x * 4, y * stride + x * 4 + 2);
            }
        }
    } else {
        ensure!(
            [4, 5, 6].contains(&format),
            "Unsupported screenshot format {format}"
        );
    }
    Ok(Captured {
        width: w,
        height: h,
        stride,
        bytes,
    })
}
