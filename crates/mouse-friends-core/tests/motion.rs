use mouse_friends_core::{
    gait::{Gait, GaitOptions},
    motion::{Orbit, OrbitOptions, Point, PointerVelocity},
};
use std::f64::consts::{PI, TAU};

#[test]
fn repeated_turns_stay_normalized_and_prediction_is_bounded() {
    let mut velocity = PointerVelocity::default();
    for n in 0..12000 {
        let angle = n as f64 * 0.04;
        let pointer = Point::new(500. + angle.cos() * 120., 500. + angle.sin() * 120.);
        velocity.tick(pointer, 1. / 120., Some(pointer + Point::new(45., 0.)));
        assert!((velocity.prediction.unwrap() - pointer).length() <= 90.0000001);
        assert!(velocity.heading.is_none_or(|heading| heading.abs() <= PI));
    }
    velocity.tick(Point::new(10000., 10000.), 1. / 120., None);
    assert_eq!(velocity.velocity, Point::default());
    assert_eq!(velocity.heading, None);
}

#[test]
fn idle_motion_settles_and_warps_reset_without_a_tail() {
    let mut velocity = PointerVelocity::default();
    for n in 0..50 {
        velocity.tick(Point::new(n as f64 * 3., 70.), 0.016, None);
    }
    for _ in 0..100 {
        velocity.tick(Point::new(147., 70.), 0.016, None);
    }
    assert_eq!(velocity.velocity, Point::default());
    assert_eq!(velocity.prediction, Some(Point::new(147., 70.)));
    assert_eq!(Point::default().limited(0.), Point::default());
}

#[test]
fn orbit_keeps_full_radius_and_pauses_without_changing_phase() {
    let mut orbit = Orbit::default();
    let mut options = OrbitOptions {
        enabled: true,
        radius: Point::new(40., 25.),
        speed: 60.,
        clockwise: true,
    };
    for _ in 0..200 {
        orbit.tick(options, 0.016, true);
    }
    let position = orbit.offset;
    assert!(((position.x / 40.).powi(2) + (position.y / 25.).powi(2) - 1.).abs() < 0.000001);
    let phase = orbit.phase;
    assert_eq!(orbit.tick(options, 0.2, false), Point::default());
    assert_eq!(orbit.phase, phase);
    options.clockwise = false;
    for _ in 0..100 {
        orbit.tick(options, 0.016, true);
    }
    let phase = orbit.phase;
    orbit.tick(options, 0.016, true);
    let difference = orbit.phase - phase;
    assert!(difference.sin().atan2(difference.cos()) < 0.);
    options.enabled = false;
    for _ in 0..200 {
        orbit.tick(options, 0.016, true);
    }
    assert_eq!(orbit.offset, Point::default());
}

#[test]
fn all_joint_options_plant_feet_and_survive_high_speed_turns() {
    for joints in 1..=3 {
        let mut gait = Gait::default();
        let options = GaitOptions {
            span: 34.02,
            bend: 3.,
            joints,
        };
        let initial = gait.tick(Point::new(500., 500.), 0.016, options, None, None, None);
        for _ in 0..20 {
            let geometry = gait.tick(Point::new(500., 500.), 0.016, options, None, None, None);
            assert_eq!(geometry[0].points, initial[0].points);
        }
        for n in 0..6000 {
            let a = n as f64 * TAU / 83.;
            let center = Point::new(500. + a.cos() * 150., 500. + a.sin() * 150.);
            let velocity = Point::new(-a.sin() * 1800., a.cos() * 1800.);
            let legs = gait.tick(
                center,
                1. / 120.,
                options,
                Some(center + velocity * 0.085),
                Some(velocity),
                Some(a),
            );
            assert_eq!(legs.len(), 8);
            for leg in legs {
                assert_eq!(leg.points.len(), joints + 2);
                assert_eq!(leg.points[0], center);
                for point in leg.points {
                    assert!(point.x.is_finite() && point.y.is_finite());
                    assert!((point - center).length() < options.span * 2.5 + 8.);
                }
            }
        }
    }
}
