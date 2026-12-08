//! A repeating orbit sampled at display cadence. The live renderer handles motion
//! and configurations whose repeating sequence would need too much storage.
use crate::{desktop::Sample, graphics};
use anyhow::Result;
use mouse_friends_art::canvas::{PixmapPaint, Transform};
use mouse_friends_core::motion::Point;
use mouse_friends_overlay::TimedOrbit;
use serde_json::Value;
use std::{
    f64::consts::TAU,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

pub const LAYERS: [&str; 5] = [
    "bee",
    "satellite-2",
    "satellite-3",
    "satellite-4",
    "satellite-5",
];
const MAX_PIXEL_BYTES: usize = 12 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
pub struct Key {
    pub serial: u64,
    pub anchor: Point,
    pub interval: Duration,
}

#[derive(Default)]
pub struct Playback {
    pub key: Option<Key>,
    pub settled_since: f64,
    pub pending: Option<Receiver<Result<TimedOrbit>>>,
    cancel: Option<Arc<AtomicBool>>,
    pub attempted: bool,
    pub active: bool,
    pub epoch: f64,
    pub timed: Option<TimedOrbit>,
    pub refill_at: Option<Instant>,
    pub error: String,
}
impl Playback {
    pub fn reset(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        *self = Self::default();
    }

    pub fn prepare(
        &mut self,
        key: Key,
        now: f64,
        phase: f64,
        sample: &Sample,
        settings: &Value,
        count: usize,
        scale: f64,
        pad: f64,
    ) {
        let rpm = graphics::n(settings, "orbit_speed");
        let wing_speed = if graphics::b(settings, "wings") {
            graphics::n(settings, "wing_speed")
        } else {
            0.
        };
        self.attempted = true;
        // A repeating atlas must close both the ellipse and wingbeat exactly.
        let wing_rpm = wing_speed * 60.;
        if rpm.fract() != 0. || (wing_rpm - wing_rpm.round()).abs() > 1e-8 {
            return;
        }
        let (mut a, mut b) = (rpm as u32, wing_rpm.round() as u32);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        if a == 0 {
            return;
        }
        let period = 60. / a as f64;
        let frames = (period / key.interval.as_secs_f64()).ceil() as usize;
        let rx = graphics::n(settings, "orbit_radius_x");
        let ry = graphics::n(settings, "orbit_radius_y");
        // The native cursor may contain empty rotation padding. Use its full
        // image and the wing extents so antialiasing is preserved at every angle.
        let w = f64::from(sample.image.width) * scale;
        let h = f64::from(sample.image.height) * scale;
        let wing_pad = if graphics::b(settings, "wings") {
            6. * graphics::n(settings, "wing_scale") + 2.
        } else {
            0.
        };
        let left = key.anchor.x - sample.hotspot.x * scale;
        let top = key.anchor.y - sample.hotspot.y * scale;
        let x0 = (left - rx + 0_f64.min(w * 0.48 - wing_pad)).floor() as i32 - 2;
        let y0 = (top - ry + 0_f64.min(h * 0.4 - wing_pad)).floor() as i32 - 2;
        let width = ((left + rx + w.max(w * 0.48 + wing_pad)).ceil() as i32 - x0 + 2) as usize;
        let height = ((top + ry + h.max(h * 0.4 + wing_pad)).ceil() as i32 - y0 + 2) as usize;
        if frames == 0 || frames > 3600 || width * height * 4 * frames > MAX_PIXEL_BYTES {
            return;
        }

        self.epoch = now;

        let speed =
            rpm * if graphics::b(settings, "orbit_clockwise") {
                1.
            } else {
                -1.
            } * TAU
                / 60.;
        let settings = settings.clone();
        let sample = sample.clone();
        let (tx, rx_frames) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.pending = Some(rx_frames);
        std::thread::spawn(move || {
            let result = (|| -> Result<TimedOrbit> {
                let mut cache = graphics::BeeCache::default();
                let mut images = Vec::with_capacity(frames);
                for i in 0..frames {
                    if cancel.load(Ordering::Relaxed) {
                        anyhow::bail!("cancelled");
                    }
                    let t = period * i as f64 / frames as f64;
                    let mut canvas = graphics::blank(width as u32, height as u32)?;
                    for j in 0..count {
                        let angle = phase + speed * t + TAU * j as f64 / count as f64;
                        let p = key.anchor + Point::new(rx * angle.cos(), ry * angle.sin());
                        let pixel = Point::new(p.x.floor(), p.y.floor());
                        let sprite = graphics::bee(
                            &mut cache,
                            &sample.image,
                            sample.hotspot,
                            &settings,
                            scale,
                            ((now + t) * wing_speed) % 1.,
                            p - pixel,
                            pad,
                        )?;
                        canvas.draw_pixmap(
                            pixel.x as i32 - pad as i32 - x0,
                            pixel.y as i32 - pad as i32 - y0,
                            sprite.as_ref(),
                            &PixmapPaint::default(),
                            Transform::identity(),
                            None,
                        );
                    }
                    images.push(canvas);
                }
                let bytes: Vec<_> = images.iter().map(|image| image.data()).collect();
                TimedOrbit::prepare(
                    "orbit-loop",
                    &bytes,
                    width as u16,
                    height as u16,
                    (x0, y0),
                    Duration::from_secs_f64(period),
                )
            })();
            let _ = tx.send(result);
        });
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl crate::App {
    pub fn stop_orbit_loop(&mut self) {
        if self.playback.key.is_some() {
            if let Some(timed) = &self.playback.timed {
                let _ = self.renderer.hide_window(timed.window_id());
            }
            self.playback.reset();
        }
    }

    pub fn update_orbit_loop(
        &mut self,
        now: f64,
        anchor: Point,
        sample: &Sample,
        count: usize,
        scale: f64,
        pad: f64,
    ) {
        let key = Key {
            anchor,
            serial: sample.serial,
            interval: self.x11.interval(anchor),
        };
        if self.playback.key != Some(key) {
            self.stop_orbit_loop();
            self.playback.key = Some(key);
            self.playback.settled_since = now;
        }
        if !self.playback.attempted && now - self.playback.settled_since >= 2.0 {
            self.playback.prepare(
                key,
                now,
                self.orbit.phase,
                sample,
                &self.options,
                count,
                scale,
                pad,
            );
        }
        if let Some(result) = self
            .playback
            .pending
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.playback.pending = None;
            match result.and_then(|mut timed| {
                let elapsed = Duration::from_secs_f64(self.now() - self.playback.epoch);
                let refill_at = timed.start(elapsed)?;
                Ok((timed, refill_at))
            }) {
                Ok((timed, refill_at)) => {
                    self.playback.refill_at = Some(refill_at);
                    self.playback.timed = Some(timed);
                    self.playback.active = true;
                }
                Err(error) => self.playback.error = error.to_string(),
            }
        }
        if self
            .playback
            .refill_at
            .is_some_and(|due| Instant::now() >= due)
        {
            if let Some(timed) = self.playback.timed.as_mut() {
                match timed.refill() {
                    Ok(deadline) => self.playback.refill_at = Some(deadline),
                    Err(error) => {
                        let _ = self.renderer.hide_window(timed.window_id());
                        self.playback.timed = None;
                        self.playback.active = false;
                        self.playback.refill_at = None;
                        self.playback.error = error.to_string();
                    }
                }
            }
        }
    }
}
