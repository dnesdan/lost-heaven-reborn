#![forbid(unsafe_code)]
//! PC Mafia 1 HUD textures, Czech bitmap fonts, and RGBA8 blitting helpers.
//!
//! Parity reference: `G_IndicatorsClass::Create` / `GameInit`
//! (`mafia-re/game/ui/g_indicators.cpp:277-415`) and the `lang_cz.def` +
//! `font0..2.gmf` + `font0..2.tga` font pipeline in `crate::menu`.

use lhr_assets::{FontGlyph, FontMetrics, Installation, Texture};

/// Windows-1250 upper half (bytes `0x80..=0xFF`) mapped to Unicode scalar values.
/// `0x0000` marks undefined code points in Windows-1250.
const CP1250_UPPER: [u32; 128] = [
    0x20ac, 0x0000, 0x201a, 0x0000, 0x201e, 0x2026, 0x2020, 0x2021, 0x0000, 0x2030, 0x0160, 0x2039,
    0x015a, 0x0164, 0x017d, 0x0179, 0x0000, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x0000, 0x2122, 0x0161, 0x203a, 0x015b, 0x0165, 0x017e, 0x017a, 0x00a0, 0x02c7, 0x02d8, 0x0141,
    0x00a4, 0x0104, 0x00a6, 0x00a7, 0x00a8, 0x00a9, 0x015e, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x017b,
    0x00b0, 0x00b1, 0x02db, 0x0142, 0x00b4, 0x00b5, 0x00b6, 0x00b7, 0x00b8, 0x0105, 0x015f, 0x00bb,
    0x013d, 0x02dd, 0x013e, 0x017c, 0x0154, 0x00c1, 0x00c2, 0x0102, 0x00c4, 0x0139, 0x0106, 0x00c7,
    0x010c, 0x00c9, 0x0118, 0x00cb, 0x011a, 0x00cd, 0x00ce, 0x010e, 0x0110, 0x0143, 0x0147, 0x00d3,
    0x00d4, 0x0150, 0x00d6, 0x00d7, 0x0158, 0x016e, 0x00da, 0x0170, 0x00dc, 0x00dd, 0x0162, 0x00df,
    0x0155, 0x00e1, 0x00e2, 0x0103, 0x00e4, 0x013a, 0x0107, 0x00e7, 0x010d, 0x00e9, 0x0119, 0x00eb,
    0x011b, 0x00ed, 0x00ee, 0x010f, 0x0111, 0x0144, 0x0148, 0x00f3, 0x00f4, 0x0151, 0x00f6, 0x00f7,
    0x0159, 0x016f, 0x00fa, 0x0171, 0x00fc, 0x00fd, 0x0163, 0x02d9,
];

/// Original Mafia 1 bitmap font decoded from `tables/font*.gmf`, `maps/font*.tga`,
/// and `tables/lang_cz.def` (56-byte header + 256 little-endian `u16` glyph slots).
#[derive(Debug, Clone)]
pub struct MafiaBitmapFont {
    pub metrics: FontMetrics,
    pub atlas: Texture,
    pub language_map: [u16; 256],
}

impl MafiaBitmapFont {
    /// Encode UTF-8 text into Windows-1250 bytes for Mafia 1's Czech glyph tables.
    ///
    /// Supports all Czech diacritics (`áéíóúůýčďěňřšťžÁÉÍÓÚŮÝČĎĚŇŘŠŤŽ`),
    /// typographic punctuation (`–`, `—`, `…`), and the full Windows-1250 table,
    /// falling back cleanly to ASCII for unmapped characters.
    pub fn encode_utf8_to_cp1250(text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        for ch in text.chars() {
            let code = ch as u32;
            if code < 0x80 {
                out.push(code as u8);
            } else if let Some(idx) = CP1250_UPPER.iter().position(|&u| u == code) {
                out.push((0x80 + idx) as u8);
            } else {
                out.push(ascii_fallback(ch));
            }
        }
        out
    }

    /// Measure the rendered pixel width of `text` at `line_height_px`.
    /// For multi-line strings separated by `\n`, returns the widest line.
    pub fn measure_width_px(&self, text: &str, line_height_px: f32) -> f32 {
        if text.is_empty() || !line_height_px.is_finite() || line_height_px <= 0.0 {
            return 0.0;
        }
        let h = line_height_px * self.metrics.height_scale;
        if !h.is_finite() || h <= 0.0 {
            return 0.0;
        }
        let tracking = h * self.metrics.tracking;
        let encoded = Self::encode_utf8_to_cp1250(text);
        let mut max_width = 0.0f32;
        for line in encoded.split(|&b| b == b'\n') {
            if line.is_empty() {
                continue;
            }
            let line_width: f32 = line
                .iter()
                .map(|&byte| self.glyph_advance(self.language_map[byte as usize], h, tracking))
                .sum::<f32>()
                + tracking;
            max_width = max_width.max(line_width.max(0.0));
        }
        max_width
    }

    /// Render alpha-blended text onto an RGBA8 canvas using `self.atlas` and
    /// `self.metrics.glyphs[glyph_id]` (with combining accent support from the
    /// high byte of `language_map[cp1250_byte]`).
    ///
    /// When `shadow` is true, renders a 1–2 px dark drop shadow underneath the
    /// foreground glyphs matching Mafia 1's `OutText`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_rgba8(
        &self,
        canvas: &mut [u8],
        canvas_w: u32,
        canvas_h: u32,
        x: f32,
        y: f32,
        line_height_px: f32,
        color: [u8; 4],
        shadow: bool,
        text: &str,
    ) {
        if text.is_empty()
            || canvas_w == 0
            || canvas_h == 0
            || !x.is_finite()
            || !y.is_finite()
            || !line_height_px.is_finite()
            || line_height_px <= 0.0
            || color[3] == 0
            || self.atlas.width == 0
            || self.atlas.height == 0
            || !font_metrics_valid(&self.metrics)
        {
            return;
        }
        let Some(atlas_required) = (self.atlas.width as usize)
            .checked_mul(self.atlas.height as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return;
        };
        if self.atlas.rgba.len() < atlas_required {
            return;
        }
        let Some(required_len) = (canvas_w as usize)
            .checked_mul(canvas_h as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return;
        };
        if canvas.len() < required_len {
            return;
        }
        let encoded = Self::encode_utf8_to_cp1250(text);
        if shadow {
            let offset = (line_height_px * 0.06).clamp(1.0, 2.0);
            let shadow_alpha = ((f32::from(color[3]) * 0.78).round() as u32).min(255) as u8;
            self.draw_encoded_pass(
                canvas,
                canvas_w,
                canvas_h,
                x + offset,
                y + offset,
                line_height_px,
                [0, 0, 0, shadow_alpha],
                &encoded,
            );
        }
        self.draw_encoded_pass(
            canvas,
            canvas_w,
            canvas_h,
            x,
            y,
            line_height_px,
            color,
            &encoded,
        );
    }

    fn glyph_advance(&self, packed: u16, h: f32, tracking: f32) -> f32 {
        let base_idx = (packed & 0xff) as usize;
        let width = self.metrics.glyphs.get(base_idx).map_or(0.0, |g| g.width);
        if width < 0.001 {
            h * self.metrics.width_scale * 0.3
        } else {
            h * self.metrics.width_scale * width - tracking
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_encoded_pass(
        &self,
        canvas: &mut [u8],
        canvas_w: u32,
        canvas_h: u32,
        origin_x: f32,
        origin_y: f32,
        line_height_px: f32,
        color: [u8; 4],
        encoded: &[u8],
    ) {
        let h = line_height_px * self.metrics.height_scale;
        if !h.is_finite() || h <= 0.0 {
            return;
        }
        let tracking = h * self.metrics.tracking;
        let baseline_y = self.metrics.baseline * h;
        let mut cursor_x = origin_x;
        let mut cursor_y = origin_y;

        for &byte in encoded {
            if byte == b'\n' {
                cursor_x = origin_x;
                cursor_y += line_height_px;
                continue;
            }
            let packed = self.language_map[byte as usize];
            let base_idx = (packed & 0xff) as usize;
            let Some(&base) = self.metrics.glyphs.get(base_idx) else {
                cursor_x += h * self.metrics.width_scale * 0.3;
                continue;
            };
            self.draw_glyph(
                canvas,
                canvas_w,
                canvas_h,
                base,
                cursor_x,
                cursor_y + baseline_y,
                h,
                color,
            );
            let accent_idx = ((packed >> 8) & 0x7f) as usize;
            if accent_idx != 0 {
                if let Some(&mark) = self.metrics.glyphs.get(accent_idx) {
                    let accent_x =
                        cursor_x + h * self.metrics.width_scale * (base.width - mark.width) * 0.5;
                    // GlyphLine::append in menu_text_drawing uses the high bit
                    // for a raised mark above capitals. The baseline and advance
                    // of the underlying letter stay unchanged.
                    let lift = if packed & 0x8000 != 0 && base.width >= 0.001 {
                        h * 0.12
                    } else {
                        0.0
                    };
                    self.draw_glyph(
                        canvas,
                        canvas_w,
                        canvas_h,
                        mark,
                        accent_x,
                        cursor_y + baseline_y - lift,
                        h,
                        color,
                    );
                }
            }
            cursor_x += self.glyph_advance(packed, h, tracking);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_glyph(
        &self,
        canvas: &mut [u8],
        canvas_w: u32,
        canvas_h: u32,
        glyph: FontGlyph,
        gx: f32,
        gy: f32,
        h: f32,
        color: [u8; 4],
    ) {
        if glyph.width < 0.001 || self.metrics.uv_height <= 0.0 {
            return;
        }
        let gw = h * self.metrics.width_scale * glyph.width;
        if gw <= 0.0 || h <= 0.0 {
            return;
        }
        let u0 = glyph.u_left;
        let v0 = glyph.v_top;
        let u1 = glyph.u_right;
        let v1 = glyph.v_top + self.metrics.uv_height;

        let x_start = (gx.floor() as i32).max(0);
        let y_start = (gy.floor() as i32).max(0);
        let x_end = ((gx + gw).ceil() as i32).min(canvas_w as i32);
        let y_end = ((gy + h).ceil() as i32).min(canvas_h as i32);
        if x_start >= x_end || y_start >= y_end {
            return;
        }

        let atlas_w = self.atlas.width as f32;
        let atlas_h = self.atlas.height as f32;
        let u_min = (u0.min(u1) * atlas_w).clamp(0.0, atlas_w - 1.0);
        let u_max = (u0.max(u1) * atlas_w).clamp(0.0, atlas_w - 1.0);
        let v_min = (v0.min(v1) * atlas_h).clamp(0.0, atlas_h - 1.0);
        let v_max = (v0.max(v1) * atlas_h).clamp(0.0, atlas_h - 1.0);
        let color_alpha = f32::from(color[3]) / 255.0;

        for py in y_start..y_end {
            let ty = ((py as f32 + 0.5) - gy) / h;
            if !(0.0..=1.0).contains(&ty) {
                continue;
            }
            let sy = ((v0 + ty * (v1 - v0)) * atlas_h - 0.5).clamp(v_min, v_max);
            for px in x_start..x_end {
                let tx = ((px as f32 + 0.5) - gx) / gw;
                if !(0.0..=1.0).contains(&tx) {
                    continue;
                }
                let sx = ((u0 + tx * (u1 - u0)) * atlas_w - 0.5).clamp(u_min, u_max);
                let sample = sample_bilinear_clamped(
                    &self.atlas,
                    sx,
                    sy,
                    u_min.floor() as u32,
                    v_min.floor() as u32,
                    u_max.ceil().min(atlas_w - 1.0) as u32,
                    v_max.ceil().min(atlas_h - 1.0) as u32,
                    false,
                    false,
                );
                let alpha = (sample[3] / 255.0) * color_alpha;
                if alpha <= 0.0 {
                    continue;
                }
                let dst_idx = ((py as u32 * canvas_w + px as u32) as usize) * 4;
                blend_pixel(
                    &mut canvas[dst_idx..dst_idx + 4],
                    [color[0], color[1], color[2]],
                    alpha,
                );
            }
        }
    }
}

/// Real PC Mafia 1 HUD textures and Czech bitmap fonts loaded best-effort from
/// an `lhr_assets::Installation`.
#[derive(Debug, Clone, Default)]
pub struct MafiaHudAssets {
    /// `maps/1int.tga` (Tommy health portrait, health bar, weapon frame).
    pub int_hud: Option<Texture>,
    /// `maps/2int.tga` (day speedometer/tachometer/fuel).
    pub tachometer_day: Option<Texture>,
    /// `maps/2intnoc.tga` (night illuminated speedometer).
    pub tachometer_night: Option<Texture>,
    /// `maps/2intmph.tga` (day MPH speedometer/tachometer/fuel).
    pub tachometer_day_mph: Option<Texture>,
    /// `maps/2intnocmph.tga` (night illuminated MPH speedometer).
    pub tachometer_night_mph: Option<Texture>,
    /// `maps/2intbenal.tga` (low-fuel red warning lamp).
    pub fuel_warning: Option<Texture>,
    /// `maps/2intauto.tga` (day dashboard gear/limiter icons).
    pub icons_day: Option<Texture>,
    /// `maps/2intauton.tga` (night dashboard gear/limiter icons).
    pub icons_night: Option<Texture>,
    /// `maps/1numbers.tga` (authentic Mafia HUD digits).
    pub numbers: Option<Texture>,
    /// `maps/0textura.tga` (police alert icons).
    pub police_icons: Option<Texture>,
    /// `maps/radarclp.bmp` (original radar frame).
    pub radar_clip: Option<Texture>,
    /// `maps/0mapar.bmp` (original Lost Heaven city map).
    pub city_map: Option<Texture>,
    /// `maps/papir3.tga` (original Mafia parchment/paper menu panel).
    pub menu_paper: Option<Texture>,
    /// `maps/papir5a.tga` (original Mafia parchment menu header).
    pub menu_header: Option<Texture>,
    /// `font0` (or `font1` fallback) with `lang_cz.def`.
    pub font_hud: Option<MafiaBitmapFont>,
    /// `font1` with `lang_cz.def`.
    pub font_menu: Option<MafiaBitmapFont>,
    /// `font2` with `lang_cz.def`.
    pub font_title: Option<MafiaBitmapFont>,
}

impl MafiaHudAssets {
    /// Best-effort load of all Mafia 1 HUD textures and Czech bitmap fonts.
    ///
    /// Missing or unreadable optional assets leave their corresponding `Option`
    /// fields as `None` rather than failing the whole load.
    pub fn load(installation: &Installation) -> Self {
        let (language_map, font_suffix) = load_language_table(installation);
        let font_menu = load_bitmap_font(installation, 1, &font_suffix, language_map);
        let font_hud = load_bitmap_font(installation, 0, &font_suffix, language_map)
            .or_else(|| font_menu.clone());
        let font_title = load_bitmap_font(installation, 2, &font_suffix, language_map);

        Self {
            int_hud: load_tga(installation, "maps/1int.tga"),
            tachometer_day: load_tga(installation, "maps/2int.tga"),
            tachometer_night: load_tga(installation, "maps/2intnoc.tga"),
            tachometer_day_mph: load_tga(installation, "maps/2intmph.tga"),
            tachometer_night_mph: load_tga(installation, "maps/2intnocmph.tga"),
            fuel_warning: load_tga(installation, "maps/2intbenal.tga"),
            icons_day: load_tga(installation, "maps/2intauto.tga"),
            icons_night: load_tga(installation, "maps/2intauton.tga"),
            numbers: load_tga(installation, "maps/1numbers.tga"),
            police_icons: load_tga(installation, "maps/0textura.tga"),
            radar_clip: load_bmp(installation, "maps/radarclp.bmp"),
            city_map: load_bmp(installation, "maps/0mapar.bmp"),
            menu_paper: load_tga(installation, "maps/papir3.tga"),
            menu_header: load_tga(installation, "maps/papir5a.tga"),
            font_hud,
            font_menu,
            font_title,
        }
    }
}

/// Blit a rectangular region `src_rect = [sx, sy, sw, sh]` from `src` onto
/// `dst_rect = [dx, dy, dw, dh]` in an RGBA8 canvas using bilinear filtering.
///
/// Supports both TGA alpha channels and Mafia 1's `ITC_COLORKEY` near-black /
/// magenta cutout when `colorkey_black` is `true`.
#[allow(clippy::too_many_arguments)]
pub fn blit_texture_region(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src: &Texture,
    src_rect: [u32; 4],
    dst_rect: [i32; 4],
    colorkey_black: bool,
    alpha_scale: f32,
) {
    let [sx0, sy0, sw, sh] = src_rect;
    let [dx0, dy0, dw, dh] = dst_rect;
    if dst_w == 0
        || dst_h == 0
        || src.width == 0
        || src.height == 0
        || sw == 0
        || sh == 0
        || dw <= 0
        || dh <= 0
        || !alpha_scale.is_finite()
        || alpha_scale <= 0.0
    {
        return;
    }
    let Some(required_dst) = (dst_w as usize)
        .checked_mul(dst_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    let Some(required_src) = (src.width as usize)
        .checked_mul(src.height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if dst.len() < required_dst || src.rgba.len() < required_src {
        return;
    }
    if sx0 >= src.width || sy0 >= src.height {
        return;
    }

    let clamped_sw = sw.min(src.width - sx0);
    let clamped_sh = sh.min(src.height - sy0);
    if clamped_sw == 0 || clamped_sh == 0 {
        return;
    }
    let max_sx = sx0 + clamped_sw - 1;
    let max_sy = sy0 + clamped_sh - 1;

    let x_start = dx0.max(0);
    let y_start = dy0.max(0);
    let x_end = dx0.saturating_add(dw).min(dst_w as i32);
    let y_end = dy0.saturating_add(dh).min(dst_h as i32);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let alpha_scale = alpha_scale.clamp(0.0, 1.0);
    let uniform_zero_alpha =
        colorkey_black && src.rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
    let inv_dw = 1.0 / (dw as f32);
    let inv_dh = 1.0 / (dh as f32);
    let sw_f = clamped_sw as f32;
    let sh_f = clamped_sh as f32;

    for py in y_start..y_end {
        let v = ((py - dy0) as f32 + 0.5) * inv_dh;
        let src_y = (sy0 as f32 + v * sh_f - 0.5).clamp(sx_f(sy0), sx_f(max_sy));
        for px in x_start..x_end {
            let u = ((px - dx0) as f32 + 0.5) * inv_dw;
            let src_x = (sx0 as f32 + u * sw_f - 0.5).clamp(sx_f(sx0), sx_f(max_sx));
            let sample = sample_bilinear_clamped(
                src,
                src_x,
                src_y,
                sx0,
                sy0,
                max_sx,
                max_sy,
                colorkey_black,
                uniform_zero_alpha,
            );
            let alpha = (sample[3] / 255.0) * alpha_scale;
            if alpha <= 0.0 {
                continue;
            }
            let dst_idx = ((py as u32 * dst_w + px as u32) as usize) * 4;
            blend_pixel(
                &mut dst[dst_idx..dst_idx + 4],
                [
                    sample[0].round().clamp(0.0, 255.0) as u8,
                    sample[1].round().clamp(0.0, 255.0) as u8,
                    sample[2].round().clamp(0.0, 255.0) as u8,
                ],
                alpha,
            );
        }
    }
}

/// Render a circular mini-radar disc sampled from `map` (`maps/0mapar.bmp`),
/// centered at `(center_x, center_y)` with `radius` pixels, rotated by `yaw_rad`
/// around normalized UV coordinate `(map_u, map_v)` with `uv_radius`.
#[allow(clippy::too_many_arguments)]
pub fn blit_rotated_map_disc(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    map: &Texture,
    center_x: i32,
    center_y: i32,
    radius: i32,
    map_u: f32,
    map_v: f32,
    uv_radius: f32,
    yaw_rad: f32,
    alpha_scale: f32,
) {
    if dst_w == 0
        || dst_h == 0
        || map.width == 0
        || map.height == 0
        || radius <= 0
        || !map_u.is_finite()
        || !map_v.is_finite()
        || !uv_radius.is_finite()
        || uv_radius <= 0.0
        || !yaw_rad.is_finite()
        || !alpha_scale.is_finite()
        || alpha_scale <= 0.0
    {
        return;
    }
    let Some(required_dst) = (dst_w as usize)
        .checked_mul(dst_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    let Some(required_map) = (map.width as usize)
        .checked_mul(map.height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if dst.len() < required_dst || map.rgba.len() < required_map {
        return;
    }

    let x_start = center_x.saturating_sub(radius).max(0);
    let y_start = center_y.saturating_sub(radius).max(0);
    let x_end = center_x
        .saturating_add(radius)
        .saturating_add(1)
        .min(dst_w as i32);
    let y_end = center_y
        .saturating_add(radius)
        .saturating_add(1)
        .min(dst_h as i32);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let r_f = radius as f32;
    let inv_r = 1.0 / r_f;
    let cos_y = yaw_rad.cos();
    let sin_y = yaw_rad.sin();
    let alpha_scale = alpha_scale.clamp(0.0, 1.0);
    let max_mx = map.width - 1;
    let max_my = map.height - 1;
    let map_w_span = max_mx as f32;
    let map_h_span = max_my as f32;

    for py in y_start..y_end {
        let dy = (py - center_y) as f32;
        let dy2 = dy * dy;
        for px in x_start..x_end {
            let dx = (px - center_x) as f32;
            let dist = (dx * dx + dy2).sqrt();
            if dist > r_f {
                continue;
            }
            let edge_alpha = (r_f - dist).clamp(0.0, 1.0);
            let nx = dx * inv_r;
            let ny = dy * inv_r;
            let rx = nx * cos_y - ny * sin_y;
            let ry = nx * sin_y + ny * cos_y;
            let u = map_u + rx * uv_radius;
            let v = map_v + ry * uv_radius;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let sample = sample_bilinear_clamped(
                map,
                u * map_w_span,
                v * map_h_span,
                0,
                0,
                max_mx,
                max_my,
                false,
                false,
            );
            let alpha = (sample[3] / 255.0) * edge_alpha * alpha_scale;
            if alpha <= 0.0 {
                continue;
            }
            let dst_idx = ((py as u32 * dst_w + px as u32) as usize) * 4;
            blend_pixel(
                &mut dst[dst_idx..dst_idx + 4],
                [
                    sample[0].round().clamp(0.0, 255.0) as u8,
                    sample[1].round().clamp(0.0, 255.0) as u8,
                    sample[2].round().clamp(0.0, 255.0) as u8,
                ],
                alpha,
            );
        }
    }
}

#[inline]
fn sx_f(v: u32) -> f32 {
    v as f32
}

fn ascii_fallback(ch: char) -> u8 {
    match ch {
        '\u{00A0}' => b' ',
        '\u{00AB}' | '\u{00BB}' | '\u{201C}' | '\u{201D}' | '\u{201E}' => b'"',
        '\u{2018}' | '\u{2019}' | '\u{201A}' => b'\'',
        '\u{2013}' | '\u{2014}' | '\u{2212}' => b'-',
        '\u{00C0}' | '\u{00C3}' | '\u{00C5}' => b'A',
        '\u{00E0}' | '\u{00E3}' | '\u{00E5}' => b'a',
        '\u{00C8}' | '\u{00CA}' => b'E',
        '\u{00E8}' | '\u{00EA}' => b'e',
        '\u{00CC}' | '\u{00CF}' => b'I',
        '\u{00EC}' | '\u{00EF}' => b'i',
        '\u{00D1}' => b'N',
        '\u{00F1}' => b'n',
        '\u{00D2}' | '\u{00D5}' | '\u{00D8}' => b'O',
        '\u{00F2}' | '\u{00F5}' | '\u{00F8}' => b'o',
        '\u{00D9}' | '\u{00DB}' => b'U',
        '\u{00F9}' | '\u{00FB}' => b'u',
        '\u{0178}' => b'Y',
        '\u{00FF}' => b'y',
        _ => b'?',
    }
}

fn load_tga(installation: &Installation, path: &str) -> Option<Texture> {
    let bytes = installation.read_optional(path).ok().flatten()?;
    lhr_assets::decode_tga(&bytes).ok()
}

fn load_bmp(installation: &Installation, path: &str) -> Option<Texture> {
    let bytes = installation.read_optional(path).ok().flatten()?;
    lhr_assets::decode_bmp_original(&bytes)
        .ok()
        .or_else(|| lhr_assets::decode_bmp(&bytes).ok())
}

fn load_language_table(installation: &Installation) -> ([u16; 256], String) {
    let fallback_identity = std::array::from_fn(|i| i as u16);

    // Prefer tables/lang_cz.def explicitly, then fall back to version.txt language map.
    let lang_bytes = installation
        .read_optional("tables/lang_cz.def")
        .ok()
        .flatten()
        .or_else(|| {
            let version = installation
                .read_optional("tables/version.txt")
                .ok()
                .flatten()
                .unwrap_or_default();
            let code = crate::original_language::language_code_from_version(&version);
            let paths = crate::original_language::language_resource_paths(code).ok()?;
            installation
                .read_optional(&paths.primary_map)
                .ok()
                .flatten()
        });

    let Some(bytes) = lang_bytes else {
        return (fallback_identity, String::new());
    };
    if bytes.len() != 568 || &bytes[..4] != b"Lang" {
        return (fallback_identity, String::new());
    }
    let map = std::array::from_fn(|i| u16::from_le_bytes([bytes[56 + i * 2], bytes[57 + i * 2]]));
    let suffix_slice = &bytes[40..56];
    let suffix_end = suffix_slice
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(suffix_slice.len());
    let suffix_bytes = &suffix_slice[..suffix_end];
    let suffix = if suffix_bytes
        .iter()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b'\\' | b':'))
    {
        std::str::from_utf8(suffix_bytes).unwrap_or("").to_owned()
    } else {
        String::new()
    };
    (map, suffix)
}

fn load_bitmap_font(
    installation: &Installation,
    index: u8,
    suffix: &str,
    language_map: [u16; 256],
) -> Option<MafiaBitmapFont> {
    let candidates: Vec<(String, String)> = if suffix.is_empty() {
        vec![(
            format!("tables/font{index}.gmf"),
            format!("maps/font{index}.tga"),
        )]
    } else {
        vec![
            (
                format!("tables/font{index}{suffix}.gmf"),
                format!("maps/font{index}{suffix}.tga"),
            ),
            (
                format!("tables/font{index}.gmf"),
                format!("maps/font{index}.tga"),
            ),
        ]
    };

    for (gmf_path, tga_path) in candidates {
        let Some(gmf_bytes) = installation.read_optional(&gmf_path).ok().flatten() else {
            continue;
        };
        let Ok(metrics) = lhr_assets::parse_font_metrics(&gmf_bytes) else {
            continue;
        };
        if !font_metrics_valid(&metrics) {
            continue;
        }
        let Some(atlas) = load_tga(installation, &tga_path) else {
            continue;
        };
        if atlas.width == 0 || atlas.height == 0 {
            continue;
        }
        return Some(MafiaBitmapFont {
            metrics,
            atlas,
            language_map,
        });
    }
    None
}

fn font_metrics_valid(metrics: &FontMetrics) -> bool {
    metrics.glyphs.len() == 256
        && (0.05..=4.0).contains(&metrics.height_scale)
        && (0.05..=4.0).contains(&metrics.width_scale)
        && (0.0005..=1.0).contains(&metrics.uv_height)
        && (0.0..=1.0).contains(&metrics.tracking)
        && metrics.baseline.is_finite()
        && metrics.baseline.abs() <= 2.0
        && metrics.glyphs.iter().all(|g| {
            g.u_left.is_finite()
                && g.v_top.is_finite()
                && g.u_right.is_finite()
                && g.width.is_finite()
                && (0.0..=1.0).contains(&g.u_left)
                && (0.0..=1.0).contains(&g.v_top)
                && (0.0..=1.0).contains(&g.u_right)
                && (0.0..=4.0).contains(&g.width)
        })
}

#[inline]
fn is_colorkey_pixel(rgba: [u8; 4]) -> bool {
    let [r, g, b, _] = rgba;
    // Mafia 1 ITC_COLORKEY: near-black or classic magenta (255, 0, 255).
    (r <= 8 && g <= 8 && b <= 8) || (r >= 245 && g <= 10 && b >= 245)
}

#[inline]
fn fetch_texel(
    src: &Texture,
    x: u32,
    y: u32,
    colorkey_black: bool,
    uniform_zero_alpha: bool,
) -> [f32; 4] {
    let idx = ((y * src.width + x) as usize) * 4;
    let p = [
        src.rgba[idx],
        src.rgba[idx + 1],
        src.rgba[idx + 2],
        src.rgba[idx + 3],
    ];
    let a = if colorkey_black {
        if is_colorkey_pixel(p) {
            0.0
        } else if uniform_zero_alpha {
            // Mafia 1 `ITC_COLORKEY` 32-bit TGAs (e.g. `2int.tga`, `2intnoc.tga`)
            // store 0 across the entire unused alpha channel; non-keyed texels are opaque.
            255.0
        } else {
            f32::from(p[3])
        }
    } else {
        f32::from(p[3])
    };
    [f32::from(p[0]), f32::from(p[1]), f32::from(p[2]), a]
}

#[allow(clippy::too_many_arguments)]
fn sample_bilinear_clamped(
    src: &Texture,
    x: f32,
    y: f32,
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    colorkey_black: bool,
    uniform_zero_alpha: bool,
) -> [f32; 4] {
    let x = x.clamp(min_x as f32, max_x as f32);
    let y = y.clamp(min_y as f32, max_y as f32);
    let x0 = (x.floor() as u32).clamp(min_x, max_x);
    let y0 = (y.floor() as u32).clamp(min_y, max_y);
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let c00 = fetch_texel(src, x0, y0, colorkey_black, uniform_zero_alpha);
    let c10 = fetch_texel(src, x1, y0, colorkey_black, uniform_zero_alpha);
    let c01 = fetch_texel(src, x0, y1, colorkey_black, uniform_zero_alpha);
    let c11 = fetch_texel(src, x1, y1, colorkey_black, uniform_zero_alpha);

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    if !colorkey_black {
        return [
            c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
            c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
            c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11,
            c00[3] * w00 + c10[3] * w10 + c01[3] * w01 + c11[3] * w11,
        ];
    }

    // Premultiplied-alpha weighting prevents dark/magenta fringes around colorkeyed cutouts.
    let a = c00[3] * w00 + c10[3] * w10 + c01[3] * w01 + c11[3] * w11;
    if a <= 1e-4 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let inv_a = 1.0 / a;
    [
        (c00[0] * c00[3] * w00
            + c10[0] * c10[3] * w10
            + c01[0] * c01[3] * w01
            + c11[0] * c11[3] * w11)
            * inv_a,
        (c00[1] * c00[3] * w00
            + c10[1] * c10[3] * w10
            + c01[1] * c01[3] * w01
            + c11[1] * c11[3] * w11)
            * inv_a,
        (c00[2] * c00[3] * w00
            + c10[2] * c10[3] * w10
            + c01[2] * c01[3] * w01
            + c11[2] * c11[3] * w11)
            * inv_a,
        a,
    ]
}

#[inline]
fn blend_pixel(dst: &mut [u8], src_rgb: [u8; 3], src_alpha: f32) {
    let sa = src_alpha.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    dst[0] = (f32::from(src_rgb[0]) * sa + f32::from(dst[0]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[1] = (f32::from(src_rgb[1]) * sa + f32::from(dst[1]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[2] = (f32::from(src_rgb[2]) * sa + f32::from(dst[2]) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    let da = f32::from(dst[3]) / 255.0;
    let out_a = sa + da * inv;
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_font() -> MafiaBitmapFont {
        // 16x16 atlas: left half (x 0..8) opaque white (glyph 1 = 'A'),
        // right half (x 8..16) opaque white on top half only (glyph 2 = combining accent).
        let w = 16u32;
        let h = 16u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..8 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        for y in 0..4 {
            for x in 8..16 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let mut glyphs = vec![
            FontGlyph {
                u_left: 0.0,
                v_top: 0.0,
                u_right: 0.0,
                width: 0.0,
            };
            256
        ];
        // Glyph 1: base letter
        glyphs[1] = FontGlyph {
            u_left: 0.0,
            v_top: 0.0,
            u_right: 0.5,
            width: 0.5,
        };
        // Glyph 2: combining accent mark
        glyphs[2] = FontGlyph {
            u_left: 0.5,
            v_top: 0.0,
            u_right: 1.0,
            width: 0.5,
        };
        let mut language_map = [0u16; 256];
        language_map[b'A' as usize] = 1;
        // Czech 'Á' (CP1250 0xC1) = base glyph 1 + accent glyph 2 in high byte.
        language_map[0xC1] = 1 | (2 << 8);

        MafiaBitmapFont {
            metrics: FontMetrics {
                raw_header: [0; 28],
                height_scale: 1.0,
                width_scale: 1.0,
                uv_height: 1.0,
                tracking: 0.0,
                baseline: 0.0,
                glyphs,
            },
            atlas: Texture {
                width: w,
                height: h,
                rgba,
            },
            language_map,
        }
    }

    #[test]
    fn utf8_to_cp1250_round_trips_all_czech_diacritics_and_punctuation() {
        let czech = "Příliš žluťoučký kůň úpěl ďábelské ódy — ÁÉÍÓÚŮÝČĎĚŇŘŠŤŽ – …";
        let encoded = MafiaBitmapFont::encode_utf8_to_cp1250(czech);
        let decoded = lhr_assets::decode_windows1250(&encoded).expect("valid Windows-1250");
        assert_eq!(decoded, czech);

        // Verify unmapped characters fall back cleanly to ASCII bytes.
        let fallback = MafiaBitmapFont::encode_utf8_to_cp1250("Ahoj 🌍 Àñ");
        assert!(fallback.iter().all(|&b| b < 0x80));
        assert_eq!(fallback, b"Ahoj ? An");
    }

    #[test]
    fn bitmap_font_measures_and_renders_with_shadow_and_combining_accent() {
        let font = synthetic_font();
        // 'A' has width 0.5 * 20 = 10px, space has width 0.3 * 20 = 6px, 'Á' has width 10px => 26px.
        let width = font.measure_width_px("A Á", 20.0);
        assert!((width - 26.0).abs() < 1e-4, "unexpected width {width}");

        let cw = 48u32;
        let ch = 32u32;
        let mut canvas = vec![0u8; (cw * ch * 4) as usize];
        // Fill background with mid-gray so shadow darkening is observable.
        for px in canvas.as_chunks_mut::<4>().0 {
            *px = [120, 120, 120, 255];
        }
        font.draw_text_rgba8(
            &mut canvas,
            cw,
            ch,
            4.0,
            4.0,
            20.0,
            [240, 200, 40, 255],
            true,
            "Á",
        );

        // Inside glyph body at (8, 10) -> foreground gold color.
        let fg_idx = ((10 * cw + 8) * 4) as usize;
        assert_eq!(&canvas[fg_idx..fg_idx + 4], &[240, 200, 40, 255]);

        // Just past bottom-right edge at (14, 24) -> darkened drop shadow.
        let sh_idx = ((24 * cw + 14) * 4) as usize;
        assert!(
            canvas[sh_idx] < 60 && canvas[sh_idx + 1] < 60 && canvas[sh_idx + 2] < 60,
            "expected drop shadow pixel, got {:?}",
            &canvas[sh_idx..sh_idx + 4]
        );
    }

    #[test]
    fn capital_accent_flag_lifts_only_the_bitmap_mark_and_preserves_advance() {
        let mut font = synthetic_font();
        let render = |font: &MafiaBitmapFont| {
            let mut canvas = vec![0u8; 40 * 40 * 4];
            font.draw_text_rgba8(&mut canvas, 40, 40, 4.0, 8.0, 25.0, [255; 4], false, "ÁA");
            canvas
        };
        let ordinary = render(&font);
        let width = font.measure_width_px("ÁA", 25.0);
        font.language_map[0xc1] |= 0x8000;
        let raised = render(&font);
        let alpha = |image: &[u8], x: usize, y: usize| image[(y * 40 + x) * 4 + 3];
        assert_eq!(alpha(&ordinary, 9, 5), 0);
        assert_eq!(alpha(&raised, 9, 4), 0);
        assert_eq!(alpha(&raised, 9, 5), 255);
        assert_eq!(alpha(&raised, 20, 5), 0);
        assert_eq!(&raised[16 * 40 * 4..], &ordinary[16 * 40 * 4..]);
        assert_eq!(font.measure_width_px("ÁA", 25.0), width);
    }

    #[test]
    fn blit_texture_region_supports_colorkey_and_alpha_scale() {
        // 4x2 source: left 2x2 is colorkey black & magenta, right 2x2 is solid red.
        let mut src_rgba = vec![0u8; 4 * 2 * 4];
        for y in 0..2 {
            for x in 0..4 {
                let idx = ((y * 4 + x) * 4) as usize;
                let px = match (x, y) {
                    (0, _) => [0, 0, 0, 255],     // black colorkey
                    (1, _) => [255, 0, 255, 255], // magenta colorkey
                    _ => [200, 40, 20, 255],      // opaque red
                };
                src_rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }
        let src = Texture {
            width: 4,
            height: 2,
            rgba: src_rgba,
        };

        let mut dst = vec![0u8; 8 * 4 * 4];
        for px in dst.as_chunks_mut::<4>().0 {
            *px = [10, 20, 30, 255];
        }

        // Blit full 4x2 into [0, 0, 8, 4] with colorkey_black=true and 0.5 alpha.
        blit_texture_region(&mut dst, 8, 4, &src, [0, 0, 4, 2], [0, 0, 8, 4], true, 0.5);

        // Far left pixel (x=0, y=1) sampled from colorkey black -> untouched background.
        let bg_idx = (8 * 4) as usize;
        assert_eq!(&dst[bg_idx..bg_idx + 4], &[10, 20, 30, 255]);

        // Far right pixel (x=7, y=1) sampled from opaque red at 0.5 alpha -> blended.
        let fg_idx = ((8 + 7) * 4) as usize;
        assert_eq!(dst[fg_idx], 105); // (200 * 0.5 + 10 * 0.5)
        assert_eq!(dst[fg_idx + 1], 30); // (40 * 0.5 + 20 * 0.5)
        assert_eq!(dst[fg_idx + 2], 25); // (20 * 0.5 + 30 * 0.5)
    }

    #[test]
    fn blit_rotated_map_disc_masks_circle_and_rotates_uv() {
        // 4x4 quadrant map:
        // top-left = red, top-right = green, bottom-left = blue, bottom-right = yellow.
        let mut map_rgba = vec![0u8; 4 * 4 * 4];
        for y in 0..4 {
            for x in 0..4 {
                let idx = ((y * 4 + x) * 4) as usize;
                let px = match (x < 2, y < 2) {
                    (true, true) => [255, 0, 0, 255],
                    (false, true) => [0, 255, 0, 255],
                    (true, false) => [0, 0, 255, 255],
                    (false, false) => [255, 255, 0, 255],
                };
                map_rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }
        let map = Texture {
            width: 4,
            height: 4,
            rgba: map_rgba,
        };

        let size = 21u32;
        let mut dst = vec![0u8; (size * size * 4) as usize];
        // Rotate by +90 degrees (PI/2): screen +X (nx>0, ny=0) maps to +V (ry>0, rx=0),
        // screen -Y (nx=0, ny<0) maps to +U (rx>0, ry=0).
        blit_rotated_map_disc(
            &mut dst,
            size,
            size,
            &map,
            10,
            10,
            8,
            0.5,
            0.5,
            0.5,
            std::f32::consts::FRAC_PI_2,
            1.0,
        );

        // Corner (0, 0) is outside radius 8 -> remains transparent black.
        assert_eq!(&dst[0..4], &[0, 0, 0, 0]);

        // Top-right of disc: dx=+4, dy=-4 => nx=+0.5, ny=-0.5.
        // Rotated +90 deg: rx = -ny = +0.5, ry = nx = +0.5 => (u, v) = (0.75, 0.75) => yellow!
        let idx = ((6 * size + 14) * 4) as usize;
        assert!(
            dst[idx] > 200 && dst[idx + 1] > 200 && dst[idx + 2] < 50 && dst[idx + 3] == 255,
            "expected yellow rotated quadrant pixel, got {:?}",
            &dst[idx..idx + 4]
        );
    }

    fn make_uncompressed_tga_32(width: u16, height: u16, bgra: [u8; 4]) -> Vec<u8> {
        let mut bytes = vec![0u8; 18 + (width as usize) * (height as usize) * 4];
        bytes[2] = 2; // uncompressed true-color
        bytes[12..14].copy_from_slice(&width.to_le_bytes());
        bytes[14..16].copy_from_slice(&height.to_le_bytes());
        bytes[16] = 32; // 32 bpp
        bytes[17] = 0x20; // top-down origin
        for px in bytes[18..].as_chunks_mut::<4>().0 {
            *px = bgra;
        }
        bytes
    }

    #[test]
    fn load_optional_mph_tachometers_and_fuel_warning_when_present_or_absent() {
        let root =
            std::env::temp_dir().join(format!("lhr_hud_assets_mph_fuel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("maps")).unwrap();

        // When absent, optional MPH & low-fuel textures stay None cleanly.
        let empty_inst = Installation::open(&root).unwrap();
        let empty_assets = MafiaHudAssets::load(&empty_inst);
        assert!(empty_assets.tachometer_day_mph.is_none());
        assert!(empty_assets.tachometer_night_mph.is_none());
        assert!(empty_assets.fuel_warning.is_none());

        // When present, all three optional TGAs decode into MafiaHudAssets.
        std::fs::write(
            root.join("maps/2intmph.tga"),
            make_uncompressed_tga_32(8, 8, [10, 20, 210, 255]),
        )
        .unwrap();
        std::fs::write(
            root.join("maps/2intnocmph.tga"),
            make_uncompressed_tga_32(8, 8, [30, 180, 40, 255]),
        )
        .unwrap();
        std::fs::write(
            root.join("maps/2intbenal.tga"),
            make_uncompressed_tga_32(16, 16, [20, 30, 240, 255]),
        )
        .unwrap();

        let inst = Installation::open(&root).unwrap();
        let loaded = MafiaHudAssets::load(&inst);
        let day_mph = loaded
            .tachometer_day_mph
            .as_ref()
            .expect("maps/2intmph.tga should load");
        assert_eq!((day_mph.width, day_mph.height), (8, 8));
        assert_eq!(&day_mph.rgba[..4], &[210, 20, 10, 255]);

        let night_mph = loaded
            .tachometer_night_mph
            .as_ref()
            .expect("maps/2intnocmph.tga should load");
        assert_eq!((night_mph.width, night_mph.height), (8, 8));
        assert_eq!(&night_mph.rgba[..4], &[40, 180, 30, 255]);

        let fuel_warn = loaded
            .fuel_warning
            .as_ref()
            .expect("maps/2intbenal.tga should load");
        assert_eq!((fuel_warn.width, fuel_warn.height), (16, 16));
        assert_eq!(&fuel_warn.rgba[..4], &[240, 30, 20, 255]);

        let _ = std::fs::remove_dir_all(&root);
    }
}
