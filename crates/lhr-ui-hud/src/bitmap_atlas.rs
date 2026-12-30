//! Canonical 5x7 ASCII bitmap font with Czech/Latin-1 diacritic folding and
//! GPU texture-atlas bakers shared by `lhr-ui-hud` and `lhr-engine`.
#![forbid(unsafe_code)]

use std::sync::Arc;

/// Dimensions of the built-in 5x7 ASCII fallback font atlas (`16x6` cells of `8x10` px).
pub const FALLBACK_FONT_ATLAS_WIDTH: u32 = 128;
pub const FALLBACK_FONT_ATLAS_HEIGHT: u32 = 64;
pub const FALLBACK_CELL_COLS: u32 = 16;
pub const FALLBACK_CELL_W: u32 = 8;
pub const FALLBACK_CELL_H: u32 = 10;
pub const FALLBACK_GLYPH_PAD_X: u32 = 1;
pub const FALLBACK_GLYPH_PAD_Y: u32 = 1;
pub const FALLBACK_GLYPH_W: u32 = 5;
pub const FALLBACK_GLYPH_H: u32 = 7;

/// Validate `src` dimensions (`1..=8192`) and return its exact `width * height * 4` RGBA slice.
pub fn validate_rgba_slice(src: &lhr_assets::Texture) -> Option<&[u8]> {
    if src.width == 0 || src.height == 0 || src.width > 8192 || src.height > 8192 {
        return None;
    }
    let required = (src.width as usize)
        .checked_mul(src.height as usize)?
        .checked_mul(4)?;
    src.rgba.get(..required)
}

/// Convert a source texture into an immutable GPU texture preserving its RGBA bytes.
pub fn bake_alpha_texture(src: &lhr_assets::Texture) -> Option<Arc<lhr_render::Texture>> {
    let pixels = validate_rgba_slice(src)?;
    Some(Arc::new(lhr_render::Texture {
        width: src.width,
        height: src.height,
        rgba: pixels.to_vec(),
        repeat: [false, false],
    }))
}

/// Convert a bitmap font atlas into a white-RGB + preserved-alpha GPU mask
/// (`[255, 255, 255, src_a]`) ready for vertex-color tinting.
pub fn bake_font_alpha_mask_texture(src: &lhr_assets::Texture) -> Option<Arc<lhr_render::Texture>> {
    let pixels = validate_rgba_slice(src)?;
    let mut rgba = Vec::with_capacity(pixels.len());
    for px in pixels.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[255, 255, 255, px[3]]);
    }
    Some(Arc::new(lhr_render::Texture {
        width: src.width,
        height: src.height,
        rgba,
        repeat: [false, false],
    }))
}

/// Mafia 1 `ITC_COLORKEY` pixel classifier (matches `mafia_hud_assets::is_colorkey_pixel`):
/// near-black `(r,g,b <= 8)` or classic magenta `(r >= 245, g <= 10, b >= 245)`.
#[inline]
pub fn is_colorkey_pixel(rgba: [u8; 4]) -> bool {
    let [r, g, b, _] = rgba;
    (r <= 8 && g <= 8 && b <= 8) || (r >= 245 && g <= 10 && b >= 245)
}

/// Convert a color-keyed HUD/menu texture (`ITC_COLORKEY`) into an immutable GPU
/// texture with `uniform_zero_alpha` recovery and a 1-pass transparent-neighbor
/// RGB bleed to eliminate dark or magenta fringes under GPU bilinear filtering.
pub fn bake_colorkey_texture(src: &lhr_assets::Texture) -> Option<Arc<lhr_render::Texture>> {
    let pixels = validate_rgba_slice(src)?;
    let w = src.width;
    let h = src.height;
    let pixel_chunks = pixels.as_chunks::<4>().0;
    let uniform_zero_alpha = pixel_chunks.iter().all(|px| px[3] == 0);

    // Pass 1: resolve colorkey alpha (including `uniform_zero_alpha` 32-bit TGAs).
    let mut pass1 = Vec::with_capacity(pixels.len());
    for &p in pixel_chunks {
        let a = if is_colorkey_pixel(p) {
            0
        } else if uniform_zero_alpha {
            255
        } else {
            p[3]
        };
        pass1.extend_from_slice(&[p[0], p[1], p[2], a]);
    }

    // Pass 2: 1-pass transparent-neighbor RGB bleed to eliminate dark/magenta
    // halos around colorkey edges under GPU bilinear filtering.
    let mut out = pass1.clone();
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let idx = ((y * w + x) as usize) * 4;
            if pass1[idx + 3] != 0 {
                continue;
            }
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut sum_r = 0u64;
            let mut sum_g = 0u64;
            let mut sum_b = 0u64;
            let mut sum_w = 0u64;
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    if nx == x && ny == y {
                        continue;
                    }
                    let n_idx = ((ny * w + nx) as usize) * 4;
                    let na = u64::from(pass1[n_idx + 3]);
                    if na > 0 {
                        sum_r += u64::from(pass1[n_idx]) * na;
                        sum_g += u64::from(pass1[n_idx + 1]) * na;
                        sum_b += u64::from(pass1[n_idx + 2]) * na;
                        sum_w += na;
                    }
                }
            }
            if let Some(nz_w) = std::num::NonZeroU64::new(sum_w) {
                let half = sum_w / 2;
                out[idx] = ((sum_r + half) / nz_w).min(255) as u8;
                out[idx + 1] = ((sum_g + half) / nz_w).min(255) as u8;
                out[idx + 2] = ((sum_b + half) / nz_w).min(255) as u8;
            }
        }
    }

    Some(Arc::new(lhr_render::Texture {
        width: w,
        height: h,
        rgba: out,
        repeat: [false, false],
    }))
}

/// Fold Latin-1, Czech, Slovak, Polish, and Central/Western European accented
/// characters and typographic punctuation into uppercase ASCII for the built-in
/// 5x7 bitmap font (e.g., `á->A`, `č->C`, `ď->D`, `é/ě->E`, `í->I`, `ň->N`,
/// `ó->O`, `ř->R`, `š->S`, `ť->T`, `ú/ů->U`, `ý->Y`, `ž->Z`).
pub fn fold_czech_char(ch: char) -> char {
    match ch {
        'a' | 'A' | 'á' | 'Á' | 'à' | 'À' | 'â' | 'Â' | 'ä' | 'Ä' | 'ã' | 'Ã' | 'å' | 'Å' | 'ă'
        | 'Ă' | 'ą' | 'Ą' | 'ā' | 'Ā' => 'A',
        'c' | 'C' | 'č' | 'Č' | 'ć' | 'Ć' | 'ç' | 'Ç' | 'ĉ' | 'Ĉ' => 'C',
        'd' | 'D' | 'ď' | 'Ď' | 'đ' | 'Đ' => 'D',
        'e' | 'E' | 'é' | 'É' | 'ě' | 'Ě' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' | 'ę' | 'Ę' | 'ē'
        | 'Ē' => 'E',
        'g' | 'G' | 'ğ' | 'Ğ' | 'ĝ' | 'Ĝ' => 'G',
        'i' | 'I' | 'í' | 'Í' | 'ì' | 'Ì' | 'î' | 'Î' | 'ï' | 'Ï' | 'ī' | 'Ī' | 'į' | 'Į' => {
            'I'
        }
        'l' | 'L' | 'ł' | 'Ł' | 'ľ' | 'Ľ' | 'ĺ' | 'Ĺ' => 'L',
        'n' | 'N' | 'ň' | 'Ň' | 'ń' | 'Ń' | 'ñ' | 'Ñ' => 'N',
        'o' | 'O' | 'ó' | 'Ó' | 'ò' | 'Ò' | 'ô' | 'Ô' | 'ö' | 'Ö' | 'õ' | 'Õ' | 'ő' | 'Ő' | 'ø'
        | 'Ø' => 'O',
        'r' | 'R' | 'ř' | 'Ř' | 'ŕ' | 'Ŕ' => 'R',
        's' | 'S' | 'š' | 'Š' | 'ś' | 'Ś' | 'ş' | 'Ş' | 'ș' | 'Ș' | 'ß' => 'S',
        't' | 'T' | 'ť' | 'Ť' | 'ţ' | 'Ţ' | 'ț' | 'Ț' => 'T',
        'u' | 'U' | 'ú' | 'Ú' | 'ů' | 'Ů' | 'ù' | 'Ù' | 'û' | 'Û' | 'ü' | 'Ü' | 'ű' | 'Ű' | 'ū'
        | 'Ū' => 'U',
        'y' | 'Y' | 'ý' | 'Ý' | 'ÿ' | 'Ÿ' => 'Y',
        'z' | 'Z' | 'ž' | 'Ž' | 'ź' | 'Ź' | 'ż' | 'Ż' => 'Z',
        '–' | '—' | '−' => '-',
        '→' => '>',
        '’' | '‘' => '\'',
        '„' | '“' | '”' => '"',
        other => other.to_ascii_uppercase(),
    }
}

/// 5x7 monochrome bitmap glyph for `ch` after folding diacritics via [`fold_czech_char`].
pub fn glyph_5x7(ch: char) -> [u8; 7] {
    match fold_czech_char(ch) {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
        '\'' => [
            0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '"' => [
            0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ';' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '>' => [
            0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000,
        ],
        '<' => [
            0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '$' => [
            0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100,
        ],
        '=' => [
            0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000,
        ],
        '*' => [
            0b00000, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0b00000,
        ],
        '\\' => [
            0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001,
        ],
        '`' => [
            0b01000, 0b00100, 0b00010, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        _ => [0; 7],
    }
}

/// Return the normalized UV rectangle `[u0, v0, u1, v1]` for `ch` inside the
/// `128x64` `fallback_font_5x7` atlas (`16x6` cells of `8x10` px, with each
/// `5x7` glyph placed at `(+1, +1)` inside its cell for clean bilinear padding).
pub fn fallback_glyph_uv(ch: char) -> Option<[f32; 4]> {
    let folded = fold_czech_char(ch);
    let code = folded as u32;
    if !(32..=127).contains(&code) {
        return None;
    }
    let idx = code - 32;
    let col = idx % FALLBACK_CELL_COLS;
    let row = idx / FALLBACK_CELL_COLS;
    let x0 = col * FALLBACK_CELL_W + FALLBACK_GLYPH_PAD_X;
    let y0 = row * FALLBACK_CELL_H + FALLBACK_GLYPH_PAD_Y;
    let x1 = x0 + FALLBACK_GLYPH_W;
    let y1 = y0 + FALLBACK_GLYPH_H;
    let inv_w = 1.0 / (FALLBACK_FONT_ATLAS_WIDTH as f32);
    let inv_h = 1.0 / (FALLBACK_FONT_ATLAS_HEIGHT as f32);
    Some([
        x0 as f32 * inv_w,
        y0 as f32 * inv_h,
        x1 as f32 * inv_w,
        y1 as f32 * inv_h,
    ])
}

/// Bake the built-in `128x64` RGBA8 5x7 ASCII fallback font atlas packing
/// ASCII `32..=127` into `16x6` cells of `8x10` px (white RGB `[255, 255, 255]`
/// + alpha `0` or `255` so bilinear filtering never blends toward black).
pub fn bake_fallback_font_5x7_atlas() -> lhr_render::Texture {
    let w = FALLBACK_FONT_ATLAS_WIDTH;
    let h = FALLBACK_FONT_ATLAS_HEIGHT;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[0] = 255;
        px[1] = 255;
        px[2] = 255;
        px[3] = 0;
    }

    for code in 32u8..=127u8 {
        let idx = u32::from(code - 32);
        let col = idx % FALLBACK_CELL_COLS;
        let row = idx / FALLBACK_CELL_COLS;
        let cell_x = col * FALLBACK_CELL_W + FALLBACK_GLYPH_PAD_X;
        let cell_y = row * FALLBACK_CELL_H + FALLBACK_GLYPH_PAD_Y;
        let bitmap = glyph_5x7(char::from(code));
        for (ry, &row_bits) in bitmap.iter().enumerate() {
            for cx in 0..FALLBACK_GLYPH_W {
                if (row_bits & (1 << (4 - cx))) != 0 {
                    let px_x = cell_x + cx;
                    let px_y = cell_y + ry as u32;
                    let offset = ((px_y * w + px_x) as usize) * 4;
                    rgba[offset + 3] = 255;
                }
            }
        }
    }

    lhr_render::Texture {
        width: w,
        height: h,
        rgba,
        repeat: [false, false],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_czech_char_maps_diacritics_and_punctuation() {
        for (input, expected) in [
            ('á', 'A'),
            ('č', 'C'),
            ('ď', 'D'),
            ('é', 'E'),
            ('ě', 'E'),
            ('í', 'I'),
            ('ň', 'N'),
            ('ó', 'O'),
            ('ř', 'R'),
            ('š', 'S'),
            ('ť', 'T'),
            ('ú', 'U'),
            ('ů', 'U'),
            ('ý', 'Y'),
            ('ž', 'Z'),
            ('—', '-'),
            ('→', '>'),
            ('’', '\''),
            ('„', '"'),
            ('`', '`'),
        ] {
            assert_eq!(fold_czech_char(input), expected, "input={input:?}");
        }
    }

    #[test]
    fn glyph_5x7_includes_superset_and_folds_diacritics() {
        assert_eq!(glyph_5x7('ř'), glyph_5x7('R'));
        assert_eq!(glyph_5x7('ě'), glyph_5x7('E'));
        for ch in ['=', '*', '\\', '`'] {
            assert!(
                glyph_5x7(ch).iter().any(|&row| row != 0),
                "expected non-empty 5x7 glyph for {ch:?}"
            );
        }
        assert_ne!(glyph_5x7('`'), glyph_5x7('\''));
        assert_ne!(glyph_5x7('\\'), glyph_5x7('/'));
    }

    #[test]
    fn fallback_atlas_and_uv_mapping() {
        let atlas = bake_fallback_font_5x7_atlas();
        assert_eq!(atlas.width, FALLBACK_FONT_ATLAS_WIDTH);
        assert_eq!(atlas.height, FALLBACK_FONT_ATLAS_HEIGHT);
        assert_eq!(atlas.repeat, [false, false]);
        assert!(atlas
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[0] == 255 && px[1] == 255 && px[2] == 255 && (px[3] == 0 || px[3] == 255)));

        assert_eq!(fallback_glyph_uv('á'), fallback_glyph_uv('A'));
        assert!(fallback_glyph_uv('\n').is_none());
        for ch in ['A', '=', '*', '\\', '`'] {
            assert!(fallback_glyph_uv(ch).is_some());
        }
    }

    #[test]
    fn texture_bakers_validate_and_transform_pixels() {
        let empty = lhr_assets::Texture {
            width: 0,
            height: 1,
            rgba: Vec::new(),
        };
        assert!(bake_alpha_texture(&empty).is_none());
        assert!(bake_font_alpha_mask_texture(&empty).is_none());
        assert!(bake_colorkey_texture(&empty).is_none());

        let font_src = lhr_assets::Texture {
            width: 2,
            height: 1,
            rgba: vec![10, 20, 30, 0, 40, 50, 60, 180],
        };
        let font_baked = bake_font_alpha_mask_texture(&font_src).expect("baked font");
        assert_eq!(font_baked.rgba, [255, 255, 255, 0, 255, 255, 255, 180]);

        let ck_src = lhr_assets::Texture {
            width: 3,
            height: 1,
            rgba: vec![0, 0, 0, 0, 220, 180, 60, 0, 255, 0, 255, 0],
        };
        assert!(is_colorkey_pixel([0, 0, 0, 255]));
        assert!(is_colorkey_pixel([255, 0, 255, 255]));
        assert!(!is_colorkey_pixel([220, 180, 60, 255]));
        let ck_baked = bake_colorkey_texture(&ck_src).expect("baked colorkey");
        assert_eq!(&ck_baked.rgba[0..4], &[220, 180, 60, 0]);
        assert_eq!(&ck_baked.rgba[4..8], &[220, 180, 60, 255]);
        assert_eq!(&ck_baked.rgba[8..12], &[220, 180, 60, 0]);
    }
}
