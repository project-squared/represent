use eframe::egui::Color32;

pub const DEFAULT_BG: Color32 = Color32::from_rgb(0xee, 0xee, 0xee);

/// Parses a hex color (`#rgb`, `#rrggbb`, `#rrggbbaa`) or common CSS named color.
pub fn parse_color(input: &str) -> Option<Color32> {
    let s = input.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex);
    }
    match s.to_ascii_lowercase().as_str() {
        "white" => Some(Color32::WHITE),
        "black" => Some(Color32::BLACK),
        "red" => Some(Color32::from_rgb(0xe5, 0x39, 0x35)),
        "green" => Some(Color32::from_rgb(0x43, 0xa0, 0x47)),
        "blue" => Some(Color32::from_rgb(0x1e, 0x88, 0xe5)),
        "yellow" => Some(Color32::from_rgb(0xfd, 0xd8, 0x35)),
        "gray" | "grey" => Some(Color32::from_rgb(0x9e, 0x9e, 0x9e)),
        "lightgray" | "lightgrey" => Some(Color32::from_rgb(0xd3, 0xd3, 0xd3)),
        "darkgray" | "darkgrey" => Some(Color32::from_rgb(0x42, 0x42, 0x42)),
        "navy" => Some(Color32::from_rgb(0x00, 0x1f, 0x3f)),
        "teal" => Some(Color32::from_rgb(0x00, 0x80, 0x80)),
        "purple" => Some(Color32::from_rgb(0x80, 0x00, 0x80)),
        "orange" => Some(Color32::from_rgb(0xfb, 0x8c, 0x00)),
        _ => None,
    }
}

fn parse_hex(hex: &str) -> Option<Color32> {
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(Color32::from_rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => None,
    }
}

/// Formats a Color32 as `#rrggbb`.
pub fn color_to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Relative luminance in [0.0, 1.0] using WCAG sRGB linearization.
pub fn relative_luminance(c: Color32) -> f32 {
    fn channel(v: u8) -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// Returns true if the background is considered dark.
pub fn is_dark(bg: Color32) -> bool {
    relative_luminance(bg) < 0.35
}

/// Returns a high-contrast primary text color for the given background.
pub fn contrasting_text_color(bg: Color32) -> Color32 {
    if is_dark(bg) {
        Color32::from_rgb(0xf5, 0xf5, 0xf7)
    } else {
        Color32::from_rgb(0x1a, 0x1a, 0x1e)
    }
}

/// Returns a muted secondary text color for the given background.
pub fn muted_text_color(bg: Color32) -> Color32 {
    if is_dark(bg) {
        Color32::from_rgb(0xb0, 0xb4, 0xc0)
    } else {
        Color32::from_rgb(0x55, 0x58, 0x62)
    }
}

/// Returns a subtle surface fill for code blocks / inline code.
pub fn code_surface_color(bg: Color32) -> Color32 {
    if is_dark(bg) {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 16)
    }
}

/// Returns an accent color for links and blockquote bars.
pub fn accent_color(bg: Color32) -> Color32 {
    if is_dark(bg) {
        Color32::from_rgb(0x64, 0xb5, 0xf6)
    } else {
        Color32::from_rgb(0x15, 0x65, 0xc0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_named_colors() {
        assert_eq!(parse_color("#eee"), Some(Color32::from_rgb(0xee, 0xee, 0xee)));
        assert_eq!(parse_color("#1e1e2e"), Some(Color32::from_rgb(0x1e, 0x1e, 0x2e)));
        assert_eq!(parse_color("white"), Some(Color32::WHITE));
        assert_eq!(parse_color("invalid"), None);
    }

    #[test]
    fn formats_hex() {
        assert_eq!(color_to_hex(Color32::from_rgb(0xee, 0xee, 0xee)), "#eeeeee");
    }

    #[test]
    fn contrasts_dark_and_light_backgrounds() {
        let light = Color32::from_rgb(0xee, 0xee, 0xee);
        let dark = Color32::from_rgb(0x1e, 0x1e, 0x2e);
        assert!(!is_dark(light));
        assert!(is_dark(dark));
        assert_eq!(contrasting_text_color(light), Color32::from_rgb(0x1a, 0x1a, 0x1e));
        assert_eq!(contrasting_text_color(dark), Color32::from_rgb(0xf5, 0xf5, 0xf7));
    }
}
