//! Live 1930s Mafia HUD overlay renderer and session telemetry bridge.
//!
//! Provides two complementary `#![forbid(unsafe_code)]` rendering paths:
//! 1. **GPU 2D overlay builder**: [`build_hud_overlay_vertices`],
//!    [`hud_quad_to_render_mesh`], [`push_hud_overlay_to_batch`] (for
//!    [`lhr_render::OrderedScreenBatch`]), plus [`build_hud_overlay_texture`] /
//!    [`build_hud_overlay_mesh`] for uploading a single fullscreen RGBA8 overlay
//!    texture via `Renderer::update_texture` + `render_scene_frame_with_overlay`.
//! 2. **Direct RGBA8 software HUD compositor**: [`composite_hud_rgba8`] and
//!    [`composite_hud_on_png`] for compositing the 1930s brass/cream/crimson
//!    Mafia HUD directly onto RGBA8 framebuffers or PNG screenshots.

#![forbid(unsafe_code)]

mod bitmap_font;
pub mod gpu_hud_atlas;
mod gpu_overlay;
mod objectives;
mod race;
mod software_widgets;
mod telemetry;
mod widgets_banners;
mod widgets_combat;
mod widgets_modals;
mod widgets_radar;
mod widgets_speedometer;
mod widgets_world_fx;

#[cfg(test)]
#[path = "session_hud_overlay/inline_tests.rs"]
mod tests;

pub use bitmap_font::fold_hud_char;
pub use gpu_hud_atlas::GpuHudAtlasCache;
pub use gpu_overlay::{
    build_gpu_hud_sprite_batch, build_hud_overlay_mesh, build_hud_overlay_texture,
    build_hud_overlay_texture_with_assets, build_hud_overlay_texture_with_assets_into,
    build_hud_overlay_vertices, hud_quad_to_render_mesh, hud_uses_cpu_fallback,
    push_hud_overlay_to_batch, HudQuad,
};
pub use software_widgets::{
    composite_hud_on_png, composite_hud_on_png_with_assets, composite_hud_rgba8,
    composite_hud_rgba8_with_assets, decode_png_to_rgba8, encode_rgba8_to_png_bytes,
};
pub use telemetry::{
    hud_overlay_fingerprint, load_localized_text_db, project_world_fx_with_camera,
    resolve_staged_objective, resolve_staged_subtitle, telemetry_from_session,
    telemetry_from_session_with_text, weapon_slot_label, CarcyclopediaHudCard,
    ChampionshipHudOverlay, ChampionshipProgress, CreditsOverlay, CreditsOverlayLine,
    ExplosionHudFx, FireZoneHudFx, HudState, HudTelemetry, HudTextLookup, LiveHudTelemetry,
    PauseMenuOverlay, PoliceAlertKind, RadarBlip, RadarBlipKind, SceneSelectorOverlay,
    ThrownProjectileHudFx, PAUSE_MENU_ITEMS, RADAR_WORLD_RANGE_METERS,
};
pub use widgets_combat::draw_sniper_scope_overlay;

// Internal items shared with `objectives` and `race` via `use super::*;`.
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
use bitmap_font::{
    clean_hud_localized_text, hud_font, measure_hud_text, text_width_px, truncate_with_ellipsis,
};
use software_widgets::{
    radar_vector, Canvas, HudLayout, COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER, COL_BRASS_SHADOW,
    COL_CREAM_MUTED, COL_IVORY, COL_IVORY_BRIGHT, COL_MISSION_BANNER_BG, COL_MODAL_SCRIM,
    COL_PANEL_RECESS, COL_RADAR_OBJECTIVE_GOLD, COL_RADAR_PURSUER_CRIMSON, COL_SHADOW,
    COL_TOAST_MAHOGANY,
};
use std::f32::consts::TAU;
use telemetry::format_championship_lap_ms;
use widgets_banners::{
    chapter_banner_geometry, mission_banner_geometry, top_center_status_bottom,
    ObjectiveCardGeometry,
};

// Test-only internal items imported by `tests`, `objectives::tests`, and `race::tests`.
#[cfg(test)]
use crate::game_housekeeping::StagedSubtitle;
#[cfg(test)]
use crate::mission_load_session::MissionLoadSession;
#[cfg(test)]
use bitmap_font::{glyph_5x7, wrap_hud_lines};
#[cfg(test)]
use software_widgets::{hud_bitmap_text_scale, world_to_radar_offset};
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use telemetry::{CameraProjectionBasis, HUD_PROJECTION_ASPECT, HUD_PROJECTION_VFOV_RAD};
#[cfg(test)]
use widgets_banners::{
    city_service_prompt_geometry, crouch_badge_geometry, interaction_prompt_geometry,
    lockpick_bar_geometry, objective_card_geometry, subtitle_bar_geometry, tram_badge_geometry,
};
#[cfg(test)]
use widgets_combat::{
    draw_police_alert_badge, int_hud_ammo_src_rect, int_hud_health_src_rect, police_icon_src_rect,
    weapon_card_geometry, ThrowableWeaponKind,
};
#[cfg(test)]
use widgets_modals::{carcyclopedia_plate_geometry, modal_menu_geometry, MAX_VISIBLE_MODAL_ITEMS};
#[cfg(test)]
use widgets_radar::compass_dial_geometry;
#[cfg(test)]
use widgets_speedometer::{
    draw_car_damage_bar, draw_speedometer_dial, headlights_pill_geometry, select_speedometer_dial,
};
