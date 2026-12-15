//! Use the entire mark as the status indicator. Keep the alpha mask intact at every DPI.
use std::sync::OnceLock;
use limita_core::LimitLevel;

const GLYPH_PNG: &[u8] = include_bytes!("../assets/status.png");
pub const SIZE: u32 = 32;

/// RGBA pixels of a `SIZE`×`SIZE` tray icon.
pub fn render(level: Option<LimitLevel>, stale: bool, light_taskbar: bool) -> Vec<u8> {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    let mut pixels = MASK.get_or_init(|| {
        let glyph = tauri::image::Image::from_bytes(GLYPH_PNG).expect("bundled glyph is a PNG");
        downscale(glyph.rgba(), glyph.width(), glyph.height(), SIZE)
    }).clone();
    let ink = colour(level, stale, light_taskbar);
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[..3].copy_from_slice(&ink);
    }
    pixels
}

// Darker green and amber keep the fine strokes readable over a light taskbar.
fn colour(level: Option<LimitLevel>, stale: bool, light: bool) -> [u8; 3] {
    let rgb = match (level, light) {
        (Some(LimitLevel::Normal), false) => [82, 235, 148],
        (Some(LimitLevel::Warning), false) => [255, 214, 10],
        (Some(LimitLevel::Critical), false) => [255, 90, 82],
        (Some(LimitLevel::Normal), true) => [0, 112, 59],
        (Some(LimitLevel::Warning), true) => [151, 100, 0],
        (Some(LimitLevel::Critical), true) => [190, 31, 37],
        (None, true) => return [0; 3],
        (None, false) => return [255; 3],
    };
    if stale {
        let grey = if light { 117 } else { 145 };
        rgb.map(|channel: u8| ((u16::from(channel) + grey * 2) / 3) as u8)
    } else {
        rgb
    }
}

/// Area-averaging downscale of RGBA `source` to `target`×`target`, weighting colour by
/// alpha so transparent pixels do not darken the edges.
fn downscale(source: &[u8], width: u32, height: u32, target: u32) -> Vec<u8> {
    let mut out = vec![0u8; (target * target * 4) as usize];
    let sx = width as f64 / target as f64;
    let sy = height as f64 / target as f64;
    for ty in 0..target {
        for tx in 0..target {
            let (x0, x1) = (tx as f64 * sx, (tx + 1) as f64 * sx);
            let (y0, y1) = (ty as f64 * sy, (ty + 1) as f64 * sy);
            let mut sum = [0.0f64; 4];
            let mut area = 0.0;
            let mut y = y0.floor() as u32;
            while (y as f64) < y1 && y < height {
                let wy = ((y + 1) as f64).min(y1) - (y as f64).max(y0);
                let mut x = x0.floor() as u32;
                while (x as f64) < x1 && x < width {
                    let wx = ((x + 1) as f64).min(x1) - (x as f64).max(x0);
                    let weight = wx * wy;
                    let index = ((y * width + x) * 4) as usize;
                    let alpha = source[index + 3] as f64;
                    for channel in 0..3 {
                        sum[channel] += source[index + channel] as f64 * alpha * weight;
                    }
                    sum[3] += alpha * weight;
                    area += weight;
                    x += 1;
                }
                y += 1;
            }
            let index = ((ty * target + tx) * 4) as usize;
            if sum[3] > 0.0 {
                for channel in 0..3 {
                    out[index + channel] = (sum[channel] / sum[3]).round() as u8;
                }
                out[index + 3] = (sum[3] / area).round() as u8;
            }
        }
    }
    out
}

/// Whether the Windows taskbar uses the light theme, where a white glyph would vanish.
#[cfg(windows)]
pub fn light_taskbar() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let value: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };
    status == 0 && data == 1
}

#[cfg(not(windows))]
pub fn light_taskbar() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_keeps_the_complete_mark_at_tray_sizes() {
        for light in [false, true] {
            for size in [16, 20, 24, 32] {
                let plain = downscale(&render(None, false, light), SIZE, SIZE, size);
                let mut colours = std::collections::BTreeSet::new();
                for level in [LimitLevel::Normal, LimitLevel::Warning, LimitLevel::Critical] {
                    for stale in [false, true] {
                        let glyph = downscale(&render(Some(level), stale, light), SIZE, SIZE, size);
                        assert!(plain[3..].iter().step_by(4).eq(glyph[3..].iter().step_by(4)));
                        let opaque = glyph.chunks_exact(4).find(|p| p[3] > 220).unwrap();
                        let rgb = colour(Some(level), stale, light);
                        assert_eq!(&opaque[..3], &rgb);
                        assert!(colours.insert(rgb));
                    }
                }
            }
        }
    }
}
