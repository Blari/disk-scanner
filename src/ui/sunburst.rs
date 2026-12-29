use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Shape, Stroke};

use crate::i18n::Lang;
use crate::tree::{format_bytes, format_files, NodeId, ScanTree};
use crate::ui::theme::{sunburst_color, Palette};

const MIN_ANGLE_RAD: f32 = 0.009; // ~0.5 deg minimum wedge visibility

#[derive(Clone, Debug)]
pub struct RenderedSlice {
    pub node_id: NodeId,
    pub depth: usize,
    pub r_inner: f32,
    pub r_outer: f32,
    pub a_start: f32,
    pub a_end: f32,
    pub color: Color32,
    pub family_idx: usize,
    pub sibling_idx: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    CenterHub,
    Node(NodeId),
    FreeSpace,
}

pub struct SunburstFrame {
    pub slices: Vec<RenderedSlice>,
    pub center: Pos2,
    pub hub_radius: f32,
    pub outer_ring_radius: f32,
    pub free_arc: Option<(f32, f32, f32, f32)>, // (r_inner, r_outer, a_start, a_end)
}

/// Compute tapered ring radial bounds so inner rings have slightly more prominence like the mockup.
fn compute_ring_radii(hub_r: f32, max_ring_r: f32, max_depth: usize) -> Vec<(f32, f32)> {
    let d_count = max_depth.max(1);
    let mut weights = Vec::with_capacity(d_count);
    let mut total_w = 0.0_f32;
    for d in 0..d_count {
        let w = (1.18 - d as f32 * 0.055).max(0.65);
        weights.push(w);
        total_w += w;
    }
    let span = (max_ring_r - hub_r).max(10.0);
    let mut radii = Vec::with_capacity(d_count);
    let mut r = hub_r;
    for w in weights {
        let next_r = r + span * (w / total_w);
        radii.push((r, next_r));
        r = next_r;
    }
    radii
}

pub fn build_sunburst_layout(
    tree: &ScanTree,
    focus_node: NodeId,
    center: Pos2,
    outer_ring_radius: f32,
    max_depth: usize,
    show_free_space: bool,
    palette: &Palette,
) -> SunburstFrame {
    let hub_radius = (outer_ring_radius * 0.245).clamp(48.0, 128.0);
    let max_ring_r = (outer_ring_radius - 11.0).max(hub_radius + 32.0);
    let ring_radii = compute_ring_radii(hub_radius, max_ring_r, max_depth);

    let focus = tree.node(focus_node);
    let focus_used = focus.size;

    let (total_scale_bytes, free_bytes) =
        if show_free_space && focus_node == tree.root {
            if let Some(cap) = tree.total_capacity {
                let free = tree.free_space.unwrap_or_else(|| cap.saturating_sub(focus_used));
                let denom = cap.max(focus_used);
                (denom, free)
            } else {
                (focus_used, 0)
            }
        } else {
            (focus_used, 0)
        };

    let mut slices = Vec::with_capacity(512);
    let start_angle = -FRAC_PI_2;

    if total_scale_bytes > 0 {
        let used_angle_span = if free_bytes > 0 {
            TAU * (focus_used as f64 / total_scale_bytes as f64).clamp(0.0, 1.0) as f32
        } else {
            TAU
        };

        // Top-level children of focus_node (depth 0)
        let mut cursor = start_angle;
        let used_end = start_angle + used_angle_span;
        let mut remainder_bytes: u64 = 0;

        for (idx, child_id) in tree.children(focus_node).enumerate() {
            let child = tree.node(child_id);
            if child.size == 0 {
                continue;
            }
            let frac = (child.size as f64 / focus_used.max(1) as f64) as f32;
            let span = used_angle_span * frac;
            if span < MIN_ANGLE_RAD {
                remainder_bytes = remainder_bytes.saturating_add(child.size);
                continue;
            }
            let a0 = cursor;
            let a1 = (cursor + span).min(used_end);
            cursor = a1;

            let (r0, r1) = ring_radii[0];
            let col = sunburst_color(idx, 0, idx, palette.is_dark, false);
            slices.push(RenderedSlice {
                node_id: child_id,
                depth: 0,
                r_inner: r0,
                r_outer: r1,
                a_start: a0,
                a_end: a1,
                color: col,
                family_idx: idx,
                sibling_idx: idx,
            });

            if child.is_dir() && max_depth > 1 {
                layout_descendants(
                    tree,
                    child_id,
                    1,
                    max_depth,
                    a0,
                    a1,
                    idx,
                    &ring_radii,
                    palette.is_dark,
                    &mut slices,
                );
            }
        }

        // Render subtle tail band for aggregated tiny siblings so the ring stays proportional
        if remainder_bytes > 0 && used_end - cursor >= MIN_ANGLE_RAD {
            let (r0, r1) = ring_radii[0];
            let muted = if palette.is_dark {
                Color32::from_rgb(56, 63, 82)
            } else {
                Color32::from_rgb(194, 202, 218)
            };
            slices.push(RenderedSlice {
                node_id: focus_node,
                depth: 0,
                r_inner: r0,
                r_outer: r1,
                a_start: cursor,
                a_end: used_end,
                color: muted,
                family_idx: 0,
                sibling_idx: 0,
            });
        }
    }

    let free_arc = if free_bytes > 0 && total_scale_bytes > 0 {
        let used_span = TAU * (focus_used as f64 / total_scale_bytes as f64).clamp(0.0, 1.0) as f32;
        let f_start = start_angle + used_span;
        let f_end = start_angle + TAU;
        if f_end - f_start >= MIN_ANGLE_RAD {
            Some((hub_radius, max_ring_r, f_start, f_end))
        } else {
            None
        }
    } else {
        None
    };

    SunburstFrame {
        slices,
        center,
        hub_radius,
        outer_ring_radius,
        free_arc,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_descendants(
    tree: &ScanTree,
    parent_id: NodeId,
    depth: usize,
    max_depth: usize,
    parent_a0: f32,
    parent_a1: f32,
    family_idx: usize,
    ring_radii: &[(f32, f32)],
    is_dark: bool,
    out: &mut Vec<RenderedSlice>,
) {
    if depth >= max_depth || depth >= ring_radii.len() {
        return;
    }
    let parent_size = tree.node(parent_id).size;
    if parent_size == 0 {
        return;
    }
    let parent_span = parent_a1 - parent_a0;
    let (r0, r1) = ring_radii[depth];
    let mut cursor = parent_a0;

    for (sib_idx, child_id) in tree.children(parent_id).enumerate() {
        let child = tree.node(child_id);
        if child.size == 0 {
            continue;
        }
        let frac = (child.size as f64 / parent_size as f64) as f32;
        let span = parent_span * frac;
        if span < MIN_ANGLE_RAD {
            continue;
        }
        let a0 = cursor;
        let a1 = (cursor + span).min(parent_a1);
        cursor = a1;

        let col = sunburst_color(family_idx, depth, sib_idx, is_dark, false);
        out.push(RenderedSlice {
            node_id: child_id,
            depth,
            r_inner: r0,
            r_outer: r1,
            a_start: a0,
            a_end: a1,
            color: col,
            family_idx,
            sibling_idx: sib_idx,
        });

        if child.is_dir() && depth + 1 < max_depth {
            layout_descendants(
                tree,
                child_id,
                depth + 1,
                max_depth,
                a0,
                a1,
                family_idx,
                ring_radii,
                is_dark,
                out,
            );
        }
    }
}

pub fn hit_test(frame: &SunburstFrame, pointer: Pos2) -> Option<HitTarget> {
    let dx = pointer.x - frame.center.x;
    let dy = pointer.y - frame.center.y;
    let dist = (dx * dx + dy * dy).sqrt();

    if dist <= frame.hub_radius {
        return Some(HitTarget::CenterHub);
    }
    if dist > frame.outer_ring_radius {
        return None;
    }

    // Normalize angle to [-FRAC_PI_2, -FRAC_PI_2 + TAU)
    let mut angle = dy.atan2(dx);
    if angle < -FRAC_PI_2 {
        angle += TAU;
    }

    for s in &frame.slices {
        if dist >= s.r_inner && dist <= s.r_outer && angle >= s.a_start && angle <= s.a_end {
            return Some(HitTarget::Node(s.node_id));
        }
    }

    if let Some((r0, r1, a0, a1)) = frame.free_arc {
        if dist >= r0 && dist <= r1 && angle >= a0 && angle <= a1 {
            return Some(HitTarget::FreeSpace);
        }
    }

    None
}

/// Draw a smoothly tessellated annular sector filled with `color`.
fn draw_annular_fill(
    painter: &Painter,
    center: Pos2,
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
    color: Color32,
) {
    let span = (a1 - a0).max(0.0);
    if span <= 0.0005 {
        return;
    }
    let steps = ((span * r1) / 3.2).ceil().clamp(2.0, 96.0) as usize;
    let mut mesh = Mesh::default();
    mesh.vertices.reserve((steps + 1) * 2);
    mesh.indices.reserve(steps * 6);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + span * t;
        let (sin_a, cos_a) = a.sin_cos();
        let p_in = Pos2::new(center.x + cos_a * r0, center.y + sin_a * r0);
        let p_out = Pos2::new(center.x + cos_a * r1, center.y + sin_a * r1);
        mesh.vertices.push(Vertex {
            pos: p_in,
            uv: WHITE_UV,
            color,
        });
        mesh.vertices.push(Vertex {
            pos: p_out,
            uv: WHITE_UV,
            color,
        });
    }

    for i in 0..steps {
        let base = (i * 2) as u32;
        mesh.indices.push(base);
        mesh.indices.push(base + 1);
        mesh.indices.push(base + 3);
        mesh.indices.push(base);
        mesh.indices.push(base + 3);
        mesh.indices.push(base + 2);
    }

    painter.add(Shape::mesh(mesh));
}

/// Draw crisp outline around an annular sector (inner arc, outer arc, two radial borders).
fn draw_annular_outline(
    painter: &Painter,
    center: Pos2,
    r0: f32,
    r1: f32,
    a0: f32,
    a1: f32,
    stroke: Stroke,
) {
    let span = (a1 - a0).max(0.0);
    if span <= 0.0005 {
        return;
    }
    let steps = ((span * r1) / 4.0).ceil().clamp(2.0, 80.0) as usize;
    let mut pts = Vec::with_capacity((steps + 1) * 2 + 1);

    // Outer arc forward
    for i in 0..=steps {
        let a = a0 + span * (i as f32 / steps as f32);
        pts.push(Pos2::new(center.x + a.cos() * r1, center.y + a.sin() * r1));
    }
    // Inner arc backward
    for i in (0..=steps).rev() {
        let a = a0 + span * (i as f32 / steps as f32);
        pts.push(Pos2::new(center.x + a.cos() * r0, center.y + a.sin() * r0));
    }
    pts.push(pts[0]);

    painter.add(Shape::line(pts, stroke));
}

pub fn paint_sunburst(
    painter: &Painter,
    frame: &SunburstFrame,
    tree: &ScanTree,
    focus_node: NodeId,
    hovered: Option<HitTarget>,
    palette: &Palette,
    lang: Lang,
) {
    // 1. Subtle outer capacity boundary ring (matching mockup)
    painter.circle_stroke(
        frame.center,
        frame.outer_ring_radius,
        Stroke::new(1.5_f32, palette.border_outer_ring),
    );

    // 2. Optional Free Space arc
    if let Some((r0, r1, a0, a1)) = frame.free_arc {
        let is_free_hovered = hovered == Some(HitTarget::FreeSpace);
        let fill = if is_free_hovered {
            palette.bg_free_wedge_hover
        } else {
            palette.bg_free_wedge
        };
        draw_annular_fill(painter, frame.center, r0, r1, a0, a1, fill);
        let stroke = if is_free_hovered {
            Stroke::new(1.8_f32, palette.accent_blue)
        } else {
            Stroke::new(1.2_f32, palette.wedge_separator)
        };
        draw_annular_outline(painter, frame.center, r0, r1, a0, a1, stroke);
    }

    // 3. Draw all regular slices
    let hovered_node = match hovered {
        Some(HitTarget::Node(id)) => Some(id),
        _ => None,
    };
    let mut hovered_slice: Option<&RenderedSlice> = None;

    for slice in &frame.slices {
        if hovered_node == Some(slice.node_id) {
            hovered_slice = Some(slice);
            let bright = sunburst_color(
                slice.family_idx,
                slice.depth,
                slice.sibling_idx,
                palette.is_dark,
                true,
            );
            draw_annular_fill(
                painter,
                frame.center,
                slice.r_inner,
                slice.r_outer,
                slice.a_start,
                slice.a_end,
                bright,
            );
        } else {
            draw_annular_fill(
                painter,
                frame.center,
                slice.r_inner,
                slice.r_outer,
                slice.a_start,
                slice.a_end,
                slice.color,
            );
            draw_annular_outline(
                painter,
                frame.center,
                slice.r_inner,
                slice.r_outer,
                slice.a_start,
                slice.a_end,
                Stroke::new(1.25_f32, palette.wedge_separator),
            );
        }
    }

    // 4. Draw hovered slice highlight outline LAST so it gleams cleanly above all neighbors
    if let Some(s) = hovered_slice {
        draw_annular_outline(
            painter,
            frame.center,
            s.r_inner,
            s.r_outer,
            s.a_start,
            s.a_end,
            Stroke::new(2.2_f32, palette.wedge_hover_stroke),
        );
    }

    // 5. Center Hub circle
    let hub_hovered = hovered == Some(HitTarget::CenterHub);
    let can_go_up = focus_node != tree.root;
    let hub_fill = if hub_hovered && can_go_up {
        palette.bg_hub_hover
    } else {
        palette.bg_hub
    };
    let hub_border = if hub_hovered && can_go_up {
        Stroke::new(1.8_f32, palette.border_active)
    } else {
        Stroke::new(1.6_f32, palette.border_card)
    };
    painter.circle_filled(frame.center, frame.hub_radius, hub_fill);
    painter.circle_stroke(frame.center, frame.hub_radius, hub_border);

    // 6. Center Hub labels (Name, Large Size, File count)
    let node = tree.node(focus_node);
    let raw_title = if focus_node == tree.root {
        if tree.is_combined {
            lang.combined()
        } else {
            tree.display_root.trim_end_matches('\\')
        }
    } else {
        tree.name(focus_node)
    };
    let max_chars = ((frame.hub_radius * 1.72) / 6.6).max(8.0) as usize;
    let title = truncate_ellipsis(raw_title, max_chars);

    let size_text = format_bytes(node.size, lang);
    let files_text = format_files(node.file_count, lang);

    let title_font_size = (frame.hub_radius * 0.165).clamp(11.0, 14.5);
    let size_font_size = (frame.hub_radius * 0.34).clamp(17.0, 29.0);
    let files_font_size = (frame.hub_radius * 0.145).clamp(10.0, 13.0);

    painter.text(
        Pos2::new(frame.center.x, frame.center.y - frame.hub_radius * 0.34),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(title_font_size),
        palette.text_secondary,
    );
    painter.text(
        Pos2::new(frame.center.x, frame.center.y + 1.0),
        Align2::CENTER_CENTER,
        size_text,
        FontId::new(size_font_size, FontFamily::Name("bold".into())),
        palette.text_primary,
    );
    painter.text(
        Pos2::new(frame.center.x, frame.center.y + frame.hub_radius * 0.34),
        Align2::CENTER_CENTER,
        files_text,
        FontId::proportional(files_font_size),
        palette.text_muted,
    );
}

/// Draw a sleek animated scanning ring when a scan is running.
#[allow(clippy::too_many_arguments)]
pub fn paint_scanning_ring(
    painter: &Painter,
    center: Pos2,
    outer_radius: f32,
    time_secs: f64,
    label: &str,
    files: u64,
    bytes: u64,
    using_mft: bool,
    palette: &Palette,
    lang: Lang,
) {
    let hub_r = (outer_radius * 0.28).clamp(58.0, 128.0);
    let track_r = hub_r + 22.0;

    painter.circle_stroke(
        center,
        outer_radius,
        Stroke::new(1.2_f32, palette.border_subtle),
    );
    painter.circle_stroke(center, track_r, Stroke::new(5.0_f32, palette.progress_track));

    // Rotating accent arc
    let a0 = (time_secs as f32 * 3.4) % TAU;
    let span = 1.65_f32;
    let steps = 32;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = a0 + span * (i as f32 / steps as f32);
        pts.push(Pos2::new(center.x + a.cos() * track_r, center.y + a.sin() * track_r));
    }
    let arc_col = if using_mft {
        palette.badge_green_fg
    } else {
        palette.accent_blue
    };
    painter.add(Shape::line(pts, Stroke::new(5.0_f32, arc_col)));

    painter.circle_filled(center, hub_r, palette.bg_hub);
    painter.circle_stroke(center, hub_r, Stroke::new(1.5_f32, palette.border_card));

    painter.text(
        Pos2::new(center.x, center.y - 26.0),
        Align2::CENTER_CENTER,
        truncate_ellipsis(label, 20),
        FontId::proportional(13.0),
        palette.text_secondary,
    );
    painter.text(
        Pos2::new(center.x, center.y + 2.0),
        Align2::CENTER_CENTER,
        format_bytes(bytes, lang),
        FontId::new(24.0, FontFamily::Name("bold".into())),
        palette.text_primary,
    );
    painter.text(
        Pos2::new(center.x, center.y + 28.0),
        Align2::CENTER_CENTER,
        format_files(files, lang),
        FontId::proportional(12.0),
        palette.text_muted,
    );
}

pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars <= 3 {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}
