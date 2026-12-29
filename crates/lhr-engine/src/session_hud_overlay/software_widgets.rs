//! Direct RGBA8 software HUD compositor, 1930s palette, responsive layout, 2D Canvas primitives, and PNG codec.
#![forbid(unsafe_code)]

use super::bitmap_font::{clean_hud_localized_text, glyph_5x7};
use super::race;
use super::telemetry::LiveHudTelemetry;
use super::widgets_banners::{
    draw_chapter_banner, draw_city_service_prompt, draw_crouch_stance_badge,
    draw_cutscene_fade_overlay, draw_cutscene_letterbox, draw_game_over_banner,
    draw_interaction_prompt, draw_lockpick_progress_bar, draw_mission_banner, draw_objective_card,
    draw_status_toast, draw_subtitle_bar, draw_tram_riding_badge, is_modal_or_map_open,
};
use super::widgets_combat::{
    draw_aim_crosshair, draw_health_card, draw_muzzle_flash, draw_police_alert_badge,
    draw_police_pursuit_overlay, draw_sniper_scope_overlay, draw_weapon_card,
};
use super::widgets_modals::{
    draw_carcyclopedia_info_plate, draw_championship_modal_overlay, draw_credits_screen_overlay,
    draw_pause_menu_overlay, draw_scene_selector_overlay,
};
use super::widgets_radar::{draw_compass_dial, draw_full_city_map_overlay, draw_radar_widget};
use super::widgets_speedometer::{
    draw_car_damage_bar, draw_cash_badge, draw_headlights_pill, draw_speed_limiter_pill,
    draw_speedometer_dial, draw_vehicle_gauges,
};
use super::widgets_world_fx::{
    draw_ballistics_fx, draw_blood_splash, draw_damage_flash, draw_engine_damage_smoke,
    draw_exhaust_smoke, draw_explosions_and_fire_fx, draw_rain_streaks,
};
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
use std::path::Path;
/// Alpha-composite the 1930s Mafia HUD directly onto an RGBA8 framebuffer.
///
/// Safely handles arbitrary viewport sizes (including tiny `64x64` targets and
/// degenerate zero-sized or short buffers) without out-of-bounds panics.
pub fn composite_hud_rgba8(rgba: &mut [u8], width: u32, height: u32, telemetry: &LiveHudTelemetry) {
    composite_hud_rgba8_with_assets(rgba, width, height, telemetry, None);
}

/// Alpha-composite the Mafia 1 HUD directly onto an RGBA8 framebuffer, using
/// original PC Mafia 1 HUD textures (`2int.tga`, `2intnoc.tga`, `0mapar.bmp`,
/// `0textura.tga`, `papir3.tga`) and Czech `MafiaBitmapFont` (`font0..2.gmf` +
/// `lang_cz.def`) when `assets` is `Some`.
///
/// Safely handles arbitrary viewport sizes (including tiny `64x64` targets and
/// degenerate zero-sized or short buffers) without out-of-bounds panics.
pub fn composite_hud_rgba8_with_assets(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) {
    if width == 0 || height == 0 {
        return;
    }
    let Some(pixel_count) = (width as usize).checked_mul(height as usize) else {
        return;
    };
    let Some(byte_len) = pixel_count.checked_mul(4) else {
        return;
    };
    if rgba.len() < byte_len {
        return;
    }

    let layout = HudLayout::for_telemetry(width, height, telemetry);
    let mut canvas = Canvas {
        rgba: &mut rgba[..byte_len],
        width: width as i32,
        height: height as i32,
    };

    if let Some(ref credits) = telemetry.credits_screen {
        draw_credits_screen_overlay(&mut canvas, credits, assets);
        return;
    }

    if let Some(ref card) = telemetry.carcyclopedia {
        draw_carcyclopedia_info_plate(&mut canvas, card, assets);
        if let Some(ref selector) = telemetry.scene_selector {
            draw_scene_selector_overlay(&mut canvas, selector, assets);
        } else if let Some(ref options) = telemetry.options_menu {
            draw_pause_menu_overlay(&mut canvas, options, assets);
        } else if let Some(ref pause) = telemetry.pause_menu {
            draw_pause_menu_overlay(&mut canvas, pause, assets);
        }
        return;
    }

    // Campaign failure stops simulation, so neither the dialog nor an opaque
    // fade can be relied on to finish before the retry prompt is shown.
    if telemetry.cutscene_letterbox || telemetry.campaign_failed {
        if telemetry.cutscene_letterbox {
            draw_cutscene_letterbox(&mut canvas, &layout, telemetry, assets);
        }
        draw_cutscene_fade_overlay(&mut canvas, telemetry);
        if telemetry.campaign_failed || telemetry.game_over || telemetry.busted {
            draw_game_over_banner(&mut canvas, &layout, telemetry, assets);
        } else if let Some(ref selector) = telemetry.scene_selector {
            draw_scene_selector_overlay(&mut canvas, selector, assets);
        } else if let Some(ref options) = telemetry.options_menu {
            draw_pause_menu_overlay(&mut canvas, options, assets);
        } else if let Some(ref pause) = telemetry.pause_menu {
            draw_pause_menu_overlay(&mut canvas, pause, assets);
        }
        return;
    }

    draw_rain_streaks(&mut canvas, telemetry);
    if !telemetry.suppress_2d_world_fx {
        draw_exhaust_smoke(&mut canvas, telemetry);
        draw_engine_damage_smoke(&mut canvas, telemetry);
        draw_muzzle_flash(&mut canvas, telemetry);
        draw_ballistics_fx(&mut canvas, &layout, telemetry);
        draw_explosions_and_fire_fx(&mut canvas, &layout, telemetry);
    }
    draw_damage_flash(&mut canvas, telemetry);
    draw_blood_splash(&mut canvas, &layout, telemetry);
    let championship = telemetry.championship_hud.as_ref();
    let in_setup = championship.is_some_and(|c| c.show_modal);
    if telemetry.sniper_scope_active
        && !is_modal_or_map_open(telemetry)
        && !telemetry.game_over
        && !telemetry.busted
        && !in_setup
    {
        draw_sniper_scope_overlay(canvas.rgba, width, height);
    }
    if !in_setup {
        draw_radar_widget(&mut canvas, &layout, telemetry, assets);
    }
    if championship.is_none() {
        draw_cash_badge(&mut canvas, &layout, telemetry, assets);
        if !telemetry.full_map_open {
            draw_compass_dial(&mut canvas, &layout, telemetry, assets);
        }
        draw_health_card(&mut canvas, &layout, telemetry, assets);
        draw_weapon_card(&mut canvas, &layout, telemetry, assets);
        draw_crouch_stance_badge(&mut canvas, &layout, telemetry, assets);
        draw_aim_crosshair(&mut canvas, &layout, telemetry);
        if let Some(damage) = telemetry
            .car_damage_bar
            .filter(|_| !telemetry.full_map_open)
        {
            draw_car_damage_bar(&mut canvas, damage, assets);
        }
    }
    if telemetry.show_vehicle_instruments() && !in_setup {
        draw_speedometer_dial(&mut canvas, &layout, telemetry, assets);
        draw_headlights_pill(&mut canvas, &layout, telemetry, assets);
        draw_speed_limiter_pill(&mut canvas, &layout, telemetry, assets);
        if !telemetry.full_map_open {
            draw_vehicle_gauges(&mut canvas, &layout, telemetry, assets);
        }
    }
    if let Some(champ) = championship {
        if !champ.show_modal {
            race::draw_strip(&mut canvas, &layout, telemetry, champ, assets);
        }
    } else {
        draw_session_messages(&mut canvas, &layout, telemetry, assets);
    }
    draw_cutscene_fade_overlay(&mut canvas, telemetry);
    if let Some(ref selector) = telemetry.scene_selector {
        draw_scene_selector_overlay(&mut canvas, selector, assets);
    } else if let Some(ref options) = telemetry.options_menu {
        draw_pause_menu_overlay(&mut canvas, options, assets);
    } else if let Some(ref pause) = telemetry.pause_menu {
        draw_pause_menu_overlay(&mut canvas, pause, assets);
    } else if let Some(champ) = championship.filter(|c| c.show_modal) {
        draw_championship_modal_overlay(&mut canvas, champ, assets);
        draw_status_toast(&mut canvas, &layout, telemetry, assets);
    } else if telemetry.full_map_open {
        if telemetry.race_route.is_some() {
            race::draw_map(&mut canvas, &layout, telemetry, true);
        } else if championship.is_none() {
            draw_full_city_map_overlay(&mut canvas, telemetry, assets);
        }
    } else if telemetry.game_over || telemetry.busted {
        draw_game_over_banner(&mut canvas, &layout, telemetry, assets);
    }
}

fn draw_session_messages(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    draw_police_alert_badge(canvas, layout, telemetry, assets);
    draw_police_pursuit_overlay(canvas, layout, telemetry, assets);
    let active_mission_banner = telemetry
        .mission_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty());
    let active_chapter_banner = telemetry
        .chapter_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty());
    if active_mission_banner.is_some() {
        draw_mission_banner(canvas, layout, telemetry, assets);
    } else if active_chapter_banner.is_some() {
        draw_chapter_banner(canvas, layout, telemetry, assets);
    }
    let active_police_prompt = (!telemetry.busted)
        .then(|| {
            telemetry
                .police_prompt
                .as_deref()
                .map(clean_hud_localized_text)
                .filter(|s| !s.is_empty())
        })
        .flatten();
    let toast_duplicates_banner = telemetry
        .status_toast
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty())
        .is_some_and(|toast| {
            let toast_lower = toast.to_lowercase();
            active_mission_banner
                .as_deref()
                .is_some_and(|b| b.to_lowercase() == toast_lower)
                || active_chapter_banner
                    .as_deref()
                    .is_some_and(|b| b.to_lowercase() == toast_lower)
                || active_police_prompt.as_deref().is_some_and(|p| {
                    let p_lower = p.to_lowercase();
                    p_lower == toast_lower
                        || (p_lower.starts_with("policie") && toast_lower.starts_with("policie"))
                })
        });
    if let Some(ms) = telemetry.vehicle_fire_warning_ms {
        race::draw_fire_warning(canvas, layout, telemetry, ms, assets);
    } else if !toast_duplicates_banner {
        draw_status_toast(canvas, layout, telemetry, assets);
    }
    draw_tram_riding_badge(canvas, layout, telemetry, assets);
    draw_lockpick_progress_bar(canvas, layout, telemetry, assets);
    draw_interaction_prompt(canvas, layout, telemetry, assets);
    draw_city_service_prompt(canvas, layout, telemetry, assets);
    draw_subtitle_bar(canvas, layout, telemetry, assets);
    draw_objective_card(canvas, layout, telemetry, assets);
}

/// Load a PNG from `png_path`, alpha-composite the 1930s Mafia HUD onto its
/// RGBA8 pixels, and write the updated PNG back to `png_path`.
pub fn composite_hud_on_png(png_path: &Path, telemetry: &LiveHudTelemetry) -> Result<(), String> {
    composite_hud_on_png_with_assets(png_path, telemetry, None)
}

/// Load a PNG from `png_path`, alpha-composite the Mafia 1 HUD (optionally
/// backed by real PC Mafia 1 HUD textures and Czech bitmap fonts) onto its
/// RGBA8 pixels, and write the updated PNG back to `png_path`.
pub fn composite_hud_on_png_with_assets(
    png_path: &Path,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) -> Result<(), String> {
    let bytes = std::fs::read(png_path)
        .map_err(|e| format!("Cannot read PNG '{}': {e}", png_path.display()))?;
    let (width, height, mut rgba) = decode_png_to_rgba8(&bytes)?;
    composite_hud_rgba8_with_assets(&mut rgba, width, height, telemetry, assets);
    let encoded = encode_rgba8_to_png_bytes(width, height, &rgba)?;
    std::fs::write(png_path, encoded)
        .map_err(|e| format!("Cannot write PNG '{}': {e}", png_path.display()))?;
    Ok(())
}

/// Encode an RGBA8 pixel buffer into standard PNG bytes (pure safe Rust, zero
/// external dependencies).
pub fn encode_rgba8_to_png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    png_codec::encode_png_rgba8(width, height, rgba)
}

/// Decode a standard non-interlaced 8-bit PNG into `(width, height, rgba8)`
/// (pure safe Rust, zero external dependencies).
pub fn decode_png_to_rgba8(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    png_codec::decode_png_rgba8(bytes)
}

pub(super) const COL_PANEL_BG: [u8; 4] = [18, 15, 13, 212];

pub(super) const COL_PANEL_RECESS: [u8; 4] = [9, 8, 7, 232];

pub(super) const COL_BRASS_OUTER: [u8; 4] = [186, 146, 74, 245];

pub(super) const COL_BRASS_HIGHLIGHT: [u8; 4] = [228, 194, 120, 250];

pub(super) const COL_BRASS_SHADOW: [u8; 4] = [92, 68, 32, 240];

pub(super) const COL_IVORY: [u8; 4] = [240, 230, 204, 255];

pub(super) const COL_IVORY_BRIGHT: [u8; 4] = [252, 249, 240, 255];

pub(super) const COL_CREAM_MUTED: [u8; 4] = [196, 182, 152, 235];

pub(super) const COL_CRIMSON: [u8; 4] = [166, 26, 22, 255];

pub(super) const COL_CRIMSON_BRIGHT: [u8; 4] = [224, 42, 32, 255];

pub(super) const COL_RADAR_DISC: [u8; 4] = [14, 21, 18, 208];

pub(super) const COL_RADAR_CROSSHAIR: [u8; 4] = [146, 126, 84, 96];

pub(super) const COL_RADAR_RING: [u8; 4] = [146, 126, 84, 76];

pub(super) const COL_RADAR_CAR_CYAN: [u8; 4] = [84, 220, 236, 255];

pub(super) const COL_RADAR_CAR_GOLD: [u8; 4] = [246, 204, 86, 255];

pub(super) const COL_RADAR_TRAFFIC_AMBER: [u8; 4] = [218, 152, 64, 215];

pub(super) const COL_RADAR_TRAM_STEEL_BLUE: [u8; 4] = [90, 175, 245, 255];

pub(super) const COL_RADAR_TRAM_BORDER: [u8; 4] = [10, 18, 28, 235];

pub(super) const COL_RADAR_OBJECTIVE_GOLD: [u8; 4] = [255, 212, 64, 255];

pub(super) const COL_RADAR_OBJECTIVE_BORDER: [u8; 4] = [44, 28, 8, 245];

pub(super) const COL_RADAR_PURSUER_CRIMSON: [u8; 4] = [238, 28, 28, 255];

pub(super) const COL_RADAR_PURSUER_RING: [u8; 4] = [255, 118, 96, 235];

pub(super) const COL_RADAR_HOSTILE_CRIMSON: [u8; 4] = [232, 26, 26, 255];

pub(super) const COL_RADAR_MEDKIT_EMERALD: [u8; 4] = [44, 232, 108, 255];

pub(super) const COL_RADAR_GAS_STATION_GREEN: [u8; 4] = [46, 204, 113, 255];

pub(super) const COL_RADAR_GARAGE_BLUE: [u8; 4] = [52, 152, 219, 255];

pub(super) const COL_RADAR_GUNSHOP_CRIMSON: [u8; 4] = [231, 76, 60, 255];

pub(super) const COL_RADAR_SERVICE_BORDER: [u8; 4] = [14, 12, 10, 235];

pub(super) const COL_MISSION_BANNER_BG: [u8; 4] = [84, 14, 14, 236];

pub(super) const COL_MISSION_BANNER_INNER: [u8; 4] = [56, 10, 10, 224];

pub(super) const COL_CHAPTER_BANNER_BG: [u8; 4] = [26, 15, 13, 238];

pub(super) const COL_CHAPTER_BANNER_INNER: [u8; 4] = [44, 19, 15, 228];

pub(super) const COL_PROMPT_PILL_BG: [u8; 4] = [18, 22, 18, 228];

pub(super) const COL_WEAPON_MOLOTOV_ORANGE: [u8; 4] = [244, 118, 32, 255];

pub(super) const COL_WEAPON_GRENADE_OLIVE: [u8; 4] = [136, 168, 76, 255];

pub(super) const COL_MODAL_SCRIM: [u8; 4] = [8, 7, 6, 178];

pub(super) const COL_MODAL_BG: [u8; 4] = [18, 15, 13, 242];

pub(super) const COL_MODAL_HEADER_BG: [u8; 4] = [44, 14, 14, 244];

pub(super) const COL_MODAL_ACTIVE_ROW: [u8; 4] = [138, 24, 20, 234];

pub(super) const COL_PARCHMENT_BG: [u8; 4] = [226, 208, 174, 240];

pub(super) const COL_PARCHMENT_HEADER_BG: [u8; 4] = [88, 22, 18, 238];

pub(super) const COL_PARCHMENT_INK: [u8; 4] = [34, 22, 14, 255];

pub(super) const COL_PARCHMENT_MUTED_INK: [u8; 4] = [78, 54, 34, 255];

pub(super) const COL_PARCHMENT_BORDER_OUTER: [u8; 4] = [96, 66, 36, 248];

pub(super) const COL_PARCHMENT_BORDER_INNER: [u8; 4] = [148, 108, 58, 232];

pub(super) const COL_MODAL_ROW_ALT: [u8; 4] = [28, 24, 20, 110];

pub(super) const COL_POLICE_NAVY_BG: [u8; 4] = [14, 24, 48, 232];

pub(super) const COL_POLICE_NAVY_WANTED_BG: [u8; 4] = [20, 18, 42, 238];

pub(super) const COL_POLICE_SIREN_RED: [u8; 4] = [226, 44, 38, 255];

pub(super) const COL_POLICE_SIREN_BLUE: [u8; 4] = [48, 128, 240, 255];

pub(super) const COL_WEAPON_PANEL_BG: [u8; 4] = [30, 20, 12, 224];

pub(super) const COL_WEAPON_AMBER_ACCENT: [u8; 4] = [206, 144, 52, 235];

pub(super) const COL_WEAPON_HOLSTER_MUTED: [u8; 4] = [210, 172, 114, 240];

pub(super) const COL_HEADLIGHT_PILL_BG: [u8; 4] = [28, 25, 19, 226];

pub(super) const COL_HEADLIGHT_IVORY_BORDER: [u8; 4] = [238, 226, 190, 245];

pub(super) const COL_HEADLIGHT_IVORY_GLOW: [u8; 4] = [252, 245, 214, 255];

pub(super) const COL_SUBTITLE_BG: [u8; 4] = [16, 13, 11, 218];

pub(super) const COL_DIAL_FACE: [u8; 4] = [14, 12, 11, 232];

pub(super) const COL_SHADOW: [u8; 4] = [0, 0, 0, 165];

pub(super) const COL_CASH_GOLD: [u8; 4] = [248, 212, 92, 255];

pub(super) const COL_RELOAD_AMBER: [u8; 4] = [248, 186, 62, 255];

pub(super) const COL_FUEL_GOLD: [u8; 4] = [238, 178, 54, 250];

pub(super) const COL_TOAST_MAHOGANY: [u8; 4] = [42, 16, 14, 222];

#[derive(Clone, Copy, Debug)]
pub(super) struct HudLayout {
    pub(super) scale: f32,
    pub(super) safe_x: f32,
    pub(super) radar_cx: f32,
    pub(super) radar_cy: f32,
    pub(super) radar_outer_r: f32,
    pub(super) radar_inner_r: f32,
    pub(super) card_x: f32,
    pub(super) card_y: f32,
    pub(super) card_w: f32,
    pub(super) card_h: f32,
    pub(super) bar_x: f32,
    pub(super) bar_y: f32,
    pub(super) bar_w: f32,
    pub(super) bar_h: f32,
    pub(super) speedo_cx: f32,
    pub(super) speedo_cy: f32,
    pub(super) speedo_outer_r: f32,
    pub(super) speedo_inner_r: f32,
}

/// Integer bitmap text scale factor for fallback 5x7 HUD typography:
/// returns `1` below 960 px width, else `(sc * 2.0).round().clamp(1.0, 6.0) as i32`
/// (`2` at 720p, `3` at 1080p, `4` at 1440p, `6` at 4K).
pub(super) fn hud_bitmap_text_scale(width: u32, sc: f32) -> i32 {
    if width < 960 {
        1
    } else {
        (sc * 2.0).round().clamp(1.0, 6.0) as i32
    }
}

impl HudLayout {
    pub(super) fn for_telemetry(width: u32, height: u32, telemetry: &LiveHudTelemetry) -> Self {
        if telemetry.championship_hud.is_none() {
            return Self::for_viewport(width, height);
        }
        let sc = race::scale(width as f32, height as f32);
        let mut layout = Self::at_scale(width, height, sc);
        layout.radar_outer_r = 76.0 * sc;
        layout.radar_inner_r = 71.0 * sc;
        layout.radar_cx = layout.safe_x + 16.0 * sc + layout.radar_outer_r;
        layout.radar_cy = 16.0 * sc + layout.radar_outer_r;
        layout
    }

    pub(super) fn for_viewport(width: u32, height: u32) -> Self {
        let w = width as f32;
        let h = height as f32;
        let hi_scale = (w / 1280.0).min(h / 720.0);
        let scale = if hi_scale >= 1.0 {
            hi_scale.clamp(1.0, 3.0)
        } else {
            // Scale uniformly down below 640x360 while preserving exact 1.0 proportions
            // across 640x360..1280x720 (4:3 800x600 / 1024x768 and 16:9 1280x720).
            (w / 640.0).min(h / 360.0).clamp(0.14, 1.0)
        };
        Self::at_scale(width, height, scale)
    }

    pub(super) fn at_scale(width: u32, height: u32, scale: f32) -> Self {
        let w = width as f32;
        let h = height as f32;
        let safe_x = ((w - h * (16.0 / 9.0)).max(0.0) * 0.5).min(w * 0.12);
        // Top-left 112x112 circular radar at scale = 1.0 (radius 56, margin 16).
        let radar_outer_r = (56.0 * scale).max(4.0);
        let radar_bezel = (5.5 * scale).max(1.2);
        let radar_inner_r = (radar_outer_r - radar_bezel).max(2.0);
        let radar_margin = (16.0 * scale).max(2.0);
        let radar_cx = safe_x + radar_margin + radar_outer_r;
        let radar_cy = radar_margin + radar_outer_r;

        // Bottom-left health & status card (216x72 at scale = 1.0).
        let card_margin = (16.0 * scale).max(2.0);
        let card_w = (216.0 * scale).min((w * 0.48).max(12.0));
        let card_h = (72.0 * scale).min((h * 0.36).max(10.0));
        let card_x = safe_x + card_margin;
        let card_y = (h - card_margin - card_h).max(0.0);

        let pad_x = (12.0 * scale).max(2.0);
        let bar_x = card_x + pad_x;
        let bar_y = card_y + card_h * 0.38;
        let bar_w = (card_w - 2.0 * pad_x).max(4.0);
        let bar_h = (15.0 * scale).max(3.0);

        // Bottom-right analog speedometer dial (radius 64 at scale = 1.0).
        let speedo_outer_r = (64.0 * scale).max(5.0);
        let speedo_bezel = (6.5 * scale).max(1.4);
        let speedo_inner_r = (speedo_outer_r - speedo_bezel).max(2.5);
        let speedo_margin = (18.0 * scale).max(2.0);
        let speedo_cx = (w - safe_x - speedo_margin - speedo_outer_r).max(speedo_outer_r);
        let speedo_cy = (h - speedo_margin - speedo_outer_r).max(speedo_outer_r);

        Self {
            scale,
            safe_x,
            radar_cx,
            radar_cy,
            radar_outer_r,
            radar_inner_r,
            card_x,
            card_y,
            card_w,
            card_h,
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            speedo_cx,
            speedo_cy,
            speedo_outer_r,
            speedo_inner_r,
        }
    }
}

pub(super) fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

pub(super) fn sanitize_non_negative(v: f32) -> f32 {
    let f = sanitize_finite(v);
    if f < 0.0 {
        0.0
    } else {
        f
    }
}

pub(super) fn sanitize_unit(v: f32) -> f32 {
    sanitize_finite(v).clamp(0.0, 1.0)
}

pub(super) fn health_fraction(health: i32, max_health: i32) -> f32 {
    if max_health <= 0 {
        return 0.0;
    }
    (health.clamp(0, max_health) as f32 / max_health as f32).clamp(0.0, 1.0)
}

/// Crimson-to-gold gradient across normalized health `0.0..=1.0`.
pub(super) fn health_bar_color(t: f32) -> [u8; 4] {
    let t = sanitize_unit(t);
    let r = lerp_u8(184, 224, t);
    let g = lerp_u8(30, 174, t);
    let b = lerp_u8(26, 62, t);
    [r, g, b, 248]
}

pub(super) fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let v = a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0);
    v.round().clamp(0.0, 255.0) as u8
}

pub(super) fn rgba_u8_to_f32(c: [u8; 4]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

pub(super) fn radar_vector(dx: f32, dz: f32, yaw: f32) -> glam::Vec2 {
    let (sy, cy) = yaw.sin_cos();
    glam::Vec2::new(dx * cy - dz * sy, -(dx * sy + dz * cy))
}

/// Project a world `[x, z]` point into the radar's local pixel offset
/// `[ox, oy]` (`+X` right, `-Y` forward/up), returning `None` if outside the
/// radar range.
pub(super) fn world_to_radar_offset(
    player_pos: [f32; 3],
    player_yaw_rad: f32,
    car_xz: [f32; 2],
    max_range_m: f32,
    inner_radius: f32,
    scale: f32,
) -> Option<[f32; 2]> {
    if !car_xz[0].is_finite()
        || !car_xz[1].is_finite()
        || !player_pos[0].is_finite()
        || !player_pos[2].is_finite()
        || !player_yaw_rad.is_finite()
        || max_range_m <= 0.0
    {
        return None;
    }
    let dx = car_xz[0] - player_pos[0];
    let dz = car_xz[1] - player_pos[2];
    let dist_sq = dx * dx + dz * dz;
    if !dist_sq.is_finite() || dist_sq > max_range_m * max_range_m {
        return None;
    }
    let usable_r = (inner_radius - 3.5 * scale).max(1.0);
    let offset = radar_vector(dx, dz, player_yaw_rad) / max_range_m * usable_r;
    Some(offset.to_array())
}

/// Speedometer sweep angle (radians from 12-o'clock, clockwise positive):
/// spans `-135 deg` (7:30) through `0 deg` (12:00) to `+135 deg` (4:30).
pub(super) fn dial_angle_for_norm(t: f32) -> f32 {
    let clamped = sanitize_unit(t);
    (-135.0_f32 + clamped * 270.0_f32).to_radians()
}

/// Unit direction vector in screen space (`+X` right, `+Y` down) for a
/// clockwise-from-up dial angle.
pub(super) fn dial_dir(angle_rad: f32) -> (f32, f32) {
    let (s, c) = angle_rad.sin_cos();
    (s, -c)
}

pub(super) fn displayed_speed(speed_kmh: f32, mph: bool) -> f32 {
    let kmh = sanitize_non_negative(speed_kmh);
    if mph {
        kmh * 0.621_371_2
    } else {
        kmh
    }
}

pub(super) fn speed_dial_norm(speed_kmh: f32, mph: bool) -> f32 {
    let val = displayed_speed(speed_kmh, mph);
    let max_dial = if mph { 120.0 } else { 200.0 };
    (val / max_dial).clamp(0.0, 1.0)
}

pub(super) fn format_gear_badge(gear: i32) -> &'static str {
    match gear {
        g if g < 0 => "R",
        0 => "N",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        _ => "5",
    }
}

pub(super) fn format_speed_readout(speed_kmh: f32, mph: bool) -> String {
    let val = displayed_speed(speed_kmh, mph).round().clamp(0.0, 999.0) as u32;
    if mph {
        format!("{val} MPH")
    } else {
        format!("{val} KM/H")
    }
}

pub(super) struct Canvas<'a> {
    pub(super) rgba: &'a mut [u8],
    pub(super) width: i32,
    pub(super) height: i32,
}

impl Canvas<'_> {
    #[inline]
    pub(super) fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 4], coverage: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let cov = coverage.clamp(0.0, 1.0);
        if cov <= 0.0 || color[3] == 0 {
            return;
        }
        let src_a = (color[3] as f32 / 255.0) * cov;
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let dst = &mut self.rgba[idx..idx + 4];
        let dst_a = dst[3] as f32 / 255.0;
        let out_a = src_a + dst_a * (1.0 - src_a);
        if out_a <= 1e-6 {
            return;
        }
        let inv_out_a = 1.0 / out_a;
        for ch in 0..3 {
            let s = color[ch] as f32;
            let d = dst[ch] as f32;
            let blended = (s * src_a + d * dst_a * (1.0 - src_a)) * inv_out_a;
            dst[ch] = blended.round().clamp(0.0, 255.0) as u8;
        }
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    pub(super) fn fill_rect(&mut self, x0: f32, y0: f32, w: f32, h: f32, color: [u8; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let ix0 = (x0.floor() as i32).max(0);
        let iy0 = (y0.floor() as i32).max(0);
        let ix1 = ((x0 + w).ceil() as i32).min(self.width);
        let iy1 = ((y0 + h).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let cy = ((y as f32 + 1.0).min(y0 + h) - (y as f32).max(y0)).clamp(0.0, 1.0);
            for x in ix0..ix1 {
                let cx = ((x as f32 + 1.0).min(x0 + w) - (x as f32).max(x0)).clamp(0.0, 1.0);
                self.blend_pixel(x, y, color, cx * cy);
            }
        }
    }

    pub(super) fn stroke_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        thickness: f32,
        color: [u8; 4],
    ) {
        let t = thickness.max(1.0).min(w * 0.5).min(h * 0.5);
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y + t, t, (h - 2.0 * t).max(0.0), color);
        self.fill_rect(x + w - t, y + t, t, (h - 2.0 * t).max(0.0), color);
    }

    pub(super) fn fill_circle_aa(&mut self, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }
        let ix0 = ((cx - radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Soft radial-falloff disc for smoke plumes, embers, and explosion halos.
    pub(super) fn fill_soft_disc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: [u8; 4],
        peak_alpha: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !rx.is_finite()
            || !ry.is_finite()
            || !peak_alpha.is_finite()
            || rx <= 0.25
            || ry <= 0.25
            || peak_alpha <= 0.002
        {
            return;
        }
        let peak = peak_alpha.clamp(0.0, 1.0);
        let ix0 = ((cx - rx).floor() as i32).max(0);
        let iy0 = ((cy - ry).floor() as i32).max(0);
        let ix1 = ((cx + rx).ceil() as i32).min(self.width);
        let iy1 = ((cy + ry).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let ny = ((y as f32 + 0.5) - cy) / ry;
            let ny2 = ny * ny;
            for x in ix0..ix1 {
                let nx = ((x as f32 + 0.5) - cx) / rx;
                let dist_sq = nx * nx + ny2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * peak;
                if cov > 0.002 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    pub(super) fn stroke_ring_aa(
        &mut self,
        cx: f32,
        cy: f32,
        r_inner: f32,
        r_outer: f32,
        color: [u8; 4],
    ) {
        if r_outer <= r_inner || r_outer <= 0.0 {
            return;
        }
        let ix0 = ((cx - r_outer - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - r_outer - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + r_outer + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + r_outer + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov_out = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
                let cov_in = (dist - (r_inner - 0.5)).clamp(0.0, 1.0);
                let cov = cov_out.min(cov_in);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased dial arc from `norm_start` to `norm_end` along the 270-deg
    /// speedometer sweep.
    pub(super) fn stroke_dial_arc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        r_inner: f32,
        r_outer: f32,
        norm_start: f32,
        norm_end: f32,
        color: [u8; 4],
    ) {
        if r_outer <= r_inner || norm_end <= norm_start {
            return;
        }
        let a_start = dial_angle_for_norm(norm_start);
        let a_end = dial_angle_for_norm(norm_end);
        let ix0 = ((cx - r_outer - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - r_outer - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + r_outer + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + r_outer + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < r_inner - 1.0 || dist > r_outer + 1.0 {
                    continue;
                }
                // Angle clockwise from up: atan2(dx, -dy) in [-PI, PI].
                let angle = dx.atan2(-dy);
                if angle < a_start || angle > a_end {
                    continue;
                }
                let cov_out = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
                let cov_in = (dist - (r_inner - 0.5)).clamp(0.0, 1.0);
                let cov = cov_out.min(cov_in);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased tapered capsule segment (for speedometer needle, dial ticks,
    /// and player chevron).
    pub(super) fn draw_tapered_segment_aa(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        r0: f32,
        r1: f32,
        color: [u8; 4],
        clip_circle: Option<(f32, f32, f32)>,
    ) {
        let vx = p1[0] - p0[0];
        let vy = p1[1] - p0[1];
        let len_sq = vx * vx + vy * vy;
        let max_r = r0.max(r1).max(0.5);
        let min_x = p0[0].min(p1[0]) - max_r - 1.5;
        let max_x = p0[0].max(p1[0]) + max_r + 1.5;
        let min_y = p0[1].min(p1[1]) - max_r - 1.5;
        let max_y = p0[1].max(p1[1]) + max_r + 1.5;
        let ix0 = (min_x.floor() as i32).max(0);
        let iy0 = (min_y.floor() as i32).max(0);
        let ix1 = (max_x.ceil() as i32).min(self.width);
        let iy1 = (max_y.ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if let Some((ccx, ccy, cr)) = clip_circle {
                    let cdx = px - ccx;
                    let cdy = py - ccy;
                    if cdx * cdx + cdy * cdy > cr * cr {
                        continue;
                    }
                }
                let t = if len_sq > 1e-6 {
                    (((px - p0[0]) * vx + (py - p0[1]) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = p0[0] + vx * t;
                let cy = p0[1] + vy * t;
                let dx = px - cx;
                let dy = py - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let rad = r0 + (r1 - r0) * t;
                let cov = (rad + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    pub(super) fn fill_circle_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        let ix0 = ((cx - radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let dx = px - cx;
                let dy = py - cy;
                let cov = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased 45-degree diamond clipped strictly inside a circular region
    /// (used for steel-blue railway tram blips on the mini-radar).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fill_diamond_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        half_radius: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !half_radius.is_finite()
            || half_radius <= 0.0
            || !clip_cx.is_finite()
            || !clip_cy.is_finite()
            || !clip_r.is_finite()
            || clip_r <= 0.0
        {
            return;
        }
        let ix0 = ((cx - half_radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - half_radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + half_radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + half_radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let manhattan = (px - cx).abs() + (py - cy).abs();
                let cov = (half_radius + 0.5 - manhattan).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased axis-aligned square clipped strictly inside a circular region
    /// (used for steel-blue garage blips on the mini-radar).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fill_square_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        half_extent: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !half_extent.is_finite()
            || half_extent <= 0.0
            || !clip_cx.is_finite()
            || !clip_cy.is_finite()
            || !clip_r.is_finite()
            || clip_r <= 0.0
        {
            return;
        }
        let ix0 = ((cx - half_extent - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - half_extent - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + half_extent + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + half_extent + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let chebyshev = (px - cx).abs().max((py - cy).abs());
                let cov = (half_extent + 0.5 - chebyshev).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Render a crisp 5x7 ASCII bitmap string with a 1px dark drop shadow.
    pub(super) fn draw_text(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        pixel_scale: i32,
        color: [u8; 4],
        shadow: bool,
    ) {
        let s = pixel_scale.max(1);
        let advance = 6 * s;
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row_idx, &row_bits) in glyph.iter().enumerate() {
                for col_idx in 0..5 {
                    if (row_bits & (1 << (4 - col_idx))) != 0 {
                        let gx = cursor_x + col_idx * s;
                        let gy = y + (row_idx as i32) * s;
                        if shadow {
                            for sy in 0..s {
                                for sx in 0..s {
                                    self.blend_pixel(gx + sx + 1, gy + sy + 1, COL_SHADOW, 1.0);
                                }
                            }
                        }
                        for sy in 0..s {
                            for sx in 0..s {
                                self.blend_pixel(gx + sx, gy + sy, color, 1.0);
                            }
                        }
                    }
                }
            }
            cursor_x += advance;
        }
    }
    /// Render text using a real PC Mafia 1 Czech [`MafiaBitmapFont`] when
    /// available, falling back cleanly to the built-in 5x7 ASCII bitmap font.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_hud_text(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        font: Option<&MafiaBitmapFont>,
        line_height_px: f32,
        fallback_scale: i32,
        color: [u8; 4],
        shadow: bool,
    ) {
        if let Some(f) = font {
            f.draw_text_rgba8(
                self.rgba,
                self.width as u32,
                self.height as u32,
                x,
                y,
                line_height_px,
                color,
                shadow,
                text,
            );
        } else {
            self.draw_text(
                x.round() as i32,
                y.round() as i32,
                text,
                fallback_scale,
                color,
                shadow,
            );
        }
    }
}

mod png_codec {
    const MAX_DIM: u32 = 16384;

    pub fn encode_png_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
            return Err("PNG dimensions out of supported range".into());
        }
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| "PNG buffer size overflow".to_string())?;
        if rgba.len() != expected_len {
            return Err(format!(
                "PNG RGBA buffer length {} does not match {}x{}x4 ({})",
                rgba.len(),
                width,
                height,
                expected_len
            ));
        }

        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG encode header failed: {e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG encode image data failed: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("PNG encode finish failed: {e}"))?;
        Ok(out)
    }

    pub fn decode_png_rgba8(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(
            png::Transformations::EXPAND
                | png::Transformations::STRIP_16
                | png::Transformations::ALPHA,
        );
        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("PNG decode header failed: {e}"))?;
        let (width, height) = reader.info().size();
        if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
            return Err("Unsupported PNG dimensions".into());
        }
        let rgba_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| "PNG RGBA size overflow".to_string())?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| format!("PNG decode frame failed: {e}"))?;
        if info.width != width || info.height != height {
            return Err("PNG frame dimensions do not match header".into());
        }
        if info.bit_depth != png::BitDepth::Eight {
            return Err(format!(
                "Unsupported decoded PNG bit depth {:?}",
                info.bit_depth
            ));
        }
        let sample_len = info.buffer_size();
        let rgba = match info.color_type {
            png::ColorType::Rgba => {
                if sample_len != rgba_len {
                    return Err("Decoded PNG RGBA buffer size mismatch".into());
                }
                buf.truncate(sample_len);
                buf
            }
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity(rgba_len);
                for rgb in buf[..sample_len].as_chunks::<3>().0 {
                    out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity(rgba_len);
                for ga in buf[..sample_len].as_chunks::<2>().0 {
                    out.extend_from_slice(&[ga[0], ga[0], ga[0], ga[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity(rgba_len);
                for &g in &buf[..sample_len] {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            other => {
                return Err(format!("Unsupported decoded PNG color type {other:?}"));
            }
        };
        if rgba.len() != rgba_len {
            return Err("Decoded PNG RGBA buffer size mismatch".into());
        }
        Ok((width, height, rgba))
    }
}
