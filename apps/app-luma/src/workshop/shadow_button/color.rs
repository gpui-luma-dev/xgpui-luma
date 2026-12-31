use gpui::Hsla;
pub(super) fn parse_shadow_color_input(raw: &str) -> Option<Hsla> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(color) = parse_hex_color(trimmed) {
        return Some(color);
    }
    let source = if trimmed.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("rgb(")) && trimmed.ends_with(')') {
        trimmed.get(4..trimmed.len() - 1)?
    } else {
        trimmed
    };
    let parts: Vec<&str> =
        source.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|s| !s.is_empty()).collect();
    if parts.len() != 3 {
        return None;
    }
    Some(gpui::rgb(rgb_hex(parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?)).into())
}
fn parse_hex_color(raw: &str) -> Option<Hsla> {
    let hex = raw.trim().trim_start_matches('#');
    let (r, g, b) = match hex.len() {
        3 => (
            u8::from_str_radix(&hex.get(0..1)?.repeat(2), 16).ok()?,
            u8::from_str_radix(&hex.get(1..2)?.repeat(2), 16).ok()?,
            u8::from_str_radix(&hex.get(2..3)?.repeat(2), 16).ok()?,
        ),
        6 => (
            u8::from_str_radix(hex.get(0..2)?, 16).ok()?,
            u8::from_str_radix(hex.get(2..4)?, 16).ok()?,
            u8::from_str_radix(hex.get(4..6)?, 16).ok()?,
        ),
        _ => return None,
    };
    Some(gpui::rgb(rgb_hex(r, g, b)).into())
}
fn rgb_hex(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

pub(super) fn format_rgb_triplet(color: Hsla) -> String {
    let rgb: gpui::Rgba = color.into();
    let [r, g, b] = [rgb.r, rgb.g, rgb.b].map(|v| (v * 255.).round() as u8);
    format!("{r}, {g}, {b}")
}
