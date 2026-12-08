//! Focused native clipping check: no desktop window is mapped or input moved.
#[allow(dead_code)]
#[path = "../src/graphics.rs"]
mod graphics;
use anyhow::{Result, ensure};
use mouse_friends_art::canvas::{Pixmap, PixmapPaint, Transform};
use mouse_friends_core::{
    gait::{Gait, GaitOptions},
    motion::Point,
};
fn main() -> Result<()> {
    let directory = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/bee-walking-check".into());
    std::fs::create_dir_all(&directory)?;
    let mut renderer = mouse_friends_overlay::Renderer::new(false)?;
    let mut checked = 0;
    let mut old_gap_pixels = 0;
    let mut sheet = Pixmap::new(256 * 6, 256 * 3).unwrap();
    for joints in 1..=3 {
        let mut gait = Gait::default();
        for index in 0..180 {
            let angle = index as f64 * 0.08;
            let root = Point::new(128. + angle.cos() * 14., 128. + angle.sin() * 14.);
            let velocity = Point::new(-angle.sin() * 750., angle.cos() * 750.);
            let legs = gait.tick(
                root,
                1. / 60.,
                GaitOptions {
                    span: 34.02,
                    bend: 1.37,
                    joints,
                },
                Some(root + velocity * 0.085),
                Some(velocity),
                Some(angle),
            );
            let mut image = graphics::blank(256, 256)?;
            graphics::legs(&mut image, &legs, Point::default());
            let bytes: Vec<_> = image
                .data()
                .chunks_exact(4)
                .flat_map(|p| [p[2], p[1], p[0], p[3]])
                .collect();
            renderer.present("walking-check", -2000, -2000, 256, 256, &bytes, false)?;
            let rectangles = renderer.visible_rectangles("walking-check")?;
            let mut covered = vec![false; 256 * 256];
            for rect in rectangles {
                for y in rect.y as usize..rect.y as usize + rect.height as usize {
                    for x in rect.x as usize..rect.x as usize + rect.width as usize {
                        covered[y * 256 + x] = true;
                    }
                }
            }
            for (index, &covered) in covered.iter().enumerate() {
                ensure!(
                    covered == (image.data()[index * 4 + 3] != 0),
                    "Native mask exposed a transparent gap or clipped an antialiased pixel"
                );
            }
            for y in 0..256 {
                let row = &image.data()[y * 1024..(y + 1) * 1024];
                let left = (0..256).find(|x| row[x * 4 + 3] != 0);
                let right = (0..256).rfind(|x| row[x * 4 + 3] != 0);
                if let (Some(left), Some(right)) = (left, right) {
                    old_gap_pixels += (left..=right).filter(|x| row[x * 4 + 3] == 0).count();
                }
            }
            if index % 30 == 0 {
                let x = (index / 30) * 256;
                let y = (joints - 1) * 256;
                sheet.draw_pixmap(
                    x as i32,
                    y as i32,
                    image.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            checked += 1;
        }
    }
    sheet.save_png(std::path::Path::new(&directory).join("turning-legs.png"))?;
    let result = serde_json::json!({"turning_frames":checked,"joint_counts":[1,2,3],"unpainted_gap_pixels_previously_inside_native_shape":old_gap_pixels,"transparent_pixels_inside_new_shape":0,"antialiased_pixels_preserved":true,"desktop_windows_mapped":false});
    std::fs::write(
        std::path::Path::new(&directory).join("results.json"),
        format!("{result:#}\n"),
    )?;
    println!("{result:#}");
    Ok(())
}
