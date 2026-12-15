//! Just enough CSS colour for checking a palette: `#rgb`, `#rrggbb`, `rgb()`,
//! `rgba()`, the stops of a gradient, blending and WCAG contrast.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 0.0 (clear) to 1.0 (opaque).
    pub a: f32,
}

impl Rgba {
    pub fn parse(css: &str) -> Option<Rgba> {
        let css = css.trim();
        if let Some(hex) = css.strip_prefix('#') {
            return parse_hex(hex);
        }
        let inner = css
            .strip_prefix("rgba(")
            .or_else(|| css.strip_prefix("rgb("))?
            .strip_suffix(')')?;
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let channel = |s: &str| s.parse::<u8>().ok();
        match parts.as_slice() {
            [r, g, b] => Some(Rgba {
                r: channel(r)?,
                g: channel(g)?,
                b: channel(b)?,
                a: 1.0,
            }),
            [r, g, b, a] => Some(Rgba {
                r: channel(r)?,
                g: channel(g)?,
                b: channel(b)?,
                a: a.parse::<f32>().ok().filter(|a| (0.0..=1.0).contains(a))?,
            }),
            _ => None,
        }
    }

    pub fn opaque(self) -> Rgba {
        Rgba { a: 1.0, ..self }
    }

    /// This colour painted over `background` (which is taken as opaque).
    pub fn over(self, background: Rgba) -> Rgba {
        let mix = |fg: u8, bg: u8| {
            (f32::from(fg) * self.a + f32::from(bg) * (1.0 - self.a)).round() as u8
        };
        Rgba {
            r: mix(self.r, background.r),
            g: mix(self.g, background.g),
            b: mix(self.b, background.b),
            a: 1.0,
        }
    }

    /// WCAG relative luminance, 0.0 (black) to 1.0 (white).
    pub fn luminance(self) -> f64 {
        let linear = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

impl fmt::Display for Rgba {
    /// `#rrggbb` (alpha dropped).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let byte = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        3 => {
            let d = |i: usize| byte(&hex[i..=i]).map(|v| v * 17);
            Some(Rgba {
                r: d(0)?,
                g: d(1)?,
                b: d(2)?,
                a: 1.0,
            })
        }
        6 => Some(Rgba {
            r: byte(&hex[0..2])?,
            g: byte(&hex[2..4])?,
            b: byte(&hex[4..6])?,
            a: 1.0,
        }),
        _ => None,
    }
}

/// Every colour written in `css`, in order: the colour itself, or a
/// gradient's stops.
pub fn stops(css: &str) -> Vec<Rgba> {
    let mut found = Vec::new();
    let mut rest = css;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('#') {
            let len = after.chars().take_while(char::is_ascii_hexdigit).count();
            if let Some(color) = parse_hex(&after[..len]) {
                found.push(color);
            }
            rest = &after[len..];
        } else if rest.starts_with("rgb") {
            let end = rest.find(')').map_or(rest.len(), |i| i + 1);
            if let Some(color) = Rgba::parse(&rest[..end]) {
                found.push(color);
            }
            rest = &rest[end..];
        } else {
            let next = rest.char_indices().nth(1).map_or(rest.len(), |(i, _)| i);
            rest = &rest[next..];
        }
    }
    found
}

/// WCAG contrast ratio between two opaque colours, 1.0 to 21.0.
pub fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_forms_palettes_use() {
        assert_eq!(
            Rgba::parse("#0a0a0f"),
            Some(Rgba {
                r: 10,
                g: 10,
                b: 15,
                a: 1.0
            })
        );
        assert_eq!(
            Rgba::parse("#fff"),
            Some(Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 1.0
            })
        );
        assert_eq!(Rgba::parse("rgba(0, 0, 0, 0.87)").map(|c| c.a), Some(0.87));
        assert_eq!(
            Rgba::parse("rgb(1,2,3)"),
            Some(Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 1.0
            })
        );
        assert_eq!(Rgba::parse("red"), None);
        assert_eq!(Rgba::parse("rgba(0, 0, 0, 2)"), None);
    }

    #[test]
    fn finds_gradient_stops() {
        let found =
            stops("linear-gradient(135deg, #0a0a0a 0%, rgba(26, 26, 46, 0.5) 50%, #16213e 100%)");
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].to_string(), "#0a0a0a");
        assert_eq!(found[1].a, 0.5);
        assert_eq!(stops("#123456").len(), 1);
        assert!(stops("transparent").is_empty());
    }

    #[test]
    fn contrast_and_blending() {
        let black = Rgba::parse("#000000").unwrap();
        let white = Rgba::parse("#ffffff").unwrap();
        assert!((contrast(black, white) - 21.0).abs() < 0.01);
        assert!((contrast(white, white) - 1.0).abs() < 0.01);
        let half = Rgba { a: 0.5, ..white }.over(black);
        assert_eq!(half.to_string(), "#808080");
    }
}
