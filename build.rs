use std::f32::consts::PI;
use tiny_skia::*;
fn symbol(size: u32) -> Vec<u8> {
    let mut p = Pixmap::new(size, size).unwrap();
    let tr = Transform::from_scale(size as f32 / 256., size as f32 / 256.);
    let mut fill = |path: Path, c: u32| {
        let mut paint = Paint::default();
        paint.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
        p.fill_path(&path, &paint, FillRule::Winding, tr, None);
    };
    let circle = |x, y, r| PathBuilder::from_circle(x, y, r).unwrap();
    fill(circle(128., 128., 126.), 0x46444e);
    fill(circle(128., 128., 121.), 0x1e1c24);
    let point = |a: f32, r: f32| (128. + a.cos() * r, 128. + a.sin() * r);
    for i in 0..8 {
        let a = i as f32 * PI / 4.;
        let selected = i == 7;
        let radius = if i % 2 == 0 { 67. } else { 97. };
        let (x, y) = point(a, radius);
        let mut line = PathBuilder::new();
        for (j, (b, r)) in [
            (a - 0.09, 36.),
            (a - 0.05, radius),
            (a + 0.05, radius),
            (a + 0.09, 36.),
        ]
        .into_iter()
        .enumerate()
        {
            let (u, v) = point(b, r);
            if j == 0 {
                line.move_to(u, v)
            } else {
                line.line_to(u, v)
            }
        }
        line.close();
        fill(
            line.finish().unwrap(),
            if selected { 0x5ae0be } else { 0x706a77 },
        );
        fill(
            circle(x, y, if selected { 25. } else { 18. }),
            if selected { 0x5ae0be } else { 0xe7e2dc },
        );
    }
    fill(circle(128., 128., 32.), 0x5ae0be);
    fill(
        circle(128., 128., if size < 28 { 13. } else { 20. }),
        0x1e1c24,
    );
    p.encode_png().unwrap()
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut payload = Vec::new();
    for n in sizes {
        let bytes = symbol(n);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bytes.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + payload.len()) as u32).to_le_bytes());
        payload.extend(bytes);
    }
    ico.extend(payload);
    let path = dir.join("WindowsPie.ico");
    std::fs::write(&path, ico).unwrap();
    std::fs::write(dir.join("WindowsPie.png"), symbol(256)).unwrap();
    let rc = dir.join("icon.rc");
    std::fs::write(
        &rc,
        format!(
            "101 ICON \"{}\"\n",
            path.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
