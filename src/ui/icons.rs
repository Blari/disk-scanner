use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Shape, Stroke};
pub use lucide_icons::Icon;

/// Render a crisp Lucide vector icon glyph centered at `center`.
#[inline]
pub fn draw_icon(painter: &Painter, center: Pos2, icon: Icon, size: f32, color: Color32) {
    let ch = char::from(icon);
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        s,
        FontId::new(size, FontFamily::Name("lucide".into())),
        color,
    );
}

/// Draw the miniature colorful sunburst app logo matching the design mockup.
pub fn draw_logo(painter: &Painter, center: Pos2, radius: f32) {
    let colors = [
        Color32::from_rgb(235, 94, 91),   // Coral
        Color32::from_rgb(245, 166, 35),  // Amber
        Color32::from_rgb(46, 204, 113),  // Emerald
        Color32::from_rgb(28, 179, 154),  // Teal
        Color32::from_rgb(82, 122, 247),  // Blue
        Color32::from_rgb(156, 107, 255), // Violet
        Color32::from_rgb(236, 98, 162),  // Rose
        Color32::from_rgb(66, 198, 175),  // Aqua
    ];
    let n = colors.len();
    let inner_r = radius * 0.42;
    let gap = 0.09_f32;
    for (i, &col) in colors.iter().enumerate() {
        let a0 = -FRAC_PI_2 + (i as f32 / n as f32) * TAU + gap;
        let a1 = -FRAC_PI_2 + ((i + 1) as f32 / n as f32) * TAU - gap;
        let mid_a = (a0 + a1) * 0.5;
        let r_mid = (inner_r + radius) * 0.5;
        let p0 = Pos2::new(center.x + a0.cos() * r_mid, center.y + a0.sin() * r_mid);
        let p1 = Pos2::new(center.x + mid_a.cos() * r_mid, center.y + mid_a.sin() * r_mid);
        let p2 = Pos2::new(center.x + a1.cos() * r_mid, center.y + a1.sin() * r_mid);
        painter.add(Shape::line(
            vec![p0, p1, p2],
            Stroke::new((radius - inner_r).max(2.0), col),
        ));
    }
}
