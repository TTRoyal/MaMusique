//! DA « Pochette · Bleu nuit » : couleurs, polices Manrope, palette des éléments sans image.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const WINDOW: Color32 = Color32::from_rgb(0x06, 0x09, 0x0F);
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x10, 0x18);
pub const SURFACE: Color32 = Color32::from_rgb(0x15, 0x1C, 0x28);
pub const SURFACE2: Color32 = Color32::from_rgb(0x22, 0x30, 0x4A);
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF6, 0xFF);
pub const MUTED: Color32 = Color32::from_rgb(0xA7, 0xB4, 0xCC);
pub const ACCENT: Color32 = Color32::from_rgb(0x5A, 0xB8, 0xFF);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x07, 0x11, 0x1D);
pub const HEADER: Color32 = Color32::from_rgb(0x14, 0x28, 0x4A);
pub const MINI: Color32 = Color32::from_rgb(0x1D, 0x3A, 0x66);
pub const TRACK: Color32 = Color32::from_rgb(0x2B, 0x4A, 0x7A);
pub const ON_HEADER_MUTED: Color32 = Color32::from_rgb(0xC3, 0xD3, 0xEE);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x8A);
pub const LIKED: Color32 = Color32::from_rgb(0x3D, 0x78, 0xC2);

/// Couleurs des éléments sans image (maquette PC) : toujours la même pour un même id.
pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(0xC2, 0x54, 0x7A),
    Color32::from_rgb(0xB8, 0x86, 0x2E),
    Color32::from_rgb(0x4A, 0x5A, 0x8A),
    Color32::from_rgb(0x2E, 0x7D, 0x6B),
    Color32::from_rgb(0x3D, 0x78, 0xC2),
    Color32::from_rgb(0x6B, 0x4E, 0x8A),
];

pub fn color_for(key: &str) -> Color32 {
    let mut h: u32 = 2166136261;
    for b in key.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

/// Mélange deux couleurs (t = part de `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("m400".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("m600".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("m700".into()))
}
pub fn extrabold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("m800".into()))
}
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor".into()))
}
pub fn icon_fill(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor-fill".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 4] = [
        ("m400", include_bytes!("../../assets/fonts/Manrope-Regular.ttf")),
        ("m600", include_bytes!("../../assets/fonts/Manrope-SemiBold.ttf")),
        ("m700", include_bytes!("../../assets/fonts/Manrope-Bold.ttf")),
        ("m800", include_bytes!("../../assets/fonts/Manrope-ExtraBold.ttf")),
    ];
    for (name, bytes) in faces {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let ph = egui_phosphor::Variant::Regular.font_data();
    let phf = egui_phosphor::Variant::Fill.font_data();
    fonts.font_data.insert("ph".into(), Arc::new(ph));
    fonts.font_data.insert("phf".into(), Arc::new(phf));
    let emoji: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, _) in faces {
        let mut list = vec![name.to_string(), "ph".to_string()];
        list.extend(emoji.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    fonts.families.insert(FontFamily::Name("phosphor".into()), vec!["ph".into(), "m400".into()]);
    fonts.families.insert(FontFamily::Name("phosphor-fill".into()), vec!["phf".into(), "m400".into()]);
    let mut prop = vec!["m400".to_string(), "ph".to_string()];
    prop.extend(emoji);
    fonts.families.insert(FontFamily::Proportional, prop);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::dark();
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
        v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
        v.window_corner_radius = egui::CornerRadius::same(18);
        v.menu_corner_radius = egui::CornerRadius::same(14);
        v.window_stroke = egui::Stroke::new(1.0, SURFACE2);
        v.popup_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(120) };
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = egui::CornerRadius::same(10);
            w.fg_stroke.color = TEXT;
        }
        v.widgets.inactive.bg_fill = SURFACE2;
        v.widgets.inactive.weak_bg_fill = SURFACE2;
        v.widgets.hovered.bg_fill = TRACK;
        v.widgets.hovered.weak_bg_fill = TRACK;
        v.widgets.active.bg_fill = TRACK;
        v.widgets.active.weak_bg_fill = TRACK;
        v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        v.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        // Barre de défilement fine bleu nuit (maquette).
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 6.0,
            floating: true,
            floating_width: 3.0,
            floating_allocated_width: 0.0,
            bar_inner_margin: 4.0,
            bar_outer_margin: 2.0,
            ..egui::style::ScrollStyle::floating()
        };
        v.widgets.inactive.fg_stroke.color = TEXT;
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.text_styles.insert(egui::TextStyle::Body, regular(14.0));
        s.text_styles.insert(egui::TextStyle::Button, bold(14.0));
        s.text_styles.insert(egui::TextStyle::Small, regular(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, extrabold(24.0));
    });
}

pub fn format_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
