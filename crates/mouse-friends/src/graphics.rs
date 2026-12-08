use anyhow::{Context, Result};
use mouse_friends_art::{Palette, canvas::*, color_shade, native_image, render_svg};
use mouse_friends_core::{
    gait::Leg, geometry::Rect, image::Image, motion::Point, rest::CozyLayout,
};
use serde_json::Value;
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};

/// Recolored cursor pixels are stable until the source cursor or appearance
/// settings change. Keeping this cache with the daemon avoids a global lock and
/// preserves the original pixels for every fractional draw position.
#[derive(Default)]
pub struct BeeCache {
    source: Option<Arc<Image>>,
    body: [u8; 3],
    dark: [u8; 3],
    stripes: bool,
    pixmap: Option<Pixmap>,
}

impl BeeCache {
    fn matches(&self, sample: &Arc<Image>, body: [u8; 3], dark: [u8; 3], stripes: bool) -> bool {
        self.body == body
            && self.dark == dark
            && self.stripes == stripes
            && self
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, sample))
    }

    fn image(
        &mut self,
        sample: &Arc<Image>,
        body: [u8; 3],
        dark: [u8; 3],
        stripes: bool,
    ) -> Option<&Pixmap> {
        if !self.matches(sample, body, dark, stripes) {
            let recolored = sample.bee(body, dark, stripes);
            self.source = Some(sample.clone());
            self.body = body;
            self.dark = dark;
            self.stripes = stripes;
            self.pixmap = native_image(&recolored);
        }
        self.pixmap.as_ref()
    }
}

pub fn n(settings: &Value, key: &str) -> f64 {
    settings[key].as_f64().unwrap_or(0.)
}
pub fn b(settings: &Value, key: &str) -> bool {
    settings[key].as_bool().unwrap_or(false)
}
pub fn rgb(settings: &Value, key: &str) -> [u8; 3] {
    mouse_friends_art::parse_color(settings[key].as_str().unwrap_or("#ffffff")).unwrap_or([255; 3])
}
pub fn palette(settings: &Value) -> Palette {
    Palette {
        body: rgb(settings, "rest_color"),
        accent: rgb(settings, "rest_accent_color"),
    }
}
pub fn blank(width: u32, height: u32) -> Result<Pixmap> {
    Pixmap::new(width, height).context("Invalid overlay size")
}
pub fn draw_bitmap(
    target: &mut Pixmap,
    source: &Pixmap,
    rect: Rect,
    opacity: f32,
    mask: Option<&Mask>,
) {
    let scale_x = rect.width as f32 / source.width() as f32;
    let scale_y = rect.height as f32 / source.height() as f32;
    target.draw_pixmap(
        0,
        0,
        source.as_ref(),
        &PixmapPaint {
            opacity,
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_row(scale_x, 0., 0., scale_y, rect.x as f32, rect.y as f32),
        mask,
    );
}
fn svg(width: f64, height: f64, content: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{content}</svg>"#
    )
}

pub fn fallback() -> Image {
    let art=render_svg(&svg(32.,32.,r##"<path d="M4 3 L4 25 L10 20 L15 29 L19 27 L14 18 L23 18 Z" fill="#f7fafb" stroke="#293137" stroke-width="1.3"/>"##),32,32).unwrap();
    Image {
        width: 32,
        height: 32,
        pixels: art
            .data()
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes([p[2], p[1], p[0], p[3]]))
            .collect(),
    }
}
// The two wing ellipses use the SVG renderer's quarter-arc conversion and
// tolerance. Drawing the identical cubic paths directly avoids parsing an
// SVG document for each live cursor sample.
fn wings(picture: &mut Pixmap, settings: &Value, x: f64, y: f64, flap: f64) {
    let mut fill = Paint::default();
    let [r, g, b] = rgb(settings, "wing_color");
    fill.set_color_rgba8(r, g, b, 205);
    let mut edge = Paint::default();
    edge.set_color_rgba8(111, 94, 38, 175);
    let stroke = Stroke {
        width: 0.65,
        ..Stroke::default()
    };
    let scale = n(settings, "wing_scale") as f32;
    let group = Transform::from_row(scale, 0., 0., scale, x as f32, y as f32);
    let cy = (-2.1 * flap) as f32;
    let ry = (2.5 * flap) as f32;
    let rx = 1.8_f32;
    for (cx, degrees) in [(-1.3_f32, -32_f64), (1.9, 32.)] {
        let mut path = PathBuilder::new();
        let mut previous = kurbo::Point::new(f64::from(cx + rx), f64::from(cy));
        path.move_to(previous.x as f32, previous.y as f32);
        for (ex, ey) in [(cx, cy + ry), (cx - rx, cy), (cx, cy - ry), (cx + rx, cy)] {
            let end = kurbo::Point::new(ex.into(), ey.into());
            let arc = kurbo::SvgArc {
                from: previous,
                to: end,
                radii: kurbo::Vec2::new(rx.into(), ry.into()),
                x_rotation: 0.,
                large_arc: false,
                sweep: true,
            };
            if let Some(arc) = kurbo::Arc::from_svg_arc(&arc) {
                arc.to_cubic_beziers(0.1, |a, b, c| {
                    path.cubic_to(
                        a.x as f32, a.y as f32, b.x as f32, b.y as f32, c.x as f32, c.y as f32,
                    )
                });
            } else {
                path.line_to(ex, ey);
            }
            previous = end;
        }
        path.close();
        let path = path.finish().unwrap();
        let (sin, cos) = degrees.to_radians().sin_cos();
        let rotation = Transform::from_row(cos as f32, sin as f32, -sin as f32, cos as f32, 0., 0.);
        let transform = group.pre_concat(rotation);
        picture.fill_path(&path, &fill, FillRule::Winding, transform, None);
        picture.stroke_path(&path, &edge, &stroke, transform, None);
    }
}
/// Conservative bounds of the antialiased body and both rotated wings on the
/// original sprite canvas, including bilinear filtering at the cursor edges.
pub fn bee_ink(
    sample: &Image,
    hotspot: Point,
    settings: &Value,
    scale: f64,
    fraction: Point,
    pad: f64,
    picture: &Pixmap,
) -> IntRect {
    let x = pad + fraction.x - hotspot.x * scale;
    let y = pad + fraction.y - hotspot.y * scale;
    let w = f64::from(sample.width) * scale;
    let h = f64::from(sample.height) * scale;
    let r = if b(settings, "wings") {
        6. * n(settings, "wing_scale") + 2.
    } else {
        0.
    };
    let full = IntRect::from_xywh(0, 0, picture.width(), picture.height()).unwrap();
    IntRect::from_ltrb(
        (x.min(x + w * 0.48 - r) - 2.).floor() as i32,
        (y.min(y + h * 0.4 - r) - 2.).floor() as i32,
        ((x + w).max(x + w * 0.48 + r) + 2.).ceil() as i32,
        ((y + h).max(y + h * 0.4 + r) + 2.).ceil() as i32,
    )
    .and_then(|ink| ink.intersect(&full))
    .unwrap_or(full)
}

/// Paint only the occupied part of a translated sprite with the same nearest
/// pixel sampling and source-over blending as draw_pixmap at integer coordinates.
pub fn stamp(target: &mut Pixmap, sprite: &Pixmap, dest: IntRect, dx: i32, dy: i32) {
    let paint = Paint {
        shader: Pattern::new(
            sprite.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Nearest,
            1.,
            Transform::from_translate(dx as f32, dy as f32),
        ),
        anti_alias: false,
        ..Paint::default()
    };
    target.fill_rect(dest.to_rect(), &paint, Transform::identity(), None);
}
pub fn bee(
    cache: &mut BeeCache,
    sample: &Arc<Image>,
    hotspot: Point,
    settings: &Value,
    scale: f64,
    phase: f64,
    fraction: Point,
    pad: f64,
) -> Result<Pixmap> {
    let size = (pad * 2. + 32.).ceil() as u32;
    let mut picture = blank(size, size)?;
    let x = pad + fraction.x - hotspot.x * scale;
    let y = pad + fraction.y - hotspot.y * scale;
    let w = sample.width as f64 * scale;
    let h = sample.height as f64 * scale;
    if b(settings, "wings") {
        let flap = 0.75 + 0.25 * (phase * TAU).sin();
        if n(settings, "opacity") == 100. {
            wings(&mut picture, settings, x + w * 0.48, y + h * 0.4, flap);
        } else {
            let wing = settings["wing_color"].as_str().unwrap_or("#e2fafa");
            let wing_scale = n(settings, "wing_scale");
            let opacity = n(settings, "opacity") / 100.;
            let content = format!(
                r##"<g opacity="{opacity}" transform="translate({} {}) scale({wing_scale})" fill="{wing}" fill-opacity="0.804" stroke="#6f5e26" stroke-opacity="0.686" stroke-width=".65"><ellipse transform="rotate(-32)" cx="-1.3" cy="{}" rx="1.8" ry="{}"/><ellipse transform="rotate(32)" cx="1.9" cy="{}" rx="1.8" ry="{}"/></g>"##,
                x + w * 0.48,
                y + h * 0.4,
                -2.1 * flap,
                2.5 * flap,
                -2.1 * flap,
                2.5 * flap
            );
            picture = render_svg(&svg(size as f64, size as f64, &content), size, size)?;
        }
    }
    if let Some(image) = cache.image(
        sample,
        rgb(settings, "body_color"),
        rgb(settings, "stripe_color"),
        b(settings, "stripes"),
    ) {
        draw_bitmap(
            &mut picture,
            image,
            Rect::new(x, y, w, h),
            (n(settings, "opacity") / 100.) as f32,
            None,
        );
    }
    Ok(picture)
}

fn paint(color: &str) -> Paint<'static> {
    // Leg colors are fixed by the spider artwork. Avoid parsing the same
    // literals for every bone on every animation frame.
    let rgb = match color {
        "#100919" => [16, 9, 25],
        "#a268e4" => [162, 104, 228],
        "#170d25" => [23, 13, 37],
        "#be90ef" => [190, 144, 239],
        "#d5acf9" => [213, 172, 249],
        _ => mouse_friends_art::parse_color(color).unwrap_or([255; 3]),
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    paint
}
pub fn legs(picture: &mut Pixmap, legs: &[Leg], origin: Point) {
    // These paints and stroke descriptions are identical for every spider
    // bone. Keep them out of the per-segment loop, where legs are redrawn on
    // every animation frame.
    let outline = paint("#100919");
    let detail = paint("#a268e4");
    let outline_stroke = Stroke {
        width: 3.1,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let detail_stroke = Stroke {
        width: 1.25,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let hinge_fill = paint("#170d25");
    let hinge_stroke = paint("#be90ef");
    let toe_fill = paint("#d5acf9");
    let mut stroker = PathStroker::new();
    for leg in legs {
        let points: Vec<_> = leg
            .points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                Point::new(
                    point.x - origin.x,
                    point.y
                        - origin.y
                        - leg.lift * (PI * index as f64 / (leg.points.len() - 1) as f64).sin(),
                )
            })
            .collect();
        // Match the original QPainter renderer: each bone is an independent
        // round-ended segment. Joined, sharply folded polylines can produce
        // tiny stroke fragments when hinges overlap during a turn.
        let mut bones = Vec::with_capacity(points.len().saturating_sub(1));
        for pair in points.windows(2) {
            let delta = pair[1] - pair[0];
            let length = delta.length();
            if !length.is_finite() || length < 0.000001 {
                continue;
            }
            let mut builder = PathBuilder::new();
            builder.move_to(pair[0].x as f32, pair[0].y as f32);
            builder.line_to(pair[1].x as f32, pair[1].y as f32);
            let Some(path) = builder.finish() else {
                continue;
            };
            bones.push(path);
        }
        // Keep the original painter order: all outline bones, then all detail
        // bones. Building each segment path only once avoids duplicate path
        // construction without changing compositing at overlapping joints.
        for (color, stroke) in [(&outline, &outline_stroke), (&detail, &detail_stroke)] {
            for path in &bones {
                // These widths exceed one device pixel. tiny-skia fills their
                // stroked contour; reuse its stroker workspace across bones.
                if let Some(contour) = stroker.stroke(path, stroke, 1.) {
                    picture.fill_path(
                        &contour,
                        color,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        for point in &points[1..points.len() - 1] {
            if let Some(rect) = tiny_rect(Rect::new(point.x - 1.6, point.y - 1.6, 3.2, 3.2)) {
                let path = PathBuilder::from_rect(rect);
                picture.fill_path(
                    &path,
                    &hinge_fill,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                picture.stroke_path(
                    &path,
                    &hinge_stroke,
                    &Stroke {
                        width: 0.8,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
        let point = points.last().unwrap();
        if let Some(rect) = tiny_rect(Rect::new(point.x - 2.4, point.y - 2.4, 4.8, 4.8)) {
            picture.stroke_path(
                &PathBuilder::from_rect(rect),
                &hinge_stroke,
                &Stroke {
                    width: 0.8,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
        if let Some(path) = PathBuilder::from_circle(point.x as f32, point.y as f32, 0.9) {
            picture.fill_path(
                &path,
                &toe_fill,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}
fn tiny_rect(rect: Rect) -> Option<mouse_friends_art::canvas::Rect> {
    mouse_friends_art::canvas::Rect::from_xywh(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
    )
}
pub fn opacity(picture: &mut Pixmap, amount: f64) {
    if amount < 0.99999 {
        for channel in picture.data_mut() {
            *channel = (*channel as f64 * amount).round() as u8;
        }
    }
}
pub fn furniture(
    art: &mut mouse_friends_art::Art,
    settings: &Value,
    scale: f64,
    overhead: bool,
    resting: bool,
    phase: f64,
) -> Result<Pixmap> {
    let style = settings["rest_style"].as_str().unwrap_or("sofa");
    let width = if style.starts_with("extended_") {
        160.
    } else {
        96.
    };
    let mut picture = blank(
        (width * scale).ceil() as u32 + 8,
        (48. * scale).ceil() as u32 + 8,
    )?;
    if b(settings, "rest_glow") && resting {
        let color = settings["rest_accent_color"].as_str().unwrap_or("#fff0c8");
        let alpha = (35. + 15. * (phase * TAU).sin()) / 255.;
        let content = format!(
            r#"<g transform="translate(4 4) scale({scale})"><ellipse cx="{}" cy="24.5" rx="{}" ry="21.5" fill="{color}" opacity="{alpha}"/></g>"#,
            width / 2. - 1.,
            (width - 8.) / 2.
        );
        picture = render_svg(
            &svg(picture.width() as f64, picture.height() as f64, &content),
            picture.width(),
            picture.height(),
        )?;
    }
    let name = if overhead {
        format!(
            "overhead-{}",
            if style.ends_with("bed") {
                "extended_bed"
            } else {
                "extended_sofa"
            }
        )
    } else {
        format!("nostalgia-{style}")
    };
    let source = art.render(&name, scale as f32, palette(settings))?;
    draw_bitmap(
        &mut picture,
        &source,
        Rect::new(4., 4., source.width() as f64, source.height() as f64),
        1.,
        None,
    );
    opacity(&mut picture, n(settings, "rest_opacity") / 100.);
    Ok(picture)
}
pub fn cozy(settings: &Value, sample: &Image, layout: &CozyLayout, scale: f64) -> Result<Pixmap> {
    let width = (layout.width as f64 * scale).ceil() as u32 + 8;
    let height = (layout.height as f64 * scale).ceil() as u32 + 8;
    let color = palette(settings);
    let body = color_shade(color.body, 100., false);
    let accent = color_shade(color.accent, 100., false);
    let outline = color_shade(color.body, 190., false);
    let frame = color_shade(color.body, 115., false);
    let pillow_line = color_shade(color.accent, 135., false);
    let pillow_inset = color_shade(color.accent, 112., false);
    let bottom = layout.bottom;
    let bed_width = layout.width as f64;
    let mut base = String::new();
    if b(settings, "rest_glow") {
        base.push_str(&format!(
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{accent}" fill-opacity=".176"/>"#,
            bed_width / 2. - 1.,
            layout.height as f64 / 2. + 0.5,
            (bed_width - 8.) / 2.,
            (layout.height as f64 - 5.) / 2.
        ));
    }
    for x in [18., bed_width - 24.] {
        base.push_str(&format!(r##"<rect x="{x}" y="{}" width="6" height="7" rx="1.5" fill="#71523e" stroke="{outline}" stroke-width="1.6"/>"##,bottom-4.));
    }
    base.push_str(&format!(r##"<rect x="8" y="7" width="{}" height="{}" rx="6" fill="{frame}" stroke="{outline}" stroke-width="1.6"/><rect x="13" y="12" width="{}" height="{}" rx="5" fill="#fff9ee" stroke="{outline}" stroke-width="1.6"/>"##,bed_width-15.,bottom-9.,bed_width-25.,bottom-14.));
    for pillow in layout.pillows {
        base.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{accent}" stroke="{pillow_line}" stroke-width=".9"/><rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="{accent}" stroke="{pillow_inset}" stroke-width=".6"/>"#,pillow.x,pillow.y,pillow.width,pillow.height,pillow.x+2.,pillow.y+2.,pillow.width-4.,pillow.height-4.));
    }
    let group =
        |content: &str| format!(r#"<g transform="translate(4 4) scale({scale})">{content}</g>"#);
    let mut picture = render_svg(
        &svg(width as f64, height as f64, &group(&base)),
        width,
        height,
    )?;
    opacity(&mut picture, n(settings, "rest_opacity") / 100.);
    let bee = sample.bee(
        rgb(settings, "body_color"),
        rgb(settings, "stripe_color"),
        b(settings, "stripes"),
    );
    for (index, image) in [sample, &bee].into_iter().enumerate() {
        let mut mask = Mask::new(width, height).unwrap();
        if let Some(rect) = mouse_friends_art::canvas::Rect::from_xywh(
            4.,
            4.,
            bed_width as f32 * scale as f32,
            layout.seams[index] as f32 * scale as f32,
        ) {
            mask.fill_path(
                &PathBuilder::from_rect(rect),
                FillRule::Winding,
                false,
                Transform::identity(),
            );
        }
        let rect = layout.images[index];
        let rect = Rect::new(
            rect.x * scale + 4.,
            rect.y * scale + 4.,
            rect.width * scale,
            rect.height * scale,
        );
        if index == 1 && b(settings, "wings") {
            let wing = settings["wing_color"].as_str().unwrap_or("#e2fafa");
            let factor = n(settings, "wing_scale");
            let content = format!(
                r##"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{wing}" fill-opacity=".706" stroke="#6f5e26" stroke-opacity=".588" stroke-width=".55"/>"##,
                rect.x + rect.width * 0.48 - 1.1 * factor,
                rect.y + rect.height * 0.4 - 0.7 * factor,
                1.5 * factor,
                1.7 * factor
            );
            let wings = render_svg(&svg(width as f64, height as f64, &content), width, height)?;
            draw_bitmap(
                &mut picture,
                &wings,
                Rect::new(0., 0., width as f64, height as f64),
                (n(settings, "opacity") / 100.) as f32,
                Some(&mask),
            );
        }
        if let Some(source) = native_image(image) {
            draw_bitmap(
                &mut picture,
                &source,
                rect,
                if index == 0 {
                    1.
                } else {
                    (n(settings, "opacity") / 100.) as f32
                },
                Some(&mask),
            );
        }
    }
    let main = layout.bodies[0];
    let bee = layout.bodies[1];
    let [a, b] = layout.seams;
    let middle = (main.right() + bee.x) / 2.;
    let edge = format!(
        "M11 {a} L{} {a} C{middle} {a} {middle} {b} {} {b} L{} {b}",
        main.right() + 2.,
        bee.x - 2.,
        bed_width - 9.
    );
    let path = format!(
        "{edge} L{} {} Q{} {bottom} {} {bottom} L15 {bottom} Q11 {bottom} 11 {} Z",
        bed_width - 9.,
        bottom - 4.,
        bed_width - 9.,
        bed_width - 13.,
        bottom - 4.
    );
    let light = color_shade(color.body, 120., true);
    let crease = color_shade(color.body, 125., false);
    let alpha = n(settings, "rest_opacity") / 100.;
    let mut duvet = format!(
        r#"<defs><linearGradient id="duvet" x1="0" y1="{}" x2="0" y2="{bottom}" gradientUnits="userSpaceOnUse"><stop stop-color="{light}"/><stop offset="1" stop-color="{body}"/></linearGradient><clipPath id="sheet"><path d="{path}"/></clipPath></defs><g opacity="{alpha}"><path d="{path}" fill="url(#duvet)" stroke="{outline}" stroke-width="1.2"/><g clip-path="url(#sheet)"><path d="{edge}" transform="translate(0 1.8)" fill="none" stroke="{accent}" stroke-width="2.4"/>"#,
        a.min(b)
    );
    for (index, body) in layout.bodies.iter().enumerate() {
        duvet.push_str(&format!(
            r#"<path d="M{} {} L{} {}" stroke="{crease}" stroke-width=".65"/>"#,
            body.center().x,
            layout.seams[index] + 7.,
            body.center().x,
            bottom - 3.
        ));
    }
    duvet.push_str("</g></g>");
    let sheet = render_svg(
        &svg(width as f64, height as f64, &group(&duvet)),
        width,
        height,
    )?;
    draw_bitmap(
        &mut picture,
        &sheet,
        Rect::new(0., 0., width as f64, height as f64),
        1.,
        None,
    );
    Ok(picture)
}
pub fn play(
    settings: &Value,
    width: f64,
    main: Point,
    bee: Point,
    throw: Option<(u8, f64)>,
    scale: f64,
) -> Result<Pixmap> {
    let color = palette(settings);
    let accent = color_shade(color.accent, 100., false);
    let edge = color_shade(color.accent, 150., false);
    let light = color_shade(color.accent, 130., true);
    let mut content = String::new();
    let pillow = |x: f64, y: f64, angle: f64| {
        format!(
            r#"<g transform="translate({x} {y}) rotate({angle})"><rect x="-5" y="-4" width="10" height="8" rx="2.8" fill="{accent}" stroke="{edge}" stroke-width=".8"/><path d="M-2.8 -2.3 H2.8" stroke="{light}" stroke-width=".7"/></g>"#
        )
    };
    if let Some((side, u)) = throw {
        let swing = (PI * u).sin() * 45.;
        content.push_str(&pillow(
            main.x + 8.,
            main.y + 7.,
            25. + if side == 0 { swing } else { 0. },
        ));
        content.push_str(&pillow(
            bee.x - 5.,
            bee.y + 6.,
            -25. - if side == 1 { swing } else { 0. },
        ));
        let (start, end) = if side == 0 { (main, bee) } else { (bee, main) };
        let progress = ((u - 0.12) / 0.65).clamp(0., 1.);
        if u > 0.12 && u < 0.77 {
            let point = start.lerp(end, progress);
            content.push_str(&pillow(
                point.x,
                point.y + 6. - 13. * (PI * progress).sin(),
                progress * 220. * if side == 0 { 1. } else { -1. },
            ));
        }
        if u > 0.77 {
            let puff = (u - 0.77) / 0.23;
            for i in 0..7 {
                let angle = i as f64 * TAU / 7.;
                let x = end.x + angle.cos() * (4. + puff * 13.);
                let y = end.y + 5. + angle.sin() * (3. + puff * 9.);
                content.push_str(&format!(r#"<path d="M{} {} L{} {}" fill="none" stroke="{accent}" stroke-width=".9" opacity="{}"/>"#,x-1.3,y-1.5,x+1.3,y+1.5,1.-puff));
            }
        }
    } else {
        let shade = color_shade(color.body, 170., false);
        for point in [main, bee] {
            let height = (12. - point.y).max(0.);
            let radius = (5. - height * 0.12).max(2.);
            let alpha = (65. - 40_f64.min(height * 2.)) / 255.;
            content.push_str(&format!(r#"<ellipse cx="{}" cy="29.25" rx="{radius}" ry="1.25" fill="{shade}" opacity="{alpha}"/>"#,point.x+3.));
        }
    }
    let w = (width * scale).ceil() as u32 + 32;
    let h = (85. * scale).ceil() as u32 + 32;
    let group = format!(
        r#"<g opacity="{}" transform="translate(8 {}) scale({scale})">{content}</g>"#,
        n(settings, "rest_opacity") / 100.,
        32. * scale + 4.
    );
    render_svg(&svg(w as f64, h as f64, &group), w, h)
}
