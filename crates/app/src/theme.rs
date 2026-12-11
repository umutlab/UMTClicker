//! Renkler (`0xRRGGBB`) ve kontrast.
use ac_core::settings::Theme;

pub const ACCENTS: [u32; 6] = [
    0x22_C55E, 0x38_BDF8, 0xA7_8BFA, 0xF4_72B6, 0xF5_9E0B, 0xEF_4444,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub card: u32,
    pub field: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    /// Vurgu zemini üstündeki yazı.
    pub on_accent: u32,
    pub danger: u32,
}

fn luminance(rgb: u32) -> f32 {
    let channel = |shift: u32| {
        let c = ((rgb >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn palette(theme: Theme, accent: u32) -> Palette {
    let on_accent = if contrast(0x00_0000, accent) >= contrast(0xFF_FFFF, accent) {
        0x00_0000
    } else {
        0xFF_FFFF
    };
    match theme {
        Theme::Dark => Palette {
            bg: 0x0B_0B0D,
            card: 0x17_171A,
            field: 0x23_2327,
            border: 0x2E_2E33,
            text: 0xF4_F4F5,
            muted: 0xA1_A1AA,
            accent,
            on_accent,
            danger: 0xFC_A5A5,
        },
        Theme::Light => Palette {
            bg: 0xF4_F4F5,
            card: 0xFF_FFFF,
            field: 0xE9_E9EC,
            border: 0xD4_D4D8,
            text: 0x18_181B,
            muted: 0x52_525B,
            accent,
            on_accent,
            danger: 0xB9_1C1C,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_on_every_surface_and_accent() {
        for theme in [Theme::Dark, Theme::Light] {
            for accent in ACCENTS {
                let p = palette(theme, accent);
                assert!(contrast(p.on_accent, accent) >= 4.5, "{accent:06x}");
                for back in [p.bg, p.card, p.field] {
                    assert!(contrast(p.text, back) >= 4.5);
                    assert!(contrast(p.muted, back) >= 4.5, "{theme:?} {back:06x}");
                    assert!(contrast(p.danger, back) >= 4.5, "{theme:?} {back:06x}");
                }
            }
        }
    }
}
