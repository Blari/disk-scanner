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
            bg_canvas: Color32::from_rgb(248, 249, 252),
            bg_chrome: Color32::from_rgb(255, 255, 255),
            bg_sidebar: Color32::from_rgb(243, 245, 250),
            bg_status: Color32::from_rgb(241, 244, 249),
            bg_card: Color32::from_rgb(255, 255, 255),
            bg_card_hover: Color32::from_rgb(246, 248, 253),
            bg_card_active: Color32::from_rgb(235, 242, 255),
            bg_pill: Color32::from_rgb(242, 244, 249),
            bg_hub: Color32::from_rgb(255, 255, 255),
            bg_hub_hover: Color32::from_rgb(242, 246, 255),
            bg_dock: Color32::from_rgb(255, 255, 255),
            bg_free_wedge: Color32::from_rgb(234, 238, 246),
            bg_free_wedge_hover: Color32::from_rgb(223, 229, 240),

            border_subtle: Color32::from_rgb(222, 227, 237),
            border_card: Color32::from_rgb(214, 220, 232),
            border_active: Color32::from_rgb(58, 108, 244),
            border_outer_ring: Color32::from_rgb(210, 217, 230),
            wedge_separator: Color32::from_rgb(248, 249, 252),
            wedge_hover_stroke: Color32::from_rgb(22, 30, 48),

            text_primary: Color32::from_rgb(22, 27, 38),
            text_secondary: Color32::from_rgb(92, 102, 122),
            text_muted: Color32::from_rgb(132, 142, 162),

            accent_blue: Color32::from_rgb(58, 108, 244),
            accent_blue_soft: Color32::from_rgb(224, 235, 255),
            progress_track: Color32::from_rgb(224, 229, 240),
            progress_inactive: Color32::from_rgb(154, 164, 184),

            badge_green_bg: Color32::from_rgb(225, 247, 235),
            badge_green_fg: Color32::from_rgb(18, 146, 78),
            badge_blue_bg: Color32::from_rgb(231, 239, 255),
            badge_blue_fg: Color32::from_rgb(48, 96, 222),

            danger: Color32::from_rgb(218, 66, 66),
            danger_bg: Color32::from_rgb(253, 234, 234),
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

    // Outward rings gradually lighten gently while preserving crispness
    let depth_f = depth as f32;
    let mut s = (base_s - depth_f * 0.035).clamp(0.38, 0.90);
    let mut l = if is_dark {
        (base_l + depth_f * 0.048).clamp(0.36, 0.76)
    } else {
        (base_l + 0.03 + depth_f * 0.045).clamp(0.42, 0.82)
    };

    if hovered {
        s = (s + 0.08).min(0.95);
        l = if is_dark {
            (l + 0.09).min(0.84)
        } else {
            (l - 0.06).max(0.34)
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
