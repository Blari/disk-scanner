use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Draw the miniature colorful sunburst app logo matching the mockup.
pub fn draw_logo(painter: &Painter, center: Pos2, radius: f32) {
    let colors = [
        Color32::from_rgb(235, 94, 91),  // Coral
        Color32::from_rgb(245, 166, 35), // Amber
        Color32::from_rgb(46, 204, 113), // Emerald
        Color32::from_rgb(28, 179, 154), // Teal
        Color32::from_rgb(82, 122, 247), // Blue
        Color32::from_rgb(156, 107, 255),// Violet
        Color32::from_rgb(236, 98, 162), // Rose
        Color32::from_rgb(66, 198, 175), // Aqua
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

pub fn draw_folder(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.5;
    let stroke = Stroke::new(1.4_f32, color);
    let pts = vec![
        Pos2::new(center.x - s, center.y - s * 0.65),
        Pos2::new(center.x - s * 0.25, center.y - s * 0.65),
        Pos2::new(center.x - s * 0.05, center.y - s * 0.35),
        Pos2::new(center.x + s, center.y - s * 0.35),
        Pos2::new(center.x + s, center.y + s * 0.72),
        Pos2::new(center.x - s, center.y + s * 0.72),
        Pos2::new(center.x - s, center.y - s * 0.65),
    ];
    painter.add(Shape::line(pts, stroke));
}

pub fn draw_disks_stack(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.48;
    let stroke = Stroke::new(1.35_f32, color);
    let r_top = Rect::from_center_size(
        Pos2::new(center.x, center.y - s * 0.45),
        Vec2::new(s * 1.85, s * 0.72),
    );
    let r_bot = Rect::from_center_size(
        Pos2::new(center.x, center.y + s * 0.45),
        Vec2::new(s * 1.85, s * 0.72),
    );
    painter.rect_stroke(r_top, 2.5, stroke, eframe::egui::StrokeKind::Middle);
    painter.rect_stroke(r_bot, 2.5, stroke, eframe::egui::StrokeKind::Middle);
    painter.circle_filled(Pos2::new(center.x + s * 0.55, r_top.center().y), 1.1, color);
    painter.circle_filled(Pos2::new(center.x + s * 0.55, r_bot.center().y), 1.1, color);
}

pub fn draw_bolt(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.5;
    let pts = vec![
        Pos2::new(center.x + s * 0.15, center.y - s),
        Pos2::new(center.x - s * 0.55, center.y + s * 0.08),
        Pos2::new(center.x + s * 0.02, center.y + s * 0.08),
        Pos2::new(center.x - s * 0.18, center.y + s),
        Pos2::new(center.x + s * 0.55, center.y - s * 0.1),
        Pos2::new(center.x - s * 0.02, center.y - s * 0.1),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn draw_sun(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.24;
    let stroke = Stroke::new(1.4_f32, color);
    painter.circle_stroke(center, r, stroke);
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let p0 = Pos2::new(center.x + a.cos() * (r + 2.4), center.y + a.sin() * (r + 2.4));
        let p1 = Pos2::new(center.x + a.cos() * (r + 4.3), center.y + a.sin() * (r + 4.3));
        painter.line_segment([p0, p1], stroke);
    }
}

pub fn draw_moon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let stroke = Stroke::new(1.45_f32, color);
    let mut pts = Vec::with_capacity(20);
    for i in 0..=16 {
        let a = -0.3 + (i as f32 / 16.0) * 4.2;
        pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(Shape::line(pts, stroke));
    let mut inner = Vec::with_capacity(14);
    let c2 = Pos2::new(center.x + r * 0.42, center.y - r * 0.28);
    let r2 = r * 0.78;
    for i in 0..=12 {
        let a = 1.65 + (i as f32 / 12.0) * 2.55;
        inner.push(Pos2::new(c2.x + a.cos() * r2, c2.y + a.sin() * r2));
    }
    painter.add(Shape::line(inner, stroke));
}

pub fn draw_pie(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.45;
    let stroke = Stroke::new(1.5_f32, color);
    painter.circle_stroke(center, r, stroke);
    painter.line_segment([center, Pos2::new(center.x, center.y - r)], stroke);
    painter.line_segment(
        [center, Pos2::new(center.x + r * 0.86, center.y + r * 0.5)],
        stroke,
    );
}

pub fn draw_folder_up(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.48;
    let stroke = Stroke::new(1.45_f32, color);
    // Folder outline
    let pts = vec![
        Pos2::new(center.x - s, center.y - s * 0.65),
        Pos2::new(center.x - s * 0.22, center.y - s * 0.65),
        Pos2::new(center.x - s * 0.02, center.y - s * 0.35),
        Pos2::new(center.x + s, center.y - s * 0.35),
        Pos2::new(center.x + s, center.y + s * 0.75),
        Pos2::new(center.x - s, center.y + s * 0.75),
        Pos2::new(center.x - s, center.y - s * 0.65),
    ];
    painter.add(Shape::line(pts, stroke));
    // Up arrow inside
    let top = Pos2::new(center.x, center.y - s * 0.05);
    let bot = Pos2::new(center.x, center.y + s * 0.52);
    painter.line_segment([bot, top], stroke);
    painter.line_segment([top, Pos2::new(center.x - s * 0.32, center.y + s * 0.24)], stroke);
    painter.line_segment([top, Pos2::new(center.x + s * 0.32, center.y + s * 0.24)], stroke);
}

pub fn draw_arrow_left(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.44;
    let stroke = Stroke::new(1.55_f32, color);
    let left = Pos2::new(center.x - s, center.y);
    let right = Pos2::new(center.x + s, center.y);
    painter.line_segment([right, left], stroke);
    painter.line_segment([left, Pos2::new(center.x - s * 0.25, center.y - s * 0.65)], stroke);
    painter.line_segment([left, Pos2::new(center.x - s * 0.25, center.y + s * 0.65)], stroke);
}

pub fn draw_refresh(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let stroke = Stroke::new(1.5_f32, color);
    let steps = 20;
    let a_start = -0.55_f32;
    let a_end = TAU - 1.15_f32;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = a_start + (i as f32 / steps as f32) * (a_end - a_start);
        pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(Shape::line(pts, stroke));
    let tip = Pos2::new(center.x + a_start.cos() * r, center.y + a_start.sin() * r);
    painter.line_segment([tip, Pos2::new(tip.x - 4.2, tip.y - 1.2)], stroke);
    painter.line_segment([tip, Pos2::new(tip.x + 0.5, tip.y - 4.5)], stroke);
}

pub fn draw_trash(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.46;
    let stroke = Stroke::new(1.45_f32, color);
    // Lid
    painter.line_segment(
        [
            Pos2::new(center.x - s * 0.85, center.y - s * 0.55),
            Pos2::new(center.x + s * 0.85, center.y - s * 0.55),
        ],
        stroke,
    );
    // Handle
    painter.line_segment(
        [
            Pos2::new(center.x - s * 0.32, center.y - s * 0.55),
            Pos2::new(center.x - s * 0.32, center.y - s * 0.85),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - s * 0.32, center.y - s * 0.85),
            Pos2::new(center.x + s * 0.32, center.y - s * 0.85),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + s * 0.32, center.y - s * 0.85),
            Pos2::new(center.x + s * 0.32, center.y - s * 0.55),
        ],
        stroke,
    );
    // Bin body
    let body = vec![
        Pos2::new(center.x - s * 0.65, center.y - s * 0.55),
        Pos2::new(center.x - s * 0.52, center.y + s * 0.85),
        Pos2::new(center.x + s * 0.52, center.y + s * 0.85),
        Pos2::new(center.x + s * 0.65, center.y - s * 0.55),
    ];
    painter.add(Shape::line(body, stroke));
    // Inner slats
    painter.line_segment(
        [
            Pos2::new(center.x - s * 0.2, center.y - s * 0.22),
            Pos2::new(center.x - s * 0.16, center.y + s * 0.55),
        ],
        Stroke::new(1.2_f32, color),
    );
    painter.line_segment(
        [
            Pos2::new(center.x + s * 0.2, center.y - s * 0.22),
            Pos2::new(center.x + s * 0.16, center.y + s * 0.55),
        ],
        Stroke::new(1.2_f32, color),
    );
}

pub fn draw_win_minimize(painter: &Painter, center: Pos2, color: Color32) {
    painter.line_segment(
        [
            Pos2::new(center.x - 5.0, center.y + 0.5),
            Pos2::new(center.x + 5.0, center.y + 0.5),
        ],
        Stroke::new(1.3_f32, color),
    );
}

pub fn draw_win_maximize(painter: &Painter, center: Pos2, color: Color32) {
    let r = Rect::from_center_size(center, Vec2::splat(9.0));
    painter.rect_stroke(r, 1.5, Stroke::new(1.25_f32, color), eframe::egui::StrokeKind::Middle);
}

pub fn draw_win_close(painter: &Painter, center: Pos2, color: Color32) {
    let s = 4.6;
    let stroke = Stroke::new(1.35_f32, color);
    painter.line_segment(
        [
            Pos2::new(center.x - s, center.y - s),
            Pos2::new(center.x + s, center.y + s),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + s, center.y - s),
            Pos2::new(center.x - s, center.y + s),
        ],
        stroke,
    );
}
