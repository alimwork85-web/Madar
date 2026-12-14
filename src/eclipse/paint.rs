//! High-craft software + Direct2D renderer for the Magical Eclipse Dark Mode toggle.
//!
//! Pass 1 writes the rounded silk stage, ambient shadow, frosted pill track, and
//! real barrel-lens optical refraction inside the liquid-glass thumb directly into
//! the 32-bit premultiplied BGRA DIB surface (using cached dark/light silk textures).
//! Pass 2 binds Direct2D (`ID2D1DCRenderTarget`) over the same DC to draw crisp
//! antialiased glass rims, sun/moon vectors, solar eclipse corona, and diamond-ring flare.

use super::theme::sample_silk;
use std::f32::consts::TAU;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub const CARD_W: f32 = 540.0;
pub const CARD_H: f32 = 310.0;
pub const CARD_R: f32 = 26.0;
pub const PAD: f32 = 24.0;
pub const WIN_W: f32 = CARD_W + PAD * 2.0;
pub const WIN_H: f32 = CARD_H + PAD * 2.0;

pub const TRACK_W: f32 = 336.0;
pub const TRACK_H: f32 = 148.0;
pub const TRACK_R: f32 = TRACK_H * 0.5;
pub const THUMB_R: f32 = 65.0;
/// Thumb center X at `t = 0.0` (Dark, Moon on right) and `t = 1.0` (Light, Sun on left).
pub const THUMB_TRAVEL: f32 = 94.0;

macro_rules! pt {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.X = $x;
        p.Y = $y;
        p
    }};
}

#[inline]
fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Signed distance to a centered rounded box of half-extents `(hx, hy)` and radius `r`.
#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

pub const DURATION_SEC: f32 = 4.45;
pub const MIDPOINT_SEC: f32 = 2.32;

#[inline]
fn ramp(start: f32, end: f32, sec: f32) -> f32 {
    if (end - start).abs() < 1e-5 {
        return if sec >= end { 1.0 } else { 0.0 };
    }
    smoothstep(start, end, sec)
}

/// Normalized thumb position in `[-1.0, +1.0]` (`+1` = Dark/Right, `0` = Eclipse/Center, `-1` = Light/Left),
/// matching `theme-switch.js`: two eased moves with a deliberate dwell at totality (`2.08..2.51`).
#[inline]
pub fn thumb_pos_norm(t: f32) -> f32 {
    let sec = t.clamp(0.0, 1.0) * DURATION_SEC;
    if sec <= MIDPOINT_SEC {
        1.0 - ramp(0.10, 2.08, sec)
    } else {
        -ramp(2.51, 4.39, sec)
    }
}

/// Inverse of `thumb_pos_norm`: maps a normalized horizontal drag position `x in [-1, 1]`
/// back to `t in [0, 1]` so the glass thumb stays attached 1:1 to the pointer.
#[inline]
pub fn t_from_pos_norm(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    if x.abs() < 1e-4 {
        return MIDPOINT_SEC / DURATION_SEC;
    }
    let u = 0.5 - ((1.0 - 2.0 * x.abs()).clamp(-1.0, 1.0).asin() / 3.0).sin();
    let sec = if x > 0.0 {
        2.08 - u * 1.98
    } else {
        2.51 + u * 1.88
    };
    (sec / DURATION_SEC).clamp(0.0, 1.0)
}

/// Thumb logical X coordinate for `t in [0, 1]` (`0` = Dark/Right, `1` = Light/Left).
#[inline]
pub fn thumb_x(t: f32) -> f32 {
    thumb_pos_norm(t) * THUMB_TRAVEL
}

/// Eclipse totality intensity peaking at `1.0` during the center dwell (`2.08..2.51` sec).
#[inline]
pub fn eclipse_amount(t: f32) -> f32 {
    let sec = t.clamp(0.0, 1.0) * DURATION_SEC;
    let enter = ramp(1.15, 2.08, sec);
    let exit = 1.0 - ramp(2.55, 3.35, sec);
    (enter * exit).clamp(0.0, 1.0)
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Surface {
    fn new(w: i32, h: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => {
                    let old = SelectObject(dc, bitmap.into());
                    Ok(Self {
                        dc,
                        bitmap,
                        old,
                        bits: bits.cast(),
                        w,
                        h,
                    })
                }
                Err(e) => {
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.w as usize) * (self.h as usize) * 4;
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct SilkCache {
    w: i32,
    h: i32,
    dark: Vec<[f32; 3]>,
    light: Vec<[f32; 3]>,
}

impl SilkCache {
    fn new(w: i32, h: i32, scale: f32) -> Self {
        let n = (w as usize) * (h as usize);
        let mut dark = vec![[0.0; 3]; n];
        let mut light = vec![[0.0; 3]; n];
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let inv_scale = 1.0 / scale.max(0.1);
        for y in 0..h {
            let ly = (y as f32 + 0.5 - cy) * inv_scale;
            let v = (ly / CARD_H + 0.5).clamp(0.0, 1.0);
            let row = (y as usize) * (w as usize);
            for x in 0..w {
                let lx = (x as f32 + 0.5 - cx) * inv_scale;
                let u = (lx / CARD_W + 0.5).clamp(0.0, 1.0);
                let (dr, dg, db) = sample_silk(u, v, false);
                let (lr, lg, lb) = sample_silk(u, v, true);
                dark[row + x as usize] = [dr, dg, db];
                light[row + x as usize] = [lr, lg, lb];
            }
        }
        Self { w, h, dark, light }
    }

    #[inline]
    fn sample(&self, px: f32, py: f32, mix_t: f32) -> [f32; 3] {
        let x = (px.round() as i32).clamp(0, self.w - 1) as usize;
        let y = (py.round() as i32).clamp(0, self.h - 1) as usize;
        let idx = y * (self.w as usize) + x;
        let d = self.dark[idx];
        let l = self.light[idx];
        [
            lerp(d[0], l[0], mix_t),
            lerp(d[1], l[1], mix_t),
            lerp(d[2], l[2], mix_t),
        ]
    }
}

pub struct EclipsePainter {
    d2d: ID2D1Factory,
    target: Option<ID2D1DCRenderTarget>,
    surface: Option<Surface>,
    silk: Option<SilkCache>,
}

impl EclipsePainter {
    pub fn new() -> Result<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(Self {
            d2d,
            target: None,
            surface: None,
            silk: None,
        })
    }

    pub fn present(
        &mut self,
        hwnd: HWND,
        center: POINT,
        scale: f32,
        t: f32,
        alpha: f32,
    ) -> Result<()> {
        let w = (WIN_W * scale).ceil() as i32;
        let h = (WIN_H * scale).ceil() as i32;
        let drawn = self.render(w, h, scale, t);
        if drawn.is_err() {
            self.target = None;
            drawn?;
        }
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        let pos = POINT {
            x: center.x - w / 2,
            y: center.y - h / 2,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pos),
                Some(&SIZE { cx: w, cy: h }),
                Some(surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// Renders a frame to the internal DIB surface (also usable by tests/preview).
    pub fn render(&mut self, w: i32, h: i32, scale: f32, t: f32) -> Result<()> {
        if self.surface.as_ref().is_none_or(|s| s.w != w || s.h != h) {
            self.surface = Some(Surface::new(w, h)?);
        }
        if self.silk.as_ref().is_none_or(|s| s.w != w || s.h != h) {
            self.silk = Some(SilkCache::new(w, h, scale));
        }

        // Pass 1: Silk background, ambient drop shadow, frosted track & real glass refraction.
        if let (Some(surface), Some(silk)) = (&mut self.surface, &self.silk) {
            render_pixels(surface, silk, scale, t);
        }

        // Pass 2: Direct2D crisp glass rims, resting icons, moon/sun/eclipse & diamond flare.
        let rt = match &self.target {
            Some(rt) => rt.clone(),
            None => {
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    ..Default::default()
                };
                let rt = unsafe { self.d2d.CreateDCRenderTarget(&props)? };
                self.target.insert(rt).clone()
            }
        };

        let Some(surface) = &self.surface else {
            return Ok(());
        };
        unsafe {
            let all = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            rt.SetDpi(96.0, 96.0);
            rt.BindDC(surface.dc, &all)?;
            rt.BeginDraw();
            let mut m = D2D1_DRAWING_STATE_DESCRIPTION::default().transform;
            (m.M11, m.M22) = (scale, scale);
            (m.M31, m.M32) = (w as f32 * 0.5, h as f32 * 0.5);
            rt.SetTransform(&m);
            let res = draw_vectors(&rt, &self.d2d, t);
            rt.EndDraw(None, None)?;
            res
        }
    }

    #[cfg(test)]
    pub fn dump_bmp(&mut self, path: &std::path::Path, scale: f32, t: f32) -> std::io::Result<()> {
        use std::io::Write;
        let w = (WIN_W * scale).ceil() as i32;
        let h = (WIN_H * scale).ceil() as i32;
        self.render(w, h, scale, t)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let surface = self.surface.as_mut().unwrap();
        let px = surface.pixels_mut();
        let row_bytes = (w as u32) * 3;
        let pad = (4 - (row_bytes % 4)) % 4;
        let stride = (row_bytes + pad) as usize;
        let pixel_bytes = stride * (h as usize);
        let file_size = 54 + pixel_bytes as u32;
        let mut f = std::fs::File::create(path)?;
        f.write_all(b"BM")?;
        f.write_all(&file_size.to_le_bytes())?;
        f.write_all(&0u32.to_le_bytes())?;
        f.write_all(&54u32.to_le_bytes())?;
        f.write_all(&40u32.to_le_bytes())?;
        f.write_all(&w.to_le_bytes())?;
        f.write_all(&(-h).to_le_bytes())?;
        f.write_all(&1u16.to_le_bytes())?;
        f.write_all(&24u16.to_le_bytes())?;
        f.write_all(&0u32.to_le_bytes())?;
        f.write_all(&(pixel_bytes as u32).to_le_bytes())?;
        f.write_all(&2835i32.to_le_bytes())?;
        f.write_all(&2835i32.to_le_bytes())?;
        f.write_all(&0u32.to_le_bytes())?;
        f.write_all(&0u32.to_le_bytes())?;
        let mut row = vec![0u8; stride];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let s = (y * w as usize + x) * 4;
                // Composite premultiplied BGRA over dark desktop backdrop (#121214).
                let a = px[s + 3] as f32 / 255.0;
                let bg = 18.0 * (1.0 - a);
                row[x * 3] = (px[s] as f32 + bg).clamp(0.0, 255.0) as u8;
                row[x * 3 + 1] = (px[s + 1] as f32 + bg).clamp(0.0, 255.0) as u8;
                row[x * 3 + 2] = (px[s + 2] as f32 + bg).clamp(0.0, 255.0) as u8;
            }
            f.write_all(&row)?;
        }
        Ok(())
    }
}

fn render_pixels(surface: &mut Surface, silk: &SilkCache, scale: f32, t: f32) {
    let w = surface.w;
    let h = surface.h;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let inv_scale = 1.0 / scale.max(0.1);
    let sec = t.clamp(0.0, 1.0) * DURATION_SEC;
    let tx = thumb_x(t);
    let mix_t = ramp(2.70, 3.85, sec);
    let ecl = eclipse_amount(t);
    // Keep the silk deep obsidian-bronze through totality, then bloom smoothly into daylight.
    let bg_mix = mix_t * (1.0 - 0.88 * ecl);
    let twilight = 1.0 - 0.34 * ecl;

    let card_hx = CARD_W * 0.5;
    let card_hy = CARD_H * 0.5;
    let track_hx = TRACK_W * 0.5;
    let track_hy = TRACK_H * 0.5;

    let pixels = surface.pixels_mut();
    for y in 0..h {
        let ly = (y as f32 + 0.5 - cy) * inv_scale;
        let row = (y as usize) * (w as usize);
        for x in 0..w {
            let lx = (x as f32 + 0.5 - cx) * inv_scale;
            let off = (row + x as usize) * 4;

            let d_card = sd_rounded_box(lx, ly, card_hx, card_hy, CARD_R);
            if d_card > 1.0 {
                // Soft ambient shadow outside the rounded card.
                let d_sh = sd_rounded_box(lx, ly - 5.0, card_hx, card_hy, CARD_R);
                let sh = (1.0 - (d_sh / (PAD - 2.0)).clamp(0.0, 1.0)).powf(2.4) * 0.42;
                let a = (sh * 255.0).round() as u8;
                pixels[off] = 0;
                pixels[off + 1] = 0;
                pixels[off + 2] = 0;
                pixels[off + 3] = a;
                continue;
            }

            let card_aa = (0.5 - d_card * scale).clamp(0.0, 1.0);
            let mut rgb = silk.sample(x as f32, y as f32, bg_mix);

            // Apply subtle twilight darkening during eclipse.
            rgb[0] *= twilight;
            rgb[1] *= twilight * (1.0 - 0.04 * ecl);
            rgb[2] *= twilight * (1.0 - 0.10 * ecl);

            // Frosted pill track interior.
            let d_track = sd_rounded_box(lx, ly, track_hx, track_hy, TRACK_R);
            if d_track < 0.5 {
                let track_aa = (0.5 - d_track * scale).clamp(0.0, 1.0);
                // Slightly softened / refracted sample for frosted glass feel.
                let blur_dx = (lx * 0.06) * scale;
                let blur_dy = (ly * 0.06) * scale;
                let refr = silk.sample(x as f32 - blur_dx, y as f32 - blur_dy, bg_mix);
                let mut tr = [
                    lerp(rgb[0], refr[0] * twilight, 0.55),
                    lerp(rgb[1], refr[1] * twilight, 0.55),
                    lerp(rgb[2], refr[2] * twilight, 0.55),
                ];
                // Dark mode: deeper smoky glass; Light mode: bright pearlescent frosted glass.
                let dark_tint = [0.05, 0.04, 0.035];
                let light_tint = [0.96, 0.94, 0.91];
                let tint_k = lerp(0.36, 0.40, bg_mix);
                let tint = [
                    lerp(dark_tint[0], light_tint[0], bg_mix),
                    lerp(dark_tint[1], light_tint[1], bg_mix),
                    lerp(dark_tint[2], light_tint[2], bg_mix),
                ];
                // Subtle top-inner shadow and bottom-inner sheen inside the track.
                let bevel = ((ly / track_hy).clamp(-1.0, 1.0)) * 0.045;
                for c in 0..3 {
                    tr[c] = (lerp(tr[c], tint[c], tint_k) + bevel).clamp(0.0, 1.0);
                }
                for c in 0..3 {
                    rgb[c] = lerp(rgb[c], tr[c], track_aa);
                }
            }

            // Liquid-glass circular thumb with real radial barrel-lens refraction.
            let dx = lx - tx;
            let dy = ly;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < THUMB_R + 1.0 {
                let thumb_aa = ((THUMB_R + 0.5 - dist) * scale).clamp(0.0, 1.0);
                let rn = (dist / THUMB_R).min(1.0);
                // Lens warp: center magnifies slightly, rim bends sharply like thick glass.
                let warp = 0.72 + 0.42 * rn.powi(3);
                let sx = cx + (tx + dx * warp) * scale;
                let sy = cy + (dy * warp) * scale;
                let mut gr = silk.sample(sx, sy, bg_mix);

                // Darken center slightly for dome depth, brighten toward glass rim.
                let dome = 0.84 + 0.22 * rn.powi(2);
                let glass_tint = lerp(0.08, 0.92, bg_mix);
                let glass_mix = lerp(0.28, 0.34, bg_mix);
                for c in 0..3 {
                    gr[c] = lerp(gr[c] * twilight * dome, glass_tint, glass_mix);
                }

                // Crisp, thin optical glass rim caustics (strongest at lower-right & upper-left).
                let rim_band = smoothstep(0.84, 0.995, rn);
                let angle = dy.atan2(dx);
                let spec_br = ((angle - 0.78).cos().max(0.0)).powf(3.5);
                let spec_tl = ((angle + 2.35).cos().max(0.0)).powf(3.5);
                let spec = rim_band * (0.18 + 0.48 * spec_br + 0.40 * spec_tl);

                // Golden eclipse reflection along the glass rim at totality.
                let gold_rim = rim_band * ecl * 0.46;
                gr[0] = (gr[0] + spec * 0.96 + gold_rim * 1.00).clamp(0.0, 1.0);
                gr[1] = (gr[1] + spec * 0.92 + gold_rim * 0.78).clamp(0.0, 1.0);
                gr[2] = (gr[2] + spec * 0.86 + gold_rim * 0.42).clamp(0.0, 1.0);

                for c in 0..3 {
                    rgb[c] = lerp(rgb[c], gr[c], thumb_aa);
                }
            }

            // Premultiplied BGRA output.
            let a = card_aa;
            pixels[off] = (rgb[2] * a * 255.0).round() as u8;
            pixels[off + 1] = (rgb[1] * a * 255.0).round() as u8;
            pixels[off + 2] = (rgb[0] * a * 255.0).round() as u8;
            pixels[off + 3] = (a * 255.0).round() as u8;
        }
    }
}

fn draw_vectors(rt: &ID2D1DCRenderTarget, d2d: &ID2D1Factory, t: f32) -> Result<()> {
    let sec = t.clamp(0.0, 1.0) * DURATION_SEC;
    let mix_t = ramp(2.70, 3.85, sec);
    let ecl = eclipse_amount(t);
    let tx = thumb_x(t);
    // Subtle organic glass lens swell during motion and totality (from theme-switch.js).
    let swell = ramp(0.06, 0.52, sec) * (1.0 - ramp(4.02, 4.44, sec));
    let thumb_rx = THUMB_R * (1.0 + 0.025 * swell + 0.012 * ecl);
    let thumb_ry = THUMB_R * (1.0 + 0.018 * ecl);

    // 1. Subtle specular outline on the rounded card.
    let card_rect = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: -CARD_W * 0.5 + 0.75,
            top: -CARD_H * 0.5 + 0.75,
            right: CARD_W * 0.5 - 0.75,
            bottom: CARD_H * 0.5 - 0.75,
        },
        radiusX: CARD_R,
        radiusY: CARD_R,
    };
    let card_rim_alpha = lerp(0.16, 0.45, mix_t) * (1.0 - 0.35 * ecl);
    let card_rim = unsafe {
        rt.CreateSolidColorBrush(&rgba(1.0, 0.97, 0.92, card_rim_alpha), None)?
    };
    unsafe { rt.DrawRoundedRectangle(&card_rect, &card_rim, 1.2, None) };

    // 2. Pill track specular rim highlight (linear gradient top-left -> bottom-right).
    let track_rect = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: -TRACK_W * 0.5,
            top: -TRACK_H * 0.5,
            right: TRACK_W * 0.5,
            bottom: TRACK_H * 0.5,
        },
        radiusX: TRACK_R,
        radiusY: TRACK_R,
    };
    let track_rim = make_linear_brush(
        rt,
        (-TRACK_W * 0.5, -TRACK_H * 0.5),
        (TRACK_W * 0.5, TRACK_H * 0.5),
        &[
            (0.0, rgba(1.0, 0.98, 0.94, lerp(0.50, 0.92, mix_t) * (1.0 - 0.35 * ecl))),
            (0.45, rgba(0.95, 0.88, 0.78, lerp(0.12, 0.30, mix_t))),
            (0.75, rgba(0.98, 0.92, 0.84, lerp(0.18, 0.40, mix_t))),
            (1.0, rgba(1.0, 0.96, 0.88, lerp(0.48, 0.88, mix_t) * (1.0 - 0.25 * ecl))),
        ],
    )?;
    unsafe { rt.DrawRoundedRectangle(&track_rect, &track_rim, 1.6, None) };

    // 3. Resting icons inside the pill track (faded away as thumb passes over them).
    // Left resting sun (visible in dark mode, matching frame-0.png).
    let left_sun_alpha = (1.0 - smoothstep(0.25, 0.65, t)) * (1.0 - ecl * 0.85) * 0.34;
    if left_sun_alpha > 0.01 {
        let brush = unsafe {
            rt.CreateSolidColorBrush(&rgba(0.92, 0.87, 0.80, left_sun_alpha), None)?
        };
        draw_sun(rt, -THUMB_TRAVEL, 0.0, 12.5, &brush, false);
    }
    // Right resting outlined crescent moon (visible in light mode, matching frame-2.png).
    let right_moon_alpha = smoothstep(0.35, 0.75, t) * (1.0 - ecl * 0.85) * 0.72;
    if right_moon_alpha > 0.01 {
        let brush = unsafe {
            rt.CreateSolidColorBrush(&rgba(0.20, 0.19, 0.18, right_moon_alpha), None)?
        };
        draw_crescent(rt, d2d, THUMB_TRAVEL, 0.0, 15.0, &brush, false)?;
    }

    // 4. Liquid-glass thumb outer shadow + glass specular rim.
    let shadow_brush = make_radial_brush(
        rt,
        (tx, 5.0),
        THUMB_R + 10.0,
        &[
            (0.74, rgba(0.0, 0.0, 0.0, lerp(0.42, 0.16, mix_t))),
            (1.0, rgba(0.0, 0.0, 0.0, 0.0)),
        ],
    )?;
    unsafe {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt!(tx, 5.0),
                radiusX: THUMB_R + 10.0,
                radiusY: THUMB_R + 10.0,
            },
            &shadow_brush,
        );
    }

    // Soft glass dome reflection inside the thumb.
    let dome_brush = make_radial_brush(
        rt,
        (tx - THUMB_R * 0.25, -THUMB_R * 0.28),
        THUMB_R * 1.15,
        &[
            (0.0, rgba(1.0, 0.98, 0.94, lerp(0.14, 0.34, mix_t) * (1.0 - 0.5 * ecl))),
            (0.55, rgba(1.0, 0.96, 0.90, 0.02)),
            (1.0, rgba(0.0, 0.0, 0.0, lerp(0.22, 0.06, mix_t))),
        ],
    )?;
    let thumb_ellipse = D2D1_ELLIPSE {
        point: pt!(tx, 0.0),
        radiusX: thumb_rx,
        radiusY: thumb_ry,
    };
    unsafe { rt.FillEllipse(&thumb_ellipse, &dome_brush) };

    // Crisp double specular rim around the liquid-glass thumb.
    let rim_gold = ecl;
    let thumb_rim = make_linear_brush(
        rt,
        (tx - thumb_rx, -thumb_ry),
        (tx + thumb_rx, thumb_ry),
        &[
            (
                0.0,
                rgba(
                    1.0,
                    lerp(0.97, 0.88, rim_gold),
                    lerp(0.92, 0.62, rim_gold),
                    lerp(0.65, 0.96, mix_t),
                ),
            ),
            (0.42, rgba(0.95, 0.86, 0.72, lerp(0.16, 0.32, mix_t))),
            (0.68, rgba(0.98, 0.88, 0.72, lerp(0.22, 0.45, mix_t))),
            (
                1.0,
                rgba(
                    1.0,
                    lerp(0.95, 0.82, rim_gold),
                    lerp(0.86, 0.48, rim_gold),
                    lerp(0.78, 0.95, mix_t),
                ),
            ),
        ],
    )?;
    unsafe { rt.DrawEllipse(&thumb_ellipse, &thumb_rim, 2.0, None) };

    // 5. Progressive Celestial Morph inside the thumb (Moon -> Eclipse -> Sun):
    //    The dark occulting disc glides smoothly across the glowing orb to close the
    //    crescent into a razor-thin golden corona at totality, then shrinks into the
    //    sun's core while the 8 rays bloom outward.
    draw_celestial_morph(rt, d2d, tx, 0.0, sec, ecl)?;

    Ok(())
}

/// Progressive Moon -> Total Solar Eclipse -> Sun morph driven by `sec in [0, 4.45]`.
fn draw_celestial_morph(
    rt: &ID2D1DCRenderTarget,
    d2d: &ID2D1Factory,
    cx: f32,
    cy: f32,
    sec: f32,
    ecl: f32,
) -> Result<()> {
    // 1. Corona & ambient glow around totality.
    if ecl > 0.01 {
        let outer = make_radial_brush(
            rt,
            (cx, cy),
            58.0,
            &[
                (0.0, rgba(1.0, 0.86, 0.56, 0.0)),
                (0.30, rgba(1.0, 0.86, 0.56, 0.56 * ecl)),
                (0.52, rgba(0.92, 0.72, 0.38, 0.24 * ecl)),
                (1.0, rgba(0.85, 0.60, 0.25, 0.0)),
            ],
        )?;
        unsafe {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt!(cx, cy),
                    radiusX: 58.0,
                    radiusY: 58.0,
                },
                &outer,
            );
        }

        let inner = make_radial_brush(
            rt,
            (cx, cy),
            30.0,
            &[
                (0.54, rgba(1.0, 0.96, 0.84, 0.94 * ecl)),
                (0.72, rgba(0.98, 0.82, 0.50, 0.52 * ecl)),
                (1.0, rgba(0.92, 0.68, 0.32, 0.0)),
            ],
        )?;
        unsafe {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt!(cx, cy),
                    radiusX: 30.0,
                    radiusY: 30.0,
                },
                &inner,
            );
        }
    }

    // 2. Progressive Crescent -> Corona Ring via Direct2D boolean difference (outer - occluder).
    let covered = ramp(1.10, 2.06, sec);
    let ring_fade = 1.0 - ramp(2.80, 3.25, sec);
    let orb_r = 19.0 + 1.0 * ramp(1.55, 2.10, sec);
    let occ_r = lerp(16.2, orb_r - 1.35, covered);
    let occ_dx = 9.4 * (1.0 - covered);
    let occ_dy = -8.4 * (1.0 - covered);

    if ring_fade > 0.01 {
        // Subtle lunar halo while in dark mode.
        let moon_glow = (1.0 - covered) * 0.22;
        if moon_glow > 0.01 {
            let halo = make_radial_brush(
                rt,
                (cx, cy),
                34.0,
                &[
                    (0.0, rgba(1.0, 0.98, 0.94, moon_glow)),
                    (1.0, rgba(1.0, 0.98, 0.94, 0.0)),
                ],
            )?;
            unsafe {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt!(cx, cy),
                        radiusX: 34.0,
                        radiusY: 34.0,
                    },
                    &halo,
                );
            }
        }

        let outer_geo = unsafe {
            d2d.CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: pt!(cx, cy),
                radiusX: orb_r,
                radiusY: orb_r,
            })?
        };
        let inner_geo = unsafe {
            d2d.CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: pt!(cx + occ_dx, cy + occ_dy),
                radiusX: occ_r,
                radiusY: occ_r,
            })?
        };
        let combined = unsafe { d2d.CreatePathGeometry()? };
        let sink = unsafe { combined.Open()? };
        unsafe {
            outer_geo.CombineWithGeometry(
                &inner_geo,
                D2D1_COMBINE_MODE_EXCLUDE,
                None,
                D2D1_DEFAULT_FLATTENING_TOLERANCE,
                &sink,
            )?;
            sink.Close()?;
        }

        // Shifts smoothly from crisp white moon to warm golden-white corona ring.
        let crescent_brush = unsafe {
            rt.CreateSolidColorBrush(
                &rgba(
                    1.0,
                    lerp(1.0, 0.95, covered),
                    lerp(1.0, 0.80, covered),
                    ring_fade,
                ),
                None,
            )?
        };
        unsafe { rt.FillGeometry(&combined, &crescent_brush, None) };
    }

    // 3. Occulting black disc during totality -> smoothly shrinks into the Sun's charcoal core!
    let disc_alpha = ramp(1.45, 2.02, sec);
    let sunrise = ramp(2.85, 3.70, sec);
    if disc_alpha > 0.01 {
        let disc_r = lerp(orb_r - 1.35, 8.8, sunrise);
        let disc_color = rgba(
            lerp(0.03, 0.16, sunrise),
            lerp(0.025, 0.15, sunrise),
            lerp(0.02, 0.14, sunrise),
            disc_alpha,
        );
        let disc_brush = unsafe { rt.CreateSolidColorBrush(&disc_color, None)? };
        let disc = D2D1_ELLIPSE {
            point: pt!(cx + occ_dx * (1.0 - sunrise), cy + occ_dy * (1.0 - sunrise)),
            radiusX: disc_r,
            radiusY: disc_r,
        };
        unsafe { rt.FillEllipse(&disc, &disc_brush) };
    }

    // 4. Diamond-ring flare on the upper-right limb during totality.
    if ecl > 0.02 {
        let limb_r = orb_r - 0.8;
        let angle: f32 = -38.0_f32.to_radians();
        let fx = cx + limb_r * angle.cos();
        let fy = cy + limb_r * angle.sin();

        let flare = make_radial_brush(
            rt,
            (fx, fy),
            18.5,
            &[
                (0.0, rgba(1.0, 1.0, 1.0, 1.0 * ecl)),
                (0.22, rgba(1.0, 0.96, 0.84, 0.86 * ecl)),
                (0.55, rgba(0.98, 0.80, 0.46, 0.30 * ecl)),
                (1.0, rgba(0.95, 0.72, 0.34, 0.0)),
            ],
        )?;
        unsafe {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt!(fx, fy),
                    radiusX: 18.5,
                    radiusY: 18.5,
                },
                &flare,
            );
        }

        let core = unsafe { rt.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 0.98 * ecl), None)? };
        unsafe {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt!(fx, fy),
                    radiusX: 2.6,
                    radiusY: 2.6,
                },
                &core,
            );
        }
        let glint = unsafe { rt.CreateSolidColorBrush(&rgba(1.0, 0.98, 0.90, 0.42 * ecl), None)? };
        unsafe {
            rt.DrawLine(pt!(fx - 9.0, fy), pt!(fx + 9.0, fy), &glint, 0.8, None);
            rt.DrawLine(pt!(fx, fy - 9.0), pt!(fx, fy + 9.0), &glint, 0.8, None);
        }
    }

    // 5. Eight sun rays blooming outward as daylight arrives (gold-tinted -> crisp charcoal).
    let rays_p = ramp(2.95, 3.85, sec);
    if rays_p > 0.01 {
        let ray_color = rgba(
            lerp(0.85, 0.16, rays_p),
            lerp(0.68, 0.15, rays_p),
            lerp(0.35, 0.14, rays_p),
            rays_p,
        );
        let ray_brush = unsafe { rt.CreateSolidColorBrush(&ray_color, None)? };
        let inner_r = 12.8;
        let outer_r = lerp(13.2, 19.2, rays_p);
        unsafe {
            for i in 0..8 {
                let a = (i as f32) * (TAU / 8.0);
                let (s, c) = a.sin_cos();
                rt.DrawLine(
                    pt!(cx + inner_r * c, cy + inner_r * s),
                    pt!(cx + outer_r * c, cy + outer_r * s),
                    &ray_brush,
                    2.3,
                    None,
                );
            }
        }
    }

    Ok(())
}

/// Draws a geometric 8-ray sun centered at `(cx, cy)`.
fn draw_sun(
    rt: &ID2D1DCRenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    brush: &ID2D1SolidColorBrush,
    solid_core: bool,
) {
    let core_r = r * 0.46;
    let core = D2D1_ELLIPSE {
        point: pt!(cx, cy),
        radiusX: core_r,
        radiusY: core_r,
    };
    unsafe {
        if solid_core {
            rt.FillEllipse(&core, brush);
        } else {
            rt.DrawEllipse(&core, brush, 1.6, None);
        }
        let inner_r = r * 0.68;
        let outer_r = r * 1.0;
        let stroke = if solid_core { 2.3 } else { 1.5 };
        for i in 0..8 {
            let a = (i as f32) * (TAU / 8.0);
            let (s, c) = a.sin_cos();
            rt.DrawLine(
                pt!(cx + inner_r * c, cy + inner_r * s),
                pt!(cx + outer_r * c, cy + outer_r * s),
                brush,
                stroke,
                None,
            );
        }
    }
}

/// Draws a crisp crescent moon centered at `(cx, cy)` using a Direct2D path geometry.
fn draw_crescent(
    rt: &ID2D1DCRenderTarget,
    d2d: &ID2D1Factory,
    cx: f32,
    cy: f32,
    r: f32,
    brush: &ID2D1SolidColorBrush,
    filled: bool,
) -> Result<()> {
    // Construct crescent from two intersecting circular arcs:
    // outer circle centered at (cx, cy) of radius `r`,
    // inner cutout circle shifted up-right by (0.44*r, -0.34*r) of radius `0.86*r`.
    let path = unsafe { d2d.CreatePathGeometry()? };
    let sink = unsafe { path.Open()? };

    let start_a: f32 = -1.18; // top-right cusp
    let end_a: f32 = 0.56; // bottom-right cusp
    let sx = cx + r * start_a.cos();
    let sy = cy + r * start_a.sin();
    let ex = cx + r * end_a.cos();
    let ey = cy + r * end_a.sin();

    unsafe {
        sink.BeginFigure(
            pt!(sx, sy),
            if filled {
                D2D1_FIGURE_BEGIN_FILLED
            } else {
                D2D1_FIGURE_BEGIN_HOLLOW
            },
        );
        // Outer major arc going counter-clockwise around the left side of the moon.
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt!(ex, ey),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_LARGE,
        });
        // Inner cutout arc curving back up to the top-right cusp.
        let inner_r = r * 0.84;
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt!(sx, sy),
            size: D2D_SIZE_F {
                width: inner_r,
                height: inner_r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;

        if filled {
            rt.FillGeometry(&path, brush, None);
        } else {
            rt.DrawGeometry(&path, brush, 1.7, None);
        }
    }
    Ok(())
}

fn make_linear_brush(
    rt: &ID2D1DCRenderTarget,
    start: (f32, f32),
    end: (f32, f32),
    stops: &[(f32, D2D1_COLOR_F)],
) -> Result<ID2D1LinearGradientBrush> {
    let gs: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
        .collect();
    unsafe {
        let coll =
            rt.CreateGradientStopCollection(&gs, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: pt!(start.0, start.1),
                endPoint: pt!(end.0, end.1),
            },
            None,
            &coll,
        )
    }
}

fn make_radial_brush(
    rt: &ID2D1DCRenderTarget,
    center: (f32, f32),
    radius: f32,
    stops: &[(f32, D2D1_COLOR_F)],
) -> Result<ID2D1RadialGradientBrush> {
    let gs: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, color)| D2D1_GRADIENT_STOP { position, color })
        .collect();
    unsafe {
        let coll =
            rt.CreateGradientStopCollection(&gs, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        rt.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: pt!(center.0, center.1),
                gradientOriginOffset: pt!(0.0, 0.0),
                radiusX: radius,
                radiusY: radius,
            },
            None,
            &coll,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eclipse_peaks_at_midpoint() {
        let mid = MIDPOINT_SEC / DURATION_SEC;
        assert!(eclipse_amount(mid) > 0.99);
        assert!(eclipse_amount(0.0) < 0.01);
        assert!(eclipse_amount(1.0) < 0.01);
    }

    #[test]
    fn thumb_moves_right_to_left() {
        let mid = MIDPOINT_SEC / DURATION_SEC;
        assert!((thumb_x(0.0) - THUMB_TRAVEL).abs() < 1e-3);
        assert!(thumb_x(mid).abs() < 1e-3);
        assert!((thumb_x(1.0) + THUMB_TRAVEL).abs() < 1e-3);
        assert!((t_from_pos_norm(0.0) - mid).abs() < 1e-3);
    }

    #[test]
    fn renders_dark_eclipse_and_light_frames() {
        let mut p = EclipsePainter::new().unwrap();
        let dir = std::env::temp_dir().join("madar-eclipse-preview");
        let _ = std::fs::create_dir_all(&dir);
        for (name, t) in [
            ("dark.bmp", 0.0),
            ("closing.bmp", 0.36),
            ("eclipse.bmp", MIDPOINT_SEC / DURATION_SEC),
            ("sunrise.bmp", 0.72),
            ("light.bmp", 1.0),
        ] {
            let path = dir.join(name);
            p.dump_bmp(&path, 1.0, t).unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() > 1000);
        }
    }
}
