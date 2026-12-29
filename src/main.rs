#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod scanner;
mod tree;
mod ui;
mod win_api;

use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, IconData, ViewportBuilder};

fn main() -> eframe::Result<()> {
    let mut initial_path: Option<PathBuf> = None;
    let mut initial_theme = ui::theme::ThemeMode::Dark;
    let mut initial_lang = i18n::Lang::detect_system();

    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--light" {
            initial_theme = ui::theme::ThemeMode::Light;
        } else if arg == "--dark" {
            initial_theme = ui::theme::ThemeMode::Dark;
        } else if arg == "--lang" {
            if let Some(val) = args.next() {
                let s = val.to_string_lossy().to_ascii_lowercase();
                if s == "en" {
                    initial_lang = i18n::Lang::En;
                } else if s == "ru" {
                    initial_lang = i18n::Lang::Ru;
                }
            }
        } else if arg == "--en" {
            initial_lang = i18n::Lang::En;
        } else if arg == "--ru" {
            initial_lang = i18n::Lang::Ru;
        } else {
            let p = PathBuf::from(arg);
            if p.exists() {
                initial_path = Some(p);
            }
        }
    }

    let icon = build_app_icon();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Scanner")
            .with_inner_size([1160.0, 740.0])
            .with_min_inner_size([840.0, 540.0])
            .with_decorations(false)
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };

    eframe::run_native(
        "Scanner",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(ui::ScannerApp::new(
                initial_path,
                initial_theme,
                initial_lang,
            )))
        }),
    )
}

/// Load native Windows Segoe UI + Segoe UI Bold fonts for crisp Cyrillic typography.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let regular_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for path in regular_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
                prop.insert(0, "segoe_ui".to_owned());
            }
            if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
                mono.push("segoe_ui".to_owned());
            }
            break;
        }
    }

    let bold_candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\seguisb.ttf",
    ];
    for path in bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("segoe_ui_bold".to_owned(), Arc::new(FontData::from_owned(bytes)));
            let mut bold_list = vec!["segoe_ui_bold".to_owned()];
            if fonts.font_data.contains_key("segoe_ui") {
                bold_list.push("segoe_ui".to_owned());
            }
            fonts
                .families
                .insert(FontFamily::Name("bold".into()), bold_list);
            break;
        }
    }
    fonts.font_data.insert(
        "lucide".to_owned(),
        Arc::new(FontData::from_static(lucide_icons::LUCIDE_FONT_BYTES)),
    );
    fonts
        .families
        .insert(FontFamily::Name("lucide".into()), vec!["lucide".to_owned()]);

    ctx.set_fonts(fonts);
}

/// Procedurally render a crisp 64x64 RGBA sunburst icon for window/taskbar.
fn build_app_icon() -> IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let colors: [(u8, u8, u8); 6] = [
        (46, 204, 113),  // Emerald
        (245, 166, 35),  // Amber
        (156, 107, 255), // Violet
        (82, 122, 247),  // Cobalt
        (28, 179, 154),  // Teal
        (235, 94, 91),   // Coral
    ];

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;

            if r >= 11.0 && r <= 29.0 {
                let mut a = dy.atan2(dx) + FRAC_PI_2;
                if a < 0.0 {
                    a += TAU;
                }
                let sector_f = (a / TAU) * colors.len() as f32;
                let sector = (sector_f as usize) % colors.len();
                let frac = sector_f.fract();
                if frac > 0.07 && frac < 0.93 {
                    let (cr, cg, cb) = colors[sector];
                    rgba[idx] = cr;
                    rgba[idx + 1] = cg;
                    rgba[idx + 2] = cb;
                    rgba[idx + 3] = 255;
                }
            } else if r < 9.0 {
                rgba[idx] = 24;
                rgba[idx + 1] = 28;
                rgba[idx + 2] = 38;
                rgba[idx + 3] = 255;
            }
        }
    }

    IconData {
        rgba,
        width: size,
        height: size,
    }
}
