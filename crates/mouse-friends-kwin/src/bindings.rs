//! ABI declarations for KDE/Qt system-library bindings. GUI-thread use only.
use mouse_friends_core::{geometry::Rect, image::Image, motion::Point};
use std::ffi::{CStr, c_char, c_void};
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RawPoint {
    pub x: f64,
    pub y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RawRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[repr(C)]
pub struct RawRaster {
    pixels: *const u32,
    length: usize,
    width: u32,
    height: u32,
    xhot: f64,
    yhot: f64,
    name: *const c_char,
    source: u64,
    kind: i32,
    blank: bool,
}
#[repr(C)]
pub struct RawWindow {
    handle: u64,
    id: *const c_char,
    title: *const c_char,
    caption: *const c_char,
    class: *const c_char,
    name: *const c_char,
    file: *const c_char,
    pid: i64,
    frame: RawRect,
    client: RawRect,
    active: bool,
    minimized: bool,
    hidden: bool,
    deleted: bool,
    fullscreen: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Raster {
    pub image: Image,
    pub hotspot: Point,
    pub name: String,
    pub source: u64,
    pub kind: i32,
    pub blank: bool,
}
unsafe fn text(raw: *const c_char) -> String {
    if raw.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned()
    }
}
unsafe extern "C" fn collect_raster(user: *mut c_void, raw: *const RawRaster) {
    let raw = unsafe { &*raw };
    let pixels = if raw.length <= 1024 * 1024 && !raw.pixels.is_null() {
        unsafe { std::slice::from_raw_parts(raw.pixels, raw.length) }.to_vec()
    } else {
        Vec::new()
    };
    unsafe {
        *user.cast::<Option<Raster>>() = Some(Raster {
            image: Image {
                width: raw.width,
                height: raw.height,
                pixels,
            },
            hotspot: Point::new(raw.xhot, raw.yhot),
            name: text(raw.name),
            source: raw.source,
            kind: raw.kind,
            blank: raw.blank,
        });
    }
}
unsafe extern "C" fn collect_window(user: *mut c_void, raw: *const RawWindow) {
    let raw = unsafe { &*raw };
    let r = |r: RawRect| serde_json::json!({"x":r.x.round(),"y":r.y.round(),"width":r.width.round(),"height":r.height.round()});
    let value = unsafe {
        serde_json::json!({"handle":raw.handle,"id":text(raw.id),"title":text(raw.title),"caption":text(raw.caption),"resource_class":text(raw.class),"resource_name":text(raw.name),"desktop_file_name":text(raw.file),"pid":raw.pid,
        "frame":r(raw.frame),"client":r(raw.client),"x":raw.frame.x.round(),"y":raw.frame.y.round(),"width":raw.frame.width.round(),"height":raw.frame.height.round(),
        "active":raw.active,"minimized":raw.minimized,"hidden":raw.hidden,"deleted":raw.deleted,"mapped":!(raw.minimized||raw.hidden||raw.deleted),"fullscreen":raw.fullscreen})
    };
    unsafe { &mut *user.cast::<Vec<serde_json::Value>>() }.push(value);
}
unsafe extern "C" fn collect_device(
    user: *mut c_void,
    id: u64,
    name: *const c_char,
    pointer: bool,
) {
    unsafe { &mut *user.cast::<Vec<(u64, String, bool)>>() }.push((
        id,
        unsafe { text(name) },
        pointer,
    ));
}
pub fn position() -> Point {
    let p = unsafe { bee_bind_position() };
    Point::new(p.x, p.y)
}
pub fn read_cursor(context: *mut c_void, id: u64) -> Raster {
    let mut result = None;
    unsafe {
        bee_bind_cursor_read(
            context,
            id,
            (&mut result as *mut Option<Raster>).cast(),
            collect_raster,
        )
    };
    result.unwrap_or_default()
}
pub fn read_theme(context: *mut c_void, index: usize) -> Option<Raster> {
    let mut result = None;
    unsafe {
        bee_bind_theme_read(
            context,
            c"left_ptr".as_ptr(),
            index,
            (&mut result as *mut Option<Raster>).cast(),
            collect_raster,
        )
    };
    result
}
pub fn rotate(image: &Image, hotspot: Point, degrees: f64) -> Raster {
    let mut result = None;
    unsafe {
        bee_bind_rotate(
            image.pixels.as_ptr(),
            image.width,
            image.height,
            degrees,
            hotspot.x,
            hotspot.y,
            (&mut result as *mut Option<Raster>).cast(),
            collect_raster,
        )
    };
    result.unwrap_or_default()
}
pub fn scale(image: &Image, width: u32, height: u32) -> Image {
    let mut result: Option<Raster> = None;
    unsafe {
        bee_bind_scale(
            image.pixels.as_ptr(),
            image.width,
            image.height,
            width,
            height,
            (&mut result as *mut Option<Raster>).cast(),
            collect_raster,
        )
    };
    result.map(|r| r.image).unwrap_or_default()
}
pub fn windows(context: *mut c_void) -> Vec<serde_json::Value> {
    let mut result = Vec::new();
    unsafe {
        bee_bind_windows(
            context,
            (&mut result as *mut Vec<serde_json::Value>).cast(),
            collect_window,
        )
    };
    result
}
pub fn devices(context: *mut c_void) -> Vec<(u64, String, bool)> {
    let mut result = Vec::new();
    unsafe {
        bee_bind_devices(
            context,
            (&mut result as *mut Vec<(u64, String, bool)>).cast(),
            collect_device,
        )
    };
    result
}
pub fn output(point: Point) -> Rect {
    let r = unsafe { bee_bind_output_at(point.x, point.y) };
    Rect::new(r.x, r.y, r.width, r.height)
}
unsafe extern "C" {
    pub fn bee_bind_bus(
        context: *mut c_void,
        enabled: bool,
        service: *const c_char,
        object: *const c_char,
    ) -> bool;
    pub fn bee_bind_emit(context: *mut c_void, text: *const c_char);
    pub fn bee_bind_emit_cursor(
        context: *mut c_void,
        bytes: *const u8,
        length: usize,
        metadata: *const c_char,
    );
    pub fn bee_bind_timer(
        context: *mut c_void,
        tag: i32,
        milliseconds: i32,
        single: bool,
        active: bool,
    );
    pub fn bee_bind_position() -> RawPoint;
    pub fn bee_bind_current_source() -> u64;
    pub fn bee_bind_locked() -> bool;
    pub fn bee_bind_constrained() -> bool;
    pub fn bee_bind_buttons() -> u32;
    pub fn bee_bind_hidden() -> bool;
    fn bee_bind_cursor_read(
        context: *mut c_void,
        id: u64,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const RawRaster),
    );
    fn bee_bind_theme_read(
        context: *mut c_void,
        name: *const c_char,
        index: usize,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const RawRaster),
    );
    pub fn bee_bind_source_watch(context: *mut c_void, id: u64);
    pub fn bee_bind_source_set(context: *mut c_void, id: u64) -> bool;
    pub fn bee_bind_shape_new(
        context: *mut c_void,
        directory: *const c_char,
        theme: *const c_char,
        shape: *const c_char,
    ) -> u64;
    fn bee_bind_windows(
        context: *mut c_void,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const RawWindow),
    );
    pub fn bee_bind_window_activate(context: *mut c_void, id: u64) -> bool;
    fn bee_bind_devices(
        context: *mut c_void,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, u64, *const c_char, bool),
    );
    pub fn bee_bind_intercept(context: *mut c_void, id: u64, enabled: bool) -> bool;
    pub fn bee_bind_motion(
        context: *mut c_void,
        id: u64,
        x: f64,
        y: f64,
        rx: f64,
        ry: f64,
        stamp: u64,
    );
    pub fn bee_bind_output_at(x: f64, y: f64) -> RawRect;
    pub fn bee_bind_warp(x: f64, y: f64);
    pub fn bee_bind_hide(hidden: bool);
    pub fn bee_bind_shortcut(
        context: *mut c_void,
        name: *const c_char,
        sequence: *const c_char,
    ) -> bool;
    fn bee_bind_rotate(
        pixels: *const u32,
        width: u32,
        height: u32,
        degrees: f64,
        hx: f64,
        hy: f64,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const RawRaster),
    );
    fn bee_bind_scale(
        pixels: *const u32,
        width: u32,
        height: u32,
        out_width: u32,
        out_height: u32,
        user: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const RawRaster),
    );
}
