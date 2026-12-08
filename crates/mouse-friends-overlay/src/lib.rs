use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::{self, BufRead, Read, Write},
    os::fd::{AsRawFd, RawFd},
};
use x11rb::protocol::shape::ConnectionExt as _;
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{shape, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

#[derive(Deserialize)]
struct Command {
    op: String,
    layer: String,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    width: u16,
    #[serde(default)]
    height: u16,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    serial: u64,
    #[serde(default)]
    inspect: bool,
}

struct Layer {
    window: Window,
    backing: Pixmap,
    gc: Gcontext,
    size: u16,
    mapped: bool,
    uploaded_bytes: u64,
    frame_width: u16,
    frame_height: u16,
    alpha_words: Vec<u64>,
    alpha_width: u16,
    alpha_height: u16,
    shape_rectangles: Vec<Rectangle>,
}

pub struct Renderer {
    connection: RustConnection,
    root: Window,
    visual: Visualid,
    colormap: Colormap,
    layers: HashMap<String, Layer>,
    protocol_events: bool,
    upload: Vec<u8>,
}

mod timed_orbit;
pub use timed_orbit::TimedOrbit;

// Up to 64 RGBA pixels in display order. Test the whole alpha byte so
// antialiased edges with alpha 1 are just as visible as opaque pixels.
fn alpha_word(pixels: &[u8]) -> u64 {
    let mut word = 0;
    let mut shift = 0;
    #[cfg(target_arch = "x86_64")]
    let pixels = {
        use std::arch::x86_64::*;
        let (blocks, tail) = pixels.as_chunks::<64>();
        for block in blocks {
            // SSE2 is baseline on x86_64. Each load stays inside this 64-byte block.
            let mask = unsafe {
                let base = block.as_ptr().cast::<__m128i>();
                let alphas = |i| _mm_srli_epi32::<24>(_mm_loadu_si128(base.add(i)));
                let bytes = _mm_packus_epi16(
                    _mm_packs_epi32(alphas(0), alphas(1)),
                    _mm_packs_epi32(alphas(2), alphas(3)),
                );
                !_mm_movemask_epi8(_mm_cmpeq_epi8(bytes, _mm_setzero_si128())) as u16
            };
            word |= u64::from(mask) << shift;
            shift += 16;
        }
        tail
    };
    for pixel in pixels.chunks_exact(4) {
        word |= u64::from(pixel[3] != 0) << shift;
        shift += 1;
    }
    word
}

impl Renderer {
    /// File descriptor that becomes readable when X11 events are queued.
    pub fn fd(&self) -> RawFd {
        self.connection.stream().as_raw_fd()
    }

    pub fn present(
        &mut self,
        name: &str,
        x: i32,
        y: i32,
        width: u16,
        height: u16,
        pixels: &[u8],
        visible: bool,
    ) -> Result<()> {
        ensure!(
            pixels.len() == usize::from(width) * usize::from(height) * 4,
            "Frame length does not match dimensions"
        );
        self.frame(
            &Command {
                op: "frame".into(),
                layer: name.into(),
                x,
                y,
                width,
                height,
                visible,
                serial: 0,
                inspect: false,
            },
            pixels,
        )
    }
    /// Upload the changed rectangle from a full premultiplied RGBA canvas.
    /// Resizing always refreshes the entire backing pixmap.
    pub fn present_rgba_damage(
        &mut self,
        name: &str,
        position: (i32, i32),
        width: u16,
        height: u16,
        pixels: &[u8],
        damage: Rectangle,
    ) -> Result<()> {
        ensure!(
            pixels.len() == usize::from(width) * usize::from(height) * 4,
            "Invalid frame length"
        );
        ensure!(
            damage.x >= 0
                && damage.y >= 0
                && damage.width > 0
                && damage.height > 0
                && i32::from(damage.x) + i32::from(damage.width) <= i32::from(width)
                && i32::from(damage.y) + i32::from(damage.height) <= i32::from(height),
            "Invalid damage rectangle"
        );
        let command = Command {
            op: "frame".into(),
            layer: name.into(),
            x: position.0,
            y: position.1,
            width,
            height,
            visible: true,
            serial: 0,
            inspect: false,
        };
        self.frame_inner(&command, pixels, Some(damage))
    }
    pub fn hide(&mut self, name: &str) -> Result<()> {
        self.command("hide", name, 0, 0)
    }
    pub fn show(&mut self, name: &str) -> Result<()> {
        self.command("show", name, 0, 0)
    }
    pub fn move_to(&mut self, name: &str, x: i32, y: i32) -> Result<()> {
        self.command("move", name, x, y)
    }
    pub fn raise(&mut self, name: &str) -> Result<()> {
        self.command("raise", name, 0, 0)
    }
    fn command(&mut self, op: &str, name: &str, x: i32, y: i32) -> Result<()> {
        self.control(&Command {
            op: op.into(),
            layer: name.into(),
            x,
            y,
            width: 0,
            height: 0,
            visible: false,
            serial: 0,
            inspect: false,
        })
    }
    pub fn window_id(&self, name: &str) -> Option<u32> {
        self.layers.get(name).map(|layer| layer.window)
    }
    pub fn visible_rectangles(&self, name: &str) -> Result<Vec<Rectangle>> {
        let layer = self.layers.get(name).context("Unknown overlay layer")?;
        Ok(self
            .connection
            .shape_get_rectangles(layer.window, shape::SK::BOUNDING)?
            .reply()?
            .rectangles)
    }
    pub fn uploaded_bytes(&self, name: &str) -> u64 {
        self.layers
            .get(name)
            .map_or(0, |layer| layer.uploaded_bytes)
    }
    pub fn mapped(&self, name: &str) -> bool {
        self.layers.get(name).is_some_and(|layer| layer.mapped)
    }
    pub fn set_input(&self, name: &str, rectangles: &[Rectangle]) -> Result<()> {
        if let Some(layer) = self.layers.get(name) {
            self.connection.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ClipOrdering::UNSORTED,
                layer.window,
                0,
                0,
                rectangles,
            )?;
            self.connection.change_window_attributes(
                layer.window,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::EXPOSURE
                        | EventMask::POINTER_MOTION
                        | EventMask::ENTER_WINDOW
                        | EventMask::LEAVE_WINDOW
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE,
                ),
            )?;
            self.connection.flush()?;
        }
        Ok(())
    }
    pub fn set_cursor(&self, name: &str, cursor: Cursor) -> Result<()> {
        if let Some(layer) = self.layers.get(name) {
            self.connection.change_window_attributes(
                layer.window,
                &ChangeWindowAttributesAux::new().cursor(cursor),
            )?;
            self.connection.flush()?;
        }
        Ok(())
    }
    pub fn events(&self) -> Result<Vec<x11rb::protocol::Event>> {
        let mut events = Vec::new();
        while let Some(event) = self.connection.poll_for_event()? {
            events.push(event);
        }
        Ok(events)
    }
    fn atom(&self, name: &str) -> Result<Atom> {
        Ok(self
            .connection
            .intern_atom(false, name.as_bytes())?
            .reply()?
            .atom)
    }
    fn cardinal(&self, w: Window, name: &str, values: &[u32]) -> Result<()> {
        self.connection.change_property32(
            PropMode::REPLACE,
            w,
            self.atom(name)?,
            AtomEnum::CARDINAL,
            values,
        )?;
        Ok(())
    }
    pub fn new(protocol_events: bool) -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        ensure!(
            connection.setup().image_byte_order == ImageOrder::LSB_FIRST,
            "Unsupported X11 byte order"
        );
        let s = &connection.setup().roots[screen];
        let root = s.root;
        let visual = s
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| &d.visuals)
            .find(|v| {
                v.class == VisualClass::TRUE_COLOR
                    && v.red_mask == 0xff0000
                    && v.green_mask == 0xff00
                    && v.blue_mask == 0xff
            })
            .context("No 32-bit ARGB visual")?
            .visual_id;
        let colormap = connection.generate_id()?;
        connection.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;
        Ok(Self {
            connection,
            root,
            visual,
            colormap,
            layers: HashMap::new(),
            protocol_events,
            upload: Vec::new(),
        })
    }
    fn create(&mut self, name: &str, required: u16) -> Result<()> {
        let c = &self.connection;
        let window = c.generate_id()?;
        let size = required.max(64).next_power_of_two();
        c.create_window(
            32,
            window,
            self.root,
            0,
            0,
            size,
            size,
            0,
            WindowClass::INPUT_OUTPUT,
            self.visual,
            &CreateWindowAux::new()
                .background_pixel(0)
                .border_pixel(0)
                .override_redirect(1)
                .colormap(self.colormap)
                .event_mask(EventMask::EXPOSURE),
        )?
        .check()?;
        c.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            format!("Mouse Friends overlay · {name}").as_bytes(),
        )?;
        c.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"mouse-friends\0mouse-friends\0",
        )?;
        let kind = self.atom("_NET_WM_WINDOW_TYPE_DND")?;
        c.change_property32(
            PropMode::REPLACE,
            window,
            self.atom("_NET_WM_WINDOW_TYPE")?,
            AtomEnum::ATOM,
            &[kind],
        )?;
        let states = [
            self.atom("_NET_WM_STATE_ABOVE")?,
            self.atom("_NET_WM_STATE_SKIP_TASKBAR")?,
            self.atom("_NET_WM_STATE_SKIP_PAGER")?,
        ];
        c.change_property32(
            PropMode::REPLACE,
            window,
            self.atom("_NET_WM_STATE")?,
            AtomEnum::ATOM,
            &states,
        )?;
        let motif = self.atom("_MOTIF_WM_HINTS")?;
        c.change_property32(PropMode::REPLACE, window, motif, motif, &[2, 0, 0, 0, 0])?;
        c.change_property32(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_HINTS,
            AtomEnum::WM_HINTS,
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
        )?;
        self.cardinal(window, "_NET_WM_PID", &[std::process::id()])?;
        self.cardinal(window, "_NET_WM_USER_TIME", &[0])?;
        self.cardinal(window, "_NET_WM_BYPASS_COMPOSITOR", &[2])?;
        self.cardinal(window, "_KDE_NET_WM_SKIP_CLOSE_ANIMATION", &[1])?;
        self.cardinal(window, "_KDE_NET_WM_SHADOW", &[])?;
        self.cardinal(window, "_NET_WM_OPAQUE_REGION", &[])?;
        c.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?;
        c.shape_rectangles(
            shape::SO::SET,
            shape::SK::BOUNDING,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?;
        let backing = c.generate_id()?;
        c.create_pixmap(32, backing, self.root, size, size)?;
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            backing,
            &CreateGCAux::new().foreground(0).graphics_exposures(0),
        )?;
        c.poly_fill_rectangle(
            backing,
            gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width: size,
                height: size,
            }],
        )?;
        c.change_window_attributes(
            window,
            &ChangeWindowAttributesAux::new().background_pixmap(backing),
        )?;
        self.layers.insert(
            name.to_owned(),
            Layer {
                window,
                backing,
                gc,
                size,
                mapped: false,
                uploaded_bytes: 0,
                frame_width: 0,
                frame_height: 0,
                alpha_words: Vec::new(),
                alpha_width: 0,
                alpha_height: 0,
                shape_rectangles: Vec::new(),
            },
        );
        if self.protocol_events {
            println!(
                "{}",
                serde_json::json!({"op":"created","layer":name,"window_id":window})
            );
            io::stdout().flush()?;
        }
        Ok(())
    }
    fn frame(&mut self, command: &Command, pixels: &[u8]) -> Result<()> {
        self.frame_inner(command, pixels, None)
    }
    fn frame_inner(
        &mut self,
        command: &Command,
        pixels: &[u8],
        rgba_damage: Option<Rectangle>,
    ) -> Result<()> {
        ensure!(
            command.width > 0
                && command.height > 0
                && command.width <= 2048
                && command.height <= 2048,
            "Bad frame dimensions"
        );
        let required = command.width.max(command.height);
        if !self.layers.contains_key(&command.layer) {
            self.create(&command.layer, required)?;
        }
        let c = &self.connection;
        let layer = self.layers.get_mut(&command.layer).unwrap();
        let resized = required > layer.size;
        if resized {
            let size = required.next_power_of_two();
            let new = c.generate_id()?;
            c.create_pixmap(32, new, self.root, size, size)?;
            c.change_window_attributes(
                layer.window,
                &ChangeWindowAttributesAux::new().background_pixmap(new),
            )?;
            c.free_pixmap(layer.backing)?;
            layer.backing = new;
            layer.size = size;
            layer.frame_width = 0;
            layer.frame_height = 0;
            layer.alpha_words.clear();
            layer.alpha_width = 0;
            layer.alpha_height = 0;
            layer.shape_rectangles.clear();
            c.configure_window(
                layer.window,
                &ConfigureWindowAux::new()
                    .width(u32::from(size))
                    .height(u32::from(size)),
            )?;
        }
        // A frame completely overwrites its previous content. Clear the
        // backing pixmap only when its dimensions change, when stale pixels
        // could remain outside the new image bounds. This avoids a full
        // pixmap fill for every animated frame while preserving the exact
        // transparent canvas when a layer grows or shrinks.
        let dimensions_changed =
            resized || layer.frame_width != command.width || layer.frame_height != command.height;
        if dimensions_changed {
            c.poly_fill_rectangle(
                layer.backing,
                layer.gc,
                &[Rectangle {
                    x: 0,
                    y: 0,
                    width: layer.size,
                    height: layer.size,
                }],
            )?;
        }
        let stride = usize::from(command.width) * 4;
        let full = Rectangle {
            x: 0,
            y: 0,
            width: command.width,
            height: command.height,
        };
        let damage = if dimensions_changed {
            full
        } else {
            rgba_damage.unwrap_or(full)
        };
        let upload_stride = usize::from(damage.width) * 4;
        let top = damage.y as usize;
        let left = damage.x as usize * 4;
        let bottom = top + usize::from(damage.height);
        let max_bytes = c.maximum_request_bytes().saturating_sub(64).min(128 * 1024);
        let rows = (max_bytes / upload_stride).max(1);
        for y in (top..bottom).step_by(rows) {
            let height = rows.min(bottom - y);
            let data = if rgba_damage.is_some() {
                self.upload.clear();
                for row in y..y + height {
                    let start = row * stride + left;
                    let dst = self.upload.len();
                    self.upload
                        .extend_from_slice(&pixels[start..start + upload_stride]);
                    // RGBA to little-endian BGRA. Copy first to reuse capacity,
                    // then swap the red and blue byte in place.
                    for p in self.upload[dst..].chunks_exact_mut(4) {
                        p.swap(0, 2);
                    }
                }
                &self.upload[..]
            } else {
                &pixels[y * stride..(y + height) * stride]
            };
            c.put_image(
                ImageFormat::Z_PIXMAP,
                layer.backing,
                layer.gc,
                damage.width,
                height as u16,
                damage.x,
                y as i16,
                0,
                32,
                data,
            )?;
        }
        // Preserve transparent gaps between individual legs. A single span
        // from the first to last painted pixel also exposes the unpainted
        // pixels between them while KWin replaces a moving shaped surface.
        // Exact alpha runs keep those gaps outside the native window entirely.
        // The alpha mask is stable for many animation frames, so avoid
        // rebuilding and sending the native shape when only color pixels
        // changed.
        let width = usize::from(command.width);
        let words_per_row = width.div_ceil(64);
        let cache_reset = dimensions_changed
            || layer.alpha_width != command.width
            || layer.alpha_height != command.height;
        if cache_reset {
            layer
                .alpha_words
                .resize(words_per_row * usize::from(command.height), 0);
            layer.alpha_width = command.width;
            layer.alpha_height = command.height;
        }
        let mut alpha_changed = cache_reset;
        for y in top..bottom {
            let row_start = y * stride;
            let first_word = damage.x as usize / 64;
            let last_word = (damage.x as usize + usize::from(damage.width) - 1) / 64;
            for word_index in first_word..=last_word {
                let x0 = word_index * 64;
                let count = (width - x0).min(64);
                let begin = row_start + x0 * 4;
                let bits = alpha_word(&pixels[begin..begin + count * 4]);
                let index = y * words_per_row + word_index;
                if layer.alpha_words[index] != bits {
                    layer.alpha_words[index] = bits;
                    alpha_changed = true;
                }
            }
        }
        if alpha_changed {
            layer.shape_rectangles.clear();
            for y in 0..usize::from(command.height) {
                for word_index in 0..words_per_row {
                    let x0 = word_index * 64;
                    let valid = (width - x0).min(64);
                    let valid_mask = if valid == 64 {
                        u64::MAX
                    } else {
                        (1u64 << valid) - 1
                    };
                    let mut bits = layer.alpha_words[y * words_per_row + word_index] & valid_mask;
                    while bits != 0 {
                        let start = bits.trailing_zeros() as usize;
                        let shifted = bits >> start;
                        let length = shifted.trailing_ones() as usize;
                        let x = x0 + start;
                        if let Some(previous) = layer.shape_rectangles.last_mut() {
                            let previous_end =
                                usize::from(previous.x as u16) + usize::from(previous.width);
                            if usize::from(previous.y as u16) == y && previous_end == x {
                                previous.width += length as u16;
                                let run_mask = if length == 64 {
                                    u64::MAX
                                } else {
                                    (1u64 << length) - 1
                                };
                                bits &= !(run_mask << start);
                                continue;
                            }
                        }
                        layer.shape_rectangles.push(Rectangle {
                            x: x as i16,
                            y: y as i16,
                            width: length as u16,
                            height: 1,
                        });
                        let run_mask = if length == 64 {
                            u64::MAX
                        } else {
                            (1u64 << length) - 1
                        };
                        bits &= !(run_mask << start);
                    }
                }
            }
            c.shape_rectangles(
                shape::SO::SET,
                shape::SK::BOUNDING,
                ClipOrdering::YX_BANDED,
                layer.window,
                0,
                0,
                &layer.shape_rectangles,
            )?;
        }
        c.configure_window(
            layer.window,
            &ConfigureWindowAux::new().x(command.x).y(command.y),
        )?;
        let copy = if dimensions_changed {
            Rectangle {
                x: 0,
                y: 0,
                width: layer.size,
                height: layer.size,
            }
        } else {
            damage
        };
        c.copy_area(
            layer.backing,
            layer.window,
            layer.gc,
            copy.x,
            copy.y,
            copy.x,
            copy.y,
            copy.width,
            copy.height,
        )?;
        layer.uploaded_bytes += u64::from(damage.width) * u64::from(damage.height) * 4;
        layer.frame_width = command.width;
        layer.frame_height = command.height;
        if command.visible && !layer.mapped {
            c.map_window(layer.window)?;
            c.configure_window(
                layer.window,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )?;
            layer.mapped = true;
        } else if !command.visible && layer.mapped {
            c.unmap_window(layer.window)?;
            layer.mapped = false;
        }
        c.flush()?;
        if command.inspect {
            c.get_geometry(layer.backing)?.reply()?;
            println!(
                "{}",
                serde_json::json!({"op":"presented","layer":command.layer,"serial":command.serial,
                "window_id":layer.window,"backing_id":layer.backing})
            );
            io::stdout().flush()?;
        }
        Ok(())
    }
    fn control(&mut self, command: &Command) -> Result<()> {
        if let Some(layer) = self.layers.get_mut(&command.layer) {
            let c = &self.connection;
            match command.op.as_str() {
                "hide" => {
                    c.unmap_window(layer.window)?;
                    layer.mapped = false;
                }
                "show" => {
                    c.map_window(layer.window)?;
                    layer.mapped = true;
                }
                "move" => {
                    c.configure_window(
                        layer.window,
                        &ConfigureWindowAux::new().x(command.x).y(command.y),
                    )?;
                }
                "raise" => {
                    c.configure_window(
                        layer.window,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    )?;
                }
                _ => anyhow::bail!("Unknown renderer command"),
            }
            c.flush()?;
        }
        Ok(())
    }
}

pub fn run() -> Result<()> {
    let mut renderer = Renderer::new(true)?;
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        ensure!(line.len() < 4096, "Oversized renderer header");
        let command: Command = serde_json::from_str(&line)?;
        if command.op == "frame" {
            let len = usize::from(command.width) * usize::from(command.height) * 4;
            ensure!(len <= 16 * 1024 * 1024, "Oversized frame");
            let mut pixels = vec![0; len];
            input.read_exact(&mut pixels)?;
            renderer.frame(&command, &pixels)?;
        } else {
            renderer.control(&command)?;
        }
    }
    Ok(())
}
