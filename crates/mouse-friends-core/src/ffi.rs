//! Temporary C ABI for parity migration. Rust owns each state; caller owns a
//! handle until `mouse_friends_core_free` and releases replies with `mouse_friends_core_string_free`.
use crate::{
    gait::{Gait, GaitOptions},
    motion::{Orbit, OrbitOptions, Point, PointerVelocity},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
};

#[derive(Default)]
struct State {
    velocity: PointerVelocity,
    orbit: Orbit,
    gait: Gait,
}
#[derive(Deserialize)]
struct Request {
    op: String,
    #[serde(default)]
    point: Option<[f64; 2]>,
    #[serde(default)]
    dt: f64,
    #[serde(default)]
    intent: Option<[f64; 2]>,
    #[serde(default)]
    velocity: Option<[f64; 2]>,
    #[serde(default)]
    heading: Option<f64>,
    #[serde(default)]
    options: Value,
    #[serde(default = "yes")]
    active: bool,
}
fn yes() -> bool {
    true
}
fn point(v: [f64; 2]) -> Point {
    Point::new(v[0], v[1])
}
fn pair(v: Point) -> [f64; 2] {
    [v.x, v.y]
}
fn run(state: &mut State, request: Request) -> Result<Value, String> {
    let dt = request.dt;
    if !dt.is_finite() || dt < 0. {
        return Err("Invalid frame duration".into());
    }
    let result = match request.op.as_str() {
        "normalize" => Value::Object(crate::settings::normalize(&request.options)),
        "choreography" => serde_json::to_value(crate::rest::choreography(
            dt,
            request.options["width"].as_f64().unwrap_or(96.),
        ))
        .map_err(|e| e.to_string())?,
        "cozy-layout" => {
            let options = &request.options;
            let image: crate::image::Image =
                serde_json::from_value(options["image"].clone()).map_err(|e| e.to_string())?;
            let bounds = image
                .opaque_bounds(80)
                .ok_or("The native cursor has no visible body")?;
            let settings = &options["settings"];
            let layout = crate::rest::cozy_layout(
                bounds,
                Point::new(image.width as f64, image.height as f64),
                point(request.point.ok_or("Missing hotspot")?),
                crate::rest::CozyOptions {
                    rest_scale: settings["rest_scale"].as_f64().unwrap_or(1.),
                    scale: settings["scale"].as_f64().unwrap_or(0.64),
                    max_size: settings["max_size"].as_f64().unwrap_or(22.),
                    extended: settings["rest_style"]
                        .as_str()
                        .unwrap_or("")
                        .starts_with("extended_"),
                },
            );
            serde_json::to_value(layout).map_err(|e| e.to_string())?
        }
        "gait-geometry" => {
            let legs = state.gait.geometry(
                request.options["span"].as_f64().unwrap_or(42.),
                request.options["bend"].as_f64().unwrap_or(1.),
                request.options["joints"].as_u64().unwrap_or(2).clamp(1, 3) as usize,
            );
            json!({"segments":legs.into_iter().map(|leg|json!({"points":leg.points.into_iter().map(pair).collect::<Vec<_>>(),"lift":leg.lift})).collect::<Vec<_>>()})
        }
        "velocity-reset" => {
            state.velocity.reset(request.point.map(point));
            json!({})
        }
        "velocity" => {
            state.velocity.tick(
                point(request.point.ok_or("Missing pointer")?),
                dt,
                request.intent.map(point),
            );
            json!({"velocity":pair(state.velocity.velocity),"heading":state.velocity.heading,
                   "prediction":state.velocity.prediction.map(pair)})
        }
        "orbit" => {
            let s = request.options;
            let options = OrbitOptions {
                enabled: s["orbit_enabled"].as_bool().unwrap_or(false),
                radius: Point::new(
                    s["orbit_radius_x"].as_f64().unwrap_or(24.),
                    s["orbit_radius_y"].as_f64().unwrap_or(18.),
                ),
                speed: s["orbit_speed"].as_f64().unwrap_or(12.),
                clockwise: s["orbit_clockwise"].as_bool().unwrap_or(true),
            };
            let offset = state.orbit.tick(options, dt, request.active);
            json!({"phase":state.orbit.phase,"amount":state.orbit.amount,"offset":pair(offset),
                   "radius":state.orbit.radius.map(pair),"speed":state.orbit.speed})
        }
        "gait" => {
            let options = GaitOptions {
                span: request.options["span"]
                    .as_f64()
                    .unwrap_or(42.)
                    .clamp(1., 1024.),
                bend: request.options["bend"].as_f64().unwrap_or(1.).clamp(0., 3.),
                joints: request.options["joints"].as_u64().unwrap_or(2).clamp(1, 3) as usize,
            };
            let legs = state.gait.tick(
                point(request.point.ok_or("Missing body")?),
                dt,
                options,
                request.intent.map(point),
                request.velocity.map(point),
                request.heading,
            );
            json!({"center":state.gait.center.map(pair),"heading":state.gait.heading,"velocity":pair(state.gait.velocity),
                "segments":legs.into_iter().map(|leg|json!({"points":leg.points.into_iter().map(pair).collect::<Vec<_>>(),"lift":leg.lift})).collect::<Vec<_>>(),
                "feet":state.gait.feet.iter().map(|foot|json!({"foot":pair(foot.point),"start":pair(foot.start),
                        "target":pair(foot.target),"t":foot.progress,"strained":foot.strained})).collect::<Vec<_>>()})
        }
        _ => return Err("Unknown core operation".into()),
    };
    Ok(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn mouse_friends_core_new() -> *mut std::ffi::c_void {
    Box::into_raw(Box::new(State::default())).cast()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mouse_friends_core_free(handle: *mut std::ffi::c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<State>()) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mouse_friends_core_step(
    handle: *mut std::ffi::c_void,
    input: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<Value, String> {
        if handle.is_null() || input.is_null() {
            return Err("Null core argument".into());
        }
        let text = unsafe { CStr::from_ptr(input) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let request = serde_json::from_str(text).map_err(|e| e.to_string())?;
        run(unsafe { &mut *handle.cast::<State>() }, request)
    }));
    let value = match result {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => json!({"error":error}),
        Err(_) => json!({"error":"Rust core panicked"}),
    };
    CString::new(value.to_string()).unwrap().into_raw()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mouse_friends_core_string_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

/// `bytes` must point to `length` readable bytes for this call. No pointer is
/// retained. `bay` is null for detection, or four coordinates for a border check.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bee_detect_bgra(
    bytes: *const u8,
    length: usize,
    width: usize,
    height: usize,
    stride: usize,
    bay: *const usize,
) -> *mut c_char {
    let result = catch_unwind(|| {
        if bytes.is_null() || length > 256 * 1024 * 1024 {
            return json!({"error":"Invalid image buffer"});
        }
        let bytes = unsafe { std::slice::from_raw_parts(bytes, length) };
        let frame = crate::detection::Frame {
            width,
            height,
            stride,
            bytes,
        };
        if !frame.valid() {
            return json!({"error":"Invalid image dimensions"});
        }
        if bay.is_null() {
            json!({"bay":frame.detect()})
        } else {
            let bay = unsafe { std::slice::from_raw_parts(bay, 4) };
            json!({"clear":frame.perimeter_clear([bay[0],bay[1],bay[2],bay[3]])})
        }
    })
    .unwrap_or_else(|_| json!({"error":"Rust detector panicked"}));
    CString::new(result.to_string()).unwrap().into_raw()
}
