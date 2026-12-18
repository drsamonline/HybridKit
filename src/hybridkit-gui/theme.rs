//! Windows Phone / Metro square-tile light theme for the GUI.
//!
//! Crisp light desktop canvas, vivid Windows Phone live-tile headers,
//! square corners, thin crisp borders, Segoe UI text, and zero shadows.

use eframe::egui::{self, Color32, Stroke, Visuals};

// Windows 10 desktop colors.
pub const WINDOW: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);
pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const BORDER: Color32 = Color32::from_rgb(0xAC, 0xAC, 0xAC);
pub const TEXT: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5A);
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x67, 0xC0);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x00, 0x5A, 0x9E);
pub const BUTTON_FACE: Color32 = Color32::from_rgb(0xE1, 0xE1, 0xE1);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0xE5, 0xF1, 0xFB);
pub const BUTTON_DOWN: Color32 = Color32::from_rgb(0xCC, 0xE4, 0xF7);

// Semantic & Windows 10 section colors (all high-contrast with dark text).
pub const STATUS_OK: Color32 = Color32::from_rgb(0x10, 0x7C, 0x10);
pub const STATUS_WARN: Color32 = Color32::from_rgb(0x8A, 0x50, 0x00);
pub const STATUS_ERR: Color32 = Color32::from_rgb(0xC5, 0x0F, 0x1F);
pub const WARN_BG: Color32 = Color32::from_rgb(0xFF, 0xF4, 0xCE);

pub const SECTION_BLUE: Color32 = Color32::from_rgb(0x00, 0x67, 0xC0);
pub const SECTION_BLUE_BG: Color32 = Color32::from_rgb(0xE8, 0xF2, 0xFC);

pub const SECTION_TEAL: Color32 = Color32::from_rgb(0x00, 0x73, 0x67);
pub const SECTION_TEAL_BG: Color32 = Color32::from_rgb(0xE4, 0xF5, 0xF2);

pub const SECTION_AMBER: Color32 = Color32::from_rgb(0xB4, 0x43, 0x00);
pub const SECTION_AMBER_BG: Color32 = Color32::from_rgb(0xFD, 0xF1, 0xE8);

pub const SECTION_GREEN: Color32 = Color32::from_rgb(0x10, 0x7C, 0x10);
pub const SECTION_GREEN_BG: Color32 = Color32::from_rgb(0xE8, 0xF5, 0xE8);

pub const SECTION_PURPLE: Color32 = Color32::from_rgb(0x5C, 0x2D, 0x91);
pub const SECTION_PURPLE_BG: Color32 = Color32::from_rgb(0xF2, 0xEC, 0xF9);

/// The style values for the classic Windows 10 look.
pub fn windows_10_visuals() -> Visuals {
    let mut visuals = Visuals::light();
    let flat_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 0.0),
        blur: 0.0,
        spread: 0.0,
        color: Color32::TRANSPARENT,
    };

    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = WINDOW;
    visuals.window_fill = WINDOW;
    visuals.faint_bg_color = WINDOW;
    visuals.extreme_bg_color = SURFACE;
    visuals.window_shadow = flat_shadow;
    visuals.popup_shadow = flat_shadow;
    visuals.window_rounding = egui::Rounding::ZERO;
    visuals.menu_rounding = egui::Rounding::ZERO;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, SURFACE);
    visuals.hyperlink_color = ACCENT;

    // Every control is square and has a thin border.
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = WINDOW;
    widgets.noninteractive.weak_bg_fill = WINDOW;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.noninteractive.rounding = egui::Rounding::ZERO;

    widgets.inactive.bg_fill = BUTTON_FACE;
    widgets.inactive.weak_bg_fill = BUTTON_FACE;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.inactive.rounding = egui::Rounding::ZERO;

    widgets.hovered.bg_fill = BUTTON_HOVER;
    widgets.hovered.weak_bg_fill = BUTTON_HOVER;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.hovered.rounding = egui::Rounding::ZERO;

    widgets.active.bg_fill = BUTTON_DOWN;
    widgets.active.weak_bg_fill = BUTTON_DOWN;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.active.rounding = egui::Rounding::ZERO;

    widgets.open.bg_fill = BUTTON_DOWN;
    widgets.open.weak_bg_fill = BUTTON_DOWN;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.open.rounding = egui::Rounding::ZERO;

    visuals
}

/// Apply the look and the fonts to a context. Call this once, at startup.
pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    for (file, family, name) in [
        (
            "C:/Windows/Fonts/segoeui.ttf",
            egui::FontFamily::Proportional,
            "segoe ui",
        ),
        (
            "C:/Windows/Fonts/consola.ttf",
            egui::FontFamily::Monospace,
            "consolas",
        ),
    ] {
        if let Ok(bytes) = std::fs::read(file) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            if let Some(list) = fonts.families.get_mut(&family) {
                list.insert(0, name.to_owned());
            }
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = windows_10_visuals();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(4.0);
    style.text_styles = [
        (egui::TextStyle::Small, egui::FontId::proportional(12.0)),
        (egui::TextStyle::Body, egui::FontId::proportional(14.0)),
        (egui::TextStyle::Button, egui::FontId::proportional(14.0)),
        (egui::TextStyle::Heading, egui::FontId::proportional(15.0)),
        (egui::TextStyle::Monospace, egui::FontId::monospace(13.0)),
    ]
    .into();

    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let value = value as f32 / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(first: Color32, second: Color32) -> f32 {
        let (light, dark) = {
            let (a, b) = (luminance(first), luminance(second));
            if a > b {
                (a, b)
            } else {
                (b, a)
            }
        };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn every_control_has_square_corners() {
        let visuals = windows_10_visuals();

        assert_eq!(visuals.window_rounding, egui::Rounding::ZERO);
        assert_eq!(visuals.menu_rounding, egui::Rounding::ZERO);
        for widget in [
            &visuals.widgets.noninteractive,
            &visuals.widgets.inactive,
            &visuals.widgets.hovered,
            &visuals.widgets.active,
            &visuals.widgets.open,
        ] {
            assert_eq!(widget.rounding, egui::Rounding::ZERO);
        }
    }

    #[test]
    fn there_are_no_shadows() {
        let visuals = windows_10_visuals();

        assert_eq!(visuals.window_shadow.blur, 0.0);
        assert_eq!(visuals.popup_shadow.blur, 0.0);
        assert_eq!(visuals.window_shadow.color, Color32::TRANSPARENT);
        assert_eq!(visuals.popup_shadow.color, Color32::TRANSPARENT);
    }

    #[test]
    fn the_surface_is_light_and_square_bordered() {
        let visuals = windows_10_visuals();

        assert_eq!(visuals.panel_fill, WINDOW);
        assert_eq!(visuals.extreme_bg_color, SURFACE);
        assert_eq!(visuals.window_stroke.color, BORDER);
        assert_eq!(visuals.window_stroke.width, 1.0);

        for widget in [
            &visuals.widgets.noninteractive,
            &visuals.widgets.inactive,
            &visuals.widgets.hovered,
            &visuals.widgets.active,
        ] {
            assert_eq!(widget.bg_stroke.width, 1.0);
        }
    }

    #[test]
    fn buttons_are_gray_until_hovered() {
        let visuals = windows_10_visuals();

        assert_eq!(visuals.widgets.inactive.bg_fill, BUTTON_FACE);
        assert_eq!(visuals.widgets.hovered.bg_fill, BUTTON_HOVER);
        assert_eq!(visuals.widgets.hovered.bg_stroke.color, ACCENT);
        assert_eq!(visuals.widgets.active.bg_stroke.color, ACCENT);
    }

    #[test]
    fn text_is_readable_on_the_surface_and_section_headers() {
        assert!(contrast(TEXT, WINDOW) >= 7.0);
        assert!(contrast(TEXT_DIM, WINDOW) >= 4.5);
        assert!(contrast(TEXT, SURFACE) >= 7.0);
        for bg in [
            SECTION_BLUE_BG,
            SECTION_TEAL_BG,
            SECTION_AMBER_BG,
            SECTION_GREEN_BG,
            SECTION_PURPLE_BG,
            WARN_BG,
        ] {
            assert!(contrast(TEXT, bg) >= 7.0, "low contrast on {bg:?}");
        }
        for tile in [
            SECTION_BLUE,
            SECTION_TEAL,
            SECTION_AMBER,
            SECTION_GREEN,
            SECTION_PURPLE,
        ] {
            assert!(contrast(SURFACE, tile) >= 4.5, "low white-text contrast on {tile:?}");
        }
        assert!(contrast(SURFACE, ACCENT) >= 4.5);
    }

    #[test]
    fn apply_sets_the_square_light_style() {
        let ctx = egui::Context::default();
        apply(&ctx);

        let style = ctx.style();
        assert_eq!(style.visuals.window_rounding, egui::Rounding::ZERO);
        assert_eq!(style.visuals.panel_fill, WINDOW);
        assert_eq!(style.visuals.widgets.inactive.rounding, egui::Rounding::ZERO);
    }
}
