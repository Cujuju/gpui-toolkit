//! sRGB channels, HSV editing coordinates and CSS color input.
mod palette;
mod state;
pub use palette::*;
pub use state::*;

pub const PERCENT: f32 = 100.;
pub const TURN: f32 = 360.;
const CHANNEL: f32 = u8::MAX as f32;
const SECTOR: f32 = TURN / 6.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn from_hex(value: u32) -> Self {
        let [_, r, g, b] = value.to_be_bytes();
        Self { r, g, b }
    }
    pub fn packed(self) -> u32 {
        u32::from_be_bytes([0, self.r, self.g, self.b])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub rgb: Rgb,
    pub a: f32,
}

/// Hue in degrees, saturation and value in percent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

fn decimal(text: &str) -> Option<f32> {
    if !text.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    text.parse().ok()
}

fn channels(text: &str) -> Option<[&str; 3]> {
    let text = text.trim();
    if text.starts_with(',') || text.ends_with(',') {
        return None;
    }
    let mut parts = text
        .split([',', ' ', '\t', '\n', '\r'])
        .filter(|s| !s.is_empty());
    let result = [parts.next()?, parts.next()?, parts.next()?];
    parts.next().is_none().then_some(result)
}

pub fn parse_rgb_input(input: &str) -> Option<Rgb> {
    let [r, g, b] = channels(input)?;
    Some(Rgb {
        r: r.parse().ok()?,
        g: g.parse().ok()?,
        b: b.parse().ok()?,
    })
}

fn parse_hex(digits: &str) -> Option<Rgba> {
    if !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let (rgb, alpha) = match digits.len() {
        3 | 4 => {
            let mut bytes = digits.chars().map(|c| c.to_digit(16).unwrap() as u8 * 0x11);
            let rgb = Rgb {
                r: bytes.next()?,
                g: bytes.next()?,
                b: bytes.next()?,
            };
            (rgb, bytes.next().unwrap_or(u8::MAX))
        }
        6 => (Rgb::from_hex(value), u8::MAX),
        8 => (Rgb::from_hex(value >> 8), value as u8),
        _ => return None,
    };
    Some(Rgba {
        rgb,
        a: alpha as f32 / CHANNEL,
    })
}

pub fn parse_color(input: &str) -> Option<Rgba> {
    let text = input.trim();
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    let (name, args) = text.strip_suffix(')')?.split_once('(')?;
    if !name.eq_ignore_ascii_case("rgb") && !name.eq_ignore_ascii_case("rgba") {
        return None;
    }
    let (base, a) = if let Some((base, alpha)) = args.split_once('/').or_else(|| {
        args.rsplit_once(',')
            .filter(|(base, _)| channels(base).is_some())
    }) {
        let alpha = alpha.trim();
        let a = if let Some(n) = alpha.strip_suffix('%') {
            decimal(n)? / PERCENT
        } else {
            decimal(alpha)?
        };
        (base, a.clamp(0., 1.))
    } else {
        (args, 1.)
    };
    let [r, g, b] = channels(base)?;
    let byte = |s| Some(decimal(s)?.round() as u8);
    Some(Rgba {
        rgb: Rgb {
            r: byte(r)?,
            g: byte(g)?,
            b: byte(b)?,
        },
        a,
    })
}

pub fn rgb_to_hsv(rgb: Rgb) -> Hsv {
    let [r, g, b] = [rgb.r, rgb.g, rgb.b].map(f32::from);
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let sector = if delta == 0. {
        0.
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.)
    } else if max == g {
        (b - r) / delta + 2.
    } else {
        (r - g) / delta + 4.
    };
    Hsv {
        h: sector * SECTOR,
        s: if max == 0. { 0. } else { delta / max * PERCENT },
        v: max / CHANNEL * PERCENT,
    }
}

pub fn hsv_to_rgb(Hsv { h, s, v }: Hsv) -> Rgb {
    let sector = h.rem_euclid(TURN) / SECTOR;
    let value = v / PERCENT;
    let c = value * s / PERCENT;
    let x = c * (1. - (sector % 2. - 1.).abs());
    let [r, g, b] = match sector as u8 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    }
    .map(|n| ((n + (value - c)) * CHANNEL).round() as u8);
    Rgb { r, g, b }
}
pub fn rgb_to_hex(rgb: Rgb) -> String {
    format!("#{:06x}", rgb.packed())
}
pub fn hsv_to_hex(hsv: Hsv) -> String {
    rgb_to_hex(hsv_to_rgb(hsv))
}
pub fn hex_to_hsv(input: &str) -> Option<Hsv> {
    Some(rgb_to_hsv(
        parse_hex(input.strip_prefix('#').unwrap_or(input))?.rgb,
    ))
}
pub fn carry_hsv(mut next: Hsv, prev: Hsv) -> Hsv {
    if next.v == 0. || next.s == 0. {
        next.h = prev.h
    }
    if next.v == 0. {
        next.s = prev.s
    }
    next
}
pub fn extract_alpha(input: &str) -> u8 {
    alpha_percent(parse_color(input))
}
fn alpha_percent(color: Option<Rgba>) -> u8 {
    (color.map_or(1., |c| c.a) * PERCENT).round() as u8
}
pub fn extract_base_hex(input: &str) -> String {
    parse_color(input).map_or_else(|| input.trim().to_owned(), |c| rgb_to_hex(c.rgb))
}
pub fn apply_alpha(hex: &str, percent: f32) -> String {
    let base = extract_base_hex(&format!("#{}", hex.strip_prefix('#').unwrap_or(hex)));
    with_alpha(base, percent)
}

fn with_alpha(mut base: String, percent: f32) -> String {
    if percent < PERCENT {
        let byte = (percent.max(0.) / PERCENT * CHANNEL).round() as u8;
        base.push_str(&format!("{byte:02x}"));
    }
    base
}
#[cfg(test)]
mod tests;
