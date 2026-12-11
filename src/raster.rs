//! MDI-paden naar pixels, voor Quick Settings-tegels en widgets (Android-bitmaps, ARGB).

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

fn build(d: &str) -> Option<tiny_skia::Path> {
    use svgtypes::SimplePathSegment as S;
    let mut pb = PathBuilder::new();
    for seg in svgtypes::SimplifyingPathParser::from(d) {
        match seg.ok()? {
            S::MoveTo { x, y } => pb.move_to(x as f32, y as f32),
            S::LineTo { x, y } => pb.line_to(x as f32, y as f32),
            S::CurveTo { x1, y1, x2, y2, x, y } => pb.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32),
            S::Quadratic { x1, y1, x, y } => pb.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            S::ClosePath => pb.close(),
        }
    }
    pb.finish()
}

/// Tekent `path` (24×24-viewbox) in `argb` op een vierkant van `size` pixels.
pub fn icon(path: &str, size: u32, argb: u32) -> Vec<i32> {
    let size = size.clamp(8, 512);
    let mut pm = Pixmap::new(size, size).expect("pixmap");
    if let Some(p) = build(path) {
        let mut paint = Paint::default();
        paint.set_color_rgba8((argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8);
        paint.anti_alias = true;
        let s = size as f32 / 24.0;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::from_scale(s, s), None);
    }
    // Bitmap.setPixels verwacht niet-voorvermenigvuldigde ARGB
    pm.pixels()
        .iter()
        .map(|c| {
            let c = c.demultiply();
            ((c.alpha() as u32) << 24 | (c.red() as u32) << 16 | (c.green() as u32) << 8 | c.blue() as u32) as i32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn draws() {
        let px = super::icon(crate::icons::path("lightbulb"), 48, 0xFFFFFFFF);
        assert_eq!(px.len(), 48 * 48);
        assert!(px.iter().any(|p| (*p as u32) >> 24 == 255));
    }
}
