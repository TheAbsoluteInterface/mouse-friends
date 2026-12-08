use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }
    pub fn limited(self, limit: f64) -> Self {
        let length = self.length();
        if limit <= 0. {
            Self::default()
        } else if length > limit {
            self * (limit / length)
        } else {
            self
        }
    }
}
impl Add for Point {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self::new(self.x + r.x, self.y + r.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self::new(self.x - r.x, self.y - r.y)
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, r: f64) -> Self {
        Self::new(self.x * r, self.y * r)
    }
}
fn mix(dt: f64, time: f64) -> f64 {
    -(-dt.max(0.) / time).exp_m1()
}

#[derive(Clone, Debug, Default)]
pub struct PointerVelocity {
    previous: Option<Point>,
    pub velocity: Point,
    pub heading: Option<f64>,
    pub prediction: Option<Point>,
}
impl PointerVelocity {
    pub fn reset(&mut self, point: Option<Point>) {
        *self = Self {
            previous: point,
            prediction: point,
            ..Self::default()
        };
    }
    pub fn tick(&mut self, point: Point, dt: f64, intent: Option<Point>) {
        let dt = dt.max(0.001);
        let Some(previous) = self.previous else {
            self.reset(Some(point));
            return;
        };
        if (point - previous).length() > (dt * 6000.).max(180.) {
            self.reset(Some(point));
            return;
        }
        self.previous = Some(point);
        self.velocity = self
            .velocity
            .lerp((point - previous) * (1. / dt), mix(dt, 0.065));
        if self.velocity.length() < 0.5 {
            self.velocity = Point::default();
        }
        let gap = intent
            .filter(|v| (*v - point).length() < 180.)
            .map(|v| v - point)
            .unwrap_or_default();
        self.prediction = Some(point + (self.velocity * 0.085 + gap * 0.35).limited(90.));
        if self.velocity.length() > 12. || gap.length() > 3. {
            let direction = self.velocity + gap * 2.;
            let desired = direction.y.atan2(direction.x);
            let mut heading = self.heading.unwrap_or(-2.2);
            let difference = desired - heading;
            let turn = difference.sin().atan2(difference.cos());
            heading += turn * mix(dt, 0.085);
            self.heading = Some(heading.sin().atan2(heading.cos()));
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct OrbitOptions {
    pub enabled: bool,
    pub radius: Point,
    pub speed: f64,
    pub clockwise: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Orbit {
    pub phase: f64,
    pub amount: f64,
    pub radius: Option<Point>,
    pub speed: Option<f64>,
    pub offset: Point,
}
impl Orbit {
    /// Return the position for one of several evenly spaced companions.
    /// Index zero is the original orbit offset, preserving the existing
    /// single-companion behavior exactly.
    pub fn companion_offset(&self, index: usize, count: usize) -> Point {
        if index == 0 || count <= 1 {
            return self.offset;
        }
        let radius = self.radius.unwrap_or_default();
        let angle = self.phase + TAU * index as f64 / count as f64;
        Point::new(angle.cos() * radius.x, angle.sin() * radius.y) * self.amount
    }

    pub fn tick(&mut self, options: OrbitOptions, dt: f64, active: bool) -> Point {
        let t = mix(dt, 0.2);
        let speed = options.speed * if options.clockwise { 1. } else { -1. };
        self.radius = Some(
            self.radius
                .map(|v| v.lerp(options.radius, t))
                .unwrap_or(options.radius),
        );
        self.speed = Some(self.speed.map(|v| v + (speed - v) * t).unwrap_or(speed));
        if !active {
            self.amount = 0.;
            self.offset = Point::default();
            return self.offset;
        }
        self.amount += ((if options.enabled { 1. } else { 0. }) - self.amount) * t;
        if self.amount < 0.0001 {
            self.amount = 0.;
            self.offset = Point::default();
            return self.offset;
        }
        self.phase = (self.phase + self.speed.unwrap() * TAU * dt / 60.).rem_euclid(TAU);
        let radius = self.radius.unwrap();
        self.offset = Point::new(
            self.phase.cos() * radius.x * self.amount,
            self.phase.sin() * radius.y * self.amount,
        );
        self.offset
    }
}
