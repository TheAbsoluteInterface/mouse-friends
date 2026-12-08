//! Replay prepainted frames on one X client. Its SYNC waits never block the
//! connection that handles pointer changes, hiding, and user interaction.
use super::Renderer;
use anyhow::{Context, Result, ensure};
use std::time::{Duration, Instant};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        shape,
        sync::{self, ConnectionExt as _},
        xfixes,
        xproto::*,
    },
    rust_connection::RustConnection,
};

pub struct TimedOrbit {
    connection: RustConnection,
    window: Window,
    gc: Gcontext,
    uploaded: Vec<(Pixmap, u32)>,
    width: u16,
    height: u16,
    period: Duration,
    elapsed: Duration,
    start: Instant,
    queued_until: u64,
    server_base_ms: u64,
    server_counter: u32,
}

impl Renderer {
    /// Raise a window owned by a timed playback connection.
    pub fn raise_window(&self, window: u32) -> Result<()> {
        self.connection.configure_window(
            window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        self.connection.flush()?;
        Ok(())
    }
    pub fn hide_window(&self, window: u32) -> Result<()> {
        self.connection.unmap_window(window)?;
        self.connection.flush()?;
        Ok(())
    }
}

impl TimedOrbit {
    pub fn window_id(&self) -> u32 {
        self.window
    }
    /// Preupload frames and queue their presentation on a separate X connection.
    pub fn prepare(
        name: &str,
        frames: &[&[u8]],
        width: u16,
        height: u16,
        position: (i32, i32),
        period: Duration,
    ) -> Result<TimedOrbit> {
        ensure!(!frames.is_empty(), "Timed orbit needs at least one frame");
        ensure!(
            width > 0 && height > 0 && width <= 2048 && height <= 2048,
            "Bad frame dimensions"
        );
        let frame_len = usize::from(width) * usize::from(height) * 4;
        ensure!(
            frames.iter().all(|frame| frame.len() == frame_len),
            "Frame length does not match dimensions"
        );
        ensure!(!period.is_zero(), "Timed orbit period must be nonzero");

        // Use the same click-through, shadowless window as the live overlay.
        let mut renderer = Renderer::new(false)?;
        let connection = &renderer.connection;
        sync::initialize(connection, 3, 1)?.reply()?;
        let version = xfixes::query_version(connection, 5, 0)?.reply()?;
        ensure!(version.major_version >= 2, "XFixes regions are unavailable");
        let counters = sync::list_system_counters(connection)?.reply()?;
        let server_counter = counters
            .counters
            .iter()
            .find(|c| c.name == b"SERVERTIME")
            .context("X11 SYNC SERVERTIME counter unavailable")?
            .counter;

        renderer.create(name, width.max(height))?;
        let layer = &renderer.layers[name];
        let (window, gc) = (layer.window, layer.gc);
        let root = renderer.root;
        let connection = renderer.connection;
        connection.configure_window(
            window,
            &ConfigureWindowAux::new().x(position.0).y(position.1),
        )?;
        connection.change_window_attributes(
            window,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
        )?;
        let mut uploaded = Vec::with_capacity(frames.len());
        for pixels in frames {
            let pixmap = connection.generate_id()?;
            connection
                .create_pixmap(32, pixmap, root, width, height)?
                .check()?;
            let mut bgra = Vec::with_capacity(frame_len);
            for px in pixels.chunks_exact(4) {
                bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
            let max_bytes = connection
                .maximum_request_bytes()
                .saturating_sub(64)
                .min(128 * 1024);
            let stride = usize::from(width) * 4;
            let rows = (max_bytes / stride).max(1);
            for y in (0..usize::from(height)).step_by(rows) {
                let h = rows.min(usize::from(height) - y);
                connection.put_image(
                    ImageFormat::Z_PIXMAP,
                    pixmap,
                    gc,
                    width,
                    h as u16,
                    0,
                    y as i16,
                    0,
                    32,
                    &bgra[y * stride..(y + h) * stride],
                )?;
            }
            let mut rectangles = Vec::new();
            for y in 0..usize::from(height) {
                let row = &pixels[y * stride..(y + 1) * stride];
                let mut start = None;
                for x in 0..=usize::from(width) {
                    let opaque = x < usize::from(width) && row[x * 4 + 3] != 0;
                    if opaque && start.is_none() {
                        start = Some(x);
                    }
                    if !opaque {
                        if let Some(left) = start.take() {
                            rectangles.push(Rectangle {
                                x: left as i16,
                                y: y as i16,
                                width: (x - left) as u16,
                                height: 1,
                            });
                        }
                    }
                }
            }
            let region = connection.generate_id()?;
            xfixes::create_region(&connection, region, &rectangles)?.check()?;
            uploaded.push((pixmap, region));
        }
        connection.flush()?;
        Ok(TimedOrbit {
            connection,
            window,
            gc,
            uploaded,
            width,
            height,
            period,
            elapsed: Duration::ZERO,
            start: Instant::now(),
            queued_until: 0,
            server_base_ms: 0,
            server_counter,
        })
    }
    pub fn start(&mut self, elapsed_since_epoch: Duration) -> Result<Instant> {
        let value = sync::query_counter(&self.connection, self.server_counter)?
            .reply()?
            .counter_value;
        let server_now = ((value.hi as i64 as u64) << 32) | u64::from(value.lo);
        self.server_base_ms = server_now.wrapping_sub(elapsed_since_epoch.as_millis() as u64);
        self.elapsed = elapsed_since_epoch;
        self.start = Instant::now();
        self.queued_until = 0;
        let (index, _) = self.frame_at(elapsed_since_epoch);
        xfixes::set_window_shape_region(
            &self.connection,
            self.window,
            shape::SK::BOUNDING,
            0,
            0,
            self.uploaded[index].1,
        )?;
        self.connection.map_window(self.window)?;
        self.connection.copy_area(
            self.uploaded[index].0,
            self.window,
            self.gc,
            0,
            0,
            0,
            0,
            self.width,
            self.height,
        )?;
        self.connection.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        self.connection.flush()?;
        self.refill()
    }

    fn frame_at(&self, elapsed: Duration) -> (usize, Duration) {
        let n = self.uploaded.len() as u32;
        let cycle_ns = self.period.as_nanos();
        let phase = elapsed.as_nanos() % cycle_ns;
        let frame = ((phase * n as u128) / cycle_ns) as usize;
        let next = (cycle_ns * (frame as u128 + 1)).div_ceil(n as u128);
        (
            frame,
            Duration::from_nanos((next - phase).min(u64::MAX as u128) as u64),
        )
    }

    pub fn refill(&mut self) -> Result<Instant> {
        let now = Instant::now();
        let elapsed = self.elapsed.saturating_add(now.duration_since(self.start));
        let n = self.uploaded.len() as u128;
        let cycle = self.period.as_nanos();
        let mut phase = elapsed.as_nanos().max(u128::from(self.queued_until));
        let horizon = phase + 2_000_000_000;
        let mut queued = 0;
        while phase < horizon && queued < 4096 {
            let cycle_no = phase / cycle;
            let in_cycle = phase % cycle;
            let frame = ((in_cycle * n) / cycle) as usize;
            let edge = cycle_no * cycle + (cycle * (frame as u128 + 1)).div_ceil(n);
            let edge = edge.max(phase + 1);
            let frame_after_edge = (((edge % cycle) * n) / cycle) as usize % self.uploaded.len();
            let absolute_ms = self.server_base_ms.wrapping_add((edge / 1_000_000) as u64);
            use x11rb::protocol::sync::{Int64, TESTTYPE, Trigger, VALUETYPE, Waitcondition};
            self.connection.sync_await_(&[Waitcondition {
                trigger: Trigger {
                    counter: self.server_counter,
                    wait_type: VALUETYPE::ABSOLUTE,
                    wait_value: Int64 {
                        hi: (absolute_ms >> 32) as i32,
                        lo: absolute_ms as u32,
                    },
                    test_type: TESTTYPE::POSITIVE_COMPARISON,
                },
                event_threshold: Int64 {
                    hi: i32::MAX,
                    lo: u32::MAX,
                },
            }])?;
            xfixes::set_window_shape_region(
                &self.connection,
                self.window,
                shape::SK::BOUNDING,
                0,
                0,
                self.uploaded[frame_after_edge].1,
            )?;
            self.connection.copy_area(
                self.uploaded[frame_after_edge].0,
                self.window,
                self.gc,
                0,
                0,
                0,
                0,
                self.width,
                self.height,
            )?;
            self.queued_until = edge as u64;
            phase = edge;
            queued += 1;
        }
        self.connection.flush()?;
        let maintenance = self
            .queued_until
            .saturating_sub(250_000_000)
            .max(elapsed.as_nanos() as u64);
        Ok(now + Duration::from_nanos(maintenance.saturating_sub(elapsed.as_nanos() as u64)))
    }
}
