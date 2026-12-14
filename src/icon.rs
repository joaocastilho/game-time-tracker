//! Procedural, 8× supersampled "Pulse Controller" icon renderer for both
//! static app icons (`.png`/`.ico`) and live Idle vs. Tracking system tray icons.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIconState {
    Idle,
    Tracking,
}

#[derive(Clone, Copy)]
struct Rgba(f32, f32, f32, f32);

impl Rgba {
    const TRANSPARENT: Self = Self(0.0, 0.0, 0.0, 0.0);

    fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        )
    }

    fn over(self, dst: Self) -> Self {
        let out_a = self.3 + dst.3 * (1.0 - self.3);
        if out_a <= 1e-6 {
            return Self::TRANSPARENT;
        }
        let r = (self.0 * self.3 + dst.0 * dst.3 * (1.0 - self.3)) / out_a;
        let g = (self.1 * self.3 + dst.1 * dst.3 * (1.0 - self.3)) / out_a;
        let b = (self.2 * self.3 + dst.2 * dst.3 * (1.0 - self.3)) / out_a;
        Self(r, g, b, out_a)
    }
}

fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (px - cx).hypot(py - cy) - r
}

fn sd_capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h) - r
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Signed distance to a bold, full-bleed minimalist gamepad silhouette in 64×64 space
/// (sized to read crisply even at 16×16 in the Windows system tray with no background box).
fn sd_controller(x: f32, y: f32) -> f32 {
    // Central body connecting both sides
    let bridge = sd_rounded_box(x, y, 32.0, 36.5, 21.8, 11.6, 9.5);
    // Left and right ergonomic grips angled slightly outward
    let left_grip = sd_capsule(x, y, 15.2, 34.5, 11.0, 50.4, 7.8);
    let right_grip = sd_capsule(x, y, 48.8, 34.5, 53.0, 50.4, 7.8);
    let body = smin(bridge, left_grip.min(right_grip), 5.0);
    // Subtle concave underside arch between grips
    let arch_cut = sd_circle(x, y, 32.0, 58.2, 13.8);
    body.max(-arch_cut)
}

/// Signed distance to the top chronometer pulse arc above the controller.
fn sd_top_arc(
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    half_angle_rad: f32,
    thickness: f32,
) -> f32 {
    let dx = x - cx;
    let dy = y - cy;
    // Angle relative to straight up (0, -1)
    let angle = dx.atan2(-dy);
    if angle.abs() <= half_angle_rad {
        (dx.hypot(dy) - radius).abs() - thickness
    } else {
        let sign = if angle >= 0.0 { 1.0 } else { -1.0 };
        let ex = cx + sign * half_angle_rad.sin() * radius;
        let ey = cy - half_angle_rad.cos() * radius;
        (x - ex).hypot(y - ey) - thickness
    }
}

/// Evaluate exact color at coordinates `(x, y)` in canonical `0.0..64.0` space.
/// Renders a transparent-background, edge-to-edge Pulse Controller with a crisp
/// dark outline so it stays legible on both dark and light taskbars/titlebars.
fn sample_pulse_controller(x: f32, y: f32, state: TrayIconState) -> Rgba {
    let is_live = state == TrayIconState::Tracking;

    let outline_dark = Rgba::from_u8(17, 21, 29, 255); // #11151D obsidian contour & cutouts
    let pad_fill = Rgba::from_u8(248, 250, 252, 255); // #F8FAFC crisp bright silver-white
    let pad_shade = Rgba::from_u8(203, 213, 225, 255); // #CBD5E1 subtle lower bevel
    let accent_primary = if is_live {
        Rgba::from_u8(34, 197, 94, 255) // #22C55E emerald
    } else {
        Rgba::from_u8(245, 158, 11, 255) // #F59E0B chronometer amber
    };
    let accent_bright = if is_live {
        Rgba::from_u8(74, 222, 128, 255) // #4ADE80
    } else {
        Rgba::from_u8(251, 191, 36, 255) // #FBBF24
    };

    let mut col = Rgba::TRANSPARENT;

    // 1. Bold top chronometer pulse arc above the controller
    let d_arc = sd_top_arc(x, y, 32.0, 29.0, 18.8, 0.44, 3.1);
    if d_arc <= 1.5 {
        if d_arc <= 0.0 {
            let t = ((y - 6.8) / 6.8).clamp(0.0, 1.0);
            let arc_col = Rgba(
                accent_bright.0 + (accent_primary.0 - accent_bright.0) * t,
                accent_bright.1 + (accent_primary.1 - accent_bright.1) * t,
                accent_bright.2 + (accent_primary.2 - accent_bright.2) * t,
                1.0,
            );
            col = arc_col.over(col);
        } else {
            col = outline_dark.over(col);
        }
    }

    // 2. Sculpted full-bleed gamepad silhouette with crisp obsidian contour
    let d_pad = sd_controller(x, y);
    if d_pad <= 2.2 {
        if d_pad <= 0.0 {
            // Gentle vertical shading from top bright white to subtle silver on lower grips
            let t = ((y - 25.0) / 33.0).clamp(0.0, 1.0);
            let body = Rgba(
                pad_fill.0 + (pad_shade.0 - pad_fill.0) * t * 0.72,
                pad_fill.1 + (pad_shade.1 - pad_fill.1) * t * 0.72,
                pad_fill.2 + (pad_shade.2 - pad_fill.2) * t * 0.72,
                1.0,
            );
            col = body.over(col);

            // Left D-pad cross cutout
            let dpad_v = sd_capsule(x, y, 18.6, 31.4, 18.6, 41.0, 2.25);
            let dpad_h = sd_capsule(x, y, 13.8, 36.2, 23.4, 36.2, 2.25);
            if dpad_v.min(dpad_h) <= 0.0 {
                col = outline_dark.over(col);
            }

            // Right action buttons: top-right accent + bottom-left dark
            let btn_accent = sd_circle(x, y, 46.8, 32.6, 4.0);
            let btn_dark = sd_circle(x, y, 40.0, 39.2, 3.6);
            if btn_accent <= 0.0 {
                col = accent_primary.over(col);
            } else if btn_dark <= 0.0 {
                col = outline_dark.over(col);
            }
        } else {
            col = outline_dark.over(col);
        }
    }

    // 3. Live emerald indicator beacon in top-right when actively tracking
    if is_live {
        let d_rim = sd_circle(x, y, 55.2, 11.2, 7.2);
        let d_dot = sd_circle(x, y, 55.2, 11.2, 5.4);
        if d_dot <= 0.0 {
            col = Rgba::from_u8(34, 197, 94, 255);
        } else if d_rim <= 0.0 {
            col = outline_dark.over(col);
        }
    }

    col
}

/// Render the Pulse Controller icon at any square `size` (e.g. 16, 32, 64, 128, 256)
/// using supersampled anti-aliasing.
pub fn render_icon_rgba(size: u32, state: TrayIconState) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    // Higher supersampling at small tray sizes for ultra-crisp edges
    let samples: u32 = if size <= 64 { 6 } else { 4 };
    let inv_total = 1.0 / (samples * samples) as f32;
    let scale = 64.0 / size as f32;

    for y in 0..size {
        for x in 0..size {
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut sum_a = 0.0f32;

            for sy in 0..samples {
                let fy = (y as f32 + (sy as f32 + 0.5) / samples as f32) * scale;
                for sx in 0..samples {
                    let fx = (x as f32 + (sx as f32 + 0.5) / samples as f32) * scale;
                    let c = sample_pulse_controller(fx, fy, state);
                    sum_r += c.0 * c.3;
                    sum_g += c.1 * c.3;
                    sum_b += c.2 * c.3;
                    sum_a += c.3;
                }
            }

            let out_a = (sum_a * inv_total).clamp(0.0, 1.0);
            let idx = ((y * size + x) * 4) as usize;
            if out_a > 1e-5 {
                let inv_a = 1.0 / sum_a;
                rgba[idx] = ((sum_r * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[idx + 1] = ((sum_g * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[idx + 2] = ((sum_b * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[idx + 3] = (out_a * 255.0).round() as u8;
            }
        }
    }

    rgba
}

pub fn icon_rgba() -> Vec<u8> {
    render_icon_rgba(32, TrayIconState::Idle)
}

pub fn icon_png_sized(size: u32, state: TrayIconState) -> Vec<u8> {
    let rgba = render_icon_rgba(size, state);
    let img = match image::RgbaImage::from_raw(size, size, rgba) {
        Some(img) => img,
        None => {
            log::error!("Failed to create RgbaImage from raw buffer");
            return Vec::new();
        }
    };
    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    if let Err(e) = img.write_to(&mut cursor, image::ImageFormat::Png) {
        log::error!("Failed to write PNG to buffer: {}", e);
        return Vec::new();
    }
    png_bytes
}

pub fn icon_png() -> Vec<u8> {
    icon_png_sized(32, TrayIconState::Idle)
}

/// Encode a square `size×size` RGBA buffer as a 32-bit BGRA Windows DIB
/// (`BITMAPINFOHEADER` + bottom-up BGRA XOR pixels + 1-bpp AND mask) for `.ico`
/// entries smaller than 256×256. Every Windows API (Win32, Explorer, GDI+)
/// decodes DIB entries natively, whereas PNG entries below 256px can fail in
/// GDI+ / `System.Drawing.Icon`.
fn encode_ico_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
    let xor_len = (size * size * 4) as usize;
    let and_row_bytes = ((size.div_ceil(32)) * 4) as usize;
    let and_len = and_row_bytes * size as usize;
    let mut dib = Vec::with_capacity(40 + xor_len + and_len);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount (32-bit BGRA)
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
    dib.extend_from_slice(&((xor_len + and_len) as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // XOR bitmap: bottom-up BGRA rows
    for y in (0..size).rev() {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            dib.push(rgba[idx + 2]); // B
            dib.push(rgba[idx + 1]); // G
            dib.push(rgba[idx]); // R
            dib.push(rgba[idx + 3]); // A
        }
    }

    // AND mask: bottom-up 1-bpp rows padded to 4-byte boundaries (1 = transparent)
    for y in (0..size).rev() {
        let mut row = vec![0u8; and_row_bytes];
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            if rgba[idx + 3] == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        dib.extend_from_slice(&row);
    }

    dib
}

/// Build a multi-resolution Windows `.ico` binary containing `sizes`
/// (e.g. `[16, 32, 48, 64, 128, 256]`) for razor-sharp rendering everywhere.
/// Sizes `< 256` use standard 32-bit BGRA DIB payloads; `256` uses PNG.
pub fn icon_ico_multi(sizes: &[u32], state: TrayIconState) -> Vec<u8> {
    let entries: Vec<(u32, Vec<u8>)> = sizes
        .iter()
        .copied()
        .map(|sz| {
            let payload = if sz >= 256 {
                icon_png_sized(sz, state)
            } else {
                let rgba = render_icon_rgba(sz, state);
                encode_ico_dib(sz, &rgba)
            };
            (sz, payload)
        })
        .collect();

    let count = entries.len() as u16;
    let header_size = 6 + (16 * entries.len());
    let total_size = header_size + entries.iter().map(|(_, p)| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_size);

    // ICONDIR header: reserved (0), type (1 = ICO), count
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_size as u32;
    for (sz, payload) in &entries {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim); // width (0 means 256)
        out.push(dim); // height
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += payload.len() as u32;
    }

    for (_, payload) in &entries {
        out.extend_from_slice(payload);
    }

    out
}

pub fn tray_icon_for_state(state: TrayIconState) -> tauri::image::Image<'static> {
    let size = 64;
    let rgba = render_icon_rgba(size, state);
    tauri::image::Image::new_owned(rgba, size, size)
}

pub fn icon_tauri_image() -> tauri::image::Image<'static> {
    tray_icon_for_state(TrayIconState::Idle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_icon_rgba_has_correct_length() {
        let rgba = icon_rgba();
        assert_eq!(rgba.len(), 32 * 32 * 4, "expected 32×32×4 = 4096 bytes");
    }

    #[test]
    fn test_icon_rgba_has_transparent_corners_and_opaque_center() {
        let rgba = icon_rgba();
        // Top-left corner (0, 0) outside squircle must be fully transparent
        assert_eq!(rgba[3], 0);
        // Center pixel (16, 16) inside controller body must be fully opaque
        let center_idx = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(rgba[center_idx + 3], 255);
    }

    #[test]
    fn test_idle_and_tracking_icons_differ() {
        let idle = render_icon_rgba(32, TrayIconState::Idle);
        let live = render_icon_rgba(32, TrayIconState::Tracking);
        assert_ne!(
            idle, live,
            "tracking tray icon must visually differ from idle"
        );
    }

    #[test]
    fn test_icon_png_has_valid_magic_header() {
        let png = icon_png();
        assert!(!png.is_empty(), "PNG output must not be empty");
        assert_eq!(
            &png[..8],
            &[137u8, 80, 78, 71, 13, 10, 26, 10],
            "output does not start with the PNG magic header"
        );
    }

    #[test]
    fn test_icon_ico_multi_header_and_entry_count() {
        let ico = icon_ico_multi(&[16, 32, 64, 256], TrayIconState::Idle);
        assert!(ico.len() > 64);
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 4);

        // First 3 entries (16, 32, 64) must be 32-bit DIBs starting with BITMAPINFOHEADER (size 40)
        for idx in 0..3 {
            let dir = 6 + idx * 16;
            let offset =
                u32::from_le_bytes([ico[dir + 12], ico[dir + 13], ico[dir + 14], ico[dir + 15]])
                    as usize;
            assert_eq!(
                u32::from_le_bytes([
                    ico[offset],
                    ico[offset + 1],
                    ico[offset + 2],
                    ico[offset + 3]
                ]),
                40,
                "entry {} must start with 40-byte BITMAPINFOHEADER",
                idx
            );
        }

        // 4th entry (256) must be PNG-encoded
        let dir256 = 6 + 3 * 16;
        assert_eq!(ico[dir256], 0); // 0 denotes 256px
        let off256 = u32::from_le_bytes([
            ico[dir256 + 12],
            ico[dir256 + 13],
            ico[dir256 + 14],
            ico[dir256 + 15],
        ]) as usize;
        assert_eq!(
            &ico[off256..off256 + 8],
            &[137u8, 80, 78, 71, 13, 10, 26, 10],
            "256px ICO entry must be PNG-encoded"
        );
    }

    /// Run with `cargo test generate_project_icon_assets -- --ignored` to regenerate
    /// all static PNG and multi-size ICO icon files from the canonical SDF renderer.
    #[test]
    #[ignore]
    fn generate_project_icon_assets() {
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let icons_dir = manifest.join("icons");
        let assets_dir = manifest.join("assets");
        std::fs::create_dir_all(&icons_dir).unwrap();
        std::fs::create_dir_all(&assets_dir).unwrap();

        let png_targets = [
            ("icon.png", 256u32),
            ("128x128.png", 128),
            ("32x32.png", 32),
            ("Square150x150Logo.png", 150),
            ("Square71x71Logo.png", 71),
            ("Square44x44Logo.png", 44),
            ("StoreLogo.png", 50),
        ];
        for (name, size) in png_targets {
            let bytes = icon_png_sized(size, TrayIconState::Idle);
            std::fs::write(icons_dir.join(name), bytes).unwrap();
        }

        let ico = icon_ico_multi(&[16, 32, 48, 64, 128, 256], TrayIconState::Idle);
        std::fs::write(icons_dir.join("icon.ico"), &ico).unwrap();
        std::fs::write(assets_dir.join("icon.ico"), &ico).unwrap();

        // Also render a Tracking-state preview in temp for visual QA
        let tracking_preview = icon_png_sized(256, TrayIconState::Tracking);
        std::fs::write(
            std::env::temp_dir().join("gtt_icon_tracking_256.png"),
            tracking_preview,
        )
        .unwrap();
    }
}
