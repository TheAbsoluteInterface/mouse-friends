//! Cozy bed geometry and play choreography, independent of rendering/input.
use crate::{geometry::Rect, motion::Point};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug, Serialize)]
pub struct CozyLayout {
    pub width: u32,
    pub height: u32,
    pub bottom: f64,
    pub pillows: [Rect; 2],
    pub images: [Rect; 2],
    pub bodies: [Rect; 2],
    pub seams: [f64; 2],
    pub hotspot: Point,
    pub bee_scale: f64,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct CozyOptions {
    pub rest_scale: f64,
    pub scale: f64,
    pub max_size: f64,
    pub extended: bool,
}
pub fn cozy_layout(
    bounds: Rect,
    image_size: Point,
    hotspot: Point,
    options: CozyOptions,
) -> CozyLayout {
    let scale = 2. / 3. * options.rest_scale;
    let bee_scale = options
        .scale
        .min(options.max_size / image_size.x.max(image_size.y));
    let factors = [1. / scale, bee_scale / scale];
    let widths = factors.map(|factor| 27_f64.max(bounds.width * factor + 8.));
    let width = (if options.extended { 160_f64 } else { 96_f64 })
        .max((widths[0] + widths[1] + 40.).ceil()) as u32;
    let mut left = (width as f64 - widths[0] - widths[1] - 8.) / 2.;
    let mut pillows = [Rect::default(); 2];
    let mut bodies = pillows;
    let mut images = pillows;
    let mut seams = [0.; 2];
    for index in 0..2 {
        let factor = factors[index];
        let pillow_width = widths[index];
        let x = left + (pillow_width - bounds.width * factor) / 2.;
        let mut body = Rect::new(x, 15., bounds.width * factor, bounds.height * factor);
        let seam = body.y + body.height / 2.;
        pillows[index] = Rect::new(left, 13., pillow_width, 12_f64.max(seam - 13. + 4.));
        let image_x = ((x - bounds.x * factor) * scale).round_ties_even() / scale;
        let image_y = ((15. - bounds.y * factor) * scale).round_ties_even() / scale;
        body.x = image_x + bounds.x * factor;
        body.y = image_y + bounds.y * factor;
        images[index] = Rect::new(
            image_x,
            image_y,
            image_size.x * factor,
            image_size.y * factor,
        );
        seams[index] = body.y + body.height / 2.;
        bodies[index] = body;
        left += pillow_width + 8.;
    }
    let bottom = 39_f64.max((bodies[0].bottom().max(bodies[1].bottom()) + 3.).ceil());
    CozyLayout {
        width,
        height: (bottom + 9.).ceil() as u32,
        bottom,
        pillows,
        images,
        bodies,
        seams,
        hotspot: Point::new(
            images[0].x + hotspot.x * factors[0],
            images[0].y + hotspot.y * factors[0],
        ),
        bee_scale,
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub enum Activity {
    #[serde(rename = "pillow fight")]
    PillowFight,
    #[serde(rename = "jumping")]
    Jumping,
    #[serde(rename = "chasing")]
    Chasing,
}
#[derive(Clone, Debug, Serialize)]
pub struct Choreography {
    pub activity: Activity,
    pub main: Point,
    pub bee: Point,
    pub throw: Option<(u8, f64)>,
}
pub fn choreography(elapsed: f64, width: f64) -> Choreography {
    let t = elapsed.rem_euclid(14.4);
    let left = width * 0.32;
    let right = width * 0.68;
    if t < 6.4 {
        let turn = t / 1.6;
        let u = turn.fract();
        let swing = (PI * u).sin().powi(2);
        let bounce = (PI * t / 0.8).sin().powi(2);
        let side = turn as u8 % 2;
        return Choreography {
            activity: Activity::PillowFight,
            main: Point::new(
                left + if side == 0 { 7. * swing } else { -2. * swing },
                12. - 3. * bounce,
            ),
            bee: Point::new(
                right + if side == 1 { -7. * swing } else { 2. * swing },
                12. - 3. * bounce,
            ),
            throw: Some((side, u)),
        };
    }
    if t < 10.4 {
        let u = (t - 6.4) / 4.;
        let sway = width * 0.13 * (TAU * u).sin() * (PI * u).sin().powi(2);
        return Choreography {
            activity: Activity::Jumping,
            main: Point::new(left + sway, 12. - 18. * (4. * PI * u).sin().powi(2)),
            bee: Point::new(right - sway, 12. - 15. * (5. * PI * u).sin().powi(2)),
            throw: None,
        };
    }
    let u = (t - 10.4) / 4.;
    let cross = (PI * u).sin().powi(2);
    let hop = (6. * PI * u).sin().powi(2) * (PI * u).sin().powi(2);
    Choreography {
        activity: Activity::Chasing,
        main: Point::new(
            left + (right - left) * cross,
            12. - 15. * (TAU * u).sin().powi(2) - 5. * hop,
        ),
        bee: Point::new(
            right - (right - left) * cross,
            12. - 4. * (TAU * u).sin().powi(2) - 7. * hop,
        ),
        throw: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pillows_receive_tips_and_sheets_cover_exactly_half_the_visible_bodies() {
        for rest_scale in [0.5, 0.81, 1., 1.6] {
            for extent in [16., 32., 96.] {
                let layout = cozy_layout(
                    Rect::new(3., 2., extent - 6., extent - 3.),
                    Point::new(extent, extent),
                    Point::new(3., 2.),
                    CozyOptions {
                        rest_scale,
                        scale: 0.56,
                        max_size: 56.,
                        extended: true,
                    },
                );
                let physical = 2. / 3. * rest_scale;
                assert_eq!(layout.images[0].width * physical, extent);
                for index in 0..2 {
                    let body = layout.bodies[index];
                    let pillow = layout.pillows[index];
                    assert!((body.y - 15.).abs() <= 0.5 / physical + 1e-9);
                    assert_eq!(layout.seams[index], body.y + body.height / 2.);
                    assert!(body.x >= pillow.x && body.right() <= pillow.right());
                    assert!(body.bottom() + 2. <= layout.bottom);
                }
            }
        }
    }
    #[test]
    fn play_is_periodic_continuous_and_includes_hops_and_alternating_throws() {
        let mut activities = [false; 3];
        let mut sides = [false; 2];
        let mut previous = None;
        let mut highest = 12_f64;
        for n in 0..14401 {
            let result = choreography(n as f64 / 1000., 160.);
            activities[match result.activity {
                Activity::PillowFight => 0,
                Activity::Jumping => 1,
                Activity::Chasing => 2,
            }] = true;
            if let Some((side, _)) = result.throw {
                sides[side as usize] = true;
            }
            highest = highest.min(result.main.y);
            if let Some(last) = previous {
                assert!((result.main - last).length() < 0.2);
            }
            previous = Some(result.main);
        }
        assert!(highest < 0.);
        assert_eq!(activities, [true; 3]);
        assert_eq!(sides, [true; 2]);
        assert_eq!(choreography(0., 160.).main, choreography(14.4, 160.).main);
    }
}
