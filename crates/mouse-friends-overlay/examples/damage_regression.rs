//! Compare full-frame uploads with the retained RGBA damage path in Xvfb.
use anyhow::{Result, ensure};
use mouse_friends_overlay::Renderer;
use x11rb::protocol::xproto::*;

fn frame(width: u16, height: u16, seed: u8) -> Vec<u8> {
    let mut pixels = vec![0; usize::from(width) * usize::from(height) * 4];
    for y in 0..height {
        for x in 0..width {
            let index = (usize::from(y) * usize::from(width) + usize::from(x)) * 4;
            let edge = (x < 3 || y < 3 || x + 3 >= width || y + 3 >= height) as u8;
            let alpha = if edge == 1 {
                0
            } else {
                80 + ((x * 7 + y * 11 + u16::from(seed)) % 176) as u8
            };
            pixels[index..index + 4].copy_from_slice(&[
                seed.wrapping_add(x as u8),
                seed.wrapping_add(y as u8),
                seed.wrapping_add((x + y) as u8),
                alpha,
            ]);
        }
    }
    pixels
}

fn x11_bytes(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect()
}

fn visible_x11_bytes(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|p| {
            if p[3] == 0 {
                [0, 0, 0, 0]
            } else {
                [p[2], p[1], p[0], p[3]]
            }
        })
        .collect()
}

fn paint_rect(
    pixels: &mut [u8],
    width: u16,
    x: u16,
    y: u16,
    rect_width: u16,
    rect_height: u16,
    value: [u8; 4],
) {
    for row in y..y + rect_height {
        for column in x..x + rect_width {
            let index = (usize::from(row) * usize::from(width) + usize::from(column)) * 4;
            pixels[index..index + 4].copy_from_slice(&value);
        }
    }
}

fn capture(window: Window) -> Result<(u16, u16, Vec<u8>)> {
    let (connection, _) = x11rb::connect(None)?;
    let geometry = connection.get_geometry(window)?.reply()?;
    let image = connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            window,
            0,
            0,
            geometry.width,
            geometry.height,
            u32::MAX,
        )?
        .reply()?;
    Ok((geometry.width, geometry.height, image.data))
}

fn compare(
    full: &Renderer,
    full_name: &str,
    partial: &Renderer,
    partial_name: &str,
    label: &str,
    expected_rgba: &[u8],
    expected_width: u16,
    expected_height: u16,
) -> Result<()> {
    let full_window = full.window_id(full_name).unwrap();
    let partial_window = partial.window_id(partial_name).unwrap();
    let full_pixels = capture(full_window)?;
    let partial_pixels = capture(partial_window)?;
    ensure!(
        full_pixels == partial_pixels,
        "X11 backing pixels differ after {label}"
    );
    let expected = visible_x11_bytes(expected_rgba);
    for y in 0..expected_height {
        let actual_start = usize::from(y) * usize::from(full_pixels.0) * 4;
        let expected_start = usize::from(y) * usize::from(expected_width) * 4;
        let row_bytes = usize::from(expected_width) * 4;
        ensure!(
            full_pixels.2.get(actual_start..actual_start + row_bytes)
                == expected.get(expected_start..expected_start + row_bytes),
            "X11 channel bytes differ from the historical RGBA-to-BGRA upload after {label}"
        );
    }
    let mut full_shape = full.visible_rectangles(full_name)?;
    let mut partial_shape = partial.visible_rectangles(partial_name)?;
    full_shape.sort_by_key(|r| (r.y, r.x, r.width, r.height));
    partial_shape.sort_by_key(|r| (r.y, r.x, r.width, r.height));
    let full_shape = full_shape
        .iter()
        .map(|r| (r.x, r.y, r.width, r.height))
        .collect::<Vec<_>>();
    let partial_shape = partial_shape
        .iter()
        .map(|r| (r.x, r.y, r.width, r.height))
        .collect::<Vec<_>>();
    ensure!(
        full_shape == partial_shape,
        "X11 shapes differ after {label}"
    );
    Ok(())
}

fn main() -> Result<()> {
    let mut full = Renderer::new(false)?;
    let mut partial = Renderer::new(false)?;
    let position = (20, 30);
    let width = 72;
    let height = 60;
    let base = frame(width, height, 17);
    full.present(
        "full",
        position.0,
        position.1,
        width,
        height,
        &x11_bytes(&base),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        width,
        height,
        &base,
        Rectangle {
            x: 0,
            y: 0,
            width,
            height,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "initial paint",
        &base,
        width,
        height,
    )?;

    let mut color = base.clone();
    paint_rect(&mut color, width, 8, 8, 11, 13, [231, 41, 92, 190]);
    full.present(
        "full",
        position.0,
        position.1,
        width,
        height,
        &x11_bytes(&color),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        width,
        height,
        &color,
        Rectangle {
            x: 8,
            y: 8,
            width: 11,
            height: 13,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "same-alpha color paint",
        &color,
        width,
        height,
    )?;

    let mut erased = color.clone();
    paint_rect(&mut erased, width, 36, 11, 16, 25, [0, 0, 0, 0]);
    full.present(
        "full",
        position.0,
        position.1,
        width,
        height,
        &x11_bytes(&erased),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        width,
        height,
        &erased,
        Rectangle {
            x: 36,
            y: 11,
            width: 16,
            height: 25,
        },
    )?;
    compare(
        &full, "full", &partial, "partial", "erase", &erased, width, height,
    )?;

    let mut alpha = erased.clone();
    paint_rect(&mut alpha, width, 5, 5, 18, 16, [24, 88, 180, 47]);
    full.present(
        "full",
        position.0,
        position.1,
        width,
        height,
        &x11_bytes(&alpha),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        width,
        height,
        &alpha,
        Rectangle {
            x: 5,
            y: 5,
            width: 18,
            height: 16,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "alpha-only update",
        &alpha,
        width,
        height,
    )?;

    let mut shape = alpha.clone();
    for y in 5_u16..21 {
        for x in 5_u16..23 {
            if (x + y) % 3 == 0 {
                let index = (usize::from(y) * usize::from(width) + usize::from(x)) * 4;
                shape[index + 3] = 0;
            }
        }
    }
    full.present(
        "full",
        position.0,
        position.1,
        width,
        height,
        &x11_bytes(&shape),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        width,
        height,
        &shape,
        Rectangle {
            x: 5,
            y: 5,
            width: 18,
            height: 16,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "same-area shape change",
        &shape,
        width,
        height,
    )?;

    let small_width = 39;
    let small_height = 31;
    let small = frame(small_width, small_height, 73);
    full.present(
        "full",
        position.0,
        position.1,
        small_width,
        small_height,
        &x11_bytes(&small),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        small_width,
        small_height,
        &small,
        Rectangle {
            x: 0,
            y: 0,
            width: small_width,
            height: small_height,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "shrink",
        &small,
        small_width,
        small_height,
    )?;

    let large_width = 150;
    let large_height = 90;
    let large = frame(large_width, large_height, 109);
    full.present(
        "full",
        position.0,
        position.1,
        large_width,
        large_height,
        &x11_bytes(&large),
        true,
    )?;
    partial.present_rgba_damage(
        "partial",
        position,
        large_width,
        large_height,
        &large,
        Rectangle {
            x: 0,
            y: 0,
            width: large_width,
            height: large_height,
        },
    )?;
    compare(
        &full,
        "full",
        &partial,
        "partial",
        "grow",
        &large,
        large_width,
        large_height,
    )?;
    println!("{{\"scenarios\":6,\"pixel_exact\":true,\"shape_exact\":true}}");
    Ok(())
}
