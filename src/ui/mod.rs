pub mod icons;
pub mod sunburst;
pub mod theme;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui::{
    self, Align, Align2, Area, Color32, Context, CornerRadius, CursorIcon, FontFamily, FontId,
    Frame, Id, Key, Layout, Margin, Order, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
    ViewportCommand,
};

use crate::i18n::Lang;
use crate::scanner::{self, ActiveScan, ScanMethod, ScanTarget};
use crate::tree::{
    format_bytes, format_drive_pair, format_duration, format_files, format_percent, NodeId,
    ScanTree, NO_NODE,
};
use crate::ui::icons::Icon;
use crate::ui::sunburst::{HitTarget, SunburstFrame};
use crate::ui::theme::{Palette, ThemeMode};
use crate::win_api::{self, DriveInfo};

#[derive(Clone, Debug, PartialEq, Eq)]
enum ActiveView {
    Drive(char),
    Combined,
    Custom(PathBuf),
}

struct CachedScan {
    tree: ScanTree,
    method: ScanMethod,
    elapsed_secs: f64,
}

struct PendingDelete {
    node_id: NodeId,
    path: PathBuf,
    size: u64,
    files: u64,
    is_dir: bool,
}

struct ContextMenuState {
    pos: Pos2,
    node_id: NodeId,
}

pub struct ScannerApp {
    drives: Vec<DriveInfo>,
    is_elevated: bool,
    theme_mode: ThemeMode,
    lang: Lang,

    active_view: ActiveView,
    cache: HashMap<PathBuf, CachedScan>,
    combined_cache: Option<CachedScan>,

    current_tree: Option<ScanTree>,
    current_method: ScanMethod,
    last_elapsed: Option<f64>,

    focus_node: NodeId,
    history: Vec<NodeId>,
    hovered: Option<HitTarget>,
    ring_depth: usize,
    show_free_space: bool,

    active_scan: Option<ActiveScan>,
    status_error: Option<String>,
    toast_msg: Option<(String, f64)>,

    context_menu: Option<ContextMenuState>,
    pending_delete: Option<PendingDelete>,
}

impl ScannerApp {
    pub fn new(initial_path: Option<PathBuf>, initial_theme: ThemeMode, initial_lang: Lang) -> Self {
        let drives = win_api::list_drives();
        let is_elevated = win_api::is_elevated();

        let (initial_view, start_target, start_label) = if let Some(path) = initial_path {
            let label = path.to_string_lossy().into_owned();
            let view = if let Some(drv) = drives.iter().find(|d| {
                d.root_path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(label.trim_end_matches('\\'))
                    || d.root_path.to_string_lossy().eq_ignore_ascii_case(&label)
            }) {
                ActiveView::Drive(drv.letter)
            } else {
                ActiveView::Custom(path.clone())
            };
            (view, Some(ScanTarget::SinglePath(path)), label)
        } else if let Some(first) = drives.iter().find(|d| d.letter == 'C').or(drives.first()) {
            let label = format!("{}:\\", first.letter);
            (
                ActiveView::Drive(first.letter),
                Some(ScanTarget::SinglePath(first.root_path.clone())),
                label,
            )
        } else {
            (ActiveView::Combined, None, String::new())
        };

        let active_scan = start_target.map(|t| scanner::start_scan(t, start_label, is_elevated));

        Self {
            drives,
            is_elevated,
            theme_mode: initial_theme,
            lang: initial_lang,
            active_view: initial_view,
            cache: HashMap::new(),
            combined_cache: None,
            current_tree: None,
            current_method: if is_elevated {
                ScanMethod::NtfsMft
            } else {
                ScanMethod::ParallelWalk
            },
            last_elapsed: None,
            focus_node: 0,
            history: Vec::new(),
            hovered: None,
            ring_depth: 6,
            show_free_space: true,
            active_scan,
            status_error: None,
            toast_msg: None,
            context_menu: None,
            pending_delete: None,
        }
    }

    fn cancel_active_scan(&mut self) {
        if let Some(scan) = self.active_scan.take() {
            scan.progress.cancel();
        }
    }

    fn select_drive(&mut self, letter: char, force_rescan: bool) {
        let Some(drive) = self.drives.iter().find(|d| d.letter == letter).cloned() else {
            return;
        };
        self.active_view = ActiveView::Drive(letter);
        self.context_menu = None;
        self.status_error = None;

        if !force_rescan {
            if let Some((tree, method, elapsed)) = self
                .cache
                .get(&drive.root_path)
                .map(|c| (c.tree.clone(), c.method, c.elapsed_secs))
            {
                self.cancel_active_scan();
                self.focus_node = tree.root;
                self.current_tree = Some(tree);
                self.current_method = method;
                self.last_elapsed = Some(elapsed);
                self.history.clear();
                self.hovered = None;
                return;
            }
        }

        self.cancel_active_scan();
        let label = format!("{}:\\", letter);
        self.active_scan = Some(scanner::start_scan(
            ScanTarget::SinglePath(drive.root_path),
            label,
            self.is_elevated,
        ));
    }

    fn select_combined(&mut self, force_rescan: bool) {
        self.active_view = ActiveView::Combined;
        self.context_menu = None;
        self.status_error = None;

        if !force_rescan {
            if let Some((tree, method, elapsed)) = self
                .combined_cache
                .as_ref()
                .map(|c| (c.tree.clone(), c.method, c.elapsed_secs))
            {
                self.cancel_active_scan();
                self.focus_node = tree.root;
                self.current_tree = Some(tree);
                self.current_method = method;
                self.last_elapsed = Some(elapsed);
                self.history.clear();
                self.hovered = None;
                return;
            }
            // If all fixed drives are already cached, assemble instantly!
            let fixed_paths: Vec<PathBuf> = self
                .drives
                .iter()
                .filter(|d| d.is_fixed)
                .map(|d| d.root_path.clone())
                .collect();
            if !fixed_paths.is_empty() && fixed_paths.iter().all(|p| self.cache.contains_key(p)) {
                let refs: Vec<&ScanTree> = fixed_paths
                    .iter()
                    .filter_map(|p| self.cache.get(p).map(|c| &c.tree))
                    .collect();
                let combined = ScanTree::build_combined(&refs);
                let all_mft = fixed_paths
                    .iter()
                    .all(|p| self.cache[p].method == ScanMethod::NtfsMft);
                let method = if all_mft {
                    ScanMethod::NtfsMft
                } else {
                    ScanMethod::Combined
                };
                self.focus_node = combined.root;
                self.current_tree = Some(combined.clone());
                self.current_method = method;
                self.last_elapsed = Some(0.01);
                self.history.clear();
                self.hovered = None;
                self.combined_cache = Some(CachedScan {
                    tree: combined,
                    method,
                    elapsed_secs: 0.01,
                });
                return;
            }
        }

        let fixed_paths: Vec<PathBuf> = self
            .drives
            .iter()
            .filter(|d| d.is_fixed)
            .map(|d| d.root_path.clone())
            .collect();
        if fixed_paths.is_empty() {
            return;
        }
        self.cancel_active_scan();
        self.active_scan = Some(scanner::start_scan(
            ScanTarget::AllDrives(fixed_paths),
            self.lang.combined().to_string(),
            self.is_elevated,
        ));
    }

    fn select_custom_folder(&mut self, path: PathBuf, force_rescan: bool) {
        self.active_view = ActiveView::Custom(path.clone());
        self.context_menu = None;
        self.status_error = None;

        if !force_rescan {
            if let Some((tree, method, elapsed)) = self
                .cache
                .get(&path)
                .map(|c| (c.tree.clone(), c.method, c.elapsed_secs))
            {
                self.cancel_active_scan();
                self.focus_node = tree.root;
                self.current_tree = Some(tree);
                self.current_method = method;
                self.last_elapsed = Some(elapsed);
                self.history.clear();
                self.hovered = None;
                return;
            }
        }

        self.cancel_active_scan();
        let label = path.to_string_lossy().into_owned();
        self.active_scan = Some(scanner::start_scan(
            ScanTarget::SinglePath(path),
            label,
            self.is_elevated,
        ));
    }

    fn rescan_current(&mut self) {
        self.drives = win_api::list_drives();
        match self.active_view.clone() {
            ActiveView::Drive(ch) => self.select_drive(ch, true),
            ActiveView::Combined => self.select_combined(true),
            ActiveView::Custom(p) => self.select_custom_folder(p, true),
        }
    }

    fn rescan_subtree(&mut self, node_id: NodeId) {
        let Some(tree) = &self.current_tree else {
            return;
        };
        if node_id == tree.root {
            self.rescan_current();
            return;
        }
        let Some(path) = tree.full_path(node_id) else {
            return;
        };
        let label = tree.name(node_id).to_string();
        self.cancel_active_scan();
        self.active_scan = Some(scanner::start_scan(
            ScanTarget::SubtreeRescan {
                target_node: node_id,
                path,
            },
            label,
            self.is_elevated,
        ));
    }

    fn navigate_to(&mut self, target: NodeId) {
        if target == self.focus_node {
            return;
        }
        if let Some(tree) = &self.current_tree {
            if (target as usize) < tree.nodes.len() && tree.node(target).is_dir() {
                self.history.push(self.focus_node);
                self.focus_node = target;
                self.hovered = None;
                self.context_menu = None;
            }
        }
    }

    fn navigate_up(&mut self) {
        if let Some(tree) = &self.current_tree {
            let parent = tree.node(self.focus_node).parent;
            if parent != NO_NODE {
                self.history.push(self.focus_node);
                self.focus_node = parent;
                self.hovered = None;
                self.context_menu = None;
            }
        }
    }

    fn navigate_back(&mut self) {
        if let Some(prev) = self.history.pop() {
            if let Some(tree) = &self.current_tree {
                if (prev as usize) < tree.nodes.len() && !tree.node(prev).is_deleted() {
                    self.focus_node = prev;
                    self.hovered = None;
                    self.context_menu = None;
                }
            }
        }
    }

    fn request_delete_node(&mut self, node_id: NodeId) {
        let Some(tree) = &self.current_tree else {
            return;
        };
        if node_id == tree.root {
            return;
        }
        // Also disallow deleting top-level drive roots inside "Суммарно"
        if tree.is_combined && tree.node(node_id).parent == tree.root {
            return;
        }
        let Some(path) = tree.full_path(node_id) else {
            return;
        };
        let n = tree.node(node_id);
        self.pending_delete = Some(PendingDelete {
            node_id,
            path,
            size: n.size,
            files: n.file_count,
            is_dir: n.is_dir(),
        });
    }

    fn execute_pending_delete(&mut self, now: f64) {
        let Some(del) = self.pending_delete.take() else {
            return;
        };
        match win_api::move_to_recycle_bin(&del.path) {
            Ok(()) => {
                if let Some(tree) = &mut self.current_tree {
                    let parent = tree.node(del.node_id).parent;
                    tree.remove_node(del.node_id);
                    if self.focus_node == del.node_id && parent != NO_NODE {
                        self.focus_node = parent;
                    }
                    // Keep cache coherent
                    if tree.is_combined {
                        self.combined_cache = None;
                    } else if let Some(cached) = self.cache.get_mut(&tree.root_path) {
                        cached.tree = tree.clone();
                    }
                }
                self.drives = win_api::list_drives();
                self.hovered = None;
                self.toast_msg = Some((
                    format!(
                        "{} {}",
                        self.lang.toast_deleted_prefix(),
                        format_bytes(del.size, self.lang)
                    ),
                    now + 3.5,
                ));
            }
            Err(e) => {
                self.status_error = Some(e);
            }
        }
    }

    fn poll_scan(&mut self, ctx: &Context) {
        let Some(scan) = &self.active_scan else {
            return;
        };
        match scan.rx.try_recv() {
            Ok(outcome) => {
                self.active_scan = None;
                for (drive_path, dtree, dmethod) in outcome.per_drive_trees {
                    self.cache.insert(
                        drive_path,
                        CachedScan {
                            tree: dtree,
                            method: dmethod,
                            elapsed_secs: 0.0,
                        },
                    );
                }
                match outcome.result {
                    Ok((tree, method, elapsed)) => {
                        self.status_error = None;
                        match outcome.target {
                            ScanTarget::SinglePath(p) => {
                                self.cache.insert(
                                    p,
                                    CachedScan {
                                        tree: tree.clone(),
                                        method,
                                        elapsed_secs: elapsed,
                                    },
                                );
                                self.combined_cache = None;
                                self.focus_node = tree.root;
                                self.current_tree = Some(tree);
                                self.current_method = method;
                                self.last_elapsed = Some(elapsed);
                                self.history.clear();
                                self.hovered = None;
                            }
                            ScanTarget::AllDrives(_) => {
                                self.combined_cache = Some(CachedScan {
                                    tree: tree.clone(),
                                    method,
                                    elapsed_secs: elapsed,
                                });
                                self.focus_node = tree.root;
                                self.current_tree = Some(tree);
                                self.current_method = method;
                                self.last_elapsed = Some(elapsed);
                                self.history.clear();
                                self.hovered = None;
                            }
                            ScanTarget::SubtreeRescan { target_node, .. } => {
                                if let Some(cur) = &mut self.current_tree {
                                    cur.replace_subtree(target_node, &tree);
                                    if !cur.is_combined {
                                        if let Some(c) = self.cache.get_mut(&cur.root_path) {
                                            c.tree = cur.clone();
                                        }
                                    }
                                }
                                self.last_elapsed = Some(elapsed);
                            }
                        }
                        self.drives = win_api::list_drives();
                    }
                    Err(e) => {
                        if !e.contains("отменено") {
                            self.status_error = Some(e);
                        }
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.active_scan = None;
            }
        }
    }

    fn apply_visuals(&self, ctx: &Context, p: &Palette) {
        let mut visuals = if p.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = p.bg_canvas;
        visuals.window_fill = p.bg_chrome;
        visuals.extreme_bg_color = p.bg_pill;
        visuals.window_stroke = Stroke::new(1.0_f32, p.border_card);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.override_text_color = Some(p.text_primary);
        visuals.widgets.noninteractive.bg_fill = p.bg_card;
        visuals.widgets.noninteractive.weak_bg_fill = p.bg_card;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
        visuals.widgets.inactive.bg_fill = p.bg_card;
        visuals.widgets.inactive.weak_bg_fill = p.bg_card;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_card);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
        visuals.widgets.hovered.bg_fill = p.bg_card_hover;
        visuals.widgets.hovered.weak_bg_fill = p.bg_card_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_active);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
        visuals.widgets.active.bg_fill = p.bg_card_active;
        visuals.widgets.active.weak_bg_fill = p.bg_card_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.border_active);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
        ctx.set_visuals(visuals);
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.pending_delete.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.pending_delete = None;
            }
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                self.context_menu = None;
            }
            if i.key_pressed(Key::F5) {
                // handled below
            }
        });
        if ctx.input(|i| i.key_pressed(Key::F5)) {
            self.rescan_current();
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace) || (i.modifiers.alt && i.key_pressed(Key::ArrowLeft))) {
            self.navigate_back();
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowUp)) {
            self.navigate_up();
        }
        if ctx.input(|i| i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
            self.ring_depth = (self.ring_depth + 1).min(12);
        }
        if ctx.input(|i| i.key_pressed(Key::Minus)) {
            self.ring_depth = self.ring_depth.saturating_sub(1).max(2);
        }
        // Drag & drop folder onto window
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(p) = dropped {
            let folder = if p.is_dir() {
                p
            } else {
                p.parent().map(|x| x.to_path_buf()).unwrap_or(p)
            };
            self.select_custom_folder(folder, true);
        }
    }

    fn render_header(&mut self, ctx: &Context, p: &Palette) {
        egui::TopBottomPanel::top("header_bar")
            .exact_height(52.0)
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.clip_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.left(), panel_rect.bottom() - 0.5),
                        Pos2::new(panel_rect.right(), panel_rect.bottom() - 0.5),
                    ],
                    Stroke::new(1.0_f32, p.border_subtle),
                );
                let header_rect = ui.max_rect();

                // Window drag background sensor (must be allocated before interactive widgets or on empty space)
                let bg_resp = ui.interact(header_rect, Id::new("titlebar_drag"), Sense::click_and_drag());
                if bg_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if bg_resp.double_clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                }

                ui.horizontal_centered(|ui| {
                    // LEFT: Logo + Scanner + Mode Badge
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    icons::draw_logo(ui.painter(), logo_rect.center(), 9.5);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Scanner")
                            .font(FontId::new(16.0, FontFamily::Name("bold".into())))
                            .color(p.text_primary),
                    );
                    ui.add_space(6.0);

                    // Mode pill: NTFS MFT ⚡ (elevated) or Многопоточный (click to elevate)
                    if self.is_elevated {
                        let (pill_rect, resp) = ui.allocate_exact_size(Vec2::new(92.0, 22.0), Sense::hover());
                        ui.painter().rect_filled(pill_rect, CornerRadius::same(6), p.badge_green_bg);
                        ui.painter().text(
                            Pos2::new(pill_rect.left() + 8.0, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            "NTFS MFT",
                            FontId::proportional(11.0),
                            p.badge_green_fg,
                        );
                        icons::draw_icon(
                            ui.painter(),
                            Pos2::new(pill_rect.right() - 12.0, pill_rect.center().y),
                            Icon::Zap,
                            12.0,
                            p.badge_green_fg,
                        );
                        resp.on_hover_text(self.lang.mft_active_tip());
                    } else {
                        let (pill_rect, resp) = ui.allocate_exact_size(Vec2::new(112.0, 22.0), Sense::click());
                        let fill = if resp.hovered() {
                            p.accent_blue_soft
                        } else {
                            p.badge_blue_bg
                        };
                        ui.painter().rect_filled(pill_rect, CornerRadius::same(6), fill);
                        ui.painter().rect_stroke(
                            pill_rect,
                            CornerRadius::same(6),
                            Stroke::new(1.0_f32, if resp.hovered() { p.accent_blue } else { Color32::TRANSPARENT }),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            Pos2::new(pill_rect.left() + 8.0, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            self.lang.mft_elevate_label(),
                            FontId::proportional(11.0),
                            p.badge_blue_fg,
                        );
                        icons::draw_icon(
                            ui.painter(),
                            Pos2::new(pill_rect.right() - 12.0, pill_rect.center().y),
                            Icon::Zap,
                            12.0,
                            p.badge_blue_fg,
                        );
                        if resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp
                            .on_hover_text(self.lang.mft_elevate_tip())
                            .clicked()
                        {
                            let cur_path = self.current_tree.as_ref().and_then(|t| {
                                if t.is_combined {
                                    None
                                } else {
                                    Some(t.root_path.clone())
                                }
                            });
                            if win_api::relaunch_as_admin(
                                cur_path.as_deref(),
                                self.lang.cli_code(),
                                self.theme_mode == ThemeMode::Light,
                            ) {
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                        }
                    }

                    // RIGHT CONTROLS + CENTER BREADCRUMB
                    // Measure right side width so breadcrumb centers neatly in remaining area
                    let right_controls_w = 278.0;
                    let avail = (ui.available_width() - right_controls_w).max(140.0);

                    // Center breadcrumb pill
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail, 34.0),
                        Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            let pill_w = (avail - 24.0).clamp(180.0, 560.0);
                            Frame::NONE
                                .fill(p.bg_pill)
                                .stroke(Stroke::new(1.0_f32, p.border_card))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(pill_w);
                                    ui.set_max_width(pill_w);
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) =
                                            ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                        icons::draw_icon(
                                            ui.painter(),
                                            ic_r.center(),
                                            Icon::Folder,
                                            14.0,
                                            p.text_muted,
                                        );
                                        ui.add_space(2.0);

                                        self.render_breadcrumbs(ui, p);
                                    });
                                });
                        },
                    );

                    // Right buttons: Theme toggle, "Папка...", Window controls
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Close
                        let (close_r, close_resp) =
                            ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
                        if close_resp.hovered() {
                            ui.painter().rect_filled(
                                close_r,
                                CornerRadius::same(6),
                                Color32::from_rgb(212, 62, 62),
                            );
                        }
                        icons::draw_icon(
                            ui.painter(),
                            close_r.center(),
                            Icon::X,
                            14.0,
                            if close_resp.hovered() {
                                Color32::WHITE
                            } else {
                                p.text_secondary
                            },
                        );
                        if close_resp.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }

                        // Maximize
                        let (max_r, max_resp) =
                            ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
                        if max_resp.hovered() {
                            ui.painter()
                                .rect_filled(max_r, CornerRadius::same(6), p.bg_card_hover);
                        }
                        icons::draw_icon(
                            ui.painter(),
                            max_r.center(),
                            Icon::Square,
                            11.5,
                            p.text_secondary,
                        );
                        if max_resp.clicked() {
                            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                        }

                        // Minimize
                        let (min_r, min_resp) =
                            ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
                        if min_resp.hovered() {
                            ui.painter()
                                .rect_filled(min_r, CornerRadius::same(6), p.bg_card_hover);
                        }
                        icons::draw_icon(
                            ui.painter(),
                            min_r.center(),
                            Icon::Minus,
                            13.5,
                            p.text_secondary,
                        );
                        if min_resp.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }

                        // Thin vertical divider
                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(8.0, 20.0), Sense::hover());
                        ui.painter().line_segment(
                            [
                                Pos2::new(div_r.center().x, div_r.top() + 2.0),
                                Pos2::new(div_r.center().x, div_r.bottom() - 2.0),
                            ],
                            Stroke::new(1.0_f32, p.border_subtle),
                        );

                        // "Папка..." button
                        let (folder_r, folder_resp) =
                            ui.allocate_exact_size(Vec2::new(72.0, 30.0), Sense::click());
                        ui.painter().rect_filled(
                            folder_r,
                            CornerRadius::same(7),
                            if folder_resp.hovered() {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            },
                        );
                        ui.painter().rect_stroke(
                            folder_r,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, p.border_card),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            folder_r.center(),
                            Align2::CENTER_CENTER,
                            self.lang.folder_btn(),
                            FontId::proportional(12.5),
                            p.text_primary,
                        );
                        if folder_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if folder_resp
                            .on_hover_text(self.lang.folder_btn_tip())
                            .clicked()
                        {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.select_custom_folder(dir, true);
                            }
                        }

                        ui.add_space(4.0);

                        // Theme toggle button
                        let (theme_r, theme_resp) =
                            ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
                        ui.painter().rect_filled(
                            theme_r,
                            CornerRadius::same(7),
                            if theme_resp.hovered() {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            },
                        );
                        ui.painter().rect_stroke(
                            theme_r,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, p.border_card),
                            StrokeKind::Inside,
                        );
                        let theme_icon = match self.theme_mode {
                            ThemeMode::Dark => Icon::Sun,
                            ThemeMode::Light => Icon::Moon,
                        };
                        icons::draw_icon(
                            ui.painter(),
                            theme_r.center(),
                            theme_icon,
                            15.5,
                            p.text_secondary,
                        );
                        if theme_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if theme_resp
                            .on_hover_text(self.lang.theme_toggle_tip())
                            .clicked()
                        {
                            self.theme_mode = match self.theme_mode {
                                ThemeMode::Dark => ThemeMode::Light,
                                ThemeMode::Light => ThemeMode::Dark,
                            };
                            ctx.request_repaint();
                        }

                        ui.add_space(4.0);

                        // Language toggle button (EN / RU)
                        let (lang_r, lang_resp) =
                            ui.allocate_exact_size(Vec2::new(32.0, 30.0), Sense::click());
                        ui.painter().rect_filled(
                            lang_r,
                            CornerRadius::same(7),
                            if lang_resp.hovered() {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            },
                        );
                        ui.painter().rect_stroke(
                            lang_r,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, p.border_card),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            lang_r.center(),
                            Align2::CENTER_CENTER,
                            self.lang.code(),
                            FontId::new(11.0, FontFamily::Name("bold".into())),
                            p.text_secondary,
                        );
                        if lang_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if lang_resp
                            .on_hover_text(self.lang.lang_toggle_tip())
                            .clicked()
                        {
                            self.lang = self.lang.toggle();
                            ctx.request_repaint();
                        }
                    });
                });
            });
    }

    fn render_breadcrumbs(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let Some(tree) = &self.current_tree else {
            let text = self
                .active_scan
                .as_ref()
                .map(|s| format!("{} {}...", self.lang.scanning_prefix(), s.label))
                .unwrap_or_else(|| self.lang.select_drive_prompt().to_string());
            ui.label(RichText::new(text).size(12.5).color(p.text_muted));
            return;
        };

        let display_node = match self.hovered {
            Some(HitTarget::Node(id)) => id,
            _ => self.focus_node,
        };
        let is_free_hover = self.hovered == Some(HitTarget::FreeSpace);

        let segments = tree.breadcrumb_segments(display_node);
        let max_show = 4usize;
        let skip = segments.len().saturating_sub(max_show);

        let mut clicked_node: Option<NodeId> = None;

        // When scanning a custom subfolder (e.g. D:\Work\PC), display its parent path prefix first
        if !tree.is_combined {
            if let Some(parent_dir) = tree.root_path.parent() {
                let prefix_parts: Vec<String> = parent_dir
                    .components()
                    .filter_map(|c| {
                        let s = c.as_os_str().to_string_lossy();
                        let clean = s.trim_end_matches('\\');
                        if clean.is_empty() {
                            None
                        } else {
                            Some(clean.to_string())
                        }
                    })
                    .collect();
                if !prefix_parts.is_empty() && segments.len() <= 3 {
                    let keep = prefix_parts.len().min(2);
                    let start = prefix_parts.len() - keep;
                    if start > 0 {
                        ui.label(RichText::new("…").size(12.5).color(p.text_muted));
                        ui.label(RichText::new("›").size(12.5).color(p.text_muted));
                    }
                    for part in &prefix_parts[start..] {
                        ui.label(
                            RichText::new(sunburst::truncate_ellipsis(part, 18))
                                .size(12.5)
                                .color(p.text_muted),
                        );
                        ui.label(RichText::new("›").size(12.5).color(p.text_muted));
                    }
                }
            }
        }

        if skip > 0 {
            ui.label(RichText::new("…").size(12.5).color(p.text_muted));
            ui.label(RichText::new("›").size(12.5).color(p.text_muted));
        }

        let visible = &segments[skip..];
        for (idx, (nid, label)) in visible.iter().enumerate() {
            if idx > 0 {
                ui.label(RichText::new("›").size(12.5).color(p.text_muted));
            }
            let is_last = idx + 1 == visible.len() && !is_free_hover;
            let display_label = if *nid == tree.root && tree.is_combined {
                self.lang.combined()
            } else {
                label.as_str()
            };
            let short = sunburst::truncate_ellipsis(display_label, 24);
            let is_dir = tree.node(*nid).is_dir();
            let text_col = if is_last {
                p.text_primary
            } else {
                p.text_secondary
            };
            let resp = ui.add(
                egui::Label::new(RichText::new(short).size(12.5).color(text_col))
                    .sense(if is_dir { Sense::click() } else { Sense::hover() }),
            );
            if is_dir && resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if is_dir && resp.clicked() {
                clicked_node = Some(*nid);
            }
        }

        if is_free_hover {
            ui.label(RichText::new("›").size(12.5).color(p.text_muted));
            ui.label(
                RichText::new(self.lang.free_space())
                    .size(12.5)
                    .color(p.text_primary),
            );
        }

        if let Some(target) = clicked_node {
            self.navigate_to(target);
        }
    }

    fn render_sidebar(&mut self, ctx: &Context, p: &Palette) {
        egui::SidePanel::left("left_sidebar")
            .exact_width(238.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(p.bg_sidebar)
                    .inner_margin(Margin::symmetric(14, 14)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.clip_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.right() - 0.5, panel_rect.top()),
                        Pos2::new(panel_rect.right() - 0.5, panel_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, p.border_subtle),
                );
                // Top section: DRIVES + drive cards + Combined
                ui.label(
                    RichText::new(self.lang.drives_heading())
                        .size(10.5)
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(8.0);

                let drives_snapshot = self.drives.clone();
                let mut select_drive_letter: Option<char> = None;

                // Reserve bottom height for ring depth + inspector card
                let bottom_reserved = 152.0;
                let scroll_max_h = (ui.available_height() - bottom_reserved).max(120.0);

                egui::ScrollArea::vertical()
                    .max_height(scroll_max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for drive in &drives_snapshot {
                            let is_active = self.active_view == ActiveView::Drive(drive.letter);
                            let (card_rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 54.0),
                                Sense::click(),
                            );

                            let fill = if is_active {
                                p.bg_card_active
                            } else if resp.hovered() {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            };
                            let border = if is_active {
                                Stroke::new(1.5_f32, p.border_active)
                            } else {
                                Stroke::new(1.0_f32, p.border_card)
                            };

                            ui.painter().rect_filled(card_rect, CornerRadius::same(9), fill);
                            ui.painter().rect_stroke(
                                card_rect,
                                CornerRadius::same(9),
                                border,
                                StrokeKind::Inside,
                            );

                            // Top row: "C:" + "312 / 476 ГБ"
                            ui.painter().text(
                                Pos2::new(card_rect.left() + 12.0, card_rect.top() + 17.0),
                                Align2::LEFT_CENTER,
                                format!("{}:", drive.letter),
                                FontId::new(13.5, FontFamily::Name("bold".into())),
                                p.text_primary,
                            );
                            let pair_text =
                                format_drive_pair(drive.used_bytes(), drive.total_bytes, self.lang);
                            ui.painter().text(
                                Pos2::new(card_rect.right() - 12.0, card_rect.top() + 17.0),
                                Align2::RIGHT_CENTER,
                                pair_text,
                                FontId::proportional(11.5),
                                p.text_secondary,
                            );

                            // Progress bar
                            let bar_rect = Rect::from_min_max(
                                Pos2::new(card_rect.left() + 12.0, card_rect.bottom() - 16.0),
                                Pos2::new(card_rect.right() - 12.0, card_rect.bottom() - 10.5),
                            );
                            ui.painter().rect_filled(
                                bar_rect,
                                CornerRadius::same(3),
                                p.progress_track,
                            );
                            let fill_w = (bar_rect.width() * drive.used_ratio()).max(4.0);
                            let fill_rect = Rect::from_min_size(
                                bar_rect.min,
                                Vec2::new(fill_w, bar_rect.height()),
                            );
                            let bar_col = if is_active {
                                p.accent_blue
                            } else {
                                p.progress_inactive
                            };
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(3), bar_col);

                            if resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            let tip = if drive.label.is_empty() {
                                format!(
                                    "{}:\\ ({}{}) · {} {}",
                                    drive.letter,
                                    drive.fs_name,
                                    if drive.is_ntfs() && self.is_elevated { " · MFT" } else { "" },
                                    self.lang.free_space_short(),
                                    format_bytes(drive.free_bytes, self.lang)
                                )
                            } else {
                                format!(
                                    "{} ({}:\\ · {}{}) · {} {}",
                                    drive.label,
                                    drive.letter,
                                    drive.fs_name,
                                    if drive.is_ntfs() && self.is_elevated { " · MFT" } else { "" },
                                    self.lang.free_space_short(),
                                    format_bytes(drive.free_bytes, self.lang)
                                )
                            };
                            if resp.on_hover_text(tip).clicked() {
                                select_drive_letter = Some(drive.letter);
                            }

                            ui.add_space(7.0);
                        }

                        // Subtle divider
                        ui.add_space(4.0);
                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().line_segment(
                            [div_r.left_center(), div_r.right_center()],
                            Stroke::new(1.0_f32, p.border_subtle),
                        );
                        ui.add_space(10.0);

                        // "Суммарно" button card
                        let is_comb = self.active_view == ActiveView::Combined;
                        let total_used_fixed: u64 = drives_snapshot
                            .iter()
                            .filter(|d| d.is_fixed)
                            .map(|d| d.used_bytes())
                            .sum();
                        let (comb_r, comb_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 42.0),
                            Sense::click(),
                        );
                        ui.painter().rect_filled(
                            comb_r,
                            CornerRadius::same(9),
                            if is_comb {
                                p.bg_card_active
                            } else if comb_resp.hovered() {
                                p.bg_card_hover
                            } else {
                                p.bg_card
                            },
                        );
                        ui.painter().rect_stroke(
                            comb_r,
                            CornerRadius::same(9),
                            if is_comb {
                                Stroke::new(1.5_f32, p.border_active)
                            } else {
                                Stroke::new(1.0_f32, p.border_card)
                            },
                            StrokeKind::Inside,
                        );
                        icons::draw_icon(
                            ui.painter(),
                            Pos2::new(comb_r.left() + 19.0, comb_r.center().y),
                            Icon::Database,
                            15.5,
                            if is_comb { p.accent_blue } else { p.text_secondary },
                        );
                        ui.painter().text(
                            Pos2::new(comb_r.left() + 34.0, comb_r.center().y),
                            Align2::LEFT_CENTER,
                            self.lang.combined(),
                            FontId::proportional(13.0),
                            p.text_primary,
                        );
                        ui.painter().text(
                            Pos2::new(comb_r.right() - 12.0, comb_r.center().y),
                            Align2::RIGHT_CENTER,
                            format_bytes(total_used_fixed, self.lang),
                            FontId::proportional(12.0),
                            p.text_secondary,
                        );
                        if comb_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if comb_resp
                            .on_hover_text(self.lang.combined_tooltip())
                            .clicked()
                        {
                            self.select_combined(false);
                        }
                    });

                if let Some(letter) = select_drive_letter {
                    self.select_drive(letter, false);
                }

                // Bottom anchored controls: Ring depth + Inspector card
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    // Bottom-most: Hovered / focused folder stats card (exact match to mockup!)
                    self.render_inspector_card(ui, p);

                    ui.add_space(10.0);

                    // Ring depth row
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.lang.ring_depth())
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // '+' button
                            let (plus_r, plus_resp) =
                                ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                            ui.painter().rect_filled(
                                plus_r,
                                CornerRadius::same(6),
                                if plus_resp.hovered() {
                                    p.bg_card_hover
                                } else {
                                    p.bg_card
                                },
                            );
                            ui.painter().rect_stroke(
                                plus_r,
                                CornerRadius::same(6),
                                Stroke::new(1.0_f32, p.border_card),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                plus_r.center(),
                                Align2::CENTER_CENTER,
                                "+",
                                FontId::proportional(14.0),
                                p.text_primary,
                            );
                            if plus_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if plus_resp.clicked() {
                                self.ring_depth = (self.ring_depth + 1).min(12);
                            }

                            // Value
                            let (val_r, _) =
                                ui.allocate_exact_size(Vec2::new(22.0, 24.0), Sense::hover());
                            ui.painter().text(
                                val_r.center(),
                                Align2::CENTER_CENTER,
                                self.ring_depth.to_string(),
                                FontId::proportional(13.0),
                                p.text_primary,
                            );

                            // '-' button
                            let (minus_r, minus_resp) =
                                ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                            ui.painter().rect_filled(
                                minus_r,
                                CornerRadius::same(6),
                                if minus_resp.hovered() {
                                    p.bg_card_hover
                                } else {
                                    p.bg_card
                                },
                            );
                            ui.painter().rect_stroke(
                                minus_r,
                                CornerRadius::same(6),
                                Stroke::new(1.0_f32, p.border_card),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                minus_r.center(),
                                Align2::CENTER_CENTER,
                                "−",
                                FontId::proportional(14.0),
                                p.text_primary,
                            );
                            if minus_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if minus_resp.clicked() {
                                self.ring_depth = self.ring_depth.saturating_sub(1).max(2);
                            }
                        });
                    });

                    ui.add_space(10.0);
                    let (div_r, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [div_r.left_center(), div_r.right_center()],
                        Stroke::new(1.0_f32, p.border_subtle),
                    );
                });
            });
    }

    fn render_inspector_card(&self, ui: &mut egui::Ui, p: &Palette) {
        let (card_rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 86.0), Sense::hover());
        ui.painter().rect_filled(card_rect, CornerRadius::same(10), p.bg_card);
        ui.painter().rect_stroke(
            card_rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, p.border_card),
            StrokeKind::Inside,
        );

        let Some(tree) = &self.current_tree else {
            ui.painter().text(
                card_rect.center(),
                Align2::CENTER_CENTER,
                self.lang.waiting_data(),
                FontId::proportional(12.0),
                p.text_muted,
            );
            return;
        };

        let focus = tree.node(self.focus_node);
        let denom = if self.show_free_space && self.focus_node == tree.root {
            tree.total_capacity.unwrap_or(focus.size).max(focus.size)
        } else {
            focus.size
        };

        let (title, size_bytes, sub_text, pct_text, full_tip) = match self.hovered {
            Some(HitTarget::Node(id)) => {
                let n = tree.node(id);
                let name = if id == tree.root {
                    if tree.is_combined {
                        self.lang.combined().to_string()
                    } else {
                        tree.display_root.trim_end_matches('\\').to_string()
                    }
                } else {
                    tree.name(id).to_string()
                };
                let tip = tree
                    .full_path(id)
                    .map(|pb| pb.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone());
                let sub = if n.is_dir() {
                    format_files(n.file_count, self.lang)
                } else {
                    self.lang.file_kind().to_string()
                };
                (name, n.size, sub, format_percent(n.size, denom, self.lang), tip)
            }
            Some(HitTarget::FreeSpace) => {
                let free = tree.free_space.unwrap_or(0);
                (
                    self.lang.free_space().to_string(),
                    free,
                    self.lang.free_space_available().to_string(),
                    format_percent(free, denom, self.lang),
                    self.lang.free_space().to_string(),
                )
            }
            _ => {
                let name = if self.focus_node == tree.root {
                    if tree.is_combined {
                        self.lang.combined().to_string()
                    } else {
                        tree.display_root.trim_end_matches('\\').to_string()
                    }
                } else {
                    tree.name(self.focus_node).to_string()
                };
                let tip = tree
                    .full_path(self.focus_node)
                    .map(|pb| pb.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone());
                (
                    name,
                    focus.size,
                    format_files(focus.file_count, self.lang),
                    format_percent(focus.size, denom, self.lang),
                    tip,
                )
            }
        };

        let pad_x = 12.0;
        ui.painter().text(
            Pos2::new(card_rect.left() + pad_x, card_rect.top() + 19.0),
            Align2::LEFT_CENTER,
            sunburst::truncate_ellipsis(&title, 24),
            FontId::proportional(12.5),
            p.text_secondary,
        );
        ui.painter().text(
            Pos2::new(card_rect.left() + pad_x, card_rect.top() + 43.0),
            Align2::LEFT_CENTER,
            format_bytes(size_bytes, self.lang),
            FontId::new(18.5, FontFamily::Name("bold".into())),
            p.text_primary,
        );
        ui.painter().text(
            Pos2::new(card_rect.left() + pad_x, card_rect.bottom() - 17.0),
            Align2::LEFT_CENTER,
            sub_text,
            FontId::proportional(11.5),
            p.text_muted,
        );

        // Percentage pill on bottom-right
        let badge_w = (pct_text.chars().count() as f32 * 6.8 + 18.0).max(48.0);
        let badge_rect = Rect::from_min_max(
            Pos2::new(card_rect.right() - 10.0 - badge_w, card_rect.bottom() - 26.0),
            Pos2::new(card_rect.right() - 10.0, card_rect.bottom() - 8.0),
        );
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same(5), p.badge_green_bg);
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            pct_text,
            FontId::proportional(11.0),
            p.badge_green_fg,
        );

        resp.on_hover_text(full_tip);
    }

    fn render_status_bar(&mut self, ctx: &Context, p: &Palette) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(28.0)
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(p.bg_status)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.clip_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.left(), panel_rect.top() + 0.5),
                        Pos2::new(panel_rect.right(), panel_rect.top() + 0.5),
                    ],
                    Stroke::new(1.0_f32, p.border_subtle),
                );
                ui.horizontal_centered(|ui| {
                    if let Some(scan) = &self.active_scan {
                        let files = scan.progress.files_scanned.load(Ordering::Relaxed);
                        let bytes = scan.progress.bytes_scanned.load(Ordering::Relaxed);
                        let elapsed = scan.started_at.elapsed().as_secs_f64();
                        let mode_tag = if scan.using_mft {
                            self.lang.method_label(ScanMethod::NtfsMft)
                        } else {
                            self.lang.method_label(ScanMethod::ParallelWalk)
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} {} ({}) · {} · {} · {}",
                                self.lang.scanning_prefix(),
                                scan.label,
                                mode_tag,
                                format_duration(elapsed, self.lang),
                                format_files(files, self.lang),
                                format_bytes(bytes, self.lang)
                            ))
                            .size(11.5)
                            .color(p.text_secondary),
                        );
                        ui.add_space(8.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(self.lang.cancel()).size(11.0).color(p.danger),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            self.cancel_active_scan();
                        }
                    } else if let Some(err) = &self.status_error {
                        ui.label(RichText::new(err).size(11.5).color(p.danger));
                    } else if let Some((msg, until)) = &self.toast_msg {
                        if ctx.input(|i| i.time) < *until {
                            ui.label(RichText::new(msg).size(11.5).color(p.badge_green_fg));
                        } else {
                            self.toast_msg = None;
                        }
                    } else if let Some(secs) = self.last_elapsed {
                        ui.label(
                            RichText::new(format!(
                                "{} · {} ({})",
                                self.lang.ready(),
                                format_duration(secs, self.lang),
                                self.lang.method_label(self.current_method)
                            ))
                            .size(11.5)
                            .color(p.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(self.lang.ready())
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(self.lang.status_hint())
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });
            });
    }

    fn render_canvas_and_dock(&mut self, ctx: &Context, p: &Palette) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.bg_canvas))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let dock_reserve = 66.0;
                let chart_area = Rect::from_min_max(
                    rect.min,
                    Pos2::new((rect.right() - dock_reserve).max(rect.left() + 180.0), rect.bottom()),
                );
                let center = chart_area.center();
                let outer_r = (chart_area.width().min(chart_area.height()) * 0.445).max(110.0);

                // Interactive canvas area
                let canvas_resp = ui.allocate_rect(chart_area, Sense::click());

                if let Some(scan) = &self.active_scan {
                    let files = scan.progress.files_scanned.load(Ordering::Relaxed);
                    let bytes = scan.progress.bytes_scanned.load(Ordering::Relaxed);
                    sunburst::paint_scanning_ring(
                        ui.painter(),
                        center,
                        outer_r,
                        ctx.input(|i| i.time),
                        &scan.label,
                        files,
                        bytes,
                        scan.using_mft,
                        p,
                        self.lang,
                    );
                } else if let Some(tree) = &self.current_tree {
                    let frame: SunburstFrame = sunburst::build_sunburst_layout(
                        tree,
                        self.focus_node,
                        center,
                        outer_r,
                        self.ring_depth,
                        self.show_free_space,
                        p,
                    );

                    // Only update hover when context menu & modal are closed
                    if self.context_menu.is_none() && self.pending_delete.is_none() {
                        self.hovered = canvas_resp
                            .hover_pos()
                            .and_then(|pos| sunburst::hit_test(&frame, pos));
                    }

                    // Cursor feedback
                    match self.hovered {
                        Some(HitTarget::Node(id)) if tree.node(id).is_dir() => {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        Some(HitTarget::CenterHub) if self.focus_node != tree.root => {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        _ => {}
                    }

                    sunburst::paint_sunburst(
                        ui.painter(),
                        &frame,
                        tree,
                        self.focus_node,
                        self.hovered,
                        p,
                        self.lang,
                    );

                    // Handle Left Click
                    if canvas_resp.clicked() && self.pending_delete.is_none() {
                        if self.context_menu.is_some() {
                            self.context_menu = None;
                        } else if let Some(pos) = canvas_resp.interact_pointer_pos() {
                            match sunburst::hit_test(&frame, pos) {
                                Some(HitTarget::Node(id)) => {
                                    if tree.node(id).is_dir() {
                                        self.navigate_to(id);
                                    }
                                }
                                Some(HitTarget::CenterHub) => {
                                    self.navigate_up();
                                }
                                _ => {}
                            }
                        }
                    }

                    // Handle Right Click -> Context Menu
                    if canvas_resp.secondary_clicked() && self.pending_delete.is_none() {
                        if let Some(pos) = canvas_resp.interact_pointer_pos() {
                            match sunburst::hit_test(&frame, pos) {
                                Some(HitTarget::Node(id)) => {
                                    self.context_menu = Some(ContextMenuState { pos, node_id: id });
                                }
                                Some(HitTarget::CenterHub) => {
                                    self.context_menu = Some(ContextMenuState {
                                        pos,
                                        node_id: self.focus_node,
                                    });
                                }
                                _ => {
                                    self.context_menu = None;
                                }
                            }
                        }
                    }
                } else {
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        self.lang.empty_canvas_prompt(),
                        FontId::proportional(14.0),
                        p.text_muted,
                    );
                }

                // Floating Right Vertical Action Pill Dock (matching mockup!)
                self.render_right_dock(ctx, rect, p);
            });
    }

    fn render_right_dock(&mut self, ctx: &Context, canvas_rect: Rect, p: &Palette) {
        let dock_w = 44.0;
        let dock_h = 212.0;
        let dock_pos = Pos2::new(
            canvas_rect.right() - dock_w - 16.0,
            canvas_rect.center().y - dock_h * 0.5,
        );

        let can_go_up = self
            .current_tree
            .as_ref()
            .is_some_and(|t| t.node(self.focus_node).parent != NO_NODE);
        let can_go_back = !self.history.is_empty();
        let can_delete_focus = self.current_tree.as_ref().is_some_and(|t| {
            self.focus_node != t.root
                && !(t.is_combined && t.node(self.focus_node).parent == t.root)
        });

        Area::new(Id::new("right_action_dock"))
            .fixed_pos(dock_pos)
            .order(Order::Middle)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(p.bg_dock)
                    .stroke(Stroke::new(1.0_f32, p.border_card))
                    .corner_radius(CornerRadius::same(13))
                    .inner_margin(Margin::symmetric(6, 7))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            // 1. Free space / Pie scale toggle
                            let pie_clicked = dock_button(
                                ui,
                                p,
                                self.show_free_space,
                                true,
                                false,
                                if self.show_free_space {
                                    self.lang.dock_free_on()
                                } else {
                                    self.lang.dock_free_off()
                                },
                                |painter, c, col| icons::draw_icon(painter, c, Icon::ChartPie, 17.5, col),
                            );
                            if pie_clicked {
                                self.show_free_space = !self.show_free_space;
                            }
                            ui.add_space(5.0);

                            // 2. Up one level
                            if dock_button(
                                ui,
                                p,
                                false,
                                can_go_up,
                                false,
                                self.lang.dock_up(),
                                |painter, c, col| icons::draw_icon(painter, c, Icon::FolderUp, 17.5, col),
                            ) {
                                self.navigate_up();
                            }
                            ui.add_space(5.0);

                            // 3. Back
                            if dock_button(
                                ui,
                                p,
                                false,
                                can_go_back,
                                false,
                                self.lang.dock_back(),
                                |painter, c, col| icons::draw_icon(painter, c, Icon::ArrowLeft, 17.5, col),
                            ) {
                                self.navigate_back();
                            }
                            ui.add_space(5.0);

                            // 4. Rescan
                            if dock_button(
                                ui,
                                p,
                                false,
                                self.active_scan.is_none(),
                                false,
                                self.lang.dock_rescan(),
                                |painter, c, col| icons::draw_icon(painter, c, Icon::RefreshCw, 16.5, col),
                            ) {
                                self.rescan_current();
                            }

                            // Divider
                            ui.add_space(5.0);
                            let (div_r, _) =
                                ui.allocate_exact_size(Vec2::new(24.0, 1.0), Sense::hover());
                            ui.painter().line_segment(
                                [div_r.left_center(), div_r.right_center()],
                                Stroke::new(1.0_f32, p.border_subtle),
                            );
                            ui.add_space(5.0);

                            // 5. Delete current folder to Recycle Bin
                            if dock_button(
                                ui,
                                p,
                                false,
                                can_delete_focus,
                                true,
                                if can_delete_focus {
                                    self.lang.dock_delete_enabled()
                                } else {
                                    self.lang.dock_delete_disabled()
                                },
                                |painter, c, col| icons::draw_icon(painter, c, Icon::Trash2, 17.0, col),
                            ) {
                                self.request_delete_node(self.focus_node);
                            }
                        });
                    });
            });
    }

    fn render_context_menu(&mut self, ctx: &Context, p: &Palette) {
        let Some(menu) = self.context_menu.as_ref() else {
            return;
        };
        let node_id = menu.node_id;
        let menu_pos = menu.pos;

        let Some(tree) = &self.current_tree else {
            self.context_menu = None;
            return;
        };
        if (node_id as usize) >= tree.nodes.len() || tree.node(node_id).is_deleted() {
            self.context_menu = None;
            return;
        }

        let is_dir = tree.node(node_id).is_dir();
        let name = if node_id == tree.root {
            if tree.is_combined {
                self.lang.combined().to_string()
            } else {
                tree.display_root.clone()
            }
        } else {
            tree.name(node_id).to_string()
        };
        let size = tree.node(node_id).size;
        let full_path = tree.full_path(node_id);
        let can_delete = full_path.is_some()
            && node_id != tree.root
            && !(tree.is_combined && tree.node(node_id).parent == tree.root);

        let mut action: Option<u8> = None;
        let screen = ctx.screen_rect();
        let clamped_pos = Pos2::new(
            menu_pos.x.min(screen.right() - 230.0).max(screen.left() + 8.0),
            menu_pos.y.min(screen.bottom() - 220.0).max(screen.top() + 56.0),
        );

        let area_resp = Area::new(Id::new("slice_context_menu"))
            .fixed_pos(clamped_pos)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(p.bg_chrome)
                    .stroke(Stroke::new(1.0_f32, p.border_card))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(210.0);
                        ui.set_max_width(240.0);

                        // Header info
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(sunburst::truncate_ellipsis(&name, 22))
                                    .size(12.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format_bytes(size, self.lang))
                                        .size(11.0)
                                        .color(p.text_muted),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().line_segment(
                            [div_r.left_center(), div_r.right_center()],
                            Stroke::new(1.0_f32, p.border_subtle),
                        );
                        ui.add_space(4.0);

                        if is_dir && node_id != self.focus_node && menu_item(ui, p, Icon::FolderOpen, self.lang.menu_open_inside(), false) {
                            action = Some(1);
                        }
                        if full_path.is_some() && menu_item(ui, p, Icon::ExternalLink, self.lang.menu_open_explorer(), false) {
                            action = Some(2);
                        }
                        if full_path.is_some() && menu_item(ui, p, Icon::Terminal, self.lang.menu_open_terminal(), false) {
                            action = Some(3);
                        }
                        if full_path.is_some() && menu_item(ui, p, Icon::Copy, self.lang.menu_copy_path(), false) {
                            action = Some(4);
                        }
                        if is_dir && full_path.is_some() && menu_item(ui, p, Icon::RefreshCw, self.lang.menu_rescan_folder(), false) {
                            action = Some(5);
                        }
                        if can_delete {
                            ui.add_space(3.0);
                            let (d2, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 1.0),
                                Sense::hover(),
                            );
                            ui.painter().line_segment(
                                [d2.left_center(), d2.right_center()],
                                Stroke::new(1.0_f32, p.border_subtle),
                            );
                            ui.add_space(3.0);
                            if menu_item(ui, p, Icon::Trash2, self.lang.menu_delete_bin(), true) {
                                action = Some(6);
                            }
                        }
                    });
            });

        // Close if clicked outside
        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(pos) && action.is_none() {
                    self.context_menu = None;
                }
            }
        }

        if let Some(act) = action {
            self.context_menu = None;
            match act {
                1 => self.navigate_to(node_id),
                2 => {
                    if let Some(fp) = full_path {
                        win_api::open_in_explorer(&fp, is_dir);
                    }
                }
                3 => {
                    if let Some(fp) = full_path {
                        win_api::open_terminal(&fp, is_dir);
                    }
                }
                4 => {
                    if let Some(fp) = full_path {
                        ctx.copy_text(fp.to_string_lossy().into_owned());
                        self.toast_msg = Some((
                            self.lang.toast_copied().to_string(),
                            ctx.input(|i| i.time) + 2.5,
                        ));
                    }
                }
                5 => self.rescan_subtree(node_id),
                6 => self.request_delete_node(node_id),
                _ => {}
            }
        }
    }

    fn render_delete_modal(&mut self, ctx: &Context, p: &Palette) {
        let Some(del) = &self.pending_delete else {
            return;
        };
        let title_str = self.lang.confirm_delete_title(del.is_dir);
        let path_str = del.path.to_string_lossy().into_owned();
        let size_str = format_bytes(del.size, self.lang);
        let files_str = format_files(del.files, self.lang);

        // Backdrop scrim
        let screen = ctx.screen_rect();
        Area::new(Id::new("delete_modal_scrim"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (_, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(135),
                );
            });

        let mut confirmed = false;
        let mut cancelled = false;

        egui::Window::new("Подтверждение удаления")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(430.0, 175.0))
            .frame(
                Frame::NONE
                    .fill(p.bg_chrome)
                    .stroke(Stroke::new(1.0_f32, p.border_card))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(title_str)
                        .size(16.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(10.0);
                Frame::NONE
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(&path_str)
                                .size(12.0)
                                .color(p.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{} · {}", size_str, files_str))
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                    });
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let del_btn = egui::Button::new(
                        RichText::new(self.lang.menu_delete_bin())
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(p.danger)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(146.0, 32.0));
                    if ui.add(del_btn).clicked() {
                        confirmed = true;
                    }
                    ui.add_space(8.0);
                    let cancel_btn = egui::Button::new(
                        RichText::new(self.lang.cancel()).size(12.5).color(p.text_primary),
                    )
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_card))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(88.0, 32.0));
                    if ui.add(cancel_btn).clicked() {
                        cancelled = true;
                    }
                });
            });

        if confirmed {
            self.execute_pending_delete(ctx.input(|i| i.time));
        } else if cancelled {
            self.pending_delete = None;
        }
    }

    fn paint_window_frame_and_resize(&self, ctx: &Context, p: &Palette) {
        let screen = ctx.screen_rect();
        // Subtle 1px crisp border around the frameless window
        ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("win_border")))
            .rect_stroke(
                screen.shrink(0.5),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, p.border_card),
                StrokeKind::Inside,
            );

        // Edge resize zones for frameless window (when not maximized)
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max {
            return;
        }
        let edge = 5.0;
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            let left = pos.x <= screen.left() + edge;
            let right = pos.x >= screen.right() - edge;
            let top = pos.y <= screen.top() + edge;
            let bottom = pos.y >= screen.bottom() - edge;

            let dir = match (left, right, top, bottom) {
                (true, false, true, false) => Some((egui::ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
                (false, true, true, false) => Some((egui::ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
                (true, false, false, true) => Some((egui::ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
                (false, true, false, true) => Some((egui::ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
                (true, false, false, false) => Some((egui::ResizeDirection::West, CursorIcon::ResizeHorizontal)),
                (false, true, false, false) => Some((egui::ResizeDirection::East, CursorIcon::ResizeHorizontal)),
                (false, false, true, false) => Some((egui::ResizeDirection::North, CursorIcon::ResizeVertical)),
                (false, false, false, true) => Some((egui::ResizeDirection::South, CursorIcon::ResizeVertical)),
                _ => None,
            };

            if let Some((resize_dir, cursor)) = dir {
                ctx.set_cursor_icon(cursor);
                if ctx.input(|i| i.pointer.primary_pressed()) {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(resize_dir));
                }
            }
        }
    }
}

impl eframe::App for ScannerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Palette::from_mode(self.theme_mode)
            .bg_canvas
            .to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_scan(ctx);
        self.handle_shortcuts(ctx);

        let palette = Palette::from_mode(self.theme_mode);
        self.apply_visuals(ctx, &palette);

        self.render_header(ctx, &palette);
        self.render_status_bar(ctx, &palette);
        self.render_sidebar(ctx, &palette);
        self.render_canvas_and_dock(ctx, &palette);
        self.render_context_menu(ctx, &palette);
        self.render_delete_modal(ctx, &palette);
        self.paint_window_frame_and_resize(ctx, &palette);
    }
}

#[allow(clippy::too_many_arguments)]
fn dock_button<F>(
    ui: &mut egui::Ui,
    p: &Palette,
    active: bool,
    enabled: bool,
    danger: bool,
    tooltip: &str,
    draw_icon: F,
) -> bool
where
    F: FnOnce(&egui::Painter, Pos2, Color32),
{
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), sense);

    let bg = if active {
        p.accent_blue_soft
    } else if enabled && resp.hovered() {
        if danger {
            p.danger_bg
        } else {
            p.bg_card_hover
        }
    } else {
        Color32::TRANSPARENT
    };

    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, p.accent_blue),
            StrokeKind::Inside,
        );
    }

    let icon_col = if !enabled {
        if danger {
            p.danger_disabled
        } else {
            p.icon_disabled
        }
    } else if active {
        p.accent_blue
    } else if danger {
        p.danger
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };

    draw_icon(ui.painter(), rect.center(), icon_col);

    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip).clicked()
}

fn menu_item(ui: &mut egui::Ui, p: &Palette, icon: Icon, label: &str, danger: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            if danger { p.danger_bg } else { p.bg_card_hover },
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let icon_col = if danger { p.danger } else { p.text_secondary };
    let text_col = if danger { p.danger } else { p.text_primary };
    icons::draw_icon(
        ui.painter(),
        Pos2::new(rect.left() + 15.0, rect.center().y),
        icon,
        14.0,
        icon_col,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 29.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        text_col,
    );
    resp.clicked()
}
