//! Deciding on and doing the 2x Retina → 1x scale-down applied only to images sent to sharing
//! (CYBERNEURA-DEV-1211).
//!
//! The pure, Tauri-independent part. It only holds the decision (`should_scale_down`) and the 1/2
//! scale-down (`maybe_scale_down`); reading the setting, getting the monitor and writing the file
//! are in `share_image.rs`. Tauri as a whole cannot be cargo-checked on this host (Linux), so this
//! part is kept in a form that can be extracted and unit-tested on its own.

use image::DynamicImage;

/// The captured monitor's logical size and scale, needed to decide on scaling down
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScreenInfo {
    pub logical_w: u32,
    pub logical_h: u32,
    pub scale_factor: f64,
}

/// Whether to scale the image to 1/2. Only "images captured on a Retina (scale 2 or more) monitor
/// that are larger than the logical size" qualify. Images captured on a 1x monitor, or that fit in
/// the logical size (= already equivalent to 1x), are not scaled down. Pasted images / images opened
/// from a file have an unknown capture scale, so the caller excludes them before getting here (`captured`).
pub(crate) fn should_scale_down(
    width: u32,
    height: u32,
    logical_w: u32,
    logical_h: u32,
    scale_factor: f64,
) -> bool {
    scale_factor >= 2.0 && (width > logical_w || height > logical_h)
}

/// Scales to 1/2 (rounding down, minimum 1px). Being for sharing, speed wins: Triangle (bilinear)
pub(crate) fn scale_down_half(img: &DynamicImage) -> DynamicImage {
    let w = (img.width() / 2).max(1);
    let h = (img.height() / 2).max(1);
    img.resize_exact(w, h, image::imageops::FilterType::Triangle)
}

/// Returns the image scaled to 1/2 only when the condition holds (otherwise returns it unchanged)
pub(crate) fn maybe_scale_down(img: DynamicImage, screen: Option<ScreenInfo>) -> DynamicImage {
    match screen {
        Some(s)
            if should_scale_down(
                img.width(),
                img.height(),
                s.logical_w,
                s.logical_h,
                s.scale_factor,
            ) =>
        {
            scale_down_half(&img)
        }
        _ => img,
    }
}

/// Reads from the PNG's pHYs chunk how many times the standard resolution (72 dpi) the density was
/// (CYBERNEURA-DEV-1237). macOS's screencapture writes 144 dpi on Retina and 72 dpi at 1x.
/// None if not a PNG, no pHYs, the unit is not meters, or the value is 0. pHYs must come before
/// IDAT, so stop once IDAT is reached
pub(crate) fn png_density_scale(png: &[u8]) -> Option<f64> {
    /// 72 dpi expressed in pixels per meter
    const PIXELS_PER_METER_AT_72_DPI: f64 = 72.0 / 0.0254;
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

    let mut rest = png.strip_prefix(SIGNATURE)?;
    while rest.len() >= 8 {
        let len = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
        let kind = &rest[4..8];
        if kind == b"IDAT" {
            return None;
        }
        let body = rest.get(8..8usize.checked_add(len)?)?;
        if kind == b"pHYs" {
            if len != 9 || body[8] != 1 {
                return None;
            }
            let per_meter = u32::from_be_bytes(body[..4].try_into().ok()?);
            return (per_meter > 0).then(|| per_meter as f64 / PIXELS_PER_METER_AT_72_DPI);
        }
        // length + type + body + CRC
        rest = rest.get(8usize.checked_add(len)?.checked_add(4)?..)?;
    }
    None
}

/// Multiplier for annotation line widths and text sizes. 2 for Retina (around 2x) captures, 1
/// otherwise. A recorded density alone decides it if present; otherwise the monitor's scale does.
/// 144 dpi falls slightly below 2.0 after pHYs's integer rounding, so the threshold is 1.9.
/// 1.5x (Windows' 150%) is not covered, same as `should_scale_down`
pub(crate) fn annotation_scale(png_density: Option<f64>, monitor_scale: Option<f64>) -> u32 {
    match png_density.or(monitor_scale) {
        Some(scale) if scale >= 1.9 => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PNG bytes with the given chunks in order (CRCs are not read, so they are zero-filled)
    fn png_with_chunks(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, body) in chunks {
            png.extend_from_slice(&(body.len() as u32).to_be_bytes());
            png.extend_from_slice(*kind);
            png.extend_from_slice(body);
            png.extend_from_slice(&[0; 4]);
        }
        png
    }

    fn phys(per_meter: u32, unit: u8) -> Vec<u8> {
        let mut body = per_meter.to_be_bytes().to_vec();
        body.extend_from_slice(&per_meter.to_be_bytes());
        body.push(unit);
        body
    }

    #[test]
    fn density_is_read_from_phys_before_idat() {
        let ihdr: (&[u8; 4], Vec<u8>) = (b"IHDR", vec![0; 13]);
        // 144 dpi / 72 dpi rounded to an integer (the value macOS's screencapture writes)
        let retina = png_with_chunks(&[
            ihdr.clone(),
            (b"pHYs", phys(5669, 1)),
            (b"IDAT", vec![0; 4]),
        ]);
        assert_eq!(annotation_scale(png_density_scale(&retina), None), 2);
        let standard = png_with_chunks(&[
            ihdr.clone(),
            (b"pHYs", phys(2835, 1)),
            (b"IDAT", vec![0; 4]),
        ]);
        assert_eq!(annotation_scale(png_density_scale(&standard), None), 1);
        // A pHYs after IDAT, no unit, 0, and a broken length are not read
        let late = png_with_chunks(&[
            ihdr.clone(),
            (b"IDAT", vec![0; 4]),
            (b"pHYs", phys(5669, 1)),
        ]);
        assert_eq!(png_density_scale(&late), None);
        let no_unit = png_with_chunks(&[ihdr.clone(), (b"pHYs", phys(5669, 0))]);
        assert_eq!(png_density_scale(&no_unit), None);
        let zero = png_with_chunks(&[ihdr.clone(), (b"pHYs", phys(0, 1))]);
        assert_eq!(png_density_scale(&zero), None);
        let mut truncated = png_with_chunks(&[ihdr, (b"pHYs", phys(5669, 1))]);
        truncated.truncate(truncated.len() - 8);
        assert_eq!(png_density_scale(&truncated), None);
        assert_eq!(png_density_scale(b"not a png"), None);
    }

    #[test]
    fn annotation_scale_prefers_the_recorded_density() {
        // An image captured on a 1x external monitor is 1 even if the window is on a Retina screen
        assert_eq!(annotation_scale(Some(1.0), Some(2.0)), 1);
        assert_eq!(annotation_scale(Some(2.0), Some(1.0)), 2);
        // Without a recorded density, the monitor decides (Windows)
        assert_eq!(annotation_scale(None, Some(2.0)), 2);
        assert_eq!(annotation_scale(None, Some(1.5)), 1);
        assert_eq!(annotation_scale(None, Some(1.0)), 1);
        assert_eq!(annotation_scale(None, None), 1);
    }

    #[test]
    fn retina_full_screen_capture_is_scaled_down() {
        // Full screen on a 2x monitor (logical 1440x900 = physical 2880x1800)
        assert!(should_scale_down(2880, 1800, 1440, 900, 2.0));
        // Covered if even one dimension exceeds the logical size
        assert!(should_scale_down(1500, 100, 1440, 900, 2.0));
        assert!(should_scale_down(100, 901, 1440, 900, 2.0));
    }

    #[test]
    fn small_or_non_retina_captures_are_left_alone() {
        // Fits within the logical size = equivalent to 1x
        assert!(!should_scale_down(1440, 900, 1440, 900, 2.0));
        assert!(!should_scale_down(800, 600, 1440, 900, 2.0));
        // On a 1x monitor, do not scale down even if large
        assert!(!should_scale_down(2880, 1800, 2880, 1800, 1.0));
        assert!(!should_scale_down(3000, 100, 2880, 1800, 1.0));
        // 1.5x (Windows' 150%) is not covered either
        assert!(!should_scale_down(2880, 1800, 1920, 1200, 1.5));
    }

    #[test]
    fn maybe_scale_down_halves_only_when_needed() {
        let img = DynamicImage::new_rgba8(2880, 1800);
        let screen = Some(ScreenInfo {
            logical_w: 1440,
            logical_h: 900,
            scale_factor: 2.0,
        });
        let small = maybe_scale_down(img.clone(), screen);
        assert_eq!((small.width(), small.height()), (1440, 900));
        // Without a known monitor, do not scale down
        let same = maybe_scale_down(img.clone(), None);
        assert_eq!((same.width(), same.height()), (2880, 1800));
        // Odd sizes are rounded down, never below 1px
        let odd = maybe_scale_down(DynamicImage::new_rgba8(2001, 1), screen);
        assert_eq!((odd.width(), odd.height()), (1000, 1));
    }
}
