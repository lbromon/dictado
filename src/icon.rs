//! Voice becoming text: a text cursor between sound bars. Drawn here at whatever size the taskbar wants.

/// Distance inside (> 0) a rounded box centred at (cx, cy), in units of the 16 x 16 design.
fn inside(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - cx).abs() - w / 2.0 + r, (y - cy).abs() - h / 2.0 + r);
    r - dx.max(0.0).hypot(dy.max(0.0)) - dx.max(dy).min(0.0)
}

/// BGRA rows from the top.
pub fn draw(n: usize) -> Vec<u8> {
    const CORAL: [f32; 3] = [255.0, 90.0, 95.0];
    const BLUE: [f32; 3] = [90.0, 169.0, 255.0];
    const WHITE: [f32; 3] = [255.0; 3];
    // x, y, width, height, colour
    // x, y, width, height, colour: edges on whole pixels at 16 x 16, to stay sharp there
    let shapes = [
        (2.5, 8.0, 1.0, 4.0, CORAL),
        (5.0, 8.0, 2.0, 8.0, CORAL),
        (11.0, 8.0, 2.0, 8.0, BLUE),
        (13.5, 8.0, 1.0, 4.0, BLUE),
        (8.0, 8.0, 2.0, 11.0, WHITE),
        (8.0, 2.5, 4.0, 1.0, WHITE),
        (8.0, 13.5, 4.0, 1.0, WHITE),
    ];
    let px = n as f32 / 16.0;
    let mut out = Vec::with_capacity(n * n * 4);
    for i in 0..n * n {
        let (x, y) = (((i % n) as f32 + 0.5) / px, ((i / n) as f32 + 0.5) / px);
        let cover = |d: f32| (d * px + 0.5).clamp(0.0, 1.0);
        let mut c = [26.0, 26.0, 32.0];
        for (cx, cy, w, h, colour) in shapes {
            let a = cover(inside(x, y, cx, cy, w, h, 0.5));
            c = std::array::from_fn(|j| c[j] + (colour[j] - c[j]) * a);
        }
        let a = cover(inside(x, y, 8.0, 8.0, 16.0, 16.0, 3.8));
        out.extend([c[2] as u8, c[1] as u8, c[0] as u8, (a * 255.0) as u8]);
    }
    out
}

#[cfg(test)]
mod tests {
    /// ICON_OUT=folder cargo test icon: raw BGRA pictures to look at.
    #[test]
    fn sizes() {
        for n in [16, 20, 24, 32, 48, 256] {
            let p = super::draw(n);
            assert_eq!((p.len(), p[3], p[(n * n / 2 + n / 2) * 4 + 3]), (n * n * 4, 0, 255));
            if let Ok(d) = std::env::var("ICON_OUT") {
                std::fs::write(format!("{d}/icon{n}.raw"), p).unwrap();
            }
        }
    }
}
