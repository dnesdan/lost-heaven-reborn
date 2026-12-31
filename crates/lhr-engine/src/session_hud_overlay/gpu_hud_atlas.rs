//! Pre-baked GPU HUD texture atlas cache and UV/glyph-layout helpers.
//!
//! Converts `MafiaHudAssets` textures and fonts into immutable
//! `Arc<lhr_render::Texture>` handles once at load time so GPU HUD draw calls
//! can reuse cached textures with zero per-frame pixel re-baking:
//! - Color-keyed HUD sprites (`1int.tga`, `2int*.tga`, `2intbenal.tga`,
//!   `2intauto*.tga`) bake `ITC_COLORKEY` cutouts + `uniform_zero_alpha`
//!   handling + a 1-pass transparent-neighbor RGB bleed to eliminate dark or
//!   magenta halos under GPU bilinear filtering.
//! - Alpha-preserved sprites (`1numbers.tga`, `0textura.tga`, `0mapar.bmp`,
//!   `radarclp.bmp`, `papir3.tga`, `papir5a.tga`) preserve source RGBA bytes.
//! - Bitmap fonts (`font0..2.tga`) bake white RGB + source alpha
//!   (`[255, 255, 255, src_a]`) matching `MafiaBitmapFont::draw_glyph` so GPU
//!   vertex-color tinting matches CPU text rendering identically.
//! - Built-in `white_1x1` and `128x64` `fallback_font_5x7` atlases are always
//!   available even when no retail `MafiaHudAssets` are loaded.

#![forbid(unsafe_code)]

use super::telemetry::PoliceAlertKind;
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
use lhr_ui_hud::bitmap_atlas::{
    bake_alpha_texture, bake_colorkey_texture, bake_fallback_font_5x7_atlas,
    bake_font_alpha_mask_texture, validate_rgba_slice,
};
pub use lhr_ui_hud::bitmap_atlas::{
    fallback_glyph_uv, is_colorkey_pixel, FALLBACK_FONT_ATLAS_HEIGHT, FALLBACK_FONT_ATLAS_WIDTH,
};
use std::fmt;
use std::sync::{Arc, Mutex, Weak};

struct CachedCutsceneOverlay {
    src_ptr: usize,
    src_weak: Weak<lhr_assets::Texture>,
    force_opaque: bool,
    converted: Arc<lhr_render::Texture>,
}

/// Pre-baked GPU textures for the 1930s Mafia HUD overlay.
#[derive(Clone)]
pub struct GpuHudAtlasCache {
    /// Solid white `1x1` texture (`[255, 255, 255, 255]`, `repeat: [false, false]`).
    pub white_1x1: Arc<lhr_render::Texture>,
    /// `128x64` RGBA8 atlas packing ASCII `32..=127` into `16x6` cells of `8x10` px
    /// using `glyph_5x7` (white RGB `[255, 255, 255]` + alpha `0` or `255`).
    pub fallback_font_5x7: Arc<lhr_render::Texture>,

    // Color-keyed with 1-pass transparent-neighbor RGB bleed + `uniform_zero_alpha`:
    pub int_hud: Option<Arc<lhr_render::Texture>>,
    pub tachometer_day: Option<Arc<lhr_render::Texture>>,
    pub tachometer_night: Option<Arc<lhr_render::Texture>>,
    pub tachometer_day_mph: Option<Arc<lhr_render::Texture>>,
    pub tachometer_night_mph: Option<Arc<lhr_render::Texture>>,
    pub fuel_warning: Option<Arc<lhr_render::Texture>>,
    pub icons_day: Option<Arc<lhr_render::Texture>>,
    pub icons_night: Option<Arc<lhr_render::Texture>>,

    // Alpha-preserved:
    pub numbers: Option<Arc<lhr_render::Texture>>,
    pub police_icons: Option<Arc<lhr_render::Texture>>,
    pub radar_clip: Option<Arc<lhr_render::Texture>>,
    pub city_map: Option<Arc<lhr_render::Texture>>,
    pub menu_paper: Option<Arc<lhr_render::Texture>>,
    pub menu_header: Option<Arc<lhr_render::Texture>>,

    // White-RGB + alpha-channel-preserved (`[255, 255, 255, src_a]`):
    pub font_hud: Option<Arc<lhr_render::Texture>>,
    pub font_menu: Option<Arc<lhr_render::Texture>>,
    pub font_title: Option<Arc<lhr_render::Texture>>,

    // Single-slot cache for the active `.rep` cutscene overlay texture so
    // `Arc::as_ptr` stays stable across frames and switching releases the old one.
    cutscene_overlay_cache: Arc<Mutex<Option<CachedCutsceneOverlay>>>,
}

impl fmt::Debug for GpuHudAtlasCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dims = |t: &Option<Arc<lhr_render::Texture>>| t.as_ref().map(|x| (x.width, x.height));
        f.debug_struct("GpuHudAtlasCache")
            .field("white_1x1", &(self.white_1x1.width, self.white_1x1.height))
            .field(
                "fallback_font_5x7",
                &(self.fallback_font_5x7.width, self.fallback_font_5x7.height),
            )
            .field("int_hud", &dims(&self.int_hud))
            .field("tachometer_day", &dims(&self.tachometer_day))
            .field("tachometer_night", &dims(&self.tachometer_night))
            .field("tachometer_day_mph", &dims(&self.tachometer_day_mph))
            .field("tachometer_night_mph", &dims(&self.tachometer_night_mph))
            .field("fuel_warning", &dims(&self.fuel_warning))
            .field("icons_day", &dims(&self.icons_day))
            .field("icons_night", &dims(&self.icons_night))
            .field("numbers", &dims(&self.numbers))
            .field("police_icons", &dims(&self.police_icons))
            .field("radar_clip", &dims(&self.radar_clip))
            .field("city_map", &dims(&self.city_map))
            .field("menu_paper", &dims(&self.menu_paper))
            .field("menu_header", &dims(&self.menu_header))
            .field("font_hud", &dims(&self.font_hud))
            .field("font_menu", &dims(&self.font_menu))
            .field("font_title", &dims(&self.font_title))
            .field(
                "cutscene_overlay_cached",
                &self
                    .cutscene_overlay_cache
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .as_ref()
                    .map(|c| (c.converted.width, c.converted.height, c.force_opaque)),
            )
            .finish()
    }
}

impl Default for GpuHudAtlasCache {
    fn default() -> Self {
        Self::from_assets(None)
    }
}

/// Positioned textured quad for a single glyph or combining diacritic mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionedGlyphQuad {
    /// Top-left screen pixel coordinate `[x, y]`.
    pub pos: [f32; 2],
    /// Pixel extent `[width, height]`.
    pub size: [f32; 2],
    /// Normalized texture UV rectangle `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
}

impl GpuHudAtlasCache {
    /// Build a GPU HUD texture atlas cache from optional loaded `MafiaHudAssets`.
    pub fn from_assets(assets: Option<&MafiaHudAssets>) -> Self {
        let white_1x1 = Arc::new(lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
            repeat: [false, false],
        });
        let fallback_font_5x7 = Arc::new(bake_fallback_font_5x7_atlas());

        Self {
            white_1x1,
            fallback_font_5x7,
            int_hud: assets
                .and_then(|a| a.int_hud.as_ref())
                .and_then(bake_colorkey_texture),
            tachometer_day: assets
                .and_then(|a| a.tachometer_day.as_ref())
                .and_then(bake_colorkey_texture),
            tachometer_night: assets
                .and_then(|a| a.tachometer_night.as_ref())
                .and_then(bake_colorkey_texture),
            tachometer_day_mph: assets
                .and_then(|a| a.tachometer_day_mph.as_ref())
                .and_then(bake_colorkey_texture),
            tachometer_night_mph: assets
                .and_then(|a| a.tachometer_night_mph.as_ref())
                .and_then(bake_colorkey_texture),
            fuel_warning: assets
                .and_then(|a| a.fuel_warning.as_ref())
                .and_then(bake_colorkey_texture),
            icons_day: assets
                .and_then(|a| a.icons_day.as_ref())
                .and_then(bake_colorkey_texture),
            icons_night: assets
                .and_then(|a| a.icons_night.as_ref())
                .and_then(bake_colorkey_texture),
            numbers: assets
                .and_then(|a| a.numbers.as_ref())
                .and_then(bake_alpha_texture),
            police_icons: assets
                .and_then(|a| a.police_icons.as_ref())
                .and_then(bake_alpha_texture),
            radar_clip: assets
                .and_then(|a| a.radar_clip.as_ref())
                .and_then(bake_alpha_texture),
            city_map: assets
                .and_then(|a| a.city_map.as_ref())
                .and_then(bake_alpha_texture),
            menu_paper: assets
                .and_then(|a| a.menu_paper.as_ref())
                .and_then(bake_alpha_texture),
            menu_header: assets
                .and_then(|a| a.menu_header.as_ref())
                .and_then(bake_alpha_texture),
            font_hud: assets
                .and_then(|a| a.font_hud.as_ref())
                .and_then(|f| bake_font_alpha_mask_texture(&f.atlas)),
            font_menu: assets
                .and_then(|a| a.font_menu.as_ref())
                .and_then(|f| bake_font_alpha_mask_texture(&f.atlas)),
            font_title: assets
                .and_then(|a| a.font_title.as_ref())
                .and_then(|f| bake_font_alpha_mask_texture(&f.atlas)),
            cutscene_overlay_cache: Arc::new(Mutex::new(None)),
        }
    }

    /// Return a cached GPU texture for the active `.rep` cutscene overlay `src`
    /// keyed by `(Arc::as_ptr(src) as usize, force_opaque)` with a `Weak` source
    /// guard against pointer reuse. Switching overlays replaces the single slot,
    /// immediately releasing the previous converted texture with zero leaks.
    pub fn get_or_convert_cutscene_overlay(
        &self,
        src: &Arc<lhr_assets::Texture>,
        force_opaque: bool,
    ) -> Option<Arc<lhr_render::Texture>> {
        let src_ptr = Arc::as_ptr(src) as usize;
        {
            let guard = self
                .cutscene_overlay_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(entry) = guard.as_ref() {
                if entry.src_ptr == src_ptr
                    && entry.force_opaque == force_opaque
                    && entry
                        .src_weak
                        .upgrade()
                        .is_some_and(|alive| Arc::ptr_eq(&alive, src))
                {
                    return Some(Arc::clone(&entry.converted));
                }
            }
        }
        let converted = convert_cutscene_overlay_texture(src, force_opaque)?;
        let mut guard = self
            .cutscene_overlay_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(CachedCutsceneOverlay {
            src_ptr,
            src_weak: Arc::downgrade(src),
            force_opaque,
            converted: Arc::clone(&converted),
        });
        Some(converted)
    }

    /// Release any cached cutscene overlay texture when no overlay is active.
    pub fn clear_cutscene_overlay_cache(&self) {
        let mut guard = self
            .cutscene_overlay_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = None;
    }

    /// Select the best available baked speedometer texture (`2int*.tga`) for the
    /// current day/night lighting and KM/H vs MPH unit setting, returning
    /// `(texture, using_mph_dial)` matching `widgets_speedometer::select_speedometer_dial`.
    pub fn select_speedometer_dial(
        &self,
        is_night_mission: bool,
        speedometer_mph: bool,
    ) -> Option<(&Arc<lhr_render::Texture>, bool)> {
        match (is_night_mission, speedometer_mph) {
            (true, true) => self
                .tachometer_night_mph
                .as_ref()
                .map(|t| (t, true))
                .or_else(|| self.tachometer_day_mph.as_ref().map(|t| (t, true)))
                .or_else(|| self.tachometer_night.as_ref().map(|t| (t, false)))
                .or_else(|| self.tachometer_day.as_ref().map(|t| (t, false))),
            (false, true) => self
                .tachometer_day_mph
                .as_ref()
                .map(|t| (t, true))
                .or_else(|| self.tachometer_night_mph.as_ref().map(|t| (t, true)))
                .or_else(|| self.tachometer_day.as_ref().map(|t| (t, false)))
                .or_else(|| self.tachometer_night.as_ref().map(|t| (t, false))),
            (true, false) => self
                .tachometer_night
                .as_ref()
                .map(|t| (t, false))
                .or_else(|| self.tachometer_day.as_ref().map(|t| (t, false)))
                .or_else(|| self.tachometer_night_mph.as_ref().map(|t| (t, true)))
                .or_else(|| self.tachometer_day_mph.as_ref().map(|t| (t, true))),
            (false, false) => self
                .tachometer_day
                .as_ref()
                .map(|t| (t, false))
                .or_else(|| self.tachometer_night.as_ref().map(|t| (t, false)))
                .or_else(|| self.tachometer_day_mph.as_ref().map(|t| (t, true)))
                .or_else(|| self.tachometer_night_mph.as_ref().map(|t| (t, true))),
        }
    }

    /// Select the best available baked compass dial texture (`2int*.tga`) for
    /// day/night lighting, matching `widgets_radar::select_compass_dial`.
    pub fn select_compass_dial(&self, is_night_mission: bool) -> Option<&Arc<lhr_render::Texture>> {
        if is_night_mission {
            self.tachometer_night
                .as_ref()
                .or(self.tachometer_day.as_ref())
                .or(self.tachometer_night_mph.as_ref())
                .or(self.tachometer_day_mph.as_ref())
        } else {
            self.tachometer_day
                .as_ref()
                .or(self.tachometer_night.as_ref())
                .or(self.tachometer_day_mph.as_ref())
                .or(self.tachometer_night_mph.as_ref())
        }
    }

    /// Select the best available baked transmission icon texture
    /// (`2intauto.tga` / `2intauton.tga`) for day/night lighting.
    pub fn select_transmission_icons(
        &self,
        is_night_mission: bool,
    ) -> Option<&Arc<lhr_render::Texture>> {
        if is_night_mission {
            self.icons_night.as_ref().or(self.icons_day.as_ref())
        } else {
            self.icons_day.as_ref().or(self.icons_night.as_ref())
        }
    }

    /// Select the baked HUD font atlas texture matching `bitmap_font::hud_font`.
    pub fn hud_font_texture(&self) -> Option<&Arc<lhr_render::Texture>> {
        self.font_hud.as_ref().or(self.font_menu.as_ref())
    }

    /// Select the baked menu font atlas texture matching `bitmap_font::menu_font`.
    pub fn menu_font_texture(&self) -> Option<&Arc<lhr_render::Texture>> {
        self.font_menu.as_ref().or(self.font_hud.as_ref())
    }

    /// Select the baked title font atlas texture matching `bitmap_font::title_font`.
    pub fn title_font_texture(&self) -> Option<&Arc<lhr_render::Texture>> {
        self.font_title
            .as_ref()
            .or(self.font_menu.as_ref())
            .or(self.font_hud.as_ref())
    }

    /// Return the normalized UV rectangle `[u0, v0, u1, v1]` for `ch` inside
    /// [`Self::fallback_font_5x7`], folding Czech/Latin-1 diacritics via
    /// [`super::bitmap_font::fold_hud_char`]. Returns `None` for control or unmapped non-ASCII chars.
    pub fn fallback_glyph_uv(ch: char) -> Option<[f32; 4]> {
        fallback_glyph_uv(ch)
    }
}

/// Convert a texel rectangle `[sx, sy, sw, sh]` in a `(tex_w, tex_h)` atlas
/// into normalized `[u0, v0, u1, v1]` UV coordinates.
#[inline]
pub fn pixel_rect_to_uv(tex_w: u32, tex_h: u32, rect: [u32; 4]) -> [f32; 4] {
    if tex_w == 0 || tex_h == 0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let inv_w = 1.0 / (tex_w as f32);
    let inv_h = 1.0 / (tex_h as f32);
    let [sx, sy, sw, sh] = rect;
    let u0 = (sx as f32 * inv_w).clamp(0.0, 1.0);
    let v0 = (sy as f32 * inv_h).clamp(0.0, 1.0);
    let u1 = (sx.saturating_add(sw) as f32 * inv_w).clamp(u0, 1.0);
    let v1 = (sy.saturating_add(sh) as f32 * inv_h).clamp(v0, 1.0);
    [u0, v0, u1, v1]
}

/// Normalized UV rect `[u0, v0, u1, v1]` for Tommy's health plate in `1int.tga`
/// (`u = 0..204/256, v = 73/256..96/256`; matches `widgets_combat::int_hud_health_src_rect`).
pub fn int_hud_health_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    let rect = if tex.width >= 64 && tex.height >= 256 {
        let sy = (tex.height as f32 * (73.0 / 256.0)).round() as u32;
        let sw = (tex.width as f32 * (204.0 / 256.0)).round().max(1.0) as u32;
        let sh = (tex.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(tex.height.saturating_sub(1)),
            sw.min(tex.width),
            sh.min(tex.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, tex.width, tex.height]
    };
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the weapon/ammo plate in `1int.tga`
/// (`u = 0..252/256, v = 1/256..24/256`; matches `widgets_combat::int_hud_ammo_src_rect`).
pub fn int_hud_ammo_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    let rect = if tex.width >= 64 && tex.height >= 256 {
        let sy = (tex.height as f32 * (1.0 / 256.0)).round() as u32;
        let sw = (tex.width as f32 * (252.0 / 256.0)).round().max(1.0) as u32;
        let sh = (tex.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(tex.height.saturating_sub(1)),
            sw.min(tex.width),
            sh.min(tex.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, tex.width, tex.height]
    };
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the car damage bar background
/// (`is_fill = false`, row 2) or active fill (`is_fill = true`, row 1) in `1int.tga`
/// (matches `widgets_speedometer::draw_car_damage_bar`).
pub fn int_hud_car_damage_uv(tex: &lhr_render::Texture, is_fill: bool, fraction: f32) -> [f32; 4] {
    let frac = if is_fill {
        if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        }
    } else {
        1.0
    };
    if tex.width >= 64 && tex.height >= 256 {
        let strip = tex.width as f32 * (63.0 / 64.0);
        let rows = tex.height as f32 * (24.0 / 256.0);
        let row = if is_fill { 1.0 } else { 2.0 };
        let rect = [
            0,
            (row * rows).round() as u32,
            (strip * frac).round() as u32,
            rows.round() as u32,
        ];
        pixel_rect_to_uv(tex.width, tex.height, rect)
    } else {
        [0.0, 0.0, frac, 1.0]
    }
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the main speedometer face in `2int*.tga`
/// (`[95, 2, 160, 160]` on `256x256` retail atlases; matches `widgets_speedometer::draw_speedometer_dial`).
pub fn speedometer_dial_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    let rect = if tex.width >= 256 && tex.height >= 256 {
        [95, 2, 160, 160]
    } else {
        [0, 0, tex.width, tex.height]
    };
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the dedicated 50x50 compass dial in `2int*.tga`
/// (`u = 187..255/256, v = 172..241/256`; matches `widgets_radar::compass_dial_src_rect`).
pub fn compass_dial_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    let rect = if tex.width >= 256 && tex.height >= 256 {
        let sx = (tex.width as f32 * (187.0 / 256.0)).round() as u32;
        let sy = (tex.height as f32 * (172.0 / 256.0)).round() as u32;
        let ex = (tex.width as f32 * (255.0 / 256.0)).round() as u32;
        let ey = (tex.height as f32 * (241.0 / 256.0)).round() as u32;
        let sx = sx.min(tex.width.saturating_sub(1));
        let sy = sy.min(tex.height.saturating_sub(1));
        let sw = ex.saturating_sub(sx).max(1).min(tex.width - sx);
        let sh = ey.saturating_sub(sy).max(1).min(tex.height - sy);
        [sx, sy, sw, sh]
    } else {
        [0, 0, tex.width, tex.height]
    };
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for decimal digit `digit % 10` in `1numbers.tga`
/// (`[d * 11, 0, 11, 16]` on retail atlases; matches `widgets_combat::draw_health_card`).
pub fn numbers_digit_uv(tex: &lhr_render::Texture, digit: u8) -> [f32; 4] {
    let d = u32::from(digit % 10);
    let rect = if tex.width >= 110 && tex.height >= 16 {
        [d * 11, 0, 11, 16]
    } else {
        let cell_w = (tex.width / 10).max(1);
        [
            (d * cell_w).min(tex.width.saturating_sub(1)),
            0,
            cell_w,
            tex.height.max(1),
        ]
    };
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the `/` ammo slash glyph in `1numbers.tga`
/// (`u = 220/256..242/256, v = 0..254/256` -> `[110, 0, 11, 16]` on retail `128x16`,
/// matching `G_IndicatorsClass::_PridejAmmo`, `g_indicators.cpp:740`).
pub fn numbers_slash_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    if tex.width >= 121 && tex.height >= 16 {
        [220.0 / 256.0, 0.0, 242.0 / 256.0, 254.0 / 256.0]
    } else if tex.width >= 11 {
        let cell_w = (tex.width / 11).max(1);
        pixel_rect_to_uv(
            tex.width,
            tex.height,
            [
                (10 * cell_w).min(tex.width.saturating_sub(1)),
                0,
                cell_w,
                tex.height.max(1),
            ],
        )
    } else {
        [0.0, 0.0, 1.0, 1.0]
    }
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the `INDF_PROGRESS` bar frame in `0textura.tga`
/// (`u = 0..254/256, v = 239/256..255/256`, matching `g_indicators.cpp:2350-2374`).
pub fn police_progress_frame_uv(tex: &lhr_render::Texture) -> [f32; 4] {
    if tex.width >= 128 && tex.height >= 256 {
        [0.0, 239.0 / 256.0, 254.0 / 256.0, 255.0 / 256.0]
    } else {
        [0.0, 0.0, 1.0, 1.0]
    }
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the `INDF_PROGRESS` bar fill in `0textura.tga`
/// (`u = 0..(fill_frac * 127/128), v = 222/256..238/256` where `fill_frac = progress * 0.95 + 0.03`,
/// matching `g_indicators.cpp:2376-2409`).
pub fn police_progress_fill_uv(tex: &lhr_render::Texture, progress: f32) -> [f32; 4] {
    let clamped = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill_frac = (clamped * 0.95 + 0.03).clamp(0.0, 1.0);
    if tex.width >= 128 && tex.height >= 256 {
        [
            0.0,
            222.0 / 256.0,
            (fill_frac * 127.0) / 128.0,
            238.0 / 256.0,
        ]
    } else {
        [0.0, 0.0, fill_frac, 1.0]
    }
}

/// Pixel rect `[sx, sy, sw, sh]` for the active police alert symbol in `0textura.tga`
/// (Ticket / Handcuffs / Colt 1911; matches `widgets_combat::police_icon_src_rect`).
fn police_icon_pixel_rect(
    tex: &lhr_render::Texture,
    alert: PoliceAlertKind,
    police_tier: u8,
) -> [u32; 4] {
    if tex.width < 128 || tex.height < 256 {
        return [0, 0, tex.width, tex.height];
    }
    let (u0, v0, u1, v1) = if police_tier >= 3 {
        (0.0_f32, 61.0 / 256.0, 128.0 / 256.0, 132.0 / 256.0)
    } else if police_tier == 2 || alert == PoliceAlertKind::Wanted {
        (0.0_f32, 0.0_f32, 234.0 / 256.0, 59.0 / 256.0)
    } else {
        (48.0 / 256.0, 149.0 / 256.0, 206.0 / 256.0, 219.0 / 256.0)
    };
    let w = tex.width as f32;
    let h = tex.height as f32;
    let sx = (u0 * w).round() as u32;
    let sy = (v0 * h).round() as u32;
    let ex = (u1 * w).round() as u32;
    let ey = (v1 * h).round() as u32;
    let sw = ex
        .saturating_sub(sx)
        .max(1)
        .min(tex.width.saturating_sub(sx));
    let sh = ey
        .saturating_sub(sy)
        .max(1)
        .min(tex.height.saturating_sub(sy));
    [sx, sy, sw, sh]
}

/// Normalized UV rect `[u0, v0, u1, v1]` for the active police alert symbol in `0textura.tga`
/// (Ticket / Handcuffs / Gun; matches `widgets_combat::police_icon_src_rect`).
pub fn police_icon_uv(
    tex: &lhr_render::Texture,
    alert: PoliceAlertKind,
    police_tier: u8,
) -> [f32; 4] {
    let rect = police_icon_pixel_rect(tex, alert, police_tier);
    pixel_rect_to_uv(tex.width, tex.height, rect)
}

/// Aspect ratio (`width / height`, clamped to `[0.5, 2.2]`) of the selected
/// `0textura.tga` police alert symbol, matching `widgets_combat::draw_police_alert_badge`.
pub fn police_icon_aspect(
    tex: &lhr_render::Texture,
    alert: PoliceAlertKind,
    police_tier: u8,
) -> f32 {
    let rect = police_icon_pixel_rect(tex, alert, police_tier);
    (rect[2] as f32 / rect[3].max(1) as f32).clamp(0.5, 2.2)
}

/// Normalized UV rect `[u0, v0, u1, v1]` for a single `MafiaBitmapFont` glyph slot.
pub fn mafia_font_glyph_uv(font: &MafiaBitmapFont, glyph_index: usize) -> Option<[f32; 4]> {
    if font.metrics.uv_height <= 0.0 || !font.metrics.uv_height.is_finite() {
        return None;
    }
    let glyph = font.metrics.glyphs.get(glyph_index)?;
    if glyph.width < 0.001 {
        return None;
    }
    Some([
        glyph.u_left,
        glyph.v_top,
        glyph.u_right,
        glyph.v_top + font.metrics.uv_height,
    ])
}

/// Drop-shadow pixel offset matching `MafiaBitmapFont::draw_text_rgba8`.
#[inline]
pub fn mafia_font_shadow_offset(line_height_px: f32) -> f32 {
    (line_height_px * 0.06).clamp(1.0, 2.0)
}

/// Lay out textured quads for `text` using a retail `MafiaBitmapFont`,
/// reproducing `MafiaBitmapFont::draw_encoded_pass` verbatim — including
/// Windows-1250 Czech encoding, combining accent marks (`(packed >> 8) & 0x7f`),
/// and the `0x8000` capital-letter accent vertical lift (`h * 0.12`).
pub fn layout_mafia_font_glyphs(
    font: &MafiaBitmapFont,
    origin_x: f32,
    origin_y: f32,
    line_height_px: f32,
    text: &str,
    out: &mut Vec<PositionedGlyphQuad>,
) {
    if text.is_empty()
        || !origin_x.is_finite()
        || !origin_y.is_finite()
        || !line_height_px.is_finite()
        || line_height_px <= 0.0
        || !font.metrics.uv_height.is_finite()
        || font.metrics.uv_height <= 0.0
    {
        return;
    }
    let h = line_height_px * font.metrics.height_scale;
    if !h.is_finite() || h <= 0.0 {
        return;
    }
    let tracking = h * font.metrics.tracking;
    let baseline_y = font.metrics.baseline * h;
    let encoded = MafiaBitmapFont::encode_utf8_to_cp1250(text);
    let mut cursor_x = origin_x;
    let mut cursor_y = origin_y;

    for &byte in &encoded {
        if byte == b'\n' {
            cursor_x = origin_x;
            cursor_y += line_height_px;
            continue;
        }
        let packed = font.language_map[byte as usize];
        let base_idx = (packed & 0xff) as usize;
        let Some(&base) = font.metrics.glyphs.get(base_idx) else {
            cursor_x += h * font.metrics.width_scale * 0.3;
            continue;
        };
        if base.width >= 0.001 {
            let gw = h * font.metrics.width_scale * base.width;
            if gw > 0.0 {
                out.push(PositionedGlyphQuad {
                    pos: [cursor_x, cursor_y + baseline_y],
                    size: [gw, h],
                    uv: [
                        base.u_left,
                        base.v_top,
                        base.u_right,
                        base.v_top + font.metrics.uv_height,
                    ],
                });
            }
        }
        let accent_idx = ((packed >> 8) & 0x7f) as usize;
        if accent_idx != 0 {
            if let Some(&mark) = font.metrics.glyphs.get(accent_idx) {
                if mark.width >= 0.001 {
                    let mw = h * font.metrics.width_scale * mark.width;
                    if mw > 0.0 {
                        let accent_x = cursor_x
                            + h * font.metrics.width_scale * (base.width - mark.width) * 0.5;
                        let lift = if packed & 0x8000 != 0 && base.width >= 0.001 {
                            h * 0.12
                        } else {
                            0.0
                        };
                        out.push(PositionedGlyphQuad {
                            pos: [accent_x, cursor_y + baseline_y - lift],
                            size: [mw, h],
                            uv: [
                                mark.u_left,
                                mark.v_top,
                                mark.u_right,
                                mark.v_top + font.metrics.uv_height,
                            ],
                        });
                    }
                }
            }
        }
        cursor_x += if base.width < 0.001 {
            h * font.metrics.width_scale * 0.3
        } else {
            h * font.metrics.width_scale * base.width - tracking
        };
    }
}

/// Lay out textured quads for `text` using the built-in `5x7` fallback font
/// atlas (`GpuHudAtlasCache::fallback_font_5x7`), matching `Canvas::draw_text`.
pub fn layout_fallback_text_glyphs(
    origin_x: f32,
    origin_y: f32,
    pixel_scale: i32,
    text: &str,
    out: &mut Vec<PositionedGlyphQuad>,
) {
    if text.is_empty() || !origin_x.is_finite() || !origin_y.is_finite() {
        return;
    }
    let s = pixel_scale.max(1) as f32;
    let advance = 6.0 * s;
    let line_step = 9.0 * s;
    let glyph_w = 5.0 * s;
    let glyph_h = 7.0 * s;
    let mut cursor_x = origin_x;
    let mut cursor_y = origin_y;

    for ch in text.chars() {
        if ch == '\n' {
            cursor_x = origin_x;
            cursor_y += line_step;
            continue;
        }
        if ch != ' ' {
            if let Some(uv) = fallback_glyph_uv(ch) {
                out.push(PositionedGlyphQuad {
                    pos: [cursor_x, cursor_y],
                    size: [glyph_w, glyph_h],
                    uv,
                });
            }
        }
        cursor_x += advance;
    }
}

fn convert_cutscene_overlay_texture(
    src: &lhr_assets::Texture,
    force_opaque: bool,
) -> Option<Arc<lhr_render::Texture>> {
    let slice = validate_rgba_slice(src)?;
    let mut rgba = slice.to_vec();
    if force_opaque {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    Some(Arc::new(lhr_render::Texture {
        width: src.width,
        height: src.height,
        rgba,
        repeat: [false, false],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_assets::{FontGlyph, FontMetrics};

    #[test]
    fn default_cache_builds_white_1x1_and_fallback_font_atlas() {
        let cache = GpuHudAtlasCache::from_assets(None);
        assert_eq!(cache.white_1x1.width, 1);
        assert_eq!(cache.white_1x1.height, 1);
        assert_eq!(cache.white_1x1.rgba, [255, 255, 255, 255]);
        assert_eq!(cache.white_1x1.repeat, [false, false]);

        assert_eq!(cache.fallback_font_5x7.width, 128);
        assert_eq!(cache.fallback_font_5x7.height, 64);
        assert_eq!(cache.fallback_font_5x7.rgba.len(), 128 * 64 * 4);
        assert_eq!(cache.fallback_font_5x7.repeat, [false, false]);
        assert!(cache
            .fallback_font_5x7
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[0] == 255
                && px[1] == 255
                && px[2] == 255
                && (px[3] == 0 || px[3] == 255)));

        // Czech folded 'á' resolves to the exact same UV rect as ASCII 'A'.
        assert_eq!(fallback_glyph_uv('á'), fallback_glyph_uv('A'));
        assert!(fallback_glyph_uv('A').is_some());
        assert!(fallback_glyph_uv('\n').is_none());
    }

    #[test]
    fn colorkey_bake_handles_uniform_zero_alpha_and_rgb_bleed() {
        // 3x1 texture: colorkey black, opaque gold, colorkey magenta (all alpha = 0).
        let src = lhr_assets::Texture {
            width: 3,
            height: 1,
            rgba: vec![
                0, 0, 0, 0, // colorkey black
                220, 180, 60, 0, // opaque gold (uniform_zero_alpha -> 255)
                255, 0, 255, 0, // colorkey magenta
            ],
        };
        let baked = bake_colorkey_texture(&src).expect("baked texture");
        // Center pixel becomes opaque gold; adjacent colorkey pixels stay alpha 0
        // but inherit the neighbor's gold RGB to avoid dark/magenta bilinear fringes.
        assert_eq!(&baked.rgba[0..4], &[220, 180, 60, 0]);
        assert_eq!(&baked.rgba[4..8], &[220, 180, 60, 255]);
        assert_eq!(&baked.rgba[8..12], &[220, 180, 60, 0]);
    }

    #[test]
    fn font_mask_bake_forces_white_rgb_and_preserves_alpha() {
        let src = lhr_assets::Texture {
            width: 2,
            height: 1,
            rgba: vec![12, 34, 56, 0, 78, 90, 12, 180],
        };
        let baked = bake_font_alpha_mask_texture(&src).expect("baked font");
        assert_eq!(baked.rgba, [255, 255, 255, 0, 255, 255, 255, 180]);
    }

    #[test]
    fn mafia_font_layout_emits_combining_accent_and_capital_lift() {
        let mut glyphs = vec![
            FontGlyph {
                u_left: 0.0,
                v_top: 0.0,
                u_right: 0.0,
                width: 0.0,
            };
            256
        ];
        glyphs[1] = FontGlyph {
            u_left: 0.0,
            v_top: 0.0,
            u_right: 0.5,
            width: 0.5,
        };
        glyphs[2] = FontGlyph {
            u_left: 0.5,
            v_top: 0.0,
            u_right: 0.75,
            width: 0.25,
        };
        let mut language_map = [0u16; 256];
        // CP1250 0xC1 ('Á'): base glyph 1, accent glyph 2, raised capital flag 0x8000.
        language_map[0xC1] = 1 | (2 << 8) | 0x8000;
        let font = MafiaBitmapFont {
            metrics: FontMetrics {
                raw_header: [0; 28],
                height_scale: 1.0,
                width_scale: 1.0,
                uv_height: 0.5,
                tracking: 0.0,
                baseline: 0.0,
                glyphs,
            },
            atlas: lhr_assets::Texture {
                width: 16,
                height: 16,
                rgba: vec![255; 16 * 16 * 4],
            },
            language_map,
        };

        let mut quads = Vec::new();
        layout_mafia_font_glyphs(&font, 10.0, 20.0, 25.0, "Á", &mut quads);
        assert_eq!(quads.len(), 2);
        // Base 'A' at (10, 20), size (12.5, 25)
        assert_eq!(quads[0].pos, [10.0, 20.0]);
        assert_eq!(quads[0].size, [12.5, 25.0]);
        assert_eq!(quads[0].uv, [0.0, 0.0, 0.5, 0.5]);
        // Combining accent centered horizontally: 10 + 25 * (0.5 - 0.25) * 0.5 = 13.125,
        // lifted vertically by 0.12 * 25 = 3.0 -> y = 17.0.
        assert!((quads[1].pos[0] - 13.125).abs() < 1e-4);
        assert!((quads[1].pos[1] - 17.0).abs() < 1e-4);
        assert_eq!(quads[1].size, [6.25, 25.0]);
        assert_eq!(quads[1].uv, [0.5, 0.0, 0.75, 0.5]);
    }

    #[test]
    fn retail_uv_helpers_match_expected_rects() {
        let dummy = |width, height| lhr_render::Texture {
            width,
            height,
            rgba: Vec::new(),
            repeat: [false, false],
        };
        let int_hud = dummy(64, 256);
        assert_eq!(
            int_hud_health_uv(&int_hud),
            [0.0, 73.0 / 256.0, 51.0 / 64.0, 96.0 / 256.0]
        );
        assert_eq!(
            int_hud_ammo_uv(&int_hud),
            [0.0, 1.0 / 256.0, 63.0 / 64.0, 24.0 / 256.0]
        );

        let speedo = dummy(256, 256);
        assert_eq!(
            speedometer_dial_uv(&speedo),
            [95.0 / 256.0, 2.0 / 256.0, 255.0 / 256.0, 162.0 / 256.0]
        );
        assert_eq!(
            compass_dial_uv(&speedo),
            [187.0 / 256.0, 172.0 / 256.0, 255.0 / 256.0, 241.0 / 256.0]
        );

        let numbers = dummy(128, 16);
        assert_eq!(
            numbers_digit_uv(&numbers, 7),
            [77.0 / 128.0, 0.0, 88.0 / 128.0, 1.0]
        );
        assert_eq!(
            numbers_slash_uv(&numbers),
            [220.0 / 256.0, 0.0, 242.0 / 256.0, 254.0 / 256.0]
        );

        let police = dummy(128, 256);
        assert_eq!(
            police_icon_uv(&police, PoliceAlertKind::Wanted, 2),
            [0.0, 0.0, 117.0 / 128.0, 59.0 / 256.0]
        );
        assert_eq!(
            police_icon_uv(&police, PoliceAlertKind::Wanted, 3),
            [0.0, 61.0 / 256.0, 64.0 / 128.0, 132.0 / 256.0]
        );
        assert_eq!(
            police_icon_uv(&police, PoliceAlertKind::Speeding, 1),
            [24.0 / 128.0, 149.0 / 256.0, 103.0 / 128.0, 219.0 / 256.0]
        );
        assert_eq!(
            police_progress_frame_uv(&police),
            [0.0, 239.0 / 256.0, 254.0 / 256.0, 255.0 / 256.0]
        );
        let fill_half = police_progress_fill_uv(&police, 0.5);
        assert!((fill_half[2] - (0.505 * 127.0 / 128.0)).abs() < 1e-5);
        assert_eq!(fill_half[1], 222.0 / 256.0);
        assert_eq!(fill_half[3], 238.0 / 256.0);
    }

    #[test]
    fn cutscene_overlay_cache_reuses_arc_and_releases_previous_on_switch_or_clear() {
        let cache = GpuHudAtlasCache::default();
        let src_a = Arc::new(lhr_assets::Texture {
            width: 2,
            height: 2,
            rgba: [10u8, 20, 30, 128].repeat(4),
        });
        let tex_a1 = cache
            .get_or_convert_cutscene_overlay(&src_a, true)
            .expect("cached overlay A opaque");
        assert_eq!(tex_a1.rgba[3], 255);
        let tex_a2 = cache
            .get_or_convert_cutscene_overlay(&src_a, true)
            .expect("second lookup must hit cache");
        assert!(
            Arc::ptr_eq(&tex_a1, &tex_a2),
            "repeated overlay frame must reuse identical Arc<Texture> pointer"
        );
        let weak_a = Arc::downgrade(&tex_a1);
        drop(tex_a1);
        drop(tex_a2);
        assert!(
            weak_a.upgrade().is_some(),
            "single-slot cache retains current overlay across frames"
        );

        // Changing force_opaque replaces the slot and releases the previous texture.
        let tex_a_alpha = cache
            .get_or_convert_cutscene_overlay(&src_a, false)
            .expect("cached overlay A translucent");
        assert_eq!(tex_a_alpha.rgba[3], 128);
        assert!(
            weak_a.upgrade().is_none(),
            "previous opaque overlay must be released when mode changes"
        );

        // Switching to a new overlay replaces the slot and releases the old one.
        let weak_a_alpha = Arc::downgrade(&tex_a_alpha);
        drop(tex_a_alpha);
        let src_b = Arc::new(lhr_assets::Texture {
            width: 1,
            height: 1,
            rgba: vec![90, 80, 70, 200],
        });
        let tex_b = cache
            .get_or_convert_cutscene_overlay(&src_b, false)
            .expect("cached overlay B");
        assert!(weak_a_alpha.upgrade().is_none());

        // Clearing releases the active cached texture immediately; Weak source does not pin src_b.
        let weak_b = Arc::downgrade(&tex_b);
        let weak_src_b = Arc::downgrade(&src_b);
        drop(tex_b);
        drop(src_b);
        assert!(
            weak_src_b.upgrade().is_none(),
            "cache must hold only Weak<lhr_assets::Texture> so source is never leaked"
        );
        cache.clear_cutscene_overlay_cache();
        assert!(weak_b.upgrade().is_none());
    }
}
