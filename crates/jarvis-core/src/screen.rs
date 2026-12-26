//! Screen capture (native X11 on Linux, PowerShell/GDI on Windows, screencapture on macOS),
//! saved as PNG, plus a downscaled JPEG for vision models.

#[cfg(not(any(windows, target_os = "macos")))]
use anyhow::bail;
use anyhow::{Context, Result};
use base64::Engine;
use image::{ImageBuffer, Rgb, codecs::jpeg::JpegEncoder, imageops::FilterType};
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, ImageFormat},
};

pub struct Shot {
    pub path: PathBuf,
    /// `data:image/jpeg;base64,…`, downscaled to at most 1600px wide.
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[cfg(windows)]
fn grab() -> Result<ImageBuffer<Rgb<u8>, Vec<u8>>> {
    let tmp = std::env::temp_dir().join(format!("darling-grab-{}.png", std::process::id()));
    crate::win::capture_png(&tmp).context("screen capture failed")?;
    let img = image::open(&tmp).context("reading the capture")?.to_rgb8();
    let _ = std::fs::remove_file(&tmp);
    Ok(img)
}

#[cfg(target_os = "macos")]
fn grab() -> Result<ImageBuffer<Rgb<u8>, Vec<u8>>> {
    let tmp = std::env::temp_dir().join(format!("darling-grab-{}.png", std::process::id()));
    crate::mac::capture_png(&tmp).context("screen capture failed")?;
    let img = image::open(&tmp).context("reading the capture")?.to_rgb8();
    let _ = std::fs::remove_file(&tmp);
    Ok(img)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn grab() -> Result<ImageBuffer<Rgb<u8>, Vec<u8>>> {
    bail!("screen capture isn't supported on this platform yet")
}

#[cfg(target_os = "linux")]
fn channel_shift_and_scale(mask: u32) -> (u32, f32) {
    if mask == 0 {
        return (0, 0.0);
    }
    let shift = mask.trailing_zeros();
    let max = (mask >> shift).max(1);
    (shift, 255.0 / max as f32)
}

#[cfg(target_os = "linux")]
fn decode_x11_pixel(raw: u32, rm: u32, gm: u32, bm: u32) -> [u8; 3] {
    let (rs, rscale) = channel_shift_and_scale(rm);
    let (gs, gscale) = channel_shift_and_scale(gm);
    let (bs, bscale) = channel_shift_and_scale(bm);
    [
        (((raw & rm) >> rs) as f32 * rscale)
            .round()
            .clamp(0.0, 255.0) as u8,
        (((raw & gm) >> gs) as f32 * gscale)
            .round()
            .clamp(0.0, 255.0) as u8,
        (((raw & bm) >> bs) as f32 * bscale)
            .round()
            .clamp(0.0, 255.0) as u8,
    ]
}

/// Returns true when every sampled pixel is near-black (common on Wayland XWayland root grabs).
pub fn looks_black(img: &ImageBuffer<Rgb<u8>, Vec<u8>>) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return true;
    }
    let step_x = (w / 32).max(1);
    let step_y = (h / 32).max(1);
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.get_pixel(x, y);
            if p[0] > 4 || p[1] > 4 || p[2] > 4 {
                return false;
            }
            x += step_x;
        }
        y += step_y;
    }
    true
}

#[cfg(target_os = "linux")]
fn grab_wayland_fallback() -> Result<ImageBuffer<Rgb<u8>, Vec<u8>>> {
    let tmp = std::env::temp_dir().join(format!("darling-wl-{}.png", std::process::id()));
    let ts = tmp.to_string_lossy().into_owned();
    let tries: &[(&str, Vec<&str>)] = &[
        ("grim", vec![ts.as_str()]),
        ("gnome-screenshot", vec!["-f", ts.as_str()]),
        ("spectacle", vec!["-b", "-n", "-o", ts.as_str()]),
    ];
    for (bin, args) in tries {
        let _ = std::fs::remove_file(&tmp);
        if let Ok(st) = std::process::Command::new(bin).args(args).status()
            && st.success()
            && tmp.exists()
        {
            let img = image::open(&tmp)
                .context("reading Wayland capture")?
                .to_rgb8();
            let _ = std::fs::remove_file(&tmp);
            return Ok(img);
        }
    }
    let _ = std::fs::remove_file(&tmp);
    bail!(
        "Wayland screenshot failed. Install grim (wlroots) or gnome-screenshot / spectacle, or allow portal screenshots."
    )
}

#[cfg(target_os = "linux")]
fn grab() -> Result<ImageBuffer<Rgb<u8>, Vec<u8>>> {
    let x11_result: Result<ImageBuffer<Rgb<u8>, Vec<u8>>> = (|| {
        let (conn, screen_num) = x11rb::connect(None).context("cannot connect to X display")?;
        let screen = &conn.setup().roots[screen_num];
        let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
        let reply = conn
            .get_image(ImageFormat::Z_PIXMAP, screen.root, 0, 0, w, h, u32::MAX)?
            .reply()
            .context("X server refused GetImage")?;
        let fmt = conn
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == reply.depth)
            .context("unknown pixmap format")?;
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.visual_id == screen.root_visual);
        let (rm, gm, bm) = visual
            .map(|v| (v.red_mask, v.green_mask, v.blue_mask))
            .unwrap_or((0x00FF_0000, 0x0000_FF00, 0x0000_00FF));
        let bpp = (fmt.bits_per_pixel / 8) as usize;
        if bpp != 4 && bpp != 3 && bpp != 2 {
            bail!("unsupported {}-bit framebuffer", fmt.bits_per_pixel);
        }
        let stride = reply.data.len() / h as usize;
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for row in reply.data.chunks_exact(stride).take(h as usize) {
            for px in row[..w as usize * bpp].chunks_exact(bpp) {
                let raw = match bpp {
                    4 => u32::from_le_bytes([px[0], px[1], px[2], px[3]]),
                    3 => u32::from_le_bytes([px[0], px[1], px[2], 0]),
                    _ => u16::from_le_bytes([px[0], px[1]]) as u32,
                };
                rgb.extend_from_slice(&decode_x11_pixel(raw, rm, gm, bm));
            }
        }
        ImageBuffer::from_raw(w as u32, h as u32, rgb).context("bad image buffer")
    })();
    match x11_result {
        Ok(img) if !crate::ui::is_wayland() || !looks_black(&img) => Ok(img),
        Ok(img) => grab_wayland_fallback().or(Ok(img)),
        Err(e) if crate::ui::is_wayland() => grab_wayland_fallback().or(Err(e)),
        Err(e) => Err(e),
    }
}

/// Paints rectangles black (password managers, keyrings) so they never reach a vision model.
pub fn black_out(img: &mut ImageBuffer<Rgb<u8>, Vec<u8>>, rects: &[[i64; 4]]) {
    let (w, h) = (img.width() as i64, img.height() as i64);
    for r in rects {
        let (x0, y0) = (r[0].clamp(0, w), r[1].clamp(0, h));
        let (x1, y1) = ((r[0] + r[2]).clamp(0, w), (r[1] + r[3]).clamp(0, h));
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x as u32, y as u32, Rgb([0, 0, 0]));
            }
        }
    }
}

pub fn capture() -> Result<Shot> {
    capture_hiding(&[], None)
}

/// The part of `img` inside `rect` (clamped to the image); the whole image when empty.
pub fn crop(img: &ImageBuffer<Rgb<u8>, Vec<u8>>, rect: [i64; 4]) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = (rect[0].clamp(0, w), rect[1].clamp(0, h));
    let (x1, y1) = (
        (rect[0] + rect[2]).clamp(0, w),
        (rect[1] + rect[3]).clamp(0, h),
    );
    if x1 - x0 < 8 || y1 - y0 < 8 {
        return img.clone();
    }
    image::imageops::crop_imm(
        img,
        x0 as u32,
        y0 as u32,
        (x1 - x0) as u32,
        (y1 - y0) as u32,
    )
    .to_image()
}

/// Scales and offsets logical screen rectangles into physical capture-image coordinates.
pub fn map_rect(rect: [i64; 4], origin: (i64, i64), scale: f64) -> [i64; 4] {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    [
        ((rect[0] - origin.0) as f64 * s).round() as i64,
        ((rect[1] - origin.1) as f64 * s).round() as i64,
        (rect[2] as f64 * s).round() as i64,
        (rect[3] as f64 * s).round() as i64,
    ]
}

/// A screenshot with `hide` rectangles blacked out, optionally cut to one window, before it
/// is saved or encoded. Handles macOS Retina scaling and Windows virtual-screen offsets.
pub fn capture_hiding(hide: &[[i64; 4]], only: Option<[i64; 4]>) -> Result<Shot> {
    let mut img = grab()?;
    #[cfg(target_os = "macos")]
    let (origin, scale) = ((0, 0), crate::mac::backing_scale());
    #[cfg(windows)]
    let (origin, scale) = (crate::win::virtual_screen_origin().unwrap_or((0, 0)), 1.0);
    #[cfg(not(any(windows, target_os = "macos")))]
    let (origin, scale) = ((0, 0), 1.0);

    let mapped_hide: Vec<[i64; 4]> = hide.iter().map(|&r| map_rect(r, origin, scale)).collect();
    black_out(&mut img, &mapped_hide);
    if let Some(r) = only {
        img = crop(&img, map_rect(r, origin, scale));
    }
    let dir = dirs::picture_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default())
        .join("Darling");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "darling-{}.png",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    img.save(&path)
        .with_context(|| format!("saving {}", path.display()))?;

    let small = if img.width() > 1600 {
        let h = (img.height() as f32 * 1600.0 / img.width() as f32) as u32;
        image::imageops::resize(&img, 1600, h, FilterType::Triangle)
    } else {
        img.clone()
    };
    let mut jpg = vec![];
    JpegEncoder::new_with_quality(&mut jpg, 82).encode_image(&small)?;
    Ok(Shot {
        path,
        data_url: format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(jpg)
        ),
        width: img.width(),
        height: img.height(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacks_out_only_the_given_rectangles() {
        let mut img = ImageBuffer::from_pixel(10, 10, Rgb([255u8, 255, 255]));
        black_out(&mut img, &[[2, 2, 3, 3], [8, 8, 50, 50]]);
        assert_eq!(img.get_pixel(3, 3), &Rgb([0, 0, 0]));
        assert_eq!(img.get_pixel(9, 9), &Rgb([0, 0, 0]));
        assert_eq!(img.get_pixel(0, 0), &Rgb([255, 255, 255]));
        assert_eq!(img.get_pixel(5, 5), &Rgb([255, 255, 255]));
        let big = ImageBuffer::from_pixel(40, 40, Rgb([9u8, 9, 9]));
        assert_eq!(crop(&big, [5, 5, 20, 12]).dimensions(), (20, 12));
        assert_eq!(
            crop(&big, [30, 30, 50, 50]).dimensions(),
            (10, 10),
            "clamped to the image"
        );
        assert_eq!(
            crop(&big, [38, 38, 50, 50]).dimensions(),
            (40, 40),
            "too small: whole image"
        );
        assert_eq!(
            map_rect([100, 50, 200, 80], (0, 0), 2.0),
            [200, 100, 400, 160]
        );
        assert_eq!(
            map_rect([-100, 50, 200, 80], (-1920, 0), 1.0),
            [1820, 50, 200, 80]
        );
        let black = ImageBuffer::from_pixel(16, 16, Rgb([0u8, 0, 0]));
        assert!(looks_black(&black));
        assert!(!looks_black(&big));
    }
}
