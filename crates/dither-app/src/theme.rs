//! The «Forgia» look: dark graphite surfaces that let the image stand out, one accent
//! colour (user-selectable, ember orange by default) for whatever is active or primary,
//! and three embedded OFL fonts (Inter, Space Grotesk, JetBrains Mono).

use eframe::egui::{
    self, epaint::Shadow, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Stroke, TextStyle,
};
use std::sync::Arc;

// Surfaces and text.
pub const CANVAS: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0E);
pub const APP_BG: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x12);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x14, 0x18);
pub const CONTROL: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x20);
pub const HOVER: Color32 = Color32::from_rgb(0x22, 0x22, 0x2A);
pub const ACTIVE: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x33);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x2E);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x37);
pub const DOT: Color32 = Color32::from_rgb(0x22, 0x22, 0x2A);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEA, 0xF2);
pub const TEXT_2: Color32 = Color32::from_rgb(0xC9, 0xC6, 0xD3);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xA9, 0xA5, 0xB6);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x8E, 0x8A, 0x9B);
pub const OK: Color32 = Color32::from_rgb(0x5F, 0xD3, 0x8A);
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x8E, 0x8E);

/// Finger-sized controls and touch gestures: always on Android; on the desktop only
/// with `DITHER_FORGE_TOUCH=1`, to try the phone interface (the mouse acts as a finger).
pub fn touch() -> bool {
    static TOUCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TOUCH.get_or_init(|| {
        cfg!(target_os = "android") || std::env::var_os("DITHER_FORGE_TOUCH").is_some()
    })
}

/// Height of a control: 44 points for fingers, `mouse` otherwise.
pub fn hit(mouse: f32) -> f32 {
    if touch() {
        mouse.max(44.0)
    } else {
        mouse
    }
}

/// Accent presets offered in Settings (name, colour). The first is the default.
/// Accent presets: (Italian name, English name, colour).
pub const ACCENTS: [(&str, &str, Color32); 6] = [
    ("Brace", "Ember", Color32::from_rgb(0xFF, 0x7A, 0x45)),
    ("Ambra", "Amber", Color32::from_rgb(0xF5, 0xB8, 0x3D)),
    ("Lime", "Lime", Color32::from_rgb(0x9B, 0xD9, 0x4A)),
    ("Ciano", "Cyan", Color32::from_rgb(0x3D, 0xC8, 0xE0)),
    ("Viola", "Violet", Color32::from_rgb(0xA7, 0x8B, 0xFA)),
    ("Rosa", "Pink", Color32::from_rgb(0xF4, 0x72, 0xB6)),
];

pub fn default_accent() -> Color32 {
    ACCENTS[0].2
}

/// Colours derived from the accent.
#[derive(Clone, Copy)]
pub struct Accent {
    pub base: Color32,
    /// Lighter tint for text on dark backgrounds.
    pub text: Color32,
    /// Translucent fill for selected cards.
    pub soft: Color32,
    /// Text colour on top of a solid accent fill.
    pub on: Color32,
}

impl Accent {
    pub fn new(base: Color32) -> Self {
        let mix = |c: u8, t: f32| (c as f32 + (255.0 - c as f32) * t).round() as u8;
        let text = Color32::from_rgb(
            mix(base.r(), 0.45),
            mix(base.g(), 0.45),
            mix(base.b(), 0.45),
        );
        let soft = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 36);
        let lum = 0.2126 * base.r() as f32 + 0.7152 * base.g() as f32 + 0.0722 * base.b() as f32;
        let on = if lum > 110.0 {
            Color32::from_rgb(0x1A, 0x0C, 0x05)
        } else {
            Color32::WHITE
        };
        Self {
            base,
            text,
            soft,
            on,
        }
    }
}

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// Android has no system-font lookup in egui: add the system's symbol fonts as the
/// last fallbacks, for glyphs such as ▾ ↶ ⚙ that egui's bundled fonts lack.
#[cfg(target_os = "android")]
fn add_android_symbol_fonts(fonts: &mut FontDefinitions) {
    let Ok(dir) = std::fs::read_dir("/system/fonts") else {
        return;
    };
    let mut files: Vec<_> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("NotoSansSymbols") || n.starts_with("NotoSansMath"))
        })
        .collect();
    files.sort();
    for path in files {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let name = format!("system-{}", path.display());
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut fonts,
        "inter",
        include_bytes!("../assets/fonts/Inter_400Regular.ttf"),
    );
    add(
        &mut fonts,
        "inter-semibold",
        include_bytes!("../assets/fonts/Inter_600SemiBold.ttf"),
    );
    add(
        &mut fonts,
        "space-grotesk",
        include_bytes!("../assets/fonts/SpaceGrotesk_600SemiBold.ttf"),
    );
    add(&mut fonts, "jetbrains-mono", dither_core::ascii::MONO_FONT);
    #[cfg(target_os = "android")]
    add_android_symbol_fonts(&mut fonts);
    // Keep egui's bundled fonts as fallbacks for symbols and emoji icons.
    let fallback_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let fallback_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str, rest: &[String]| {
        let mut v = vec![first.to_string()];
        v.extend(rest.iter().cloned());
        v
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with("inter", &fallback_prop));
    fonts.families.insert(
        FontFamily::Monospace,
        with("jetbrains-mono", &fallback_mono),
    );
    fonts
        .families
        .insert(display(), with("space-grotesk", &fallback_prop));
    fonts
        .families
        .insert(strong(), with("inter-semibold", &fallback_prop));
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, accent: Accent) {
    ctx.set_theme(egui::ThemePreference::Dark);
    if touch() {
        // Not on press: the keyboard would close and move the next field from under the
        // finger, and scrolling would end the edit.
        ctx.options_mut(|o| {
            o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Clicks;
        });
    }
    ctx.all_styles_mut(|style| {
        let body = if touch() { 14.0 } else { 13.0 };
        let small = if touch() { 12.0 } else { 11.0 };
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(small, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(body, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(body, FontFamily::Proportional),
            ),
            (TextStyle::Heading, FontId::new(17.0, display())),
            (
                TextStyle::Monospace,
                FontId::new(12.0, FontFamily::Monospace),
            ),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = egui::vec2(6.0, 6.0);
        s.button_padding = egui::vec2(10.0, 5.0);
        s.interact_size = egui::vec2(40.0, 28.0);
        s.slider_width = 200.0;
        s.combo_width = 200.0;
        s.window_margin = egui::Margin::same(16);
        s.menu_margin = egui::Margin::same(6);
        if touch() {
            // Finger-sized targets. Lists scroll by dragging them, so the bar is only a
            // thin position mark.
            s.item_spacing = egui::vec2(8.0, 8.0);
            s.button_padding = egui::vec2(12.0, 8.0);
            s.interact_size.y = hit(28.0);
            s.icon_width = 22.0;
            s.icon_width_inner = 13.0;
            s.scroll = egui::style::ScrollStyle::thin();
        }
        style.interaction.selectable_labels = false;
        style.animation_time = 0.12;

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = APP_BG;
        v.faint_bg_color = CONTROL;
        v.window_stroke = Stroke::new(1.0, Color32::from_rgb(0x2A, 0x2A, 0x33));
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = Shadow {
            offset: [0, 16],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.hyperlink_color = accent.text;
        v.selection.bg_fill = accent.soft;
        v.selection.stroke = Stroke::new(1.0, accent.text);
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;
        v.override_text_color = None;

        let r = CornerRadius::same(7);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_2);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = CONTROL;
        w.inactive.weak_bg_fill = CONTROL;
        w.inactive.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = HOVER;
        w.hovered.weak_bg_fill = HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3A, 0x44));
        w.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = ACTIVE;
        w.active.weak_bg_fill = ACTIVE;
        w.active.bg_stroke = Stroke::new(1.0, accent.base);
        w.active.fg_stroke = Stroke::new(1.5, TEXT);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open = w.active;
        w.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    });
}
