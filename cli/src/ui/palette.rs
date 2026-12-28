use super::*;

pub(super) const SAMPLE_WIDTH: u16 = 20;

#[derive(Clone, Copy)]
enum Background {
    Light,
    Dark,
}

impl Background {
    fn detect() -> Self {
        // COLORFGBG ends with the background index. ANSI 7 is light gray
        // and 8 is dark gray, despite their numeric order.
        let colors = std::env::var("COLORFGBG").unwrap_or_default();
        let last = colors.rsplit(';').next().unwrap_or_default();

        match last.parse::<u8>() {
            Ok(7 | 9..) => Self::Light,
            _ => Self::Dark,
        }
    }

    fn change_colors(self) -> (Color, Color) {
        match self {
            Self::Light => (rgb(0x2f6f28), rgb(0xaf2e4a)),
            Self::Dark => (rgb(0x9ece6a), rgb(0xf7768e)),
        }
    }
}

// Colors are foregrounds over the user's own terminal background.
struct Swatches {
    accent: u32,
    highlight: u32,
    muted: u32,
    border: u32,
    heat: [u32; 4],
}

impl Palette {
    fn swatches(self, background: Background) -> Swatches {
        use Background::{Dark, Light};
        use Palette::*;

        match (self, background) {
            (Ocean, Dark) => Swatches {
                accent: 0x7aa2f7,
                highlight: 0xe0af68,
                muted: 0x9aa5ce,
                border: 0x414868,
                heat: [0x347787, 0x3191a3, 0x2badc1, 0x2ac3de],
            },
            (Ocean, Light) => Swatches {
                accent: 0x234ca6,
                highlight: 0x954f06,
                muted: 0x4f5c73,
                border: 0x9ca6c1,
                heat: [0x5694a0, 0x2f8390, 0x0e6f84, 0x00566d],
            },
            (Mint, Dark) => Swatches {
                accent: 0x5ddbb2,
                highlight: 0xf4c987,
                muted: 0x92b7b0,
                border: 0x355d59,
                heat: [0x397666, 0x529c77, 0x75c991, 0xa6e3a1],
            },
            (Mint, Light) => Swatches {
                accent: 0x006947,
                highlight: 0x915211,
                muted: 0x45685d,
                border: 0x91b3a5,
                heat: [0x68a88a, 0x478957, 0x26753e, 0x155927],
            },
            (Amber, Dark) => Swatches {
                accent: 0xe9b872,
                highlight: 0x8bcdce,
                muted: 0xc2a891,
                border: 0x69513c,
                heat: [0x905340, 0xb15b3d, 0xc96b44, 0xe68a58],
            },
            (Amber, Light) => Swatches {
                accent: 0x8f4e0b,
                highlight: 0x00606a,
                muted: 0x705744,
                border: 0xb8a38b,
                heat: [0xc78c67, 0xb66839, 0x995127, 0x813712],
            },
            (Violet, Dark) => Swatches {
                accent: 0xbb9af7,
                highlight: 0x73daca,
                muted: 0xb1a2c6,
                border: 0x5b476f,
                heat: [0x775589, 0x9969a6, 0xc08ac3, 0xe0afdc],
            },
            (Violet, Light) => Swatches {
                accent: 0x683da4,
                highlight: 0x006758,
                muted: 0x615373,
                border: 0xb4a1c5,
                heat: [0xb288bf, 0x9b60aa, 0x853980, 0x69225d],
            },
        }
    }
}

fn rgb(value: u32) -> Color {
    let [_, red, green, blue] = value.to_be_bytes();
    Color::Rgb(red, green, blue)
}

impl Ink {
    pub(super) fn new(theme: Theme, palette: Palette) -> Self {
        if std::env::var_os("NO_COLOR").is_some() {
            return Self::monochrome();
        }

        match theme {
            Theme::Auto => Self::for_background(palette, Background::detect()),
            Theme::Dark => Self::for_background(palette, Background::Dark),
            Theme::Light => Self::for_background(palette, Background::Light),
            Theme::Mono => Self::monochrome(),
        }
    }

    fn monochrome() -> Self {
        Self {
            fg: Color::Reset,
            accent: Color::Reset,
            muted: Color::Reset,
            border: Color::Reset,
            hot: Color::Reset,
            good: Color::Reset,
            bad: Color::Reset,
            heat: Color::Reset,
            levels: [Color::Reset; 4],
        }
    }

    fn for_background(palette: Palette, background: Background) -> Self {
        let swatches = palette.swatches(background);
        let levels = swatches.heat.map(rgb);
        let (good, bad) = background.change_colors();

        Self {
            fg: Color::Reset,
            accent: rgb(swatches.accent),
            muted: rgb(swatches.muted),
            border: rgb(swatches.border),
            hot: rgb(swatches.highlight),
            good,
            bad,
            heat: levels[3],
            levels,
        }
    }
}

pub(super) fn sample(frame: &mut Frame, area: Rect, ink: Ink) {
    let mut x = area.x;
    print(frame, x, area.y, 3, "◆", ink.accent);
    x += 3;

    let shades = ["░░", "▒▒", "▓▓", "██"];
    for (glyph, color) in shades.into_iter().zip(ink.levels) {
        print(frame, x, area.y, 2, glyph, color);
        x += 2;
    }

    x += 2;
    for (glyph, width, color) in [("━", 3, ink.hot), ("+", 2, ink.good), ("−", 1, ink.bad)] {
        print(frame, x, area.y, width, glyph, color);
        x += width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_palette_has_light_dark_and_monochrome_modes() {
        for background in [Background::Dark, Background::Light] {
            let ocean = Ink::for_background(Palette::Ocean, background);
            let mut seen = Vec::new();

            for scheme in Palette::ALL {
                let ink = Ink::for_background(scheme, background);
                assert!(!seen.contains(&ink.accent));
                seen.push(ink.accent);

                assert_eq!((ink.good, ink.bad), (ocean.good, ocean.bad));
                assert_ne!(ink.accent, ink.heat);
            }
        }

        for scheme in Palette::ALL {
            let dark = Ink::for_background(scheme, Background::Dark);
            let light = Ink::for_background(scheme, Background::Light);
            assert_ne!(dark.accent, light.accent);

            let mono = Ink::new(Theme::Mono, scheme);
            assert_eq!(mono.levels, [Color::Reset; 4]);
            assert_eq!(mono.accent, Color::Reset);
        }
    }
}
