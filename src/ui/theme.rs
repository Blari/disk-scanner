use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_chrome: Color32,
    pub bg_sidebar: Color32,
    pub bg_status: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_card_active: Color32,
    pub bg_pill: Color32,
    pub bg_hub: Color32,
    pub bg_hub_hover: Color32,
    pub bg_dock: Color32,
    pub bg_free_wedge: Color32,
    pub bg_free_wedge_hover: Color32,

    pub border_subtle: Color32,
    pub border_card: Color32,
    pub border_active: Color32,
    pub border_outer_ring: Color32,
    pub wedge_separator: Color32,
    pub wedge_hover_stroke: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    pub icon_disabled: Color32,
    pub danger_disabled: Color32,

    pub accent_blue: Color32,
    pub accent_blue_soft: Color32,
    pub progress_track: Color32,
    pub progress_inactive: Color32,

    pub badge_green_bg: Color32,
    pub badge_green_fg: Color32,
    pub badge_blue_bg: Color32,
    pub badge_blue_fg: Color32,

    pub danger: Color32,
    pub danger_bg: Color32,
    pub is_dark: bool,
}

impl Palette {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(14, 17, 23),
            bg_chrome: Color32::from_rgb(21, 24, 33),
            bg_sidebar: Color32::from_rgb(20, 23, 32),
            bg_status: Color32::from_rgb(18, 21, 29),
            bg_card: Color32::from_rgb(25, 29, 40),
            bg_card_hover: Color32::from_rgb(31, 36, 50),
            bg_card_active: Color32::from_rgb(27, 37, 58),
            bg_pill: Color32::from_rgb(26, 30, 41),
            bg_hub: Color32::from_rgb(24, 28, 38),
            bg_hub_hover: Color32::from_rgb(31, 37, 52),
            bg_dock: Color32::from_rgb(22, 26, 36),
            bg_free_wedge: Color32::from_rgb(21, 25, 34),
            bg_free_wedge_hover: Color32::from_rgb(28, 34, 47),

            border_subtle: Color32::from_rgb(35, 40, 54),
            border_card: Color32::from_rgb(40, 46, 62),
            border_active: Color32::from_rgb(77, 124, 255),
            border_outer_ring: Color32::from_rgb(39, 45, 60),
            wedge_separator: Color32::from_rgb(14, 17, 23),
            wedge_hover_stroke: Color32::from_rgb(246, 249, 255),

            text_primary: Color32::from_rgb(242, 244, 248),
            text_secondary: Color32::from_rgb(144, 153, 173),
            text_muted: Color32::from_rgb(104, 113, 134),

            icon_disabled: Color32::from_rgb(70, 78, 98),
            danger_disabled: Color32::from_rgb(106, 60, 66),

            accent_blue: Color32::from_rgb(80, 133, 255),
            accent_blue_soft: Color32::from_rgb(30, 44, 77),
            progress_track: Color32::from_rgb(38, 44, 60),
            progress_inactive: Color32::from_rgb(106, 116, 138),

            badge_green_bg: Color32::from_rgb(18, 45, 35),
            badge_green_fg: Color32::from_rgb(46, 214, 123),
            badge_blue_bg: Color32::from_rgb(28, 37, 58),
            badge_blue_fg: Color32::from_rgb(132, 168, 255),

            danger: Color32::from_rgb(235, 94, 91),
            danger_bg: Color32::from_rgb(56, 26, 30),
            is_dark: true,
        }
    }

    pub fn light() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(241, 244, 249),
            bg_chrome: Color32::from_rgb(255, 255, 255),
            bg_sidebar: Color32::from_rgb(246, 248, 252),
            bg_status: Color32::from_rgb(236, 240, 247),
            bg_card: Color32::from_rgb(255, 255, 255),
            bg_card_hover: Color32::from_rgb(242, 246, 253),
            bg_card_active: Color32::from_rgb(232, 240, 255),
            bg_pill: Color32::from_rgb(238, 241, 247),
            bg_hub: Color32::from_rgb(255, 255, 255),
            bg_hub_hover: Color32::from_rgb(238, 244, 255),
            bg_dock: Color32::from_rgb(255, 255, 255),
            bg_free_wedge: Color32::from_rgb(225, 231, 242),
            bg_free_wedge_hover: Color32::from_rgb(212, 220, 235),

            border_subtle: Color32::from_rgb(216, 223, 236),
            border_card: Color32::from_rgb(203, 212, 227),
            border_active: Color32::from_rgb(56, 108, 244),
            border_outer_ring: Color32::from_rgb(198, 208, 225),
            wedge_separator: Color32::from_rgb(241, 244, 249),
            wedge_hover_stroke: Color32::from_rgb(20, 28, 46),

            text_primary: Color32::from_rgb(20, 26, 38),
            text_secondary: Color32::from_rgb(76, 87, 108),
            text_muted: Color32::from_rgb(112, 124, 146),

            icon_disabled: Color32::from_rgb(164, 174, 192),
            danger_disabled: Color32::from_rgb(214, 152, 154),

            accent_blue: Color32::from_rgb(56, 108, 244),
            accent_blue_soft: Color32::from_rgb(224, 236, 255),
            progress_track: Color32::from_rgb(220, 226, 238),
            progress_inactive: Color32::from_rgb(142, 154, 176),

            badge_green_bg: Color32::from_rgb(220, 246, 232),
            badge_green_fg: Color32::from_rgb(16, 138, 74),
            badge_blue_bg: Color32::from_rgb(228, 238, 255),
            badge_blue_fg: Color32::from_rgb(44, 92, 218),

            danger: Color32::from_rgb(216, 62, 62),
            danger_bg: Color32::from_rgb(253, 232, 232),
            is_dark: false,
        }
    }
}

/// Curated 6-family sunburst hues matching the mockup:
/// Emerald, Amber-Gold, Violet, Cobalt-Blue, Teal, Coral-Red (arranged cleanly around the wheel).
const FAMILY_HSL: [(f32, f32, f32); 6] = [
    (145.0, 0.68, 0.44), // Emerald green
    (36.0, 0.86, 0.54),  // Warm amber gold
    (262.0, 0.84, 0.68), // Violet / lavender
    (224.0, 0.82, 0.63), // Cobalt blue
    (168.0, 0.68, 0.42), // Teal
    (2.0, 0.78, 0.62),   // Coral red
];

/// Compute harmonious color for a sunburst wedge by top-level branch family, ring depth (0-based),
/// and sibling index within parent.
pub fn sunburst_color(
    family_idx: usize,
    depth: usize,
    sibling_idx: usize,
    is_dark: bool,
    hovered: bool,
) -> Color32 {
    let (base_h, base_s, base_l) = FAMILY_HSL[family_idx % FAMILY_HSL.len()];
    // Slight cyclic hue offset if there are more than 6 top-level branches
    let cycle = (family_idx / FAMILY_HSL.len()) as f32;
    let sibling_shift = ((sibling_idx % 5) as f32 - 2.0) * 3.8;
    let h = (base_h + cycle * 19.0 + sibling_shift).rem_euclid(360.0);

    // Outward rings gradually shift lightness gently while preserving crispness on both themes
    let depth_f = depth as f32;
    let mut s = if is_dark {
        (base_s - depth_f * 0.035).clamp(0.38, 0.90)
    } else {
        (base_s + 0.04 - depth_f * 0.025).clamp(0.48, 0.92)
    };
    let mut l = if is_dark {
        (base_l + depth_f * 0.048).clamp(0.36, 0.76)
    } else {
        (base_l - 0.04 + depth_f * 0.042).clamp(0.36, 0.68)
    };

    if hovered {
        s = (s + 0.08).min(0.95);
        l = if is_dark {
            (l + 0.09).min(0.84)
        } else {
            (l - 0.08).max(0.28)
        };
    }

    hsl_to_rgb(h, s, l)
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    Color32::from_rgb(
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}
