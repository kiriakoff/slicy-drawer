//! RGB color of a glyph.

use ratatui::style::Color;

/// Cell color in 24-bit RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Default color.
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    /// Into a ratatui color for drawing.
    pub fn to_ratatui(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }

    /// `#rrggbb` string.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Parse user input: `255,128,0`, `255 128 0`, `255;128;0`, `#ff8000`,
    /// `ff8000`. `None` — not a color.
    pub fn parse(text: &str) -> Option<Rgb> {
        let t = text.trim().trim_start_matches('#');
        if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(Rgb(
                u8::from_str_radix(&t[0..2], 16).ok()?,
                u8::from_str_radix(&t[2..4], 16).ok()?,
                u8::from_str_radix(&t[4..6], 16).ok()?,
            ));
        }
        let mut parts = t.split([',', ' ', ';']).filter(|s| !s.is_empty());
        let r = parts.next()?.parse::<u8>().ok()?;
        let g = parts.next()?.parse::<u8>().ok()?;
        let b = parts.next()?.parse::<u8>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Rgb(r, g, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_formats() {
        assert_eq!(Rgb::parse("255,128,0"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("255 128 0"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("255;128;0"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("#ff8000"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("FF8000"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("  10,20,30  "), Some(Rgb(10, 20, 30)));
    }

    #[test]
    fn parse_rejects_garbage() {
        assert_eq!(Rgb::parse("300,0,0"), None); // > 255
        assert_eq!(Rgb::parse("1,2"), None); // too few parts
        assert_eq!(Rgb::parse("1,2,3,4"), None); // too many parts
        assert_eq!(Rgb::parse("abc"), None);
        assert_eq!(Rgb::parse("#fff"), None); // exactly 6 hex digits required
        assert_eq!(Rgb::parse(""), None);
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(Rgb(255, 128, 0).hex(), "#ff8000");
        assert_eq!(Rgb::parse(&Rgb(10, 20, 30).hex()), Some(Rgb(10, 20, 30)));
    }
}
