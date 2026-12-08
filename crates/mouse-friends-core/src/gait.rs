//! World-space planted feet. High-speed steps cannot outrun their canvas.
use crate::motion::Point;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub point: Point,
    pub start: Point,
    pub target: Point,
    pub progress: f64,
    pub strained: bool,
}
#[derive(Clone, Debug)]
pub struct Gait {
    pub center: Option<Point>,
    pub heading: f64,
    pub feet: Vec<Foot>,
    pub group: usize,
    pub velocity: Point,
}
impl Default for Gait {
    fn default() -> Self {
        Self {
            center: None,
            heading: -2.2,
            feet: Vec::new(),
            group: 0,
            velocity: Point::default(),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct GaitOptions {
    pub span: f64,
    pub bend: f64,
    pub joints: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Leg {
    pub points: Vec<Point>,
    pub lift: f64,
}
impl Gait {
    fn rest(&self, center: Point, index: usize, span: f64) -> Point {
        let side = if index < 4 { -1. } else { 1. };
        let row = index % 4;
        let forward = [0.83, 0.32, -0.35, -0.86][row] * span;
        let sideways = [0.82, 1.02, 1.03, 0.83][row] * span * side;
        let (s, c) = self.heading.sin_cos();
        center + Point::new(c * forward - s * sideways, s * forward + c * sideways)
    }
    pub fn within_reach(point: Point, center: Point, span: f64) -> Point {
        center + (point - center).limited(span * 1.8)
    }
    pub fn reset(&mut self, center: Point, span: f64) {
        self.center = Some(center);
        self.velocity = Point::default();
        self.feet = (0..8)
            .map(|index| {
                let point = self.rest(center, index, span);
                Foot {
                    point,
                    start: point,
                    target: point,
                    progress: 1.,
                    strained: false,
                }
            })
            .collect();
    }
    pub fn tick(
        &mut self,
        center: Point,
        dt: f64,
        options: GaitOptions,
        intent: Option<Point>,
        velocity: Option<Point>,
        heading: Option<f64>,
    ) -> Vec<Leg> {
        let GaitOptions { span, bend, joints } = options;
        if self
            .center
            .is_none_or(|old| (center - old).length() > span * 3.)
        {
            self.reset(center, span);
        }
        let delta = center - self.center.unwrap();
        self.velocity = self
            .velocity
            .lerp(delta * (1. / dt.max(0.001)), -(-dt / 0.06).exp_m1());
        let mut lead = intent.map(|p| p - center).unwrap_or(self.velocity * 0.045);
        let limit = span * if velocity.is_some() { 0.9 } else { 0.62 };
        lead = lead * 0.78_f64.min(limit / lead.length().max(0.001));
        let direction = if lead.length() > 1. { lead } else { delta };
        if heading.is_some() || direction.length() > 0.25 {
            let angle = heading.unwrap_or_else(|| direction.y.atan2(direction.x));
            let turn = angle - self.heading;
            self.heading += turn.sin().atan2(turn.cos()) * (dt * 9.).min(1.);
        }
        self.center = Some(center);
        let speed = velocity.unwrap_or(self.velocity).length();
        let duration = if velocity.is_some() {
            (0.14 - speed * 0.00006).clamp(0.055, 0.14)
        } else {
            0.075
        };
        let duration = duration.min((span * 0.65 / speed.max(1.)).max(0.018));
        let mut moving = [false; 2];
        for (index, foot) in self.feet.iter_mut().enumerate() {
            foot.strained = (foot.point - center).length() > span * 1.8;
            foot.point = Self::within_reach(foot.point, center, span);
            if foot.progress < 1. {
                foot.start = Self::within_reach(foot.start, center, span);
                foot.target = Self::within_reach(foot.target, center, span);
                foot.progress = (foot.progress + dt / duration).min(1.);
                let t = foot.progress;
                foot.point = foot.start.lerp(foot.target, t * t * (3. - 2. * t));
                if t < 1. {
                    moving[(index + index / 4) % 2] = true;
                }
            }
        }
        let threshold = span
            * if velocity.is_some() {
                (0.30 - speed * 0.00005).max(0.18)
            } else {
                0.27
            };
        let candidates: Vec<_> = self
            .feet
            .iter()
            .enumerate()
            .filter_map(|(index, foot)| {
                let target =
                    Self::within_reach(self.rest(center + lead, index, span), center, span);
                let distance = (foot.point - target).length();
                (foot.progress >= 1. && distance > threshold).then_some((distance, index, target))
            })
            .collect();
        if !moving[0] && !moving[1] {
            // Python's tuple max chooses the larger index on equal distances.
            if let Some((_, index, _)) = candidates
                .iter()
                .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            {
                self.group = (index + index / 4) % 2;
            }
        }
        for (_, index, target) in candidates {
            let group = (index + index / 4) % 2;
            let foot = &mut self.feet[index];
            if (group == self.group && !moving[1 - group]) || foot.strained {
                foot.start = foot.point;
                foot.target = target;
                foot.progress = 0.;
            }
        }
        self.geometry(span, bend, joints)
    }
    pub fn geometry(&self, span: f64, bend: f64, joints: usize) -> Vec<Leg> {
        let Some(center) = self.center else {
            return Vec::new();
        };
        let (s, c) = self.heading.sin_cos();
        self.feet
            .iter()
            .enumerate()
            .map(|(index, foot)| {
                let side = if index < 4 { -1. } else { 1. };
                let row = index % 4;
                let vector = foot.point - center;
                let forward = [0.15, 0.08, -0.08, -0.15][row] * span * bend;
                let outward = side * span * 0.12 * bend;
                let bow = Point::new(c * forward - s * outward, s * forward + c * outward);
                let normal = Point::new(-vector.y, vector.x) * (1. / vector.length().max(0.001));
                let mut points = vec![center];
                for n in 1..=joints {
                    let t = n as f64 / (joints + 1) as f64;
                    let fold = if joints > 1 {
                        (TAU * t).sin() * span * 0.13 * bend * side
                    } else {
                        0.
                    };
                    points.push(center + vector * t + bow * (PI * t).sin() + normal * fold);
                }
                points.push(foot.point);
                let lift = if foot.progress < 1. {
                    (foot.progress * PI).sin() * 2.5 * bend.min(1.)
                } else {
                    0.
                };
                Leg { points, lift }
            })
            .collect()
    }
}
