//! GPU 2D HUD overlay vertex/quad batch builder and fullscreen overlay texture/mesh builders.
#![forbid(unsafe_code)]

use super::bitmap_font::{
    clean_hud_localized_text, hud_font, measure_hud_text, text_width_px, title_font,
    truncate_with_ellipsis, wrap_hud_lines,
};
use super::gpu_hud_atlas::{
    compass_dial_uv, int_hud_ammo_uv, int_hud_car_damage_uv, int_hud_health_uv,
    layout_fallback_text_glyphs, layout_mafia_font_glyphs, mafia_font_shadow_offset,
    numbers_digit_uv, police_icon_aspect, police_icon_uv, speedometer_dial_uv, GpuHudAtlasCache,
    PositionedGlyphQuad,
};
use super::objectives;
use super::race;
use super::software_widgets::{
    composite_hud_rgba8_with_assets, dial_angle_for_norm, dial_dir, displayed_speed,
    format_gear_badge, format_speed_readout, health_bar_color, health_fraction,
    hud_bitmap_text_scale, lerp_u8, rgba_u8_to_f32, sanitize_finite, sanitize_non_negative,
    sanitize_unit, speed_dial_norm, world_to_radar_offset, Canvas, HudLayout, COL_BRASS_HIGHLIGHT,
    COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CASH_GOLD, COL_CHAPTER_BANNER_BG,
    COL_CHAPTER_BANNER_INNER, COL_CREAM_MUTED, COL_CRIMSON, COL_CRIMSON_BRIGHT, COL_DIAL_FACE,
    COL_FUEL_GOLD, COL_HEADLIGHT_IVORY_BORDER, COL_HEADLIGHT_IVORY_GLOW, COL_HEADLIGHT_PILL_BG,
    COL_IVORY, COL_IVORY_BRIGHT, COL_MISSION_BANNER_BG, COL_MISSION_BANNER_INNER, COL_MODAL_BG,
    COL_MODAL_SCRIM, COL_PANEL_BG, COL_PANEL_RECESS, COL_PARCHMENT_BG, COL_POLICE_NAVY_BG,
    COL_POLICE_NAVY_WANTED_BG, COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED, COL_PROMPT_PILL_BG,
    COL_RADAR_CAR_CYAN, COL_RADAR_CAR_GOLD, COL_RADAR_CROSSHAIR, COL_RADAR_DISC,
    COL_RADAR_GARAGE_BLUE, COL_RADAR_GAS_STATION_GREEN, COL_RADAR_GUNSHOP_CRIMSON,
    COL_RADAR_HOSTILE_CRIMSON, COL_RADAR_MEDKIT_EMERALD, COL_RADAR_OBJECTIVE_BORDER,
    COL_RADAR_OBJECTIVE_GOLD, COL_RADAR_PURSUER_CRIMSON, COL_RADAR_PURSUER_RING, COL_RADAR_RING,
    COL_RADAR_SERVICE_BORDER, COL_RADAR_TRAFFIC_AMBER, COL_RADAR_TRAM_BORDER,
    COL_RADAR_TRAM_STEEL_BLUE, COL_RELOAD_AMBER, COL_SHADOW, COL_SUBTITLE_BG, COL_TOAST_MAHOGANY,
    COL_WEAPON_AMBER_ACCENT, COL_WEAPON_GRENADE_OLIVE, COL_WEAPON_HOLSTER_MUTED,
    COL_WEAPON_MOLOTOV_ORANGE, COL_WEAPON_PANEL_BG,
};
use super::telemetry::{
    format_championship_lap_ms, ChampionshipHudOverlay, LiveHudTelemetry, PauseMenuOverlay,
    PoliceAlertKind, RadarBlipKind, RADAR_WORLD_RANGE_METERS,
};
use super::widgets_banners::{
    chapter_banner_geometry, city_service_prompt_geometry, crouch_badge_geometry,
    interaction_prompt_geometry, is_modal_or_map_open, lockpick_bar_geometry,
    mission_banner_geometry, objective_card_geometry, subtitle_bar_geometry,
    top_center_status_bottom, tram_badge_geometry,
};
use super::widgets_combat::{police_alert_geometry, weapon_card_geometry, ThrowableWeaponKind};
use super::widgets_modals::{
    carcyclopedia_plate_geometry, draw_pause_menu_overlay, modal_menu_geometry,
};
use super::widgets_radar::compass_dial_geometry;
use super::widgets_speedometer::headlights_pill_geometry;
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
use glam::Vec2;
use lhr_render::{HudFilterMode, HudSpriteBatch};
use std::f32::consts::TAU;
use std::sync::Arc;
/// A single screen-space solid-color quad produced by
/// [`build_hud_overlay_vertices`].
///
/// Vertices are ordered `[top_left, top_right, bottom_right, bottom_left]`
/// (for rotated shapes, the 4 corners of an oriented quad) so triangles
/// `[0, 1, 2]` and `[0, 2, 3]` triangulate cleanly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudQuad {
    /// Four quad corners in top-left-origin viewport pixels.
    pub pixel_positions: [[f32; 2]; 4],
    /// Corresponding four quad corners in Normalized Device Coordinates
    /// (`x in [-1, 1]` left-to-right, `y in [-1, 1]` bottom-to-top).
    pub ndc_positions: [[f32; 2]; 4],
    /// Normalized RGBA color (`0.0..=1.0`).
    pub color: [f32; 4],
}

/// Convert a [`HudQuad`] into an untextured solid-color [`lhr_render::Mesh`]
/// suitable for [`lhr_render::OrderedScreenBatch::push`].
pub fn hud_quad_to_render_mesh(quad: &HudQuad) -> lhr_render::Mesh {
    let vertices = [
        lhr_render::Vertex {
            position: [quad.pixel_positions[0][0], quad.pixel_positions[0][1], 0.0],
            uv: [0.0, 0.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[1][0], quad.pixel_positions[1][1], 0.0],
            uv: [1.0, 0.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[2][0], quad.pixel_positions[2][1], 0.0],
            uv: [1.0, 1.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[3][0], quad.pixel_positions[3][1], 0.0],
            uv: [0.0, 1.0],
        },
    ]
    .to_vec();

    lhr_render::Mesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
        material: lhr_render::RenderMaterial::OriginalNull {
            color: [
                sanitize_unit(quad.color[0]),
                sanitize_unit(quad.color[1]),
                sanitize_unit(quad.color[2]),
                sanitize_unit(quad.color[3]),
            ],
            sort_center: [0.0, 0.0, 0.0],
            visual_z_bias: false,
        },
    }
}

/// Build solid-color screen-space HUD quads with finite NDC and pixel
/// coordinates for GPU overlay rendering.
pub fn build_hud_overlay_vertices(
    telemetry: &LiveHudTelemetry,
    viewport: [u32; 2],
) -> Vec<HudQuad> {
    if viewport[0] == 0 || viewport[1] == 0 {
        return Vec::new();
    }
    let layout = HudLayout::for_telemetry(viewport[0], viewport[1], telemetry);
    let w = viewport[0] as f32;
    let h = viewport[1] as f32;
    let mut quads = Vec::with_capacity(96);

    if telemetry.credits_screen.is_some() {
        let pad_x = (w * 0.06).clamp(4.0, 64.0);
        let pad_y = (h * 0.05).clamp(4.0, 48.0);
        let cw = (w - 2.0 * pad_x).max(1.0);
        let ch = (h - 2.0 * pad_y).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            0.0,
            0.0,
            w,
            h,
            rgba_u8_to_f32(COL_MODAL_SCRIM),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pad_x,
            pad_y,
            cw,
            ch,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        let bw = (2.0 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            pad_x + bw,
            pad_y + bw,
            (cw - 2.0 * bw).max(1.0),
            (ch - 2.0 * bw).max(1.0),
            rgba_u8_to_f32(COL_MODAL_BG),
        );
        return quads;
    }

    if telemetry.carcyclopedia.is_some() {
        let geom = carcyclopedia_plate_geometry(viewport[0], viewport[1]);
        let bw = (2.0 * geom.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            geom.x,
            geom.y,
            geom.w,
            geom.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            geom.x + bw,
            geom.y + bw,
            (geom.w - 2.0 * bw).max(1.0),
            (geom.h - 2.0 * bw).max(1.0),
            rgba_u8_to_f32(COL_PARCHMENT_BG),
        );
        return quads;
    }

    // 1. Top-left circular brass-rimmed mini-radar.
    push_polygon_disc_quads(
        &mut quads,
        w,
        h,
        layout.radar_cx,
        layout.radar_cy,
        layout.radar_outer_r,
        16,
        rgba_u8_to_f32(COL_BRASS_OUTER),
    );
    push_polygon_disc_quads(
        &mut quads,
        w,
        h,
        layout.radar_cx,
        layout.radar_cy,
        layout.radar_inner_r,
        16,
        rgba_u8_to_f32(COL_RADAR_DISC),
    );
    // Subtle crosshairs.
    let cross_t = (1.0 * layout.scale).max(0.75);
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.radar_cx - layout.radar_inner_r + 2.0 * layout.scale,
        layout.radar_cy - cross_t * 0.5,
        (layout.radar_inner_r - 2.0 * layout.scale).max(1.0) * 2.0,
        cross_t,
        rgba_u8_to_f32(COL_RADAR_CROSSHAIR),
    );
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.radar_cx - cross_t * 0.5,
        layout.radar_cy - layout.radar_inner_r + 2.0 * layout.scale,
        cross_t,
        (layout.radar_inner_r - 2.0 * layout.scale).max(1.0) * 2.0,
        rgba_u8_to_f32(COL_RADAR_CROSSHAIR),
    );
    // North marker rotated by player yaw.
    let yaw = sanitize_finite(telemetry.player_yaw_rad);
    let (sy, cy) = yaw.sin_cos();
    let north_r = layout.radar_outer_r;
    let nx = layout.radar_cx + (-sy) * north_r;
    let ny = layout.radar_cy + (-cy) * north_r;
    let n_half = (3.5 * layout.scale).max(1.0);
    push_rect_quad(
        &mut quads,
        w,
        h,
        nx - n_half,
        ny - n_half,
        n_half * 2.0,
        n_half * 2.0,
        rgba_u8_to_f32(COL_CRIMSON_BRIGHT),
    );
    // Ambient living-city traffic & railway tram blips (drawn under mission cars, clipped inside radar circle).
    let traffic_half = (1.8 * layout.scale).max(0.8);
    let tram_half = (2.5 * layout.scale).max(1.1);
    let blip_half = (2.6 * layout.scale).max(1.0);
    for blip in &telemetry.traffic_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            match blip.kind {
                RadarBlipKind::TrafficCar => {
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - traffic_half,
                        by - traffic_half,
                        traffic_half * 2.0,
                        traffic_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_TRAFFIC_AMBER),
                    );
                }
                RadarBlipKind::MissionCar => {
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - blip_half,
                        by - blip_half,
                        blip_half * 2.0,
                        blip_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_CAR_GOLD),
                    );
                }
                RadarBlipKind::RailwayTram => {
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        tram_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_TRAM_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        tram_half,
                        rgba_u8_to_f32(COL_RADAR_TRAM_STEEL_BLUE),
                    );
                }
                RadarBlipKind::Objective => {
                    let obj_half = (3.4 * layout.scale).max(1.4);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        obj_half + (1.0 * layout.scale).max(0.6),
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        obj_half,
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_GOLD),
                    );
                }
                RadarBlipKind::Pursuer => {
                    let pulse = if (telemetry.fps_or_tick / 10).is_multiple_of(2) {
                        1.2
                    } else {
                        0.9
                    };
                    let ring_half = (3.6 * layout.scale * pulse).max(1.5);
                    let dot_half = (2.8 * layout.scale).max(1.1);
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - ring_half,
                        by - ring_half,
                        ring_half * 2.0,
                        ring_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_PURSUER_RING),
                    );
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - dot_half,
                        by - dot_half,
                        dot_half * 2.0,
                        dot_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_PURSUER_CRIMSON),
                    );
                }
                RadarBlipKind::GasStation => {
                    let svc_half = (3.0 * layout.scale).max(1.2);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half,
                        rgba_u8_to_f32(COL_RADAR_GAS_STATION_GREEN),
                    );
                }
                RadarBlipKind::Garage => {
                    let svc_half = (2.8 * layout.scale).max(1.2);
                    let border_half = svc_half + (0.9 * layout.scale).max(0.5);
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - border_half,
                        by - border_half,
                        border_half * 2.0,
                        border_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - svc_half,
                        by - svc_half,
                        svc_half * 2.0,
                        svc_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_GARAGE_BLUE),
                    );
                }
                RadarBlipKind::Gunshop => {
                    let svc_half = (3.1 * layout.scale).max(1.3);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half,
                        rgba_u8_to_f32(COL_RADAR_GUNSHOP_CRIMSON),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        (svc_half * 0.42).max(0.6),
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_GOLD),
                    );
                }
            }
        }
    }
    // Radar mission car blips (clipped strictly inside radar circle).
    for (idx, &car_xz) in telemetry.radar_cars.iter().enumerate() {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            car_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let color = if idx % 2 == 0 {
                COL_RADAR_CAR_CYAN
            } else {
                COL_RADAR_CAR_GOLD
            };
            push_rect_quad(
                &mut quads,
                w,
                h,
                layout.radar_cx + ox - blip_half,
                layout.radar_cy + oy - blip_half,
                blip_half * 2.0,
                blip_half * 2.0,
                rgba_u8_to_f32(color),
            );
        }
    }
    // Hostile gangster/enemy crimson diamond blips (clipped strictly inside radar circle).
    let hostile_half = (3.3 * layout.scale).max(1.3);
    for &hostile_xz in &telemetry.hostile_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            hostile_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            push_diamond_quad(
                &mut quads,
                w,
                h,
                bx,
                by,
                hostile_half + (0.9 * layout.scale).max(0.5),
                rgba_u8_to_f32([18, 4, 4, 235]),
            );
            push_diamond_quad(
                &mut quads,
                w,
                h,
                bx,
                by,
                hostile_half,
                rgba_u8_to_f32(COL_RADAR_HOSTILE_CRIMSON),
            );
        }
    }
    // Nearby wall Medkit bright emerald green cross blip.
    if let Some(medkit_xz) = telemetry.medkit_blip {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            medkit_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            let arm = (3.6 * layout.scale).max(1.4);
            let thick = (1.6 * layout.scale).max(0.8);
            push_rect_quad(
                &mut quads,
                w,
                h,
                bx - arm,
                by - thick * 0.5,
                arm * 2.0,
                thick,
                rgba_u8_to_f32(COL_RADAR_MEDKIT_EMERALD),
            );
            push_rect_quad(
                &mut quads,
                w,
                h,
                bx - thick * 0.5,
                by - arm,
                thick,
                arm * 2.0,
                rgba_u8_to_f32(COL_RADAR_MEDKIT_EMERALD),
            );
        }
    }
    objectives::draw_compass(&layout, telemetry, |tip, end, radius, color| {
        push_segment_quad(
            &mut quads,
            w,
            h,
            tip,
            end,
            2.0 * radius,
            rgba_u8_to_f32(color),
        );
    });
    // Player chevron at center (two angled segments forming upward '^').
    let chev_len = (7.0 * layout.scale).max(2.0);
    let chev_w = (2.0 * layout.scale).max(0.9);
    push_segment_quad(
        &mut quads,
        w,
        h,
        [layout.radar_cx, layout.radar_cy - chev_len * 0.7],
        [
            layout.radar_cx - chev_len * 0.65,
            layout.radar_cy + chev_len * 0.55,
        ],
        chev_w,
        rgba_u8_to_f32(COL_IVORY_BRIGHT),
    );
    push_segment_quad(
        &mut quads,
        w,
        h,
        [layout.radar_cx, layout.radar_cy - chev_len * 0.7],
        [
            layout.radar_cx + chev_len * 0.65,
            layout.radar_cy + chev_len * 0.55,
        ],
        chev_w,
        rgba_u8_to_f32(COL_IVORY_BRIGHT),
    );

    // 2. Bottom-left health & status card.
    let bw = (2.0 * layout.scale).max(1.0);
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.card_x,
        layout.card_y,
        layout.card_w,
        layout.card_h,
        rgba_u8_to_f32(COL_BRASS_OUTER),
    );
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.card_x + bw,
        layout.card_y + bw,
        (layout.card_w - 2.0 * bw).max(1.0),
        (layout.card_h - 2.0 * bw).max(1.0),
        rgba_u8_to_f32(COL_PANEL_BG),
    );
    // Health bar track.
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        rgba_u8_to_f32(COL_PANEL_RECESS),
    );
    let health_frac = health_fraction(telemetry.health, telemetry.max_health);
    if health_frac > 0.0 {
        let fill_w = (layout.bar_w * health_frac).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.bar_x,
            layout.bar_y,
            fill_w,
            layout.bar_h,
            rgba_u8_to_f32(health_bar_color(health_frac)),
        );
    }

    // 3. Bottom-right analog speedometer dial for the driver.
    if telemetry.show_vehicle_instruments() {
        push_polygon_disc_quads(
            &mut quads,
            w,
            h,
            layout.speedo_cx,
            layout.speedo_cy,
            layout.speedo_outer_r,
            20,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_polygon_disc_quads(
            &mut quads,
            w,
            h,
            layout.speedo_cx,
            layout.speedo_cy,
            layout.speedo_inner_r,
            20,
            rgba_u8_to_f32(COL_DIAL_FACE),
        );
        // 13 major tick marks (0..=120).
        for step in 0..=12 {
            let t = step as f32 / 12.0;
            let angle = dial_angle_for_norm(t);
            let (dx, dy) = dial_dir(angle);
            let r_out = layout.speedo_inner_r - 2.5 * layout.scale;
            let r_in = layout.speedo_inner_r - 9.5 * layout.scale;
            let color = if step >= 10 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_IVORY
            };
            push_segment_quad(
                &mut quads,
                w,
                h,
                [layout.speedo_cx + dx * r_in, layout.speedo_cy + dy * r_in],
                [layout.speedo_cx + dx * r_out, layout.speedo_cy + dy * r_out],
                (1.6 * layout.scale).max(0.8),
                rgba_u8_to_f32(color),
            );
        }
        // Redline arc segments (75%..100%).
        let redline_color = if sanitize_unit(telemetry.car_rpm_norm) > 0.78 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_CRIMSON
        };
        let r_arc = layout.speedo_inner_r - 4.0 * layout.scale;
        for seg in 0..6 {
            let t0 = 0.75 + 0.25 * (seg as f32 / 6.0);
            let t1 = 0.75 + 0.25 * ((seg + 1) as f32 / 6.0);
            let (x0, y0) = dial_dir(dial_angle_for_norm(t0));
            let (x1, y1) = dial_dir(dial_angle_for_norm(t1));
            push_segment_quad(
                &mut quads,
                w,
                h,
                [layout.speedo_cx + x0 * r_arc, layout.speedo_cy + y0 * r_arc],
                [layout.speedo_cx + x1 * r_arc, layout.speedo_cy + y1 * r_arc],
                (2.4 * layout.scale).max(1.0),
                rgba_u8_to_f32(redline_color),
            );
        }
        // Crimson speedometer needle.
        let speed_norm = speed_dial_norm(telemetry.speed_kmh, telemetry.speedometer_mph);
        let needle_angle = dial_angle_for_norm(speed_norm);
        let (nx, ny) = dial_dir(needle_angle);
        let tip_r = layout.speedo_inner_r - 11.0 * layout.scale;
        let tail_r = 9.0 * layout.scale;
        push_segment_quad(
            &mut quads,
            w,
            h,
            [
                layout.speedo_cx - nx * tail_r,
                layout.speedo_cy - ny * tail_r,
            ],
            [layout.speedo_cx + nx * tip_r, layout.speedo_cy + ny * tip_r],
            (2.8 * layout.scale).max(1.0),
            rgba_u8_to_f32(COL_CRIMSON_BRIGHT),
        );
        // Brass center cap.
        let cap_r = (4.5 * layout.scale).max(1.5);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.speedo_cx - cap_r,
            layout.speedo_cy - cap_r,
            cap_r * 2.0,
            cap_r * 2.0,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        // Gear badge frame.
        let gb_w = (20.0 * layout.scale).max(5.0);
        let gb_h = (14.0 * layout.scale).max(4.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.speedo_cx - gb_w * 0.5,
            layout.speedo_cy + 14.0 * layout.scale,
            gb_w,
            gb_h,
            rgba_u8_to_f32(COL_BRASS_SHADOW),
        );
    }

    // 4. Bottom-center gold-bordered subtitle bar (only when subtitle_text is non-empty).
    if let Some(sub_rect) = subtitle_bar_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let sb_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            sub_rect.x,
            sub_rect.y,
            sub_rect.w,
            sub_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            sub_rect.x + sb_bw,
            sub_rect.y + sb_bw,
            (sub_rect.w - 2.0 * sb_bw).max(1.0),
            (sub_rect.h - 2.0 * sb_bw).max(1.0),
            rgba_u8_to_f32(COL_SUBTITLE_BG),
        );
    }

    // 5. Top-right compact Mission Objective card (only when objective_text is non-empty).
    if let Some(obj_rect) =
        objective_card_geometry(viewport[0], viewport[1], &layout, telemetry, None)
    {
        let obj_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            obj_rect.x,
            obj_rect.y,
            obj_rect.w,
            obj_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            obj_rect.x + obj_bw,
            obj_rect.y + obj_bw,
            (obj_rect.w - 2.0 * obj_bw).max(1.0),
            (obj_rect.h - 2.0 * obj_bw).max(1.0),
            rgba_u8_to_f32(COL_PANEL_BG),
        );
        let rule_y = obj_rect.y + obj_rect.header_h;
        if rule_y + 1.0 < obj_rect.y + obj_rect.h {
            push_rect_quad(
                &mut quads,
                w,
                h,
                obj_rect.x + (8.0 * layout.scale).max(2.0),
                rule_y,
                (obj_rect.w - (16.0 * layout.scale).max(4.0)).max(1.0),
                (1.0 * layout.scale).max(0.8),
                rgba_u8_to_f32(COL_BRASS_SHADOW),
            );
        }
    }

    // 6. Top-center 1930s Police alert badge (Speeding / Wanted).
    if let Some(pol_rect) = police_alert_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let pol_bw = (1.5 * layout.scale).max(1.0);
        let (border_col, bg_col) = match pol_rect.kind {
            PoliceAlertKind::Wanted => (COL_BRASS_HIGHLIGHT, COL_POLICE_NAVY_WANTED_BG),
            PoliceAlertKind::Speeding | PoliceAlertKind::None => {
                (COL_BRASS_OUTER, COL_POLICE_NAVY_BG)
            }
        };
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.x,
            pol_rect.y,
            pol_rect.w,
            pol_rect.h,
            rgba_u8_to_f32(border_col),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.x + pol_bw,
            pol_rect.y + pol_bw,
            (pol_rect.w - 2.0 * pol_bw).max(1.0),
            (pol_rect.h - 2.0 * pol_bw).max(1.0),
            rgba_u8_to_f32(bg_col),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.bar_x,
            pol_rect.bar_y,
            pol_rect.bar_w,
            pol_rect.bar_h,
            rgba_u8_to_f32(COL_PANEL_RECESS),
        );
        if pol_rect.progress > 0.0 {
            let fill_w = (pol_rect.bar_w * pol_rect.progress).max(1.0);
            let siren_flip = (telemetry.fps_or_tick / 12).is_multiple_of(2);
            let (first_col, second_col) = if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            };
            let split_w = fill_w * 0.5;
            push_rect_quad(
                &mut quads,
                w,
                h,
                pol_rect.bar_x,
                pol_rect.bar_y,
                split_w.max(0.5),
                pol_rect.bar_h,
                rgba_u8_to_f32(first_col),
            );
            if fill_w > split_w {
                push_rect_quad(
                    &mut quads,
                    w,
                    h,
                    pol_rect.bar_x + split_w,
                    pol_rect.bar_y,
                    (fill_w - split_w).max(0.5),
                    pol_rect.bar_h,
                    rgba_u8_to_f32(second_col),
                );
            }
        }
    }

    // 7. Bottom-left dark-amber weapon / holster & ammo card.
    if let Some(wpn_rect) = weapon_card_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let wpn_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x,
            wpn_rect.y,
            wpn_rect.w,
            wpn_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x + wpn_bw,
            wpn_rect.y + wpn_bw,
            (wpn_rect.w - 2.0 * wpn_bw).max(1.0),
            (wpn_rect.h - 2.0 * wpn_bw).max(1.0),
            rgba_u8_to_f32(COL_WEAPON_PANEL_BG),
        );
        let stripe_col = if wpn_rect.holstered {
            COL_WEAPON_AMBER_ACCENT
        } else if matches!(telemetry.weapon_ammo, Some((0, _))) {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x + wpn_bw + (2.0 * layout.scale).max(1.0),
            wpn_rect.y + wpn_bw + (2.0 * layout.scale).max(1.0),
            (3.0 * layout.scale).max(1.0),
            (wpn_rect.h - 2.0 * wpn_bw - (4.0 * layout.scale).max(2.0)).max(1.0),
            rgba_u8_to_f32(stripe_col),
        );
    }

    // 8. Warm-ivory headlights indicator pill beside the driver's speedometer.
    if let Some(hl_rect) = headlights_pill_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let hl_bw = (1.2 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x,
            hl_rect.y,
            hl_rect.w,
            hl_rect.h,
            rgba_u8_to_f32(COL_HEADLIGHT_IVORY_BORDER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x + hl_bw,
            hl_rect.y + hl_bw,
            (hl_rect.w - 2.0 * hl_bw).max(1.0),
            (hl_rect.h - 2.0 * hl_bw).max(1.0),
            rgba_u8_to_f32(COL_HEADLIGHT_PILL_BG),
        );
        let lamp_s = (4.5 * layout.scale)
            .max(1.5)
            .min((hl_rect.h - 2.0 * hl_bw).max(1.0));
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x + hl_bw + (3.5 * layout.scale).max(1.0),
            hl_rect.y + (hl_rect.h - lamp_s) * 0.5,
            lamp_s,
            lamp_s,
            rgba_u8_to_f32(COL_HEADLIGHT_IVORY_GLOW),
        );
    }

    // 9. Top-center 1930s crimson/gold mission banner (when mission_banner is non-empty).
    if let Some(banner) = mission_banner_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let bn_bw = (1.8 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            banner.x,
            banner.y,
            banner.w,
            banner.h,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            banner.x + bn_bw,
            banner.y + bn_bw,
            (banner.w - 2.0 * bn_bw).max(1.0),
            (banner.h - 2.0 * bn_bw).max(1.0),
            rgba_u8_to_f32(COL_MISSION_BANNER_BG),
        );
    }

    // 10. Centered 1930s modal overlay (scene selector, options submenu, or pause menu).
    let active_modal = telemetry
        .scene_selector
        .as_ref()
        .map(|s| {
            modal_menu_geometry(
                viewport[0],
                viewport[1],
                &s.title,
                &s.items,
                s.selected_index,
                &s.footer_hint,
            )
        })
        .or_else(|| {
            telemetry.options_menu.as_ref().map(|o| {
                modal_menu_geometry(
                    viewport[0],
                    viewport[1],
                    &o.title,
                    &o.items,
                    o.selected_index,
                    &o.footer_hint,
                )
            })
        })
        .or_else(|| {
            telemetry.pause_menu.as_ref().map(|p| {
                modal_menu_geometry(
                    viewport[0],
                    viewport[1],
                    &p.title,
                    &p.items,
                    p.selected_index,
                    &p.footer_hint,
                )
            })
        });
    if let Some(modal) = active_modal {
        push_rect_quad(
            &mut quads,
            w,
            h,
            0.0,
            0.0,
            w,
            h,
            rgba_u8_to_f32(COL_MODAL_SCRIM),
        );
        let mbw = (2.0 * modal.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            modal.x,
            modal.y,
            modal.w,
            modal.h,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            modal.x + mbw,
            modal.y + mbw,
            (modal.w - 2.0 * mbw).max(1.0),
            (modal.h - 2.0 * mbw).max(1.0),
            rgba_u8_to_f32(COL_MODAL_BG),
        );
    }

    quads
}

/// Push all GPU overlay quads for `telemetry` into an existing
/// [`lhr_render::OrderedScreenBatch`].
pub fn push_hud_overlay_to_batch(
    batch: &mut lhr_render::OrderedScreenBatch<'_>,
    telemetry: &LiveHudTelemetry,
    viewport: [u32; 2],
) -> Result<(), String> {
    for quad in build_hud_overlay_vertices(telemetry, viewport) {
        batch.push(hud_quad_to_render_mesh(&quad))?;
    }
    Ok(())
}

/// Render the full 1930s Mafia HUD (including crisp 5x7 bitmap typography and
/// anti-aliased speedometer needle) into a transparent RGBA8
/// [`lhr_render::Texture`] ready for `Renderer::update_texture` +
/// `Renderer::render_scene_frame_with_overlay`.
pub fn build_hud_overlay_texture(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
) -> lhr_render::Texture {
    build_hud_overlay_texture_with_assets(width, height, telemetry, None)
}

/// Render the full Mafia 1 HUD into a transparent RGBA8 [`lhr_render::Texture`],
/// using real PC Mafia 1 HUD textures and Czech bitmap fonts when `assets` is
/// `Some`, or falling back cleanly to procedural 1930s graphics when `None`.
pub fn build_hud_overlay_texture_with_assets(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) -> lhr_render::Texture {
    let mut rgba = Vec::new();
    let [width, height] =
        build_hud_overlay_texture_with_assets_into(width, height, telemetry, assets, &mut rgba);
    lhr_render::Texture {
        width,
        height,
        rgba,
        repeat: [false, false],
    }
}

/// Render the full Mafia 1 HUD into a caller-owned RGBA8 scratch buffer,
/// clearing and reusing its existing heap capacity instead of allocating a
/// fresh multi-megabyte buffer on every frame.
///
/// Returns the clamped `[width, height]` dimensions actually rasterized into
/// `rgba_scratch` (whose length is set to `width * height * 4`).
pub fn build_hud_overlay_texture_with_assets_into(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
    rgba_scratch: &mut Vec<u8>,
) -> [u32; 2] {
    let width = width.max(1);
    let height = height.max(1);
    let byte_len = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    rgba_scratch.clear();
    rgba_scratch.resize(byte_len, 0);
    composite_hud_rgba8_with_assets(rgba_scratch, width, height, telemetry, assets);
    [width, height]
}

fn transparent_hud_texture([width, height]: [u32; 2]) -> lhr_render::Texture {
    let width = width.max(1);
    let height = height.max(1);
    lhr_render::Texture {
        width,
        height,
        rgba: vec![
            0;
            (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
        ],
        repeat: [false, false],
    }
}

impl PauseMenuOverlay {
    /// A script dialog owns the entire foreground. Leave the game scene
    /// visible under the scrim without adding the player HUD or radar.
    pub fn build_texture(
        &self,
        viewport: [u32; 2],
        assets: Option<&MafiaHudAssets>,
    ) -> lhr_render::Texture {
        let mut texture = transparent_hud_texture(viewport);
        let mut canvas = Canvas {
            rgba: &mut texture.rgba,
            width: texture.width as i32,
            height: texture.height as i32,
        };
        draw_pause_menu_overlay(&mut canvas, self, assets);
        texture
    }
}

/// Create a fullscreen design-canvas overlay [`lhr_render::Mesh`] carrying a
/// HUD [`lhr_render::Texture`] for `Renderer::render_scene_frame_with_overlay`.
pub fn build_hud_overlay_mesh(
    design: [f32; 2],
    texture: Arc<lhr_render::Texture>,
) -> lhr_render::Mesh {
    let dw = if design[0].is_finite() && design[0] > 0.0 {
        design[0]
    } else {
        texture.width as f32
    };
    let dh = if design[1].is_finite() && design[1] > 0.0 {
        design[1]
    } else {
        texture.height as f32
    };
    lhr_render::Mesh {
        vertices: vec![
            lhr_render::Vertex {
                position: [0.0, 0.0, 0.0],
                uv: [0.0, 0.0],
            },
            lhr_render::Vertex {
                position: [dw, 0.0, 0.0],
                uv: [1.0, 0.0],
            },
            lhr_render::Vertex {
                position: [dw, dh, 0.0],
                uv: [1.0, 1.0],
            },
            lhr_render::Vertex {
                position: [0.0, dh, 0.0],
                uv: [0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: Some(texture),
        material: lhr_render::RenderMaterial::Legacy,
    }
}

fn pixel_to_ndc(px: f32, py: f32, vw: f32, vh: f32) -> [f32; 2] {
    let x = ((sanitize_finite(px) / vw) * 2.0 - 1.0).clamp(-2.0, 2.0);
    let y = (1.0 - (sanitize_finite(py) / vh) * 2.0).clamp(-2.0, 2.0);
    [x, y]
}

fn make_hud_quad(corners: [[f32; 2]; 4], vw: f32, vh: f32, color: [f32; 4]) -> HudQuad {
    let pixel_positions = [
        [
            sanitize_finite(corners[0][0]),
            sanitize_finite(corners[0][1]),
        ],
        [
            sanitize_finite(corners[1][0]),
            sanitize_finite(corners[1][1]),
        ],
        [
            sanitize_finite(corners[2][0]),
            sanitize_finite(corners[2][1]),
        ],
        [
            sanitize_finite(corners[3][0]),
            sanitize_finite(corners[3][1]),
        ],
    ];
    let ndc_positions = [
        pixel_to_ndc(pixel_positions[0][0], pixel_positions[0][1], vw, vh),
        pixel_to_ndc(pixel_positions[1][0], pixel_positions[1][1], vw, vh),
        pixel_to_ndc(pixel_positions[2][0], pixel_positions[2][1], vw, vh),
        pixel_to_ndc(pixel_positions[3][0], pixel_positions[3][1], vw, vh),
    ];
    HudQuad {
        pixel_positions,
        ndc_positions,
        color: [
            sanitize_unit(color[0]),
            sanitize_unit(color[1]),
            sanitize_unit(color[2]),
            sanitize_unit(color[3]),
        ],
    }
}

fn push_rect_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(make_hud_quad(
        [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        vw,
        vh,
        color,
    ));
}

fn push_diamond_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    cx: f32,
    cy: f32,
    half_radius: f32,
    color: [f32; 4],
) {
    if !cx.is_finite() || !cy.is_finite() || !half_radius.is_finite() || half_radius <= 0.0 {
        return;
    }
    out.push(make_hud_quad(
        [
            [cx, cy - half_radius],
            [cx + half_radius, cy],
            [cx, cy + half_radius],
            [cx - half_radius, cy],
        ],
        vw,
        vh,
        color,
    ));
}

fn push_segment_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    p0: [f32; 2],
    p1: [f32; 2],
    thickness: f32,
    color: [f32; 4],
) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let half = (thickness * 0.5).max(0.4);
    let nx = -dy / len * half;
    let ny = dx / len * half;
    out.push(make_hud_quad(
        [
            [p0[0] + nx, p0[1] + ny],
            [p1[0] + nx, p1[1] + ny],
            [p1[0] - nx, p1[1] - ny],
            [p0[0] - nx, p0[1] - ny],
        ],
        vw,
        vh,
        color,
    ));
}

/// Approximate a filled disc as radial trapezoid/triangle-pair quads around
/// `(cx, cy)`.
fn push_polygon_disc_quads(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    segments: usize,
    color: [f32; 4],
) {
    if radius <= 0.0 || segments < 4 {
        return;
    }
    // Pair adjacent wedges into quads `[center, v0, v1, v2]`.
    let pairs = (segments / 2).max(2);
    let total = pairs * 2;
    for i in 0..pairs {
        let a0 = (i * 2) as f32 / total as f32 * TAU;
        let a1 = (i * 2 + 1) as f32 / total as f32 * TAU;
        let a2 = (i * 2 + 2) as f32 / total as f32 * TAU;
        let v0 = [cx + a0.cos() * radius, cy + a0.sin() * radius];
        let v1 = [cx + a1.cos() * radius, cy + a1.sin() * radius];
        let v2 = [cx + a2.cos() * radius, cy + a2.sin() * radius];
        out.push(make_hud_quad([[cx, cy], v0, v1, v2], vw, vh, color));
    }
}

// ============================================================================
// GPU 2D HUD Sprite Batch Builder (`HudSpriteBatch`)
// ============================================================================

const NO_CLIP: [f32; 4] = [0.0; 4];
const UNIT_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// Returns `true` ONLY for rare/static fullscreen modals & overlays where the
/// fingerprinted CPU RGBA8 overlay has zero steady-state cost.
///
/// Returns `false` for normal on-foot play, driving, combat, police pursuit,
/// and cutscenes so 100% of live gameplay HUD rendering runs on the GPU
/// `HudSpriteBatch` path without per-frame CPU rasterization or PCIe uploads.
pub fn hud_uses_cpu_fallback(telemetry: &LiveHudTelemetry, script_menu_open: bool) -> bool {
    script_menu_open
        || telemetry.carcyclopedia.is_some()
        || telemetry.credits_screen.is_some()
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
        || telemetry.full_map_open
        || telemetry
            .championship_hud
            .as_ref()
            .is_some_and(|c| c.show_modal)
        || telemetry.sniper_scope_active
        || telemetry.game_over
        || telemetry.busted
        || telemetry.campaign_failed
}

/// Build a complete GPU 2D HUD sprite batch (`lhr_render::HudSpriteBatch`) for
/// live in-game driving, on-foot combat, police pursuit, and cutscene states.
///
/// Reuses immutable pre-baked textures from `atlas` (`GpuHudAtlasCache`) and
/// emits strictly finite, run-coalesced vertices matching the layout,
/// typography, colors, and proportions of the CPU HUD compositor.
pub fn build_gpu_hud_sprite_batch(
    telemetry: &LiveHudTelemetry,
    width: u32,
    height: u32,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    if width == 0 || height == 0 {
        return batch;
    }

    let layout = HudLayout::for_telemetry(width, height, telemetry);

    // Cutscene mode: widescreen letterbox bars, cutscene subtitles, and fade/overlay texture.
    if telemetry.cutscene_letterbox {
        emit_gpu_cutscene_letterbox(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_cutscene_fade_overlay(&mut batch, width, height, telemetry, atlas);
        return batch;
    }

    // 1. World-2D screen overlays (rain streaks, damage flash vignette, blood splash).
    emit_gpu_rain_streaks(&mut batch, width, height, telemetry);
    emit_gpu_damage_flash(&mut batch, width, height, telemetry);
    emit_gpu_blood_splash(&mut batch, width, height, telemetry);

    let championship = telemetry.championship_hud.as_ref();
    let in_setup = championship.is_some_and(|c| c.show_modal);

    // 2. Top-left mini-radar (or race circuit minimap when `race_route` is active).
    if !in_setup {
        emit_gpu_radar_widget(&mut batch, &layout, telemetry, atlas);
    }

    // 3. Standard gameplay widgets (cash, compass, health, weapon/ammo, crouch, crosshair, car damage).
    if championship.is_none() {
        emit_gpu_cash_badge(&mut batch, width, height, &layout, telemetry, assets, atlas);
        if !telemetry.full_map_open {
            emit_gpu_compass_dial(&mut batch, width, height, &layout, telemetry, atlas);
        }
        emit_gpu_health_card(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_weapon_card(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_crouch_stance_badge(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_aim_crosshair(&mut batch, width, height, &layout, telemetry);
        if let Some(damage) = telemetry
            .car_damage_bar
            .filter(|_| !telemetry.full_map_open)
        {
            emit_gpu_car_damage_bar(&mut batch, width, height, damage, atlas);
        }
    }

    // 4. Driving instruments (speedometer/tachometer, fuel lamp, RPM sub-dial, pills, gauges).
    if telemetry.show_vehicle_instruments() && !in_setup {
        emit_gpu_speedometer_dial(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_headlights_pill(&mut batch, width, height, &layout, telemetry, assets, atlas);
        emit_gpu_speed_limiter_pill(&mut batch, width, height, &layout, telemetry, assets, atlas);
        if !telemetry.full_map_open {
            emit_gpu_vehicle_gauges(&mut batch, width, height, &layout, telemetry, assets, atlas);
        }
    }

    // 5. Top/bottom session messages, police alert/pursuit, banners, prompts, subtitles, objectives.
    if let Some(champ) = championship {
        if !champ.show_modal {
            emit_gpu_race_strip(
                &mut batch, width, height, &layout, telemetry, champ, assets, atlas,
            );
        }
    } else {
        emit_gpu_session_messages(&mut batch, width, height, &layout, telemetry, assets, atlas);
    }

    // 6. Optional fullscreen cutscene fade / overlay texture (e.g. mission fade-in/out).
    emit_gpu_cutscene_fade_overlay(&mut batch, width, height, telemetry, atlas);

    batch
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GpuTextFont {
    Hud,
    Title,
}

fn active_hud_font<'a>(
    assets: Option<&'a MafiaHudAssets>,
    atlas: &'a GpuHudAtlasCache,
) -> Option<(&'a MafiaBitmapFont, &'a Arc<lhr_render::Texture>)> {
    Some((hud_font(assets)?, atlas.hud_font_texture()?))
}

fn active_title_font<'a>(
    assets: Option<&'a MafiaHudAssets>,
    atlas: &'a GpuHudAtlasCache,
) -> Option<(&'a MafiaBitmapFont, &'a Arc<lhr_render::Texture>)> {
    Some((title_font(assets)?, atlas.title_font_texture()?))
}

fn active_font_for_kind<'a>(
    kind: GpuTextFont,
    assets: Option<&'a MafiaHudAssets>,
    atlas: &'a GpuHudAtlasCache,
) -> Option<(&'a MafiaBitmapFont, &'a Arc<lhr_render::Texture>)> {
    match kind {
        GpuTextFont::Hud => active_hud_font(assets, atlas),
        GpuTextFont::Title => active_title_font(assets, atlas),
    }
}

/// Emit crisp GPU typography with optional 1–2 px dark drop shadow.
///
/// Uses `layout_mafia_font_glyphs` + the baked retail font atlas (full Czech
/// CP1250 + combining accents) when loaded, falling back cleanly to
/// `layout_fallback_text_glyphs` + `atlas.fallback_font_5x7` (`HudFilterMode::Nearest`).
#[allow(clippy::too_many_arguments)]
fn emit_gpu_text(
    batch: &mut HudSpriteBatch,
    x: f32,
    y: f32,
    text: &str,
    font_kind: GpuTextFont,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
    line_height_px: f32,
    fallback_scale: i32,
    color: [u8; 4],
    shadow: bool,
) {
    if text.is_empty()
        || !x.is_finite()
        || !y.is_finite()
        || !line_height_px.is_finite()
        || line_height_px <= 0.0
        || color[3] == 0
    {
        return;
    }

    let mut glyphs: Vec<PositionedGlyphQuad> = Vec::with_capacity(text.len().saturating_mul(2));
    if let Some((font, tex)) = active_font_for_kind(font_kind, assets, atlas) {
        layout_mafia_font_glyphs(font, x, y, line_height_px, text, &mut glyphs);
        if glyphs.is_empty() {
            return;
        }
        if shadow {
            let off = mafia_font_shadow_offset(line_height_px);
            let shadow_col = [0.0, 0.0, 0.0, (f32::from(color[3]) / 255.0) * 0.78];
            for g in &glyphs {
                gpu_textured_rect(
                    batch,
                    g.pos[0] + off,
                    g.pos[1] + off,
                    g.size[0],
                    g.size[1],
                    g.uv,
                    shadow_col,
                    tex,
                    HudFilterMode::Linear,
                );
            }
        }
        let fg = rgba_u8_to_f32(color);
        for g in &glyphs {
            gpu_textured_rect(
                batch,
                g.pos[0],
                g.pos[1],
                g.size[0],
                g.size[1],
                g.uv,
                fg,
                tex,
                HudFilterMode::Linear,
            );
        }
    } else {
        layout_fallback_text_glyphs(x, y, fallback_scale, text, &mut glyphs);
        if glyphs.is_empty() {
            return;
        }
        let tex = &atlas.fallback_font_5x7;
        if shadow {
            let off = fallback_scale.max(1) as f32;
            let shadow_col = [
                0.0,
                0.0,
                0.0,
                (f32::from(color[3]) / 255.0) * (165.0 / 255.0),
            ];
            for g in &glyphs {
                gpu_textured_rect(
                    batch,
                    g.pos[0] + off,
                    g.pos[1] + off,
                    g.size[0],
                    g.size[1],
                    g.uv,
                    shadow_col,
                    tex,
                    HudFilterMode::Nearest,
                );
            }
        }
        let fg = rgba_u8_to_f32(color);
        for g in &glyphs {
            gpu_textured_rect(
                batch,
                g.pos[0],
                g.pos[1],
                g.size[0],
                g.size[1],
                g.uv,
                fg,
                tex,
                HudFilterMode::Nearest,
            );
        }
    }
}

#[inline]
fn gpu_fill_rect(batch: &mut HudSpriteBatch, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || w <= 0.0
        || h <= 0.0
        || color[3] == 0
    {
        return;
    }
    batch.push_colored_quad(x, y, w, h, rgba_u8_to_f32(color));
}

fn gpu_stroke_rect(
    batch: &mut HudSpriteBatch,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    thickness: f32,
    color: [u8; 4],
) {
    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || !thickness.is_finite()
        || w <= 0.0
        || h <= 0.0
        || color[3] == 0
    {
        return;
    }
    let t = thickness.max(1.0).min(w * 0.5).min(h * 0.5);
    gpu_fill_rect(batch, x, y, w, t, color);
    gpu_fill_rect(batch, x, y + h - t, w, t, color);
    let inner_h = (h - 2.0 * t).max(0.0);
    if inner_h > 0.0 {
        gpu_fill_rect(batch, x, y + t, t, inner_h, color);
        gpu_fill_rect(batch, x + w - t, y + t, t, inner_h, color);
    }
}

/// Emit a single GPU shader-antialiased filled circle using `clip_circle`.
fn gpu_fill_circle(batch: &mut HudSpriteBatch, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    if !cx.is_finite() || !cy.is_finite() || !radius.is_finite() || radius <= 0.0 || color[3] == 0 {
        return;
    }
    let feather = 1.0_f32.min(radius * 0.5).max(0.1);
    batch.push_clipped_quad(
        cx - radius,
        cy - radius,
        radius * 2.0,
        radius * 2.0,
        [0.0, 0.0],
        [1.0, 1.0],
        rgba_u8_to_f32(color),
        [cx, cy, radius, feather],
        None,
        HudFilterMode::Linear,
    );
}

/// Emit a small polygon disc clipped against an outer `clip_circle` (e.g. radar blips).
fn gpu_fill_circle_clipped(
    batch: &mut HudSpriteBatch,
    cx: f32,
    cy: f32,
    radius: f32,
    segments: usize,
    color: [u8; 4],
    clip_circle: [f32; 4],
) {
    if !cx.is_finite()
        || !cy.is_finite()
        || !radius.is_finite()
        || radius <= 0.0
        || color[3] == 0
        || !clip_circle.iter().all(|v| v.is_finite())
    {
        return;
    }
    let pairs = (segments / 2).max(2);
    let total = pairs * 2;
    let col = rgba_u8_to_f32(color);
    for i in 0..pairs {
        let a0 = (i * 2) as f32 / total as f32 * TAU;
        let a1 = (i * 2 + 1) as f32 / total as f32 * TAU;
        let a2 = (i * 2 + 2) as f32 / total as f32 * TAU;
        let corners = [
            [cx, cy],
            [cx + a0.cos() * radius, cy + a0.sin() * radius],
            [cx + a1.cos() * radius, cy + a1.sin() * radius],
            [cx + a2.cos() * radius, cy + a2.sin() * radius],
        ];
        batch.push_quad(
            corners,
            UNIT_UVS,
            col,
            clip_circle,
            None,
            HudFilterMode::Linear,
        );
    }
}

/// Emit a closed circular ring quad strip (`segments` quads) between `r_in` and `r_out`.
#[allow(clippy::too_many_arguments)]
fn gpu_stroke_ring(
    batch: &mut HudSpriteBatch,
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    segments: usize,
    color: [u8; 4],
    clip_circle: [f32; 4],
) {
    if !cx.is_finite()
        || !cy.is_finite()
        || !r_in.is_finite()
        || !r_out.is_finite()
        || r_out <= r_in
        || r_out <= 0.0
        || segments < 4
        || color[3] == 0
        || !clip_circle.iter().all(|v| v.is_finite())
    {
        return;
    }
    let r_in = r_in.max(0.0);
    let col = rgba_u8_to_f32(color);
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let corners = [
            [cx + c0 * r_in, cy + s0 * r_in],
            [cx + c0 * r_out, cy + s0 * r_out],
            [cx + c1 * r_out, cy + s1 * r_out],
            [cx + c1 * r_in, cy + s1 * r_in],
        ];
        batch.push_quad(
            corners,
            UNIT_UVS,
            col,
            clip_circle,
            None,
            HudFilterMode::Linear,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn gpu_stroke_dial_arc(
    batch: &mut HudSpriteBatch,
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    t0: f32,
    t1: f32,
    segments: usize,
    color: [u8; 4],
) {
    if !cx.is_finite()
        || !cy.is_finite()
        || !r_in.is_finite()
        || !r_out.is_finite()
        || r_out <= r_in
        || segments == 0
        || color[3] == 0
    {
        return;
    }
    let t0 = sanitize_unit(t0);
    let t1 = sanitize_unit(t1);
    if t1 <= t0 {
        return;
    }
    let col = rgba_u8_to_f32(color);
    for i in 0..segments {
        let f0 = t0 + (t1 - t0) * (i as f32 / segments as f32);
        let f1 = t0 + (t1 - t0) * ((i + 1) as f32 / segments as f32);
        let (dx0, dy0) = dial_dir(dial_angle_for_norm(f0));
        let (dx1, dy1) = dial_dir(dial_angle_for_norm(f1));
        let corners = [
            [cx + dx0 * r_in, cy + dy0 * r_in],
            [cx + dx0 * r_out, cy + dy0 * r_out],
            [cx + dx1 * r_out, cy + dy1 * r_out],
            [cx + dx1 * r_in, cy + dy1 * r_in],
        ];
        batch.push_colored_corners(corners, col);
    }
}

fn gpu_tapered_segment(
    batch: &mut HudSpriteBatch,
    p0: [f32; 2],
    p1: [f32; 2],
    r0: f32,
    r1: f32,
    color: [u8; 4],
    clip_circle: [f32; 4],
) {
    if !p0[0].is_finite()
        || !p0[1].is_finite()
        || !p1[0].is_finite()
        || !p1[1].is_finite()
        || !r0.is_finite()
        || !r1.is_finite()
        || color[3] == 0
        || !clip_circle.iter().all(|v| v.is_finite())
    {
        return;
    }
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let nx = -dy / len;
    let ny = dx / len;
    let r0 = r0.max(0.35);
    let r1 = r1.max(0.35);
    let corners = [
        [p0[0] + nx * r0, p0[1] + ny * r0],
        [p1[0] + nx * r1, p1[1] + ny * r1],
        [p1[0] - nx * r1, p1[1] - ny * r1],
        [p0[0] - nx * r0, p0[1] - ny * r0],
    ];
    if clip_circle[2] > 0.0 {
        batch.push_quad(
            corners,
            UNIT_UVS,
            rgba_u8_to_f32(color),
            clip_circle,
            None,
            HudFilterMode::Linear,
        );
    } else {
        batch.push_colored_corners(corners, rgba_u8_to_f32(color));
    }
}

fn gpu_fill_diamond(
    batch: &mut HudSpriteBatch,
    cx: f32,
    cy: f32,
    half_r: f32,
    color: [u8; 4],
    clip_circle: [f32; 4],
) {
    if !cx.is_finite()
        || !cy.is_finite()
        || !half_r.is_finite()
        || half_r <= 0.0
        || color[3] == 0
        || !clip_circle.iter().all(|v| v.is_finite())
    {
        return;
    }
    let corners = [
        [cx, cy - half_r],
        [cx + half_r, cy],
        [cx, cy + half_r],
        [cx - half_r, cy],
    ];
    if clip_circle[2] > 0.0 {
        batch.push_quad(
            corners,
            UNIT_UVS,
            rgba_u8_to_f32(color),
            clip_circle,
            None,
            HudFilterMode::Linear,
        );
    } else {
        batch.push_colored_corners(corners, rgba_u8_to_f32(color));
    }
}

#[allow(clippy::too_many_arguments)]
fn gpu_textured_rect(
    batch: &mut HudSpriteBatch,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    color: [f32; 4],
    tex: &Arc<lhr_render::Texture>,
    filter: HudFilterMode,
) {
    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || w <= 0.0
        || h <= 0.0
        || !uv.iter().all(|v| v.is_finite())
        || !color.iter().all(|v| v.is_finite())
        || color[3] <= 0.0
    {
        return;
    }
    batch.push_textured_quad(
        x,
        y,
        w,
        h,
        [uv[0], uv[1]],
        [uv[2], uv[3]],
        color,
        Arc::clone(tex),
        filter,
    );
}

// ----------------------------------------------------------------------------
// Cutscene letterbox, fade, and optional `.rep` overlay texture
// ----------------------------------------------------------------------------

fn emit_gpu_cutscene_fade_overlay(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    atlas: &GpuHudAtlasCache,
) {
    let w = width as f32;
    let h = height as f32;
    let alpha = sanitize_unit(telemetry.cutscene_fade_alpha);

    let emit_solid_fade = |batch: &mut HudSpriteBatch, alpha: f32| {
        if alpha <= 0.004 {
            return;
        }
        let color = telemetry.cutscene_fade_color;
        let r = ((color >> 16) & 0xff) as u8;
        let g = ((color >> 8) & 0xff) as u8;
        let b = (color & 0xff) as u8;
        let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        gpu_fill_rect(batch, 0.0, 0.0, w, h, [r, g, b, a]);
    };

    if let Some(src) = telemetry.cutscene_overlay_texture.as_ref() {
        if telemetry.cutscene_overlay_opaque {
            if let Some(tex) = atlas.get_or_convert_cutscene_overlay(src, true) {
                gpu_textured_rect(
                    batch,
                    0.0,
                    0.0,
                    w,
                    h,
                    [0.0, 0.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0, 1.0],
                    &tex,
                    HudFilterMode::Linear,
                );
            }
            emit_solid_fade(batch, alpha);
        } else if alpha > 0.004 {
            if let Some(tex) = atlas.get_or_convert_cutscene_overlay(src, false) {
                gpu_textured_rect(
                    batch,
                    0.0,
                    0.0,
                    w,
                    h,
                    [0.0, 0.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0, alpha],
                    &tex,
                    HudFilterMode::Linear,
                );
            }
        }
        return;
    }

    atlas.clear_cutscene_overlay_cache();
    emit_solid_fade(batch, alpha);
}

fn emit_gpu_cutscene_letterbox(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let w = width as f32;
    let h = height as f32;
    let bar_h = ((h * 0.11).round().max(1.0)).min((h * 0.5).floor().max(1.0));
    let bottom_y = (h - bar_h).max(0.0);

    gpu_fill_rect(batch, 0.0, 0.0, w, bar_h, [0, 0, 0, 255]);
    gpu_fill_rect(batch, 0.0, bottom_y, w, bar_h, [0, 0, 0, 255]);

    if bar_h >= 2.0 && h >= 4.0 {
        let hairline = [92, 68, 32, 200];
        gpu_fill_rect(batch, 0.0, bar_h - 1.0, w, 1.0, hairline);
        gpu_fill_rect(batch, 0.0, bottom_y, w, 1.0, hairline);
    }

    let Some(raw) = telemetry.subtitle_text.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return;
    }
    let sc = layout.scale;
    if sc < 0.45 {
        return;
    }

    let sub_col = [245, 240, 224, 255];
    if let Some((font, _)) = active_hud_font(assets, atlas) {
        let mut line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let max_chars = ((w * 0.78) / (line_h * 0.55).max(4.0)).floor() as usize;
        let lines = wrap_hud_lines(&cleaned, max_chars.max(8), 2);
        if lines.is_empty() {
            return;
        }
        let max_block_h = (bar_h - 6.0).max(10.0);
        let mut total_h =
            line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        if total_h > max_block_h {
            line_h = ((max_block_h - line_gap * (lines.len().saturating_sub(1) as f32))
                / (lines.len() as f32))
                .max(9.0);
            total_h =
                line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        }
        let start_y = bottom_y + ((bar_h - total_h) * 0.5).max(2.0);
        for (idx, line) in lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            emit_gpu_text(
                batch,
                tx,
                ty,
                line,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                sub_col,
                true,
            );
        }
        return;
    }

    let mut text_scale = if sc >= 0.85 {
        hud_bitmap_text_scale(width, sc)
    } else {
        1
    };
    let line_gap = (4.0 * sc).max(2.0);
    let max_chars = (((w * 0.80) / ((6 * text_scale) as f32)).floor() as usize).max(8);
    let mut lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return;
    }
    let mut line_h = (7 * text_scale) as f32;
    let mut total_h =
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    if text_scale > 1 && total_h > (bar_h - 4.0) {
        text_scale = 1;
        let max_chars_1x = (((w * 0.80) / 6.0).floor() as usize).max(8);
        lines = wrap_hud_lines(&cleaned, max_chars_1x, 2);
        line_h = 7.0;
        total_h = line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    }
    let line_step = (line_h + line_gap).round();
    let start_y = (bottom_y + ((bar_h - total_h) * 0.5).max(2.0)).round();
    for (idx, line) in lines.iter().enumerate() {
        let lw = text_width_px(line, text_scale) as f32;
        let tx = ((w - lw) * 0.5).round();
        let ty = start_y + (idx as f32) * line_step;
        emit_gpu_text(
            batch,
            tx,
            ty,
            line,
            GpuTextFont::Hud,
            None,
            atlas,
            line_h,
            text_scale,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

// ----------------------------------------------------------------------------
// World-2D screen overlays (rain streaks, damage flash vignette, blood splash)
// ----------------------------------------------------------------------------

fn emit_gpu_rain_streaks(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
) {
    let intensity = sanitize_finite(telemetry.rain_intensity).clamp(0.0, 1.0);
    if intensity <= 0.01 {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let streak_count = ((intensity * 140.0).round() as usize).clamp(4, 140);
    let tick_phase = (telemetry.particle_tick % 100_000) as f32;
    let thickness_scale = (w / 1280.0).min(h / 720.0).clamp(0.35, 1.25);

    for i in 0..streak_count {
        let mut hash = (i as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(0xBF58_476D_1CE4_E5B9);
        hash ^= hash >> 30;
        hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        hash ^= hash >> 27;

        let u0 = ((hash & 0xFFFF) as f32) / 65535.0;
        let v0 = (((hash >> 16) & 0xFFFF) as f32) / 65535.0;
        let depth = (((hash >> 32) & 0xFFFF) as f32) / 65535.0;

        let speed_y = 0.018 + depth * 0.024;
        let wind_x = -0.0045 - depth * 0.0055;
        let x_frac = (u0 + tick_phase * wind_x).rem_euclid(1.0);
        let y_frac = (v0 + tick_phase * speed_y).rem_euclid(1.0);

        let x0 = x_frac * w;
        let y0 = y_frac * h;
        let len = (h * (0.028 + depth * 0.032)).clamp(1.0, 52.0);
        let slant = 0.22 + depth * 0.08;
        let x1 = x0 - len * slant;
        let y1 = y0 + len;

        let alpha = ((46.0 + depth * 72.0) * (0.45 + 0.55 * intensity))
            .round()
            .clamp(1.0, 165.0) as u8;
        let col = [
            lerp_u8(168, 206, depth),
            lerp_u8(192, 224, depth),
            lerp_u8(220, 248, depth),
            alpha,
        ];
        let r0 = (0.35 + depth * 0.30) * thickness_scale;
        let r1 = (0.55 + depth * 0.45) * thickness_scale;
        gpu_tapered_segment(batch, [x0, y0], [x1, y1], r0, r1, col, NO_CLIP);
    }
}

fn emit_gpu_damage_flash(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
) {
    let alpha_in = sanitize_finite(telemetry.damage_flash_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 {
        return;
    }
    let peak_a = alpha_in * 0.55;
    let w = width as f32;
    let h = height as f32;
    // Layered 3-band crimson border vignette matching `widgets_world_fx::draw_damage_flash`
    // while keeping the aiming center clear.
    for &(frac, weight) in &[
        (0.14_f32, 0.22_f32),
        (0.08_f32, 0.34_f32),
        (0.035_f32, 0.44_f32),
    ] {
        let ex = (w * frac).max(1.0);
        let ey = (h * frac).max(1.0);
        let a = (peak_a * weight * 255.0).round().clamp(1.0, 255.0) as u8;
        let col = [198, 22, 20, a];
        gpu_fill_rect(batch, 0.0, 0.0, w, ey, col);
        gpu_fill_rect(batch, 0.0, (h - ey).max(0.0), w, ey, col);
        let mid_h = (h - 2.0 * ey).max(0.0);
        if mid_h > 0.0 {
            gpu_fill_rect(batch, 0.0, ey, ex, mid_h, col);
            gpu_fill_rect(batch, (w - ex).max(0.0), ey, ex, mid_h, col);
        }
    }
}

fn emit_gpu_blood_splash(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
) {
    let alpha_in = sanitize_finite(telemetry.blood_splash_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 || is_modal_or_map_open(telemetry) {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let min_dim = w.min(h);

    const DROPLETS: [(f32, f32, f32, f32); 18] = [
        (0.055, 0.120, 0.022, 0.036),
        (0.095, 0.245, 0.013, 0.018),
        (0.042, 0.440, 0.025, 0.042),
        (0.078, 0.675, 0.018, 0.028),
        (0.115, 0.865, 0.021, 0.024),
        (0.245, 0.055, 0.019, 0.032),
        (0.410, 0.042, 0.014, 0.020),
        (0.625, 0.052, 0.020, 0.034),
        (0.790, 0.075, 0.016, 0.024),
        (0.935, 0.135, 0.024, 0.040),
        (0.905, 0.290, 0.015, 0.022),
        (0.952, 0.485, 0.026, 0.044),
        (0.918, 0.690, 0.019, 0.030),
        (0.875, 0.870, 0.022, 0.026),
        (0.715, 0.935, 0.017, 0.018),
        (0.545, 0.948, 0.015, 0.016),
        (0.350, 0.932, 0.019, 0.020),
        (0.175, 0.092, 0.011, 0.014),
    ];

    let drip_progress = (1.0 - alpha_in * 0.65).clamp(0.15, 1.0);
    let rim_a = (210.0 * alpha_in).round().clamp(1.0, 230.0) as u8;
    let body_a = (232.0 * alpha_in).round().clamp(1.0, 245.0) as u8;
    let spec_a = (135.0 * alpha_in).round().clamp(1.0, 185.0) as u8;

    for (idx, &(nx, ny, r_frac, drip_frac)) in DROPLETS.iter().enumerate() {
        let cx = nx * w;
        let cy = ny * h;
        let r = (r_frac * min_dim).clamp(0.9, 28.0);
        let drip = drip_frac * min_dim * drip_progress;

        if drip >= 1.5 {
            gpu_tapered_segment(
                batch,
                [cx, cy],
                [cx, cy + drip],
                (r * 0.44).max(0.5),
                (r * 0.14).max(0.3),
                [124, 10, 12, rim_a],
                NO_CLIP,
            );
        }
        gpu_fill_circle(batch, cx, cy, r * 1.12, [96, 8, 10, rim_a]);
        gpu_fill_circle(batch, cx, cy, r, [172, 14, 16, body_a]);
        if r >= 2.2 {
            gpu_fill_circle(
                batch,
                cx - r * 0.28,
                cy - r * 0.28,
                (r * 0.28).max(0.5),
                [232, 74, 68, spec_a],
            );
            let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
            gpu_fill_circle(
                batch,
                cx + side * r * 1.55,
                cy - r * 0.45,
                (r * 0.34).max(0.6),
                [154, 12, 14, body_a],
            );
        }
    }
}

// ----------------------------------------------------------------------------
// Mini-radar + Race circuit minimap + 50x50 Compass dial + Cash badge
// ----------------------------------------------------------------------------

fn emit_gpu_chevron(
    batch: &mut HudSpriteBatch,
    center: Vec2,
    dir: Vec2,
    r: f32,
    color: [u8; 4],
    clip_circle: [f32; 4],
) {
    let tip = center + dir * r;
    let back = center - dir * (r * 0.65);
    let side = dir.perp() * (r * 0.75);
    for (ink, radius) in [(COL_PANEL_RECESS, r * 0.38), (color, r * 0.22)] {
        for end in [back + side, back - side] {
            gpu_tapered_segment(
                batch,
                tip.to_array(),
                end.to_array(),
                radius,
                radius,
                ink,
                clip_circle,
            );
        }
    }
}

fn emit_gpu_race_minimap(
    batch: &mut HudSpriteBatch,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> bool {
    let Some(points) = &telemetry.race_route else {
        return false;
    };
    if points.len() < 3 {
        return false;
    }
    let cx = layout.radar_cx;
    let cy = layout.radar_cy;
    let r = layout.radar_outer_r;
    let sc = r / 76.0;
    let center = Vec2::new(cx, cy);
    let map_radius = r - 15.0 * sc;
    if map_radius <= 0.0 {
        return false;
    }

    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    for &point in points {
        let p = Vec2::from_array(point);
        if !p.is_finite() {
            return false;
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let origin = (lo + hi) * 0.5;
    let extent = points
        .iter()
        .map(|&p| origin.distance_squared(Vec2::from_array(p)))
        .fold(0.0_f32, f32::max)
        .sqrt();
    if !extent.is_finite() || extent < 0.001 {
        return false;
    }
    let ppm = map_radius / extent;
    let project = |pt: [f32; 2]| {
        let off = (Vec2::from_array(pt) - origin) * ppm;
        center + Vec2::new(off.x, -off.y)
    };

    gpu_fill_circle(batch, cx + sc, cy + 2.0 * sc, r + sc, COL_SHADOW);
    gpu_fill_circle(batch, cx, cy, r, [14, 23, 21, 232]);
    gpu_stroke_ring(
        batch,
        cx,
        cy,
        r - 4.0 * sc,
        r,
        32,
        COL_BRASS_SHADOW,
        NO_CLIP,
    );
    gpu_stroke_ring(
        batch,
        cx,
        cy,
        r - 2.6 * sc,
        r - sc,
        32,
        COL_BRASS_HIGHLIGHT,
        NO_CLIP,
    );
    gpu_stroke_ring(
        batch,
        cx,
        cy,
        r - 6.0 * sc,
        r - 5.2 * sc,
        32,
        COL_BRASS_OUTER,
        NO_CLIP,
    );

    let clip = [cx, cy, r - 4.0 * sc, 1.0];
    for (radius, color) in [(2.8 * sc, COL_PANEL_RECESS), (1.55 * sc, COL_IVORY)] {
        let mut prev = project(points[points.len() - 1]);
        for &point in points {
            let pos = project(point);
            gpu_tapered_segment(
                batch,
                prev.to_array(),
                pos.to_array(),
                radius,
                radius,
                color,
                clip,
            );
            prev = pos;
        }
    }

    let [px, _, pz] = telemetry.player_pos;
    let offset = project([px, pz]) - center;
    let player = (offset.is_finite() && telemetry.player_yaw_rad.is_finite())
        .then(|| center + offset.clamp_length_max(map_radius));

    for kind in [RadarBlipKind::Objective, RadarBlipKind::Pursuer] {
        for blip in telemetry.traffic_blips.iter().filter(|b| b.kind == kind) {
            let p = project(blip.world_xz);
            if !p.is_finite() || p.distance(center) > map_radius + 3.0 * sc {
                continue;
            }
            if kind == RadarBlipKind::Objective {
                gpu_fill_diamond(batch, p.x, p.y, 7.0 * sc, COL_PANEL_RECESS, clip);
                gpu_fill_diamond(batch, p.x, p.y, 5.5 * sc, COL_RADAR_OBJECTIVE_GOLD, clip);
            } else {
                gpu_fill_circle_clipped(batch, p.x, p.y, 4.3 * sc, 10, COL_PANEL_RECESS, clip);
                gpu_fill_circle_clipped(
                    batch,
                    p.x,
                    p.y,
                    3.1 * sc,
                    10,
                    COL_RADAR_PURSUER_CRIMSON,
                    clip,
                );
            }
        }
    }
    if let Some(player) = player {
        let (sin, cos) = telemetry.player_yaw_rad.sin_cos();
        gpu_fill_circle_clipped(
            batch,
            player.x,
            player.y,
            7.0 * sc,
            12,
            [17, 43, 48, 245],
            clip,
        );
        emit_gpu_chevron(
            batch,
            player,
            Vec2::new(sin, -cos),
            6.6 * sc,
            COL_IVORY_BRIGHT,
            clip,
        );
    }
    true
}

fn emit_gpu_radar_widget(
    batch: &mut HudSpriteBatch,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    atlas: &GpuHudAtlasCache,
) {
    if emit_gpu_race_minimap(batch, layout, telemetry) {
        return;
    }

    let allow_city_map = telemetry.championship_hud.is_none() && telemetry.race_route.is_none();
    let cx = layout.radar_cx;
    let cy = layout.radar_cy;
    let r_out = layout.radar_outer_r;
    let r_in = layout.radar_inner_r;
    let sc = layout.scale;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);
    let radar_clip = [cx, cy, r_in, 1.0];

    // 1. Soft drop shadow + circular dark backing disc.
    gpu_fill_circle(
        batch,
        cx + 1.5 * sc,
        cy + 2.0 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 110],
    );

    if let Some(city_map) = atlas.city_map.as_ref().filter(|_| allow_city_map) {
        gpu_fill_circle(batch, cx, cy, r_in + 0.5, [14, 18, 16, 224]);
        let map_u = 0.5 + sanitize_finite(telemetry.player_pos[0]) / 4400.0;
        let map_v = 0.5 - sanitize_finite(telemetry.player_pos[2]) / 4400.0;
        let uv_radius = 0.085_f32;
        let (sin_y, cos_y) = yaw.sin_cos();
        // Matches `mafia_hud_assets::blit_rotated_map_disc`:
        //   rx = nx * cos_y - ny * sin_y
        //   ry = nx * sin_y + ny * cos_y
        let corner_uv = |nx: f32, ny: f32| -> [f32; 2] {
            let rx = nx * cos_y - ny * sin_y;
            let ry = nx * sin_y + ny * cos_y;
            [map_u + rx * uv_radius, map_v + ry * uv_radius]
        };
        let corners = [
            [cx - r_in, cy - r_in],
            [cx + r_in, cy - r_in],
            [cx + r_in, cy + r_in],
            [cx - r_in, cy + r_in],
        ];
        let uvs = [
            corner_uv(-1.0, -1.0),
            corner_uv(1.0, -1.0),
            corner_uv(1.0, 1.0),
            corner_uv(-1.0, 1.0),
        ];
        batch.push_quad(
            corners,
            uvs,
            [1.0, 1.0, 1.0, 0.92],
            radar_clip,
            Some(Arc::clone(city_map)),
            HudFilterMode::Linear,
        );
    } else {
        gpu_fill_circle(batch, cx, cy, r_in + 0.5, COL_RADAR_DISC);
    }

    // 2. Concentric range ring + crosshairs clipped to inner disc.
    gpu_stroke_ring(
        batch,
        cx,
        cy,
        (r_in * 0.5 - 0.6 * sc).max(0.5),
        r_in * 0.5 + 0.6 * sc,
        32,
        COL_RADAR_RING,
        radar_clip,
    );
    let cross_r = (0.5 * sc).max(0.35);
    gpu_tapered_segment(
        batch,
        [cx - r_in + 1.5 * sc, cy],
        [cx + r_in - 1.5 * sc, cy],
        cross_r,
        cross_r,
        COL_RADAR_CROSSHAIR,
        radar_clip,
    );
    gpu_tapered_segment(
        batch,
        [cx, cy - r_in + 1.5 * sc],
        [cx, cy + r_in - 1.5 * sc],
        cross_r,
        cross_r,
        COL_RADAR_CROSSHAIR,
        radar_clip,
    );

    // 3. Ambient traffic, tram, and city-service blips clipped to inner disc.
    let traffic_r = (2.0 * sc).max(0.9);
    let tram_half = (2.75 * sc).max(1.25);
    let blip_r = (3.0 * sc).max(1.2);
    for blip in &telemetry.traffic_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            match blip.kind {
                RadarBlipKind::TrafficCar => {
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        traffic_r + 0.75 * sc,
                        8,
                        [8, 8, 8, 190],
                        radar_clip,
                    );
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        traffic_r,
                        8,
                        COL_RADAR_TRAFFIC_AMBER,
                        radar_clip,
                    );
                }
                RadarBlipKind::MissionCar => {
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        blip_r + 0.75 * sc,
                        8,
                        [8, 8, 8, 190],
                        radar_clip,
                    );
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        blip_r,
                        8,
                        COL_RADAR_CAR_GOLD,
                        radar_clip,
                    );
                }
                RadarBlipKind::RailwayTram => {
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        tram_half + (1.0 * sc).max(0.6),
                        COL_RADAR_TRAM_BORDER,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        tram_half,
                        COL_RADAR_TRAM_STEEL_BLUE,
                        radar_clip,
                    );
                }
                RadarBlipKind::GasStation => {
                    let svc_half = (3.1 * sc).max(1.3);
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GAS_STATION_GREEN,
                        radar_clip,
                    );
                }
                RadarBlipKind::Garage => {
                    let svc_half = (2.8 * sc).max(1.2);
                    let border_half = svc_half + (1.0 * sc).max(0.6);
                    batch.push_clipped_quad(
                        bx - border_half,
                        by - border_half,
                        border_half * 2.0,
                        border_half * 2.0,
                        [0.0, 0.0],
                        [1.0, 1.0],
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                        radar_clip,
                        None,
                        HudFilterMode::Linear,
                    );
                    batch.push_clipped_quad(
                        bx - svc_half,
                        by - svc_half,
                        svc_half * 2.0,
                        svc_half * 2.0,
                        [0.0, 0.0],
                        [1.0, 1.0],
                        rgba_u8_to_f32(COL_RADAR_GARAGE_BLUE),
                        radar_clip,
                        None,
                        HudFilterMode::Linear,
                    );
                }
                RadarBlipKind::Gunshop => {
                    let svc_half = (3.2 * sc).max(1.3);
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GUNSHOP_CRIMSON,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        (svc_half * 0.42).max(0.6),
                        COL_RADAR_OBJECTIVE_GOLD,
                        radar_clip,
                    );
                }
                RadarBlipKind::Objective | RadarBlipKind::Pursuer => {}
            }
        }
    }

    // 4. Radar mission car blips.
    for (idx, &car_xz) in telemetry.radar_cars.iter().enumerate() {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            car_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            let blip_color = if idx % 2 == 0 {
                COL_RADAR_CAR_CYAN
            } else {
                COL_RADAR_CAR_GOLD
            };
            gpu_fill_circle_clipped(
                batch,
                bx,
                by,
                blip_r + 1.0 * sc,
                8,
                [8, 8, 8, 220],
                radar_clip,
            );
            gpu_fill_circle_clipped(batch, bx, by, blip_r, 8, blip_color, radar_clip);
        }
    }

    // 5. Priority mission contacts: Objective & Pursuer.
    let obj_half = (3.6 * sc).max(1.5);
    let pursuer_r = (3.2 * sc).max(1.3);
    let pursuer_pulse = if (telemetry.fps_or_tick / 10).is_multiple_of(2) {
        1.25
    } else {
        0.92
    };
    for blip in &telemetry.traffic_blips {
        if !matches!(blip.kind, RadarBlipKind::Objective | RadarBlipKind::Pursuer) {
            continue;
        }
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            match blip.kind {
                RadarBlipKind::Objective => {
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        obj_half + (1.2 * sc).max(0.7),
                        COL_RADAR_OBJECTIVE_BORDER,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        obj_half,
                        COL_RADAR_OBJECTIVE_GOLD,
                        radar_clip,
                    );
                    gpu_fill_diamond(
                        batch,
                        bx,
                        by,
                        (obj_half * 0.35).max(0.6),
                        COL_IVORY_BRIGHT,
                        radar_clip,
                    );
                }
                RadarBlipKind::Pursuer => {
                    let ring_r = pursuer_r * pursuer_pulse + (1.5 * sc).max(0.7);
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        ring_r + (0.9 * sc).max(0.5),
                        10,
                        [12, 4, 4, 210],
                        radar_clip,
                    );
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        ring_r,
                        10,
                        COL_RADAR_PURSUER_RING,
                        radar_clip,
                    );
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        pursuer_r + (0.6 * sc).max(0.35),
                        10,
                        [24, 6, 6, 225],
                        radar_clip,
                    );
                    gpu_fill_circle_clipped(
                        batch,
                        bx,
                        by,
                        pursuer_r,
                        10,
                        COL_RADAR_PURSUER_CRIMSON,
                        radar_clip,
                    );
                }
                _ => {}
            }
        }
    }

    // 6. Hostile gangster crimson diamonds.
    let hostile_half = (3.3 * sc).max(1.3);
    for &hostile_xz in &telemetry.hostile_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            hostile_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            gpu_fill_diamond(
                batch,
                bx,
                by,
                hostile_half + (1.0 * sc).max(0.6),
                [18, 4, 4, 235],
                radar_clip,
            );
            gpu_fill_diamond(
                batch,
                bx,
                by,
                hostile_half,
                COL_RADAR_HOSTILE_CRIMSON,
                radar_clip,
            );
            gpu_fill_diamond(
                batch,
                bx,
                by,
                (hostile_half * 0.35).max(0.5),
                [255, 112, 96, 240],
                radar_clip,
            );
        }
    }

    // 7. Wall Medkit emerald cross blip.
    if let Some(medkit_xz) = telemetry.medkit_blip {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            medkit_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            let arm = (3.8 * sc).max(1.5);
            let thick = (1.3 * sc).max(0.6);
            gpu_fill_circle_clipped(
                batch,
                bx,
                by,
                arm + (1.2 * sc).max(0.6),
                10,
                [8, 22, 12, 225],
                radar_clip,
            );
            gpu_tapered_segment(
                batch,
                [bx - arm, by],
                [bx + arm, by],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                radar_clip,
            );
            gpu_tapered_segment(
                batch,
                [bx, by - arm],
                [bx, by + arm],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                radar_clip,
            );
            gpu_fill_circle_clipped(
                batch,
                bx,
                by,
                (thick * 0.72).max(0.45),
                8,
                [196, 255, 214, 245],
                radar_clip,
            );
        }
    }

    // 8. Off-radar objective edge indicator.
    objectives::draw_compass(layout, telemetry, |tip, end, radius, color| {
        gpu_tapered_segment(batch, tip, end, radius, radius, color, radar_clip);
    });

    // 9. Player heading chevron at radar center.
    let tip = [cx, cy - 6.5 * sc];
    let left_wing = [cx - 5.2 * sc, cy + 4.8 * sc];
    let right_wing = [cx + 5.2 * sc, cy + 4.8 * sc];
    let notch = [cx, cy + 1.8 * sc];
    let shadow_w = (2.1 * sc).max(0.8);
    let chev_w = (1.3 * sc).max(0.6);
    gpu_tapered_segment(
        batch, tip, left_wing, shadow_w, shadow_w, COL_SHADOW, radar_clip,
    );
    gpu_tapered_segment(
        batch, tip, right_wing, shadow_w, shadow_w, COL_SHADOW, radar_clip,
    );
    gpu_tapered_segment(
        batch,
        tip,
        left_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        radar_clip,
    );
    gpu_tapered_segment(
        batch,
        tip,
        right_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        radar_clip,
    );
    gpu_tapered_segment(
        batch,
        left_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        radar_clip,
    );
    gpu_tapered_segment(
        batch,
        right_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        radar_clip,
    );

    // 10. 32-segment brass Art-Deco multi-stepped bezel ring strip.
    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    gpu_stroke_ring(batch, cx, cy, r_in, mid_r, 32, COL_BRASS_SHADOW, NO_CLIP);
    gpu_stroke_ring(batch, cx, cy, mid_r, hi_r, 32, COL_BRASS_OUTER, NO_CLIP);
    gpu_stroke_ring(batch, cx, cy, hi_r, r_out, 32, COL_BRASS_HIGHLIGHT, NO_CLIP);

    // 11. Rotating crimson/gold North badge + "N" glyph on outer bezel.
    let (sy, cy_yaw) = yaw.sin_cos();
    let nx = cx + (-sy) * r_out;
    let ny = cy + (-cy_yaw) * r_out;
    let badge_r = (6.5 * sc).max(1.8);
    gpu_fill_circle(batch, nx, ny, badge_r, COL_CRIMSON);
    gpu_stroke_ring(
        batch,
        nx,
        ny,
        (badge_r - 1.0 * sc).max(0.5),
        badge_r,
        20,
        COL_BRASS_HIGHLIGHT,
        NO_CLIP,
    );
    if sc >= 0.55 {
        emit_gpu_text(
            batch,
            (nx - 2.5).round(),
            (ny - 3.5).round(),
            "N",
            GpuTextFont::Hud,
            None,
            atlas,
            7.0,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn emit_gpu_compass_dial(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    atlas: &GpuHudAtlasCache,
) {
    let Some(target_xz) = telemetry
        .traffic_blips
        .iter()
        .find(|blip| {
            blip.kind == RadarBlipKind::Objective
                && blip.world_xz[0].is_finite()
                && blip.world_xz[1].is_finite()
        })
        .map(|blip| blip.world_xz)
    else {
        return;
    };
    let Some(geom) = compass_dial_geometry(width, height, layout, telemetry) else {
        return;
    };

    let sc = layout.scale;
    let cx = geom.cx;
    let cy = geom.cy;
    let r_out = geom.outer_r;
    let r_in = geom.inner_r;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);

    // 1. Authentic `2int*.tga` compass face slice or procedural brass dial.
    if let Some(dial) = atlas.select_compass_dial(telemetry.is_night_mission) {
        let uv = compass_dial_uv(dial);
        gpu_textured_rect(
            batch,
            geom.x,
            geom.y,
            geom.size,
            geom.size,
            uv,
            [1.0, 1.0, 1.0, 0.96],
            dial,
            HudFilterMode::Linear,
        );
    } else {
        gpu_fill_circle(
            batch,
            cx + 1.2 * sc,
            cy + 1.5 * sc,
            r_out + 1.0 * sc,
            [0, 0, 0, 118],
        );
        let face_col = if telemetry.is_night_mission {
            [28, 25, 17, 238]
        } else {
            [20, 18, 15, 234]
        };
        gpu_fill_circle(batch, cx, cy, r_in + 0.5, face_col);
        gpu_stroke_ring(
            batch,
            cx,
            cy,
            (r_in * 0.72 - 0.5 * sc).max(0.5),
            r_in * 0.72 + 0.5 * sc,
            24,
            COL_RADAR_RING,
            NO_CLIP,
        );
        for step in 0..8 {
            let tick_angle = -yaw + (step as f32) * std::f32::consts::FRAC_PI_4;
            let (tdx, tdy) = dial_dir(tick_angle);
            let is_cardinal = step % 2 == 0;
            let t_out = r_in - 1.2 * sc;
            let t_in = r_in - if is_cardinal { 4.8 * sc } else { 3.0 * sc };
            let t_col = if step == 0 {
                COL_CRIMSON_BRIGHT
            } else if is_cardinal {
                COL_BRASS_HIGHLIGHT
            } else {
                COL_CREAM_MUTED
            };
            gpu_tapered_segment(
                batch,
                [cx + tdx * t_in, cy + tdy * t_in],
                [cx + tdx * t_out, cy + tdy * t_out],
                (0.75 * sc).max(0.4),
                (0.75 * sc).max(0.4),
                t_col,
                NO_CLIP,
            );
        }
        let mid_r = r_in + (r_out - r_in) * 0.40;
        let hi_r = r_in + (r_out - r_in) * 0.75;
        gpu_stroke_ring(batch, cx, cy, r_in, mid_r, 24, COL_BRASS_SHADOW, NO_CLIP);
        gpu_stroke_ring(batch, cx, cy, mid_r, hi_r, 24, COL_BRASS_OUTER, NO_CLIP);
        gpu_stroke_ring(batch, cx, cy, hi_r, r_out, 24, COL_BRASS_HIGHLIGHT, NO_CLIP);
    }

    // 2. Rotating North crimson tick & "N" glyph.
    let (n_dx, n_dy) = dial_dir(-yaw);
    let n_tick_in = (r_in * 0.74).max(1.0);
    let n_tick_out = (r_in * 0.98).max(1.5);
    gpu_tapered_segment(
        batch,
        [cx + n_dx * n_tick_in, cy + n_dy * n_tick_in],
        [cx + n_dx * n_tick_out, cy + n_dy * n_tick_out],
        (1.05 * sc).max(0.45),
        (1.05 * sc).max(0.45),
        COL_CRIMSON_BRIGHT,
        NO_CLIP,
    );

    // 3. Rotating crimson/gold objective needle via `push_colored_corners`.
    let dx = target_xz[0] - sanitize_finite(telemetry.player_pos[0]);
    let dz = target_xz[1] - sanitize_finite(telemetry.player_pos[2]);
    let rel_bearing = if dx * dx + dz * dz > 1e-6 {
        dx.atan2(dz) - yaw
    } else {
        0.0
    };
    let (dir_x, dir_y) = dial_dir(rel_bearing);
    let tip_len = (r_in * 0.84).max(3.0);
    let tail_len = (r_in * 0.56).max(2.0);
    let tip = [cx + dir_x * tip_len, cy + dir_y * tip_len];
    let tail = [cx - dir_x * tail_len, cy - dir_y * tail_len];
    let hub_r = (2.3 * sc).max(0.8);
    let tip_r = (0.65 * sc).max(0.35);
    let tail_r = (0.9 * sc).max(0.4);

    gpu_tapered_segment(
        batch,
        [tail[0] + 1.0 * sc, tail[1] + 1.2 * sc],
        [tip[0] + 1.0 * sc, tip[1] + 1.2 * sc],
        hub_r,
        tip_r + 0.2,
        [0, 0, 0, 140],
        NO_CLIP,
    );
    gpu_tapered_segment(
        batch,
        [cx, cy],
        tail,
        hub_r * 0.85,
        tail_r,
        COL_BRASS_HIGHLIGHT,
        NO_CLIP,
    );
    let needle_crimson = if telemetry.is_night_mission {
        [244, 52, 40, 255]
    } else {
        [224, 34, 26, 255]
    };
    gpu_tapered_segment(batch, [cx, cy], tip, hub_r, tip_r, needle_crimson, NO_CLIP);
    gpu_tapered_segment(
        batch,
        [cx + dir_x * (hub_r * 0.5), cy + dir_y * (hub_r * 0.5)],
        [cx + dir_x * (tip_len * 0.70), cy + dir_y * (tip_len * 0.70)],
        (0.8 * sc).max(0.35),
        (0.4 * sc).max(0.25),
        COL_RADAR_OBJECTIVE_GOLD,
        NO_CLIP,
    );
    let cap_r = (2.9 * sc).max(1.0);
    gpu_fill_circle(batch, cx, cy, cap_r, COL_BRASS_SHADOW);
    gpu_fill_circle(batch, cx, cy, cap_r * 0.65, COL_BRASS_HIGHLIGHT);

    if sc >= 0.75 {
        let n_pos_r = (r_in * 0.58).max(2.0);
        emit_gpu_text(
            batch,
            (cx + n_dx * n_pos_r - 2.5).round(),
            (cy + n_dy * n_pos_r - 3.5).round(),
            "N",
            GpuTextFont::Hud,
            None,
            atlas,
            7.0,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn emit_gpu_cash_badge(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(cash) = telemetry.cash_usd else {
        return;
    };
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let label = format!("${}", cash.max(0));
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let line_h = (12.0 * sc).clamp(8.5, 14.0);
    let text_w = measure_hud_text(&label, font, line_h, 1);

    let pad_x = (10.0 * sc).max(2.0);
    let badge_w = (text_w + 2.0 * pad_x)
        .max(76.0 * sc)
        .min((w * 0.40).max(12.0))
        .max(8.0);
    let badge_h = (22.0 * sc).min((h * 0.14).max(6.0)).max(5.0);
    let gap = (7.0 * sc).max(2.0);
    let max_x = (w - badge_w).max(0.0);
    let min_x = (2.0 * sc).min(max_x);
    let x = (layout.radar_cx - badge_w * 0.5).clamp(min_x, max_x);
    let y = (layout.radar_cy + layout.radar_outer_r + gap).clamp(0.0, (h - badge_h).max(0.0));

    gpu_fill_rect(
        batch,
        x + 1.5 * sc,
        y + 1.5 * sc,
        badge_w,
        badge_h,
        [0, 0, 0, 128],
    );
    gpu_fill_rect(batch, x, y, badge_w, badge_h, [16, 12, 9, 232]);
    let border_t = (1.4 * sc).max(1.0);
    gpu_stroke_rect(batch, x, y, badge_w, badge_h, border_t, COL_BRASS_OUTER);
    if badge_w > 12.0 && badge_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            x + inset,
            y + inset,
            (badge_w - 2.0 * inset).max(1.0),
            (badge_h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let tx = x + (badge_w - text_w) * 0.5;
        let ty = if font.is_some() {
            y + (badge_h - line_h) * 0.5
        } else {
            y + (badge_h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            &label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_CASH_GOLD,
            true,
        );
    }
}

// ----------------------------------------------------------------------------
// Health card, Weapon/Ammo card, Crouch badge, Crosshair, Car damage bar
// ----------------------------------------------------------------------------

fn emit_gpu_health_card(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let sc = layout.scale;
    let frac = health_fraction(telemetry.health, telemetry.max_health);

    if let Some(int_hud) = atlas.int_hud.as_ref() {
        let w = width as f32;
        let h = height as f32;
        let margin = (16.0 * sc).max(2.0);
        let plate_w = (204.0 * sc).min((w * 0.46).max(12.0));
        let plate_h = (42.0 * sc).min((h * 0.20).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (h - margin - plate_h).max(0.0);

        gpu_fill_rect(
            batch,
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        gpu_fill_rect(batch, px, py, plate_w, plate_h, [14, 11, 9, 172]);

        let health_uv = int_hud_health_uv(int_hud);
        gpu_textured_rect(
            batch,
            px,
            py,
            plate_w,
            plate_h,
            health_uv,
            [1.0, 1.0, 1.0, 0.96],
            int_hud,
            HudFilterMode::Linear,
        );

        let bar_x = px + plate_w * 0.30;
        let bar_y = py + plate_h * 0.66;
        let bar_w = (plate_w * 0.44).max(4.0);
        let bar_h = (plate_h * 0.22).max(2.5);
        gpu_fill_rect(batch, bar_x, bar_y, bar_w, bar_h, [18, 8, 8, 215]);
        gpu_stroke_rect(
            batch,
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            1.0,
            COL_BRASS_SHADOW,
        );
        if frac > 0.0 {
            let fill_w = (bar_w * frac).max(1.0);
            gpu_fill_rect(batch, bar_x, bar_y, fill_w, bar_h, COL_CRIMSON_BRIGHT);
            let hi_h = (2.0 * sc).max(1.0).min(bar_h * 0.35);
            gpu_fill_rect(batch, bar_x, bar_y, fill_w, hi_h, [255, 190, 170, 90]);
        }

        let health_val = telemetry.health.clamp(0, telemetry.max_health.max(0)) as u32;
        if let Some(numbers_tex) = atlas.numbers.as_ref() {
            let digit_w = (14.0 * sc).max(3.0).min(plate_w * 0.14);
            let digit_h = (22.0 * sc).max(4.0).min(plate_h * 0.62);
            let mut cursor_x = px + plate_w - (6.0 * sc).max(2.0) - digit_w;
            let digit_y = py + (plate_h - digit_h) * 0.5;
            let mut rem = health_val;
            for _ in 0..3 {
                let d = (rem % 10) as u8;
                let uv = numbers_digit_uv(numbers_tex, d);
                gpu_textured_rect(
                    batch,
                    cursor_x,
                    digit_y,
                    digit_w,
                    digit_h,
                    uv,
                    [1.0, 1.0, 1.0, 0.98],
                    numbers_tex,
                    HudFilterMode::Linear,
                );
                rem /= 10;
                if rem == 0 {
                    break;
                }
                cursor_x -= if d == 1 {
                    digit_w * 0.55
                } else {
                    digit_w * 0.90
                };
            }
        } else if sc >= 0.55 {
            let font = active_hud_font(assets, atlas).map(|(f, _)| f);
            let line_h = (15.0 * sc).clamp(10.0, 48.0);
            let health_str = format!("{health_val}");
            let hw = measure_hud_text(&health_str, font, line_h, 1);
            let rx = (px + plate_w - hw - 6.0 * sc).max(px + 4.0);
            let ry = py + (plate_h - line_h) * 0.5;
            let num_color = if frac < 0.28 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            emit_gpu_text(
                batch,
                rx,
                ry,
                &health_str,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                num_color,
                true,
            );
        }
        return;
    }

    // Procedural fallback health card.
    let x = layout.card_x;
    let y = layout.card_y;
    let w = layout.card_w;
    let h = layout.card_h;

    gpu_fill_rect(batch, x + 2.0 * sc, y + 2.0 * sc, w, h, [0, 0, 0, 120]);
    gpu_fill_rect(batch, x, y, w, h, COL_PANEL_BG);

    let outer_t = (2.0 * sc).max(1.0);
    gpu_stroke_rect(batch, x, y, w, h, outer_t, COL_BRASS_OUTER);
    if w > 12.0 && h > 10.0 {
        let inset = outer_t + (1.5 * sc).max(1.0);
        gpu_stroke_rect(
            batch,
            x + inset,
            y + inset,
            (w - 2.0 * inset).max(1.0),
            (h - 2.0 * inset).max(1.0),
            (1.0 * sc).max(0.7),
            COL_BRASS_SHADOW,
        );
    }

    gpu_fill_rect(
        batch,
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        COL_PANEL_RECESS,
    );
    gpu_stroke_rect(
        batch,
        layout.bar_x - 1.0,
        layout.bar_y - 1.0,
        layout.bar_w + 2.0,
        layout.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );

    if frac > 0.0 {
        let fill_w = (layout.bar_w * frac).max(1.0);
        let segs = 8usize;
        let seg_w = fill_w / (segs as f32);
        for s in 0..segs {
            let local_t = ((s as f32 + 0.5) / segs as f32) * frac;
            gpu_fill_rect(
                batch,
                layout.bar_x + (s as f32) * seg_w,
                layout.bar_y,
                seg_w + 0.25,
                layout.bar_h,
                health_bar_color(local_t),
            );
        }
        let hi_h = (2.5 * sc).max(1.0).min(layout.bar_h * 0.35);
        gpu_fill_rect(
            batch,
            layout.bar_x,
            layout.bar_y,
            fill_w,
            hi_h,
            [255, 244, 212, 72],
        );
    }
    if layout.bar_w >= 24.0 {
        for q in 1..4 {
            let qx = layout.bar_x + layout.bar_w * (q as f32 * 0.25);
            gpu_fill_rect(
                batch,
                qx,
                layout.bar_y,
                1.0,
                layout.bar_h,
                [18, 14, 12, 130],
            );
        }
    }

    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let label_x = layout.bar_x;
        let top_y = if font.is_some() {
            y + 5.0 * sc
        } else {
            y + 9.0 * sc
        };
        let health_label = if font.is_some() { "ZDRAVÍ" } else { "HEALTH" };
        emit_gpu_text(
            batch,
            label_x,
            top_y,
            health_label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY,
            true,
        );

        let health_val = telemetry.health.clamp(0, telemetry.max_health.max(0));
        let health_str = format!("{health_val}");
        let hw = measure_hud_text(&health_str, font, line_h, 1);
        let right_x = (layout.bar_x + layout.bar_w - hw).max(label_x);
        let num_color = if frac < 0.28 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        emit_gpu_text(
            batch,
            right_x,
            top_y,
            &health_str,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            num_color,
            true,
        );

        let bot_h = (11.5 * sc).clamp(8.5, 13.0);
        let bot_y = if font.is_some() {
            layout.bar_y + layout.bar_h + 4.0 * sc
        } else {
            layout.bar_y + layout.bar_h + 7.0 * sc
        };
        let mission_clean: String = telemetry.mission_label.chars().take(10).collect();
        let mode_tag = if telemetry.in_car {
            "DRIVING"
        } else {
            "ON FOOT"
        };
        let cam_clean: String = telemetry.camera_mode_label.chars().take(6).collect();
        let status_left = if mission_clean.is_empty() {
            mode_tag.to_string()
        } else {
            format!("{mission_clean} {mode_tag}")
        };
        emit_gpu_text(
            batch,
            label_x,
            bot_y,
            &status_left,
            GpuTextFont::Hud,
            assets,
            atlas,
            bot_h,
            1,
            COL_CREAM_MUTED,
            true,
        );

        if !cam_clean.is_empty() {
            let cw = measure_hud_text(&cam_clean, font, bot_h, 1);
            let cam_x = layout.bar_x + layout.bar_w - cw;
            let left_end = label_x + measure_hud_text(&status_left, font, bot_h, 1) + 4.0;
            if cam_x > left_end {
                emit_gpu_text(
                    batch,
                    cam_x,
                    bot_y,
                    &cam_clean,
                    GpuTextFont::Hud,
                    assets,
                    atlas,
                    bot_h,
                    1,
                    COL_BRASS_OUTER,
                    true,
                );
            }
        }
    }
}

fn emit_gpu_weapon_card(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let sc = layout.scale;
    let is_reloading = telemetry.reloading && !telemetry.weapon_holstered;
    let Some(geom) = weapon_card_geometry(width, height, layout, telemetry) else {
        if is_reloading {
            emit_gpu_standalone_reload_pill(batch, width, height, layout, assets, atlas);
        }
        return;
    };
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);

    if let Some(int_hud) = atlas.int_hud.as_ref() {
        let w = width as f32;
        let h = height as f32;
        let margin = (16.0 * sc).max(2.0);
        let gap = (6.0 * sc).max(2.0);
        let health_plate_h = (42.0 * sc).min((h * 0.20).max(10.0));
        let health_plate_y = (h - margin - health_plate_h).max(0.0);
        let radar_bottom = layout.radar_cy + layout.radar_outer_r;

        let plate_w = (224.0 * sc).min((w * 0.48).max(14.0));
        let plate_h = (36.0 * sc).min((h * 0.18).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (health_plate_y - gap - plate_h)
            .max(radar_bottom + gap)
            .min((health_plate_y - plate_h).max(0.0))
            .clamp(0.0, (h - plate_h).max(0.0));

        gpu_fill_rect(
            batch,
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        gpu_fill_rect(batch, px, py, plate_w, plate_h, [18, 13, 10, 188]);

        let ammo_uv = int_hud_ammo_uv(int_hud);
        gpu_textured_rect(
            batch,
            px,
            py,
            plate_w,
            plate_h,
            ammo_uv,
            [1.0, 1.0, 1.0, 0.96],
            int_hud,
            HudFilterMode::Linear,
        );

        // Holster / throwable / reload accent indicator bar.
        let bar_w = (3.0 * sc).max(1.0);
        if geom.holstered {
            gpu_fill_rect(
                batch,
                px + (2.0 * sc).max(1.0),
                py + (3.0 * sc).max(1.0),
                bar_w,
                (plate_h - (6.0 * sc).max(2.0)).max(1.0),
                COL_WEAPON_AMBER_ACCENT,
            );
        } else if let Some(kind) = geom.throwable {
            if !geom.empty_mag {
                let accent = match kind {
                    ThrowableWeaponKind::Molotov => COL_WEAPON_MOLOTOV_ORANGE,
                    ThrowableWeaponKind::Grenade => COL_WEAPON_GRENADE_OLIVE,
                };
                gpu_fill_rect(
                    batch,
                    px + (2.0 * sc).max(1.0),
                    py + (3.0 * sc).max(1.0),
                    bar_w,
                    (plate_h - (6.0 * sc).max(2.0)).max(1.0),
                    accent,
                );
            }
        }
        if is_reloading {
            let pulse = ((telemetry.fps_or_tick % 40) as f32 / 40.0).clamp(0.15, 1.0);
            let prog_h = (2.5 * sc).max(1.5);
            let prog_w = (plate_w - 8.0 * sc).max(4.0);
            gpu_fill_rect(
                batch,
                px + 4.0 * sc,
                py + plate_h - prog_h - 2.0 * sc,
                prog_w,
                prog_h,
                COL_PANEL_RECESS,
            );
            gpu_fill_rect(
                batch,
                px + 4.0 * sc,
                py + plate_h - prog_h - 2.0 * sc,
                prog_w * pulse,
                prog_h,
                COL_RELOAD_AMBER,
            );
        }

        if sc >= 0.55 {
            let line_h = (12.0 * sc).clamp(9.0, 42.0);
            let pad_x = (10.0 * sc).max(3.0);
            let text_y = if font.is_some() {
                py + (plate_h - line_h) * 0.5
            } else {
                py + (plate_h - 7.0) * 0.5
            };
            emit_gpu_text(
                batch,
                px + pad_x,
                text_y,
                &geom.weapon_name,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                COL_IVORY_BRIGHT,
                true,
            );

            let status_col = if geom.holstered {
                COL_WEAPON_HOLSTER_MUTED
            } else if is_reloading {
                COL_RELOAD_AMBER
            } else if geom.empty_mag {
                COL_CRIMSON_BRIGHT
            } else {
                match geom.throwable {
                    Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
                    Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
                    None => COL_BRASS_HIGHLIGHT,
                }
            };
            let status_str = if is_reloading {
                "PŘEBÍJENÍ..."
            } else if font.is_some() && !geom.holstered && telemetry.weapon_ammo.is_none() {
                "PŘIPRAVENO"
            } else {
                &geom.status_text
            };
            let sw = measure_hud_text(status_str, font, line_h, 1);
            let right_x = (px + plate_w - pad_x - sw).max(px + pad_x);
            let left_end = px + pad_x + measure_hud_text(&geom.weapon_name, font, line_h, 1) + 4.0;
            if right_x >= left_end {
                emit_gpu_text(
                    batch,
                    right_x,
                    text_y,
                    status_str,
                    GpuTextFont::Hud,
                    assets,
                    atlas,
                    line_h,
                    1,
                    status_col,
                    true,
                );
            }
        }
        return;
    }

    // Procedural fallback weapon card.
    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_WEAPON_PANEL_BG);

    let outer_t = (1.6 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_OUTER,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if geom.holstered {
            COL_BRASS_SHADOW
        } else {
            COL_WEAPON_AMBER_ACCENT
        };
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    let stripe_w = (3.0 * sc).max(1.0);
    let stripe_x = geom.x + outer_t + (2.5 * sc).max(1.0);
    let stripe_y = geom.y + outer_t + (2.5 * sc).max(1.0);
    let stripe_h = (geom.h - 2.0 * outer_t - (5.0 * sc).max(2.0)).max(1.0);
    let stripe_col = if geom.holstered {
        COL_WEAPON_AMBER_ACCENT
    } else if is_reloading {
        COL_RELOAD_AMBER
    } else if geom.empty_mag {
        COL_CRIMSON_BRIGHT
    } else {
        match geom.throwable {
            Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
            Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
            None => COL_BRASS_HIGHLIGHT,
        }
    };
    gpu_fill_rect(batch, stripe_x, stripe_y, stripe_w, stripe_h, stripe_col);

    if is_reloading {
        let pulse = ((telemetry.fps_or_tick % 40) as f32 / 40.0).clamp(0.15, 1.0);
        let prog_h = (2.2 * sc).max(1.2);
        let prog_x = stripe_x + stripe_w + (4.0 * sc).max(1.5);
        let prog_w = (geom.x + geom.w - geom.pad_x - prog_x).max(4.0);
        let prog_y = geom.y + geom.h - outer_t - prog_h - 1.5 * sc;
        gpu_fill_rect(batch, prog_x, prog_y, prog_w, prog_h, COL_PANEL_RECESS);
        gpu_fill_rect(
            batch,
            prog_x,
            prog_y,
            prog_w * pulse,
            prog_h,
            COL_RELOAD_AMBER,
        );
    }

    if sc >= 0.55 {
        let line_h = (12.0 * sc).clamp(9.0, 42.0);
        let text_x = stripe_x + stripe_w + (6.0 * sc).max(2.0);
        let top_y = if font.is_some() {
            geom.y + (geom.pad_y - 2.0 * sc).max(1.0)
        } else {
            geom.y + geom.pad_y
        };
        emit_gpu_text(
            batch,
            text_x,
            top_y,
            &geom.weapon_name,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );

        let bot_y = if font.is_some() {
            (geom.y + geom.h - geom.pad_y - line_h).max(top_y + line_h * 0.85)
        } else {
            (geom.y + geom.h - geom.pad_y - 7.0).max(geom.y + geom.pad_y + 9.0)
        };
        let status_col = if geom.holstered {
            COL_WEAPON_HOLSTER_MUTED
        } else if is_reloading {
            COL_RELOAD_AMBER
        } else if geom.empty_mag {
            COL_CRIMSON_BRIGHT
        } else {
            match geom.throwable {
                Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
                Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
                None => COL_BRASS_HIGHLIGHT,
            }
        };
        let status_str = if is_reloading {
            "PŘEBÍJENÍ..."
        } else if font.is_some() && !geom.holstered && telemetry.weapon_ammo.is_none() {
            "PŘIPRAVENO"
        } else {
            &geom.status_text
        };
        emit_gpu_text(
            batch,
            text_x,
            bot_y,
            status_str,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            status_col,
            true,
        );

        if !geom.holstered && !is_reloading && telemetry.weapon_ammo.is_some() {
            let tag = match geom.throwable {
                Some(ThrowableWeaponKind::Molotov) => {
                    if font.is_some() {
                        "ZÁPALNÁ"
                    } else {
                        "ZAPALNA"
                    }
                }
                Some(ThrowableWeaponKind::Grenade) => "VRH",
                None => {
                    if font.is_some() {
                        "NÁBOJE"
                    } else {
                        "NABOJE"
                    }
                }
            };
            let tag_w = measure_hud_text(tag, font, line_h, 1);
            let right_edge = geom.x + geom.w - geom.pad_x;
            let tag_x = right_edge - tag_w;
            let left_end = text_x + measure_hud_text(status_str, font, line_h, 1) + 6.0;
            if tag_x > left_end {
                emit_gpu_text(
                    batch,
                    tag_x,
                    bot_y,
                    tag,
                    GpuTextFont::Hud,
                    assets,
                    atlas,
                    line_h,
                    1,
                    COL_CREAM_MUTED,
                    true,
                );
            }
        }
    }
}

fn emit_gpu_standalone_reload_pill(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let pill_w = (128.0 * sc).min((w - layout.card_x).max(8.0)).max(8.0);
    let pill_h = (24.0 * sc).min((h * 0.16).max(6.0)).max(4.0);
    let x = layout.card_x.clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.card_y - gap - pill_h)
        .max(radar_bottom + gap)
        .min((layout.card_y - pill_h).max(0.0))
        .clamp(0.0, (h - pill_h).max(0.0));

    gpu_fill_rect(
        batch,
        x + 1.5 * sc,
        y + 1.5 * sc,
        pill_w,
        pill_h,
        [0, 0, 0, 120],
    );
    gpu_fill_rect(batch, x, y, pill_w, pill_h, COL_WEAPON_PANEL_BG);
    gpu_stroke_rect(
        batch,
        x,
        y,
        pill_w,
        pill_h,
        (1.3 * sc).max(1.0),
        COL_RELOAD_AMBER,
    );

    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let label = "PŘEBÍJENÍ...";
        let lw = measure_hud_text(label, font, line_h, 1);
        let tx = x + (pill_w - lw) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_RELOAD_AMBER,
            true,
        );
    }
}

fn emit_gpu_crouch_stance_badge(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = crouch_badge_geometry(width, height, layout, telemetry, assets) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 128],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);
    let border_t = (1.4 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_OUTER,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.50 {
        let label = "KRČENÍ";
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_BRASS_HIGHLIGHT,
            true,
        );
    }
}

fn emit_gpu_aim_crosshair(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    if telemetry.in_car
        || telemetry.weapon_holstered
        || telemetry.sniper_scope_active
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return;
    }

    let sc = layout.scale;
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let spread = sanitize_unit(telemetry.crosshair_spread);
    let hit_flash = sanitize_unit(telemetry.crosshair_hit_flash);

    let base_gap = (4.0 + spread * 14.0) * sc;
    let gap = if telemetry.crouching {
        base_gap * 0.65
    } else {
        base_gap
    };
    let tick_len = (7.5 * sc).max(1.0);
    let tick_thick = (2.0 * sc).max(1.0);
    let outline_pad = 1.0;

    let base_col: [u8; 4] = [245, 232, 196, 225];
    let crimson_col: [u8; 4] = [238, 38, 30, 248];
    let tick_col = if hit_flash > 0.01 {
        let t = (0.35 + 0.65 * hit_flash).clamp(0.0, 1.0);
        [
            lerp_u8(base_col[0], crimson_col[0], t),
            lerp_u8(base_col[1], crimson_col[1], t),
            lerp_u8(base_col[2], crimson_col[2], t),
            lerp_u8(base_col[3], crimson_col[3], t),
        ]
    } else {
        base_col
    };
    let outline_col: [u8; 4] = [10, 8, 7, 210];

    let ticks = [
        (
            cx - gap - tick_len,
            cy - tick_thick * 0.5,
            tick_len,
            tick_thick,
        ),
        (cx + gap, cy - tick_thick * 0.5, tick_len, tick_thick),
        (
            cx - tick_thick * 0.5,
            cy - gap - tick_len,
            tick_thick,
            tick_len,
        ),
        (cx - tick_thick * 0.5, cy + gap, tick_thick, tick_len),
    ];
    for (rx, ry, rw, rh) in ticks {
        gpu_fill_rect(
            batch,
            rx - outline_pad,
            ry - outline_pad,
            rw + 2.0 * outline_pad,
            rh + 2.0 * outline_pad,
            outline_col,
        );
        gpu_fill_rect(batch, rx, ry, rw, rh, tick_col);
    }

    let pip_size = (2.0 * sc).max(1.0);
    let pip_x = cx - pip_size * 0.5;
    let pip_y = cy - pip_size * 0.5;
    gpu_fill_rect(
        batch,
        pip_x - outline_pad,
        pip_y - outline_pad,
        pip_size + 2.0 * outline_pad,
        pip_size + 2.0 * outline_pad,
        outline_col,
    );
    gpu_fill_rect(batch, pip_x, pip_y, pip_size, pip_size, tick_col);

    if hit_flash > 0.01 {
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let diag_in = (3.0 * sc).max(1.0);
        let diag_out = diag_in + (5.5 * sc * (0.45 + 0.55 * hit_flash)).max(1.0);
        let hit_a = (245.0 * hit_flash).round().clamp(16.0, 248.0) as u8;
        let hit_outline_a = (180.0 * hit_flash).round().clamp(12.0, 200.0) as u8;
        let hit_col = [238, 38, 30, hit_a];
        let hit_outline = [12, 6, 6, hit_outline_a];
        let hit_r = (0.95 * sc).max(0.5);
        for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let p0 = [cx + sx * inv_sqrt2 * diag_in, cy + sy * inv_sqrt2 * diag_in];
            let p1 = [
                cx + sx * inv_sqrt2 * diag_out,
                cy + sy * inv_sqrt2 * diag_out,
            ];
            gpu_tapered_segment(
                batch,
                p0,
                p1,
                hit_r + 0.9,
                hit_r + 0.9,
                hit_outline,
                NO_CLIP,
            );
            gpu_tapered_segment(batch, p0, p1, hit_r, hit_r, hit_col, NO_CLIP);
        }
    }
}

fn emit_gpu_car_damage_bar(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    damage: f32,
    atlas: &GpuHudAtlasCache,
) {
    let w = width as f32;
    let h = height as f32;
    let screens = if w > h * 3.0 {
        3.0
    } else if w > h * 2.0 {
        2.0
    } else {
        1.0
    };
    let scale = (w / (800.0 * screens)).min(h / 600.0);
    let bar_w = (scale * 63.0).round().max(1.0);
    let bar_h = (scale * 23.0).round().max(1.0);
    let x = (w * 0.5 - scale * 32.0)
        .round()
        .clamp(0.0, (w - bar_w).max(0.0));
    let y = (h - scale * 32.0).round().clamp(0.0, (h - bar_h).max(0.0));
    let fill = crate::indicators::car_damage_bar_fraction(damage).clamp(0.0, 1.0);

    if let Some(int_hud) = atlas
        .int_hud
        .as_ref()
        .filter(|tex| tex.width >= 64 && tex.height >= 256)
    {
        let bg_uv = int_hud_car_damage_uv(int_hud, false, 1.0);
        gpu_textured_rect(
            batch,
            x,
            y,
            bar_w,
            bar_h,
            bg_uv,
            [1.0, 1.0, 1.0, 1.0],
            int_hud,
            HudFilterMode::Linear,
        );
        if fill > 0.001 {
            let fill_uv = int_hud_car_damage_uv(int_hud, true, fill);
            gpu_textured_rect(
                batch,
                x,
                y,
                (bar_w * fill).max(1.0),
                bar_h,
                fill_uv,
                [1.0, 1.0, 1.0, 1.0],
                int_hud,
                HudFilterMode::Linear,
            );
        }
    } else {
        gpu_fill_rect(batch, x, y, bar_w, bar_h, COL_PANEL_RECESS);
        gpu_fill_rect(batch, x, y, bar_w * fill, bar_h, COL_CRIMSON_BRIGHT);
        gpu_stroke_rect(batch, x, y, bar_w, bar_h, scale.max(1.0), COL_BRASS_OUTER);
    }
}

// ----------------------------------------------------------------------------
// Speedometer / Tachometer, Fuel lamp, RPM sub-dial, Headlights & Limiter pills, AUTO/PALIVO
// ----------------------------------------------------------------------------

fn car_condition_color_gpu(norm: f32) -> [u8; 4] {
    let t = sanitize_unit(norm);
    if t >= 0.5 {
        let k = (t - 0.5) * 2.0;
        [
            lerp_u8(234, 74, k),
            lerp_u8(176, 198, k),
            lerp_u8(46, 86, k),
            250,
        ]
    } else {
        let k = t * 2.0;
        [
            lerp_u8(216, 234, k),
            lerp_u8(38, 176, k),
            lerp_u8(34, 46, k),
            250,
        ]
    }
}

fn emit_gpu_speedometer_dial(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let cx = layout.speedo_cx;
    let cy = layout.speedo_cy;
    let r_out = layout.speedo_outer_r;
    let r_in = layout.speedo_inner_r;
    let sc = layout.scale;
    let px = sc.round().max(1.0) as i32;
    let vw = width as f32;
    let vh = height as f32;

    if let Some((dial, using_mph_dial)) =
        atlas.select_speedometer_dial(telemetry.is_night_mission, telemetry.speedometer_mph)
    {
        let dx0 = (cx - r_out).round();
        let dy0 = (cy - r_out).round();
        let dw = (r_out * 2.0).round().max(1.0);
        let dh = dw;

        // 1. Main `2int*.tga` speedometer dial face.
        let dial_uv = speedometer_dial_uv(dial);
        gpu_textured_rect(
            batch,
            dx0,
            dy0,
            dw,
            dh,
            dial_uv,
            [1.0, 1.0, 1.0, 0.96],
            dial,
            HudFilterMode::Linear,
        );

        let unit = dw / 180.0;
        let (speed_def, speed_val) = if using_mph_dial {
            (
                crate::indicators::NeedleDef {
                    range: 160.0,
                    ..crate::indicators::TACHOMETER_DEF_SPEED
                },
                displayed_speed(telemetry.speed_kmh, true),
            )
        } else {
            (
                crate::indicators::TACHOMETER_DEF_SPEED,
                sanitize_non_negative(telemetry.speed_kmh),
            )
        };
        let speed_cx = dx0 + speed_def.x * unit;
        let speed_cy = dy0 + speed_def.y * unit;
        let needle =
            crate::indicators::compute_needle_corners(&speed_def, speed_val, [dx0, dy0], [unit; 2]);
        let midpoint = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let tail = midpoint(needle.tail_left, needle.tail_right);
        let tip = midpoint(needle.tip_left, needle.tip_right);
        let tail_r = (2.2 * sc).max(0.8);
        let tip_r = (0.8 * sc).max(0.4);
        let needle_col = if telemetry.is_night_mission {
            [220, 42, 32, 255]
        } else {
            [116, 19, 13, 255]
        };

        // 2. Speed needle shadow + tapered body + center cap.
        gpu_tapered_segment(
            batch,
            [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
            [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
            tail_r + 0.3,
            tip_r + 0.2,
            [0, 0, 0, 145],
            NO_CLIP,
        );
        gpu_tapered_segment(batch, tail, tip, tail_r, tip_r, needle_col, NO_CLIP);
        let cap_r = (4.5 * sc).max(1.5);
        gpu_fill_circle(batch, speed_cx, speed_cy, cap_r, COL_BRASS_SHADOW);
        gpu_fill_circle(batch, speed_cx, speed_cy, cap_r * 0.68, COL_BRASS_HIGHLIGHT);

        // 3. Analog fuel needle inside bottom fuel sub-arc.
        let fuel_norm = sanitize_unit(telemetry.car_fuel);
        let fuel_def = &crate::indicators::TACHOMETER_DEF_FUEL;
        let fuel_needle =
            crate::indicators::compute_needle_corners(fuel_def, fuel_norm, [dx0, dy0], [unit; 2]);
        let fuel_tail = midpoint(fuel_needle.tail_left, fuel_needle.tail_right);
        let fuel_tip = midpoint(fuel_needle.tip_left, fuel_needle.tip_right);
        let fuel_tail_r = (1.5 * sc).max(0.6);
        let fuel_tip_r = (0.65 * sc).max(0.35);
        gpu_tapered_segment(
            batch,
            [fuel_tail[0] + 0.8 * sc, fuel_tail[1] + 1.0 * sc],
            [fuel_tip[0] + 0.8 * sc, fuel_tip[1] + 1.0 * sc],
            fuel_tail_r + 0.2,
            fuel_tip_r + 0.15,
            [0, 0, 0, 130],
            NO_CLIP,
        );
        gpu_tapered_segment(
            batch,
            fuel_tail,
            fuel_tip,
            fuel_tail_r,
            fuel_tip_r,
            needle_col,
            NO_CLIP,
        );
        let fuel_cap_x = dx0 + fuel_def.x * unit;
        let fuel_cap_y = dy0 + fuel_def.y * unit;
        let fuel_cap_r = (2.3 * sc).max(1.0);
        gpu_fill_circle(batch, fuel_cap_x, fuel_cap_y, fuel_cap_r, COL_BRASS_SHADOW);
        gpu_fill_circle(
            batch,
            fuel_cap_x,
            fuel_cap_y,
            fuel_cap_r * 0.65,
            COL_BRASS_HIGHLIGHT,
        );

        // 4. Analog RPM sub-dial above-left of the main dial.
        let rpm_r_out = (26.0 * sc).max(4.0);
        let rpm_bezel = (2.8 * sc).max(0.8);
        let rpm_r_in = (rpm_r_out - rpm_bezel).max(2.0);
        let rpm_cx = cx - r_out * 0.44;
        let rpm_cy = cy - r_out - rpm_r_out - 6.0 * sc;
        if rpm_cx - rpm_r_out >= 0.0
            && rpm_cx + rpm_r_out <= vw
            && rpm_cy - rpm_r_out >= 0.0
            && rpm_cy + rpm_r_out <= cy - r_out
        {
            let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
            let rpm_face_col = if telemetry.is_night_mission {
                [30, 26, 17, 238]
            } else {
                [22, 20, 17, 232]
            };
            gpu_fill_circle(
                batch,
                rpm_cx + 1.5 * sc,
                rpm_cy + 1.8 * sc,
                rpm_r_out + 1.0 * sc,
                [0, 0, 0, 120],
            );
            gpu_fill_circle(batch, rpm_cx, rpm_cy, rpm_r_in + 0.5, rpm_face_col);
            let rpm_mid_r = rpm_r_in + rpm_bezel * 0.42;
            gpu_stroke_ring(
                batch,
                rpm_cx,
                rpm_cy,
                rpm_r_in,
                rpm_mid_r,
                24,
                COL_BRASS_SHADOW,
                NO_CLIP,
            );
            gpu_stroke_ring(
                batch,
                rpm_cx,
                rpm_cy,
                rpm_mid_r,
                rpm_r_out,
                24,
                COL_BRASS_OUTER,
                NO_CLIP,
            );

            let revs_def = &crate::indicators::TACHOMETER_DEF_REVS;
            for step in 0..=8 {
                let t = step as f32 / 8.0;
                let angle = revs_def.angle + t * revs_def.angle_range;
                let (dx, dy) = dial_dir(angle);
                let t_out = rpm_r_in - 1.5 * sc;
                let t_in = rpm_r_in - if step % 2 == 0 { 5.2 * sc } else { 3.5 * sc };
                let t_col = if step >= 6 {
                    COL_CRIMSON_BRIGHT
                } else {
                    COL_IVORY
                };
                gpu_tapered_segment(
                    batch,
                    [rpm_cx + dx * t_in, rpm_cy + dy * t_in],
                    [rpm_cx + dx * t_out, rpm_cy + dy * t_out],
                    (0.75 * sc).max(0.4),
                    (0.75 * sc).max(0.4),
                    t_col,
                    NO_CLIP,
                );
            }

            let rpm_x0 = rpm_cx - rpm_r_out;
            let rpm_y0 = rpm_cy - rpm_r_out;
            let rpm_unit = (rpm_r_out * 2.0) / 76.0;
            let rpm_needle = crate::indicators::compute_needle_corners(
                revs_def,
                rpm_norm,
                [rpm_x0, rpm_y0],
                [rpm_unit; 2],
            );
            let rpm_tail = midpoint(rpm_needle.tail_left, rpm_needle.tail_right);
            let rpm_tip = midpoint(rpm_needle.tip_left, rpm_needle.tip_right);
            let rpm_needle_col = if rpm_norm >= 0.78 || telemetry.car_gear < 0 {
                COL_CRIMSON_BRIGHT
            } else {
                needle_col
            };
            gpu_tapered_segment(
                batch,
                [rpm_tail[0] + 0.9 * sc, rpm_tail[1] + 1.1 * sc],
                [rpm_tip[0] + 0.9 * sc, rpm_tip[1] + 1.1 * sc],
                (1.5 * sc).max(0.6),
                (0.65 * sc).max(0.35),
                [0, 0, 0, 130],
                NO_CLIP,
            );
            gpu_tapered_segment(
                batch,
                rpm_tail,
                rpm_tip,
                (1.4 * sc).max(0.6),
                (0.6 * sc).max(0.35),
                rpm_needle_col,
                NO_CLIP,
            );
            let rpm_cap_r = (2.6 * sc).max(1.0);
            gpu_fill_circle(batch, rpm_cx, rpm_cy, rpm_cap_r, COL_BRASS_SHADOW);
            gpu_fill_circle(batch, rpm_cx, rpm_cy, rpm_cap_r * 0.68, COL_BRASS_HIGHLIGHT);
        }

        // 5. Amber diamond speed-limiter lamp (`60` / `40`) when speed limiter is engaged.
        let mut limiter_lamp_label: Option<(f32, f32, &'static str)> = None;
        if telemetry.speed_limiter_on {
            let lim_r = (13.5 * sc).max(3.0);
            let lim_cx = cx + r_out * 0.54;
            let lim_cy = cy - r_out - lim_r - 7.0 * sc;
            if lim_cx - lim_r >= 0.0
                && lim_cx + lim_r <= vw
                && lim_cy - lim_r >= 0.0
                && lim_cy + lim_r <= cy - r_out
            {
                gpu_fill_diamond(
                    batch,
                    lim_cx + 1.2 * sc,
                    lim_cy + 1.5 * sc,
                    lim_r + 1.2 * sc,
                    [0, 0, 0, 125],
                    NO_CLIP,
                );
                gpu_fill_circle(batch, lim_cx, lim_cy, lim_r * 1.12, [244, 176, 44, 62]);
                gpu_fill_diamond(batch, lim_cx, lim_cy, lim_r, [44, 30, 10, 245], NO_CLIP);
                gpu_fill_diamond(
                    batch,
                    lim_cx,
                    lim_cy,
                    (lim_r - (1.8 * sc).max(0.8)).max(1.0),
                    [232, 166, 46, 250],
                    NO_CLIP,
                );
                if sc >= 0.55 {
                    let lim_label = if telemetry.speedometer_mph {
                        "40"
                    } else {
                        "60"
                    };
                    limiter_lamp_label = Some((lim_cx, lim_cy, lim_label));
                }
            }
        }

        // 6. KM/H / MPH pill backing (grouped with solid run before textures/text).
        let pill_w = (84.0 * sc).min((vw * 0.26).max(12.0)).max(8.0);
        let pill_h = (20.0 * sc).min((vh * 0.14).max(6.0)).max(4.0);
        let gap = (8.0 * sc).max(2.0);
        let pill_x = (cx - r_out - gap - pill_w).clamp(0.0, (vw - pill_w).max(0.0));
        let pill_y = (cy + 16.0 * sc).clamp(0.0, (vh - pill_h).max(0.0));
        if sc >= 0.55 {
            gpu_fill_rect(
                batch,
                pill_x + 1.5 * sc,
                pill_y + 1.5 * sc,
                pill_w,
                pill_h,
                [0, 0, 0, 120],
            );
            gpu_fill_rect(batch, pill_x, pill_y, pill_w, pill_h, COL_PANEL_BG);
            gpu_stroke_rect(
                batch,
                pill_x,
                pill_y,
                pill_w,
                pill_h,
                (1.3 * sc).max(1.0),
                COL_BRASS_OUTER,
            );
        }

        // 7. Low-fuel warning lamp (`2intbenal.tga`) when `car_fuel < 0.20`.
        if fuel_norm < 0.20 {
            let warn_size = (16.0 * unit).max(4.0);
            let warn_x = (dx0 + 57.0 * unit).clamp(0.0, (vw - warn_size).max(0.0));
            let warn_y = (dy0 + 148.0 * unit).clamp(0.0, (vh - warn_size).max(0.0));
            let pulse_alpha = if (telemetry.fps_or_tick / 15).is_multiple_of(2) {
                1.0_f32
            } else {
                0.72_f32
            };
            if let Some(fuel_lamp) = atlas.fuel_warning.as_ref() {
                gpu_textured_rect(
                    batch,
                    warn_x,
                    warn_y,
                    warn_size,
                    warn_size,
                    [0.0, 0.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0, pulse_alpha],
                    fuel_lamp,
                    HudFilterMode::Linear,
                );
            } else {
                let lcx = warn_x + warn_size * 0.5;
                let lcy = warn_y + warn_size * 0.5;
                let lr = (warn_size * 0.42).max(1.5);
                let a_halo = (110.0 * pulse_alpha).round() as u8;
                let a_core = (248.0 * pulse_alpha).round() as u8;
                gpu_fill_circle(batch, lcx, lcy, lr * 1.45, [224, 34, 24, a_halo]);
                gpu_fill_circle(batch, lcx, lcy, lr, [242, 46, 32, a_core]);
                gpu_fill_circle(batch, lcx, lcy, lr * 0.45, [255, 198, 130, a_core]);
            }
        }

        // 8. Speedometer typography (coalesced into a single font run!).
        if sc >= 0.55 {
            let font = active_hud_font(assets, atlas).map(|(f, _)| f);
            if let Some((lim_cx, lim_cy, lim_label)) = limiter_lamp_label {
                let lim_line_h = (10.5 * sc).max(7.5);
                let lw = measure_hud_text(lim_label, font, lim_line_h, 1);
                let lx = lim_cx - lw * 0.5;
                let ly = if font.is_some() {
                    lim_cy - lim_line_h * 0.5
                } else {
                    lim_cy - 3.5
                };
                emit_gpu_text(
                    batch,
                    lx,
                    ly,
                    lim_label,
                    GpuTextFont::Hud,
                    assets,
                    atlas,
                    lim_line_h,
                    1,
                    [24, 16, 8, 255],
                    false,
                );
            }

            let gear_h = (14.0 * unit).max(7.0);
            let gear_str = format_gear_badge(telemetry.car_gear);
            let gw = measure_hud_text(gear_str, font, gear_h, px);
            let gx = speed_cx - gw * 0.5;
            let glyph_h = if font.is_some() {
                gear_h
            } else {
                (7 * px) as f32
            };
            let gy = dy0 + 70.0 * unit - glyph_h * 0.5;
            let gear_col = if telemetry.car_gear < 0 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            emit_gpu_text(
                batch,
                gx,
                gy,
                gear_str,
                GpuTextFont::Hud,
                assets,
                atlas,
                gear_h,
                px,
                gear_col,
                true,
            );

            let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
            let line_h = (11.5 * sc).max(8.5);
            let sw = measure_hud_text(&speed_str, font, line_h, px);
            let sx = pill_x + (pill_w - sw) * 0.5;
            let sy = if font.is_some() {
                pill_y + (pill_h - line_h) * 0.5
            } else {
                pill_y + (pill_h - (7 * px) as f32) * 0.5
            };
            emit_gpu_text(
                batch,
                sx,
                sy,
                &speed_str,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                px,
                COL_IVORY_BRIGHT,
                true,
            );
        }
        return;
    }

    // Procedural fallback vintage speedometer dial.
    gpu_fill_circle(
        batch,
        cx + 2.0 * sc,
        cy + 2.5 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 125],
    );
    gpu_fill_circle(batch, cx, cy, r_in + 0.5, COL_DIAL_FACE);
    gpu_stroke_ring(
        batch,
        cx,
        cy,
        (r_in * 0.62 - 0.6 * sc).max(0.5),
        r_in * 0.62 + 0.6 * sc,
        32,
        [140, 110, 58, 72],
        NO_CLIP,
    );

    let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
    let rpm_r_in = (r_in - 6.5 * sc).max(1.0);
    let rpm_r_out = (r_in - 2.0 * sc).max(rpm_r_in + 0.8);
    gpu_stroke_dial_arc(
        batch,
        cx,
        cy,
        rpm_r_in,
        rpm_r_out,
        0.75,
        1.0,
        8,
        [130, 22, 20, 185],
    );
    if rpm_norm > 0.02 {
        let live_col = if rpm_norm >= 0.78 {
            COL_CRIMSON_BRIGHT
        } else {
            [208, 162, 70, 170]
        };
        gpu_stroke_dial_arc(
            batch,
            cx,
            cy,
            (rpm_r_in - 2.5 * sc).max(0.8),
            rpm_r_in,
            0.0,
            rpm_norm,
            16,
            live_col,
        );
    }

    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    gpu_stroke_ring(batch, cx, cy, r_in, mid_r, 32, COL_BRASS_SHADOW, NO_CLIP);
    gpu_stroke_ring(batch, cx, cy, mid_r, hi_r, 32, COL_BRASS_OUTER, NO_CLIP);
    gpu_stroke_ring(batch, cx, cy, hi_r, r_out, 32, COL_BRASS_HIGHLIGHT, NO_CLIP);

    for step in 0..=24 {
        let t = step as f32 / 24.0;
        let is_major = step % 2 == 0;
        let angle = dial_angle_for_norm(t);
        let (dx, dy) = dial_dir(angle);
        let tick_out = r_in - 2.0 * sc;
        let tick_in = if is_major {
            r_in - 10.0 * sc
        } else {
            r_in - 6.0 * sc
        };
        let tick_r = if is_major {
            (0.95 * sc).max(0.45)
        } else {
            (0.55 * sc).max(0.35)
        };
        let tick_col = if step >= 18 {
            COL_CRIMSON_BRIGHT
        } else if is_major {
            COL_IVORY
        } else {
            COL_CREAM_MUTED
        };
        gpu_tapered_segment(
            batch,
            [cx + dx * tick_in, cy + dy * tick_in],
            [cx + dx * tick_out, cy + dy * tick_out],
            tick_r,
            tick_r,
            tick_col,
            NO_CLIP,
        );
    }

    let badge_w = (18.0 * sc).max(5.0);
    let badge_h = (13.0 * sc).max(4.0);
    let badge_x = cx - badge_w * 0.5;
    let badge_y = cy + 12.0 * sc;
    gpu_fill_rect(batch, badge_x, badge_y, badge_w, badge_h, COL_PANEL_RECESS);
    gpu_stroke_rect(
        batch,
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        (1.0 * sc).max(0.75),
        COL_BRASS_OUTER,
    );

    // Tapered speed needle + center cap.
    let speed_norm = speed_dial_norm(telemetry.speed_kmh, telemetry.speedometer_mph);
    let (dx, dy) = dial_dir(dial_angle_for_norm(speed_norm));
    let tail = [cx - dx * 10.0 * sc, cy - dy * 10.0 * sc];
    let tip = [cx + dx * (r_in - 11.5 * sc), cy + dy * (r_in - 11.5 * sc)];
    let tail_r = (2.1 * sc).max(0.8);
    let tip_r = (0.75 * sc).max(0.4);
    gpu_tapered_segment(
        batch,
        [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
        [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
        tail_r + 0.3,
        tip_r + 0.2,
        [0, 0, 0, 140],
        NO_CLIP,
    );
    gpu_tapered_segment(batch, tail, tip, tail_r, tip_r, COL_CRIMSON_BRIGHT, NO_CLIP);

    let cap_r = (5.0 * sc).max(1.6);
    gpu_fill_circle(batch, cx, cy, cap_r, COL_BRASS_SHADOW);
    gpu_fill_circle(batch, cx, cy, cap_r * 0.72, COL_BRASS_HIGHLIGHT);

    if sc >= 0.75 {
        let labels = [
            (0.0_f32, "0"),
            (
                0.5_f32,
                if telemetry.speedometer_mph {
                    "60"
                } else {
                    "100"
                },
            ),
            (
                1.0_f32,
                if telemetry.speedometer_mph {
                    "120"
                } else {
                    "200"
                },
            ),
        ];
        let num_r = r_in - 17.5 * sc;
        for (norm, label) in labels {
            let (ldx, ldy) = dial_dir(dial_angle_for_norm(norm));
            let lw = text_width_px(label, px) as f32;
            emit_gpu_text(
                batch,
                (cx + ldx * num_r - lw * 0.5).round(),
                (cy + ldy * num_r - 3.5 * px as f32).round(),
                label,
                GpuTextFont::Hud,
                None,
                atlas,
                (7 * px) as f32,
                px,
                COL_CREAM_MUTED,
                true,
            );
        }
    }

    if sc >= 0.55 {
        let gear_str = format_gear_badge(telemetry.car_gear);
        let gw = text_width_px(gear_str, px) as f32;
        let gx = (cx - gw * 0.5).round();
        let gy = (badge_y + (badge_h - (7 * px) as f32) * 0.5).round();
        let gear_col = if telemetry.car_gear < 0 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        emit_gpu_text(
            batch,
            gx,
            gy,
            gear_str,
            GpuTextFont::Hud,
            None,
            atlas,
            (7 * px) as f32,
            px,
            gear_col,
            true,
        );

        let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
        let sw = text_width_px(&speed_str, px) as f32;
        emit_gpu_text(
            batch,
            (cx - sw * 0.5).round(),
            (badge_y + badge_h + 5.0 * sc).round(),
            &speed_str,
            GpuTextFont::Hud,
            None,
            atlas,
            (7 * px) as f32,
            px,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn emit_gpu_headlights_pill(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = headlights_pill_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_HEADLIGHT_PILL_BG);
    let border_t = (1.2 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_HEADLIGHT_IVORY_BORDER,
    );

    let bulb_r = (3.0 * sc).max(1.2).min((geom.h * 0.28).max(1.0));
    let bulb_cx = geom.x + border_t + (6.5 * sc).max(2.0);
    let bulb_cy = geom.y + geom.h * 0.5;
    gpu_fill_circle(
        batch,
        bulb_cx,
        bulb_cy,
        bulb_r + 1.0 * sc,
        [252, 245, 214, 72],
    );
    gpu_fill_circle(batch, bulb_cx, bulb_cy, bulb_r, COL_HEADLIGHT_IVORY_GLOW);

    if sc >= 0.55 {
        let ray_x = (bulb_cx - bulb_r - 3.5 * sc).max(geom.x + border_t + 1.0);
        let ray_w = (2.5 * sc).max(1.0);
        let ray_h = (1.0 * sc).max(1.0);
        for dy_off in [-2.5_f32, 0.0, 2.5] {
            gpu_fill_rect(
                batch,
                ray_x,
                bulb_cy + dy_off * sc - ray_h * 0.5,
                ray_w,
                ray_h,
                COL_HEADLIGHT_IVORY_GLOW,
            );
        }

        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (11.5 * sc).max(8.5);
        let label = if font.is_some() { "SVĚTLA" } else { "SVETLA" };
        let tx = bulb_cx + bulb_r + (5.0 * sc).max(2.0);
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_HEADLIGHT_IVORY_GLOW,
            true,
        );
    }
}

fn emit_gpu_speed_limiter_pill(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    if !telemetry.show_vehicle_instruments() || !telemetry.speed_limiter_on {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let pill_w = (96.0 * sc).min((w * 0.28).max(12.0)).max(8.0);
    let pill_h = (20.0 * sc).min((h * 0.14).max(6.0)).max(4.0);
    let gap = (8.0 * sc).max(2.0);
    let x =
        (layout.speedo_cx - layout.speedo_outer_r - gap - pill_w).clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.speedo_cy - 10.0 * sc).clamp(0.0, (h - pill_h).max(0.0));

    let border_col = [238, 174, 52, 245];
    let bg_col = [36, 24, 10, 230];
    let text_col = [252, 206, 92, 255];

    gpu_fill_rect(
        batch,
        x + 1.5 * sc,
        y + 1.5 * sc,
        pill_w,
        pill_h,
        [0, 0, 0, 120],
    );
    gpu_fill_rect(batch, x, y, pill_w, pill_h, bg_col);
    let border_t = (1.3 * sc).max(1.0);
    gpu_stroke_rect(batch, x, y, pill_w, pill_h, border_t, border_col);

    let dot_r = (2.8 * sc).max(1.1).min((pill_h * 0.26).max(1.0));
    let dot_cx = x + border_t + (6.0 * sc).max(2.0);
    let dot_cy = y + pill_h * 0.5;
    gpu_fill_circle(batch, dot_cx, dot_cy, dot_r + 1.0 * sc, [246, 178, 48, 80]);
    gpu_fill_circle(batch, dot_cx, dot_cy, dot_r, border_col);

    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (11.5 * sc).max(8.5);
        let label = if telemetry.speedometer_mph {
            "OMEZOVAČ 40"
        } else {
            "OMEZOVAČ 60"
        };
        let tx = dot_cx + dot_r + (5.0 * sc).max(2.0);
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            text_col,
            true,
        );
    }
}

fn emit_gpu_vehicle_gauges(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    if !telemetry.show_vehicle_instruments() || telemetry.full_map_open {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let panel_w = (114.0 * sc).min((w * 0.30).max(12.0)).max(8.0);
    let panel_h = (28.0 * sc).min((h * 0.16).max(8.0)).max(6.0);
    let x = (layout.speedo_cx - layout.speedo_outer_r - gap - panel_w)
        .clamp(0.0, (w - panel_w).max(0.0));
    let y = (layout.speedo_cy + 39.0 * sc).clamp(0.0, (h - panel_h).max(0.0));

    gpu_fill_rect(
        batch,
        x + 1.5 * sc,
        y + 1.5 * sc,
        panel_w,
        panel_h,
        [0, 0, 0, 120],
    );
    gpu_fill_rect(batch, x, y, panel_w, panel_h, COL_PANEL_BG);
    gpu_stroke_rect(
        batch,
        x,
        y,
        panel_w,
        panel_h,
        (1.3 * sc).max(1.0),
        COL_BRASS_OUTER,
    );

    let pad_x = (5.0 * sc).max(1.5);
    let pad_y = (4.0 * sc).max(1.0);
    let row_gap = (3.5 * sc).max(1.0);
    let inner_h = (panel_h - 2.0 * pad_y - row_gap).max(2.0);
    let row_h = (inner_h * 0.5).max(1.5);

    let label_w = if sc >= 0.55 {
        (40.0 * sc).min(panel_w * 0.42)
    } else {
        0.0
    };
    let bar_x = x + pad_x + label_w;
    let bar_w = (x + panel_w - pad_x - bar_x).max(2.0);

    let health_norm = (sanitize_finite(telemetry.car_health) / 100.0).clamp(0.0, 1.0);
    let fuel_norm = sanitize_unit(telemetry.car_fuel);
    let rows = [
        ("AUTO", health_norm, car_condition_color_gpu(health_norm)),
        ("PALIVO", fuel_norm, COL_FUEL_GOLD),
    ];

    // Emit bar rectangles first so they coalesce cleanly with panel quads.
    for (idx, &(_, frac, fill_col)) in rows.iter().enumerate() {
        let ry = y + pad_y + (idx as f32) * (row_h + row_gap);
        gpu_fill_rect(batch, bar_x, ry, bar_w, row_h, COL_PANEL_RECESS);
        gpu_stroke_rect(
            batch,
            bar_x,
            ry,
            bar_w,
            row_h,
            (0.9 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
        let inset = (1.0 * sc).max(0.5);
        let fill_max_w = (bar_w - 2.0 * inset).max(0.0);
        let fill_h = (row_h - 2.0 * inset).max(1.0);
        let fill_w = fill_max_w * frac;
        if fill_w > 0.25 {
            gpu_fill_rect(batch, bar_x + inset, ry + inset, fill_w, fill_h, fill_col);
            if fill_h >= 3.0 {
                gpu_fill_rect(
                    batch,
                    bar_x + inset,
                    ry + inset,
                    fill_w,
                    (1.2 * sc).max(1.0),
                    [255, 248, 224, 70],
                );
            }
        }
    }

    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (9.5 * sc).max(7.5);
        for (idx, &(label, _, _)) in rows.iter().enumerate() {
            let ry = y + pad_y + (idx as f32) * (row_h + row_gap);
            let ty = if font.is_some() {
                ry + (row_h - line_h) * 0.5
            } else {
                ry + (row_h - 7.0) * 0.5
            };
            emit_gpu_text(
                batch,
                x + pad_x,
                ty,
                label,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                COL_CREAM_MUTED,
                true,
            );
        }
    }
}

// ----------------------------------------------------------------------------
// Police alert / pursuit, Banners, Toasts, Prompts, Subtitles, Objective card, Race strip
// ----------------------------------------------------------------------------

fn emit_gpu_session_messages(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    emit_gpu_police_alert_badge(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_police_pursuit_overlay(batch, width, height, layout, telemetry, assets, atlas);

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
        emit_gpu_mission_banner(batch, width, height, layout, telemetry, assets, atlas);
    } else if active_chapter_banner.is_some() {
        emit_gpu_chapter_banner(batch, width, height, layout, telemetry, assets, atlas);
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
        emit_gpu_fire_warning(batch, width, height, layout, telemetry, ms, assets, atlas);
    } else if !toast_duplicates_banner {
        emit_gpu_status_toast(batch, width, height, layout, telemetry, assets, atlas);
    }

    emit_gpu_tram_riding_badge(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_lockpick_progress_bar(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_interaction_prompt(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_city_service_prompt(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_subtitle_bar(batch, width, height, layout, telemetry, assets, atlas);
    emit_gpu_objective_card(batch, width, height, layout, telemetry, assets, atlas);
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_striped_siren_bar(
    batch: &mut HudSpriteBatch,
    x: f32,
    y: f32,
    fill_w: f32,
    h: f32,
    period_px: f32,
    first_ratio: f32,
    scroll_px: f32,
    first_col: [u8; 4],
    second_col: [u8; 4],
) {
    if fill_w <= 0.0 || h <= 0.0 || period_px <= 1.0 {
        return;
    }
    let split = period_px * first_ratio;
    let mut cursor = 0.0_f32;
    while cursor < fill_w {
        let phase = (cursor + scroll_px).rem_euclid(period_px);
        let (col, step) = if phase < split {
            (first_col, (split - phase).max(1.0))
        } else {
            (second_col, (period_px - phase).max(1.0))
        };
        let seg_w = step.min(fill_w - cursor);
        if seg_w <= 0.0 {
            break;
        }
        gpu_fill_rect(batch, x + cursor, y, seg_w, h, col);
        cursor += seg_w;
    }
}

fn emit_gpu_police_alert_badge(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = police_alert_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;
    let is_wanted = geom.kind == PoliceAlertKind::Wanted;
    let siren_flip = (telemetry.fps_or_tick / 12).is_multiple_of(2);

    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 130],
    );
    let bg_col = if is_wanted {
        COL_POLICE_NAVY_WANTED_BG
    } else {
        COL_POLICE_NAVY_BG
    };
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, bg_col);

    let outer_t = (1.8 * sc).max(1.0);
    let outer_col = if is_wanted {
        COL_BRASS_HIGHLIGHT
    } else {
        COL_BRASS_OUTER
    };
    gpu_stroke_rect(batch, geom.x, geom.y, geom.w, geom.h, outer_t, outer_col);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if is_wanted {
            COL_CRIMSON
        } else {
            COL_BRASS_SHADOW
        };
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    // Flanking siren indicator pips.
    let pip_r = (2.6 * sc).max(1.1);
    if geom.w >= 48.0 * sc && geom.h >= 14.0 * sc {
        let pip_y = geom.y + geom.pad_y + (3.5 * sc).max(1.5);
        let left_pip_x = geom.x + geom.pad_x + pip_r;
        let right_pip_x = geom.x + geom.w - geom.pad_x - pip_r;
        let (left_col, right_col) = if is_wanted {
            if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            }
        } else if siren_flip {
            (COL_BRASS_HIGHLIGHT, COL_POLICE_SIREN_BLUE)
        } else {
            (COL_POLICE_SIREN_BLUE, COL_BRASS_HIGHLIGHT)
        };
        gpu_fill_circle(batch, left_pip_x, pip_y, pip_r, left_col);
        gpu_fill_circle(batch, right_pip_x, pip_y, pip_r, right_col);
    }

    // Striped animated red/blue progress bar.
    gpu_fill_rect(
        batch,
        geom.bar_x,
        geom.bar_y,
        geom.bar_w,
        geom.bar_h,
        COL_PANEL_RECESS,
    );
    gpu_stroke_rect(
        batch,
        geom.bar_x - 1.0,
        geom.bar_y - 1.0,
        geom.bar_w + 2.0,
        geom.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );
    if geom.progress > 0.0 {
        let fill_w = (geom.bar_w * geom.progress).max(1.0);
        let scroll = ((telemetry.fps_or_tick / 2) % 16) as f32;
        if is_wanted {
            emit_gpu_striped_siren_bar(
                batch,
                geom.bar_x,
                geom.bar_y,
                fill_w,
                geom.bar_h,
                16.0,
                0.5,
                scroll,
                COL_POLICE_SIREN_RED,
                COL_POLICE_SIREN_BLUE,
            );
        } else {
            emit_gpu_striped_siren_bar(
                batch,
                geom.bar_x,
                geom.bar_y,
                fill_w,
                geom.bar_h,
                16.0,
                10.0 / 16.0,
                scroll,
                COL_POLICE_SIREN_BLUE,
                COL_POLICE_SIREN_RED,
            );
        }
        let hi_h = (1.5 * sc).max(1.0).min(geom.bar_h * 0.4);
        gpu_fill_rect(
            batch,
            geom.bar_x,
            geom.bar_y,
            fill_w,
            hi_h,
            [255, 255, 255, 58],
        );
    }

    // Authentic `0textura.tga` police alert symbol (Ticket / Handcuffs / Colt 1911).
    if let Some(police_tex) = atlas.police_icons.as_ref() {
        let uv = police_icon_uv(police_tex, geom.kind, telemetry.police_tier);
        let aspect = police_icon_aspect(police_tex, geom.kind, telemetry.police_tier);
        let max_h = (26.0 * sc).max(1.0);
        let icon_h = (geom.h - 4.0 * sc).clamp(max_h.min(8.0), max_h);
        let radar_right = layout.radar_cx + layout.radar_outer_r;
        let max_w = (geom.x - radar_right - 8.0 * sc).max(icon_h).min(54.0 * sc);
        let icon_w = (icon_h * aspect).clamp(1.0, max_w.max(1.0));
        let icon_x = (geom.x - icon_w - 4.0 * sc).max(2.0);
        let icon_y = geom.y + (geom.h - icon_h) * 0.5;
        gpu_textured_rect(
            batch,
            icon_x,
            icon_y,
            icon_w,
            icon_h,
            uv,
            [1.0, 1.0, 1.0, 0.96],
            police_tex,
            HudFilterMode::Linear,
        );
    }

    // Police banner label.
    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (12.5 * sc).clamp(9.0, 42.0);
        let label = if font.is_some() {
            match geom.kind {
                PoliceAlertKind::Wanted => "POLICIE - HLEDANÝ",
                PoliceAlertKind::Speeding | PoliceAlertKind::None => "POLICIE - RYCHLOST",
            }
        } else {
            geom.label
        };
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.pad_y - 2.0 * sc).max(1.0)
        } else {
            geom.y + geom.pad_y
        };
        let text_col = if is_wanted {
            COL_IVORY_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            text_col,
            true,
        );
    }
}

fn emit_gpu_police_pursuit_overlay(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    if telemetry.busted {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let gap = (6.0 * sc).max(2.0);
    let badge_bottom = police_alert_geometry(width, height, layout, telemetry)
        .map_or((16.0 * sc).max(2.0), |g| g.y + g.h + gap);
    let mut next_y = badge_bottom;
    let siren_flip = (telemetry.fps_or_tick / 10).is_multiple_of(2);
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);

    if let Some(prompt_raw) = telemetry.police_prompt.as_deref() {
        let prompt = clean_hud_localized_text(prompt_raw);
        if !prompt.is_empty() {
            let line_h = (12.5 * sc).clamp(8.5, 42.0);
            let pad_x = (14.0 * sc).max(4.0);
            let pad_y = (6.0 * sc).max(2.0);
            let radar_right = layout.radar_cx + layout.radar_outer_r + (10.0 * sc).max(2.0);
            let max_pill_w = ((w - 2.0 * radar_right).max(w * 0.52))
                .min((w - (12.0 * sc).max(4.0)).max(12.0))
                .max(12.0);
            let inner_w = (max_pill_w - 2.0 * pad_x).max(6.0);
            let max_chars = ((inner_w / 6.0).floor() as usize).max(8);
            let label = truncate_with_ellipsis(&prompt, max_chars);
            let tw = measure_hud_text(&label, font, line_h, 1);
            let pill_w = (tw + 2.0 * pad_x + (12.0 * sc).max(4.0))
                .clamp((48.0 * sc).min(max_pill_w), max_pill_w);
            let pill_h = (line_h + 2.0 * pad_y).min((h * 0.16).max(6.0)).max(6.0);
            let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));
            let y = next_y.clamp(0.0, (h - pill_h).max(0.0));

            let bg_col = if telemetry.police_tier >= 3 {
                [56, 12, 18, 238]
            } else if telemetry.police_tier == 2 {
                [24, 18, 46, 236]
            } else {
                COL_POLICE_NAVY_BG
            };
            gpu_fill_rect(
                batch,
                x + 2.0 * sc,
                y + 2.0 * sc,
                pill_w,
                pill_h,
                [0, 0, 0, 145],
            );
            gpu_fill_rect(batch, x, y, pill_w, pill_h, bg_col);
            let border_t = (1.6 * sc).max(1.0);
            gpu_stroke_rect(batch, x, y, pill_w, pill_h, border_t, COL_BRASS_HIGHLIGHT);

            let accent_w = (3.5 * sc).max(1.5).min((pill_w * 0.12).max(1.0));
            let inner_h = (pill_h - 2.0 * border_t).max(1.0);
            let (left_col, right_col) = if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            };
            gpu_fill_rect(
                batch,
                x + border_t,
                y + border_t,
                accent_w,
                inner_h,
                left_col,
            );
            gpu_fill_rect(
                batch,
                (x + pill_w - border_t - accent_w).max(x),
                y + border_t,
                accent_w,
                inner_h,
                right_col,
            );

            if sc >= 0.45 {
                let tx = x + (pill_w - tw) * 0.5;
                let glyph_h = if font.is_some() { line_h } else { 7.0 };
                let ty = y + (pill_h - glyph_h) * 0.5;
                let text_col = if telemetry.police_tier >= 2 {
                    COL_IVORY_BRIGHT
                } else {
                    COL_BRASS_HIGHLIGHT
                };
                emit_gpu_text(
                    batch,
                    tx,
                    ty,
                    &label,
                    GpuTextFont::Hud,
                    assets,
                    atlas,
                    line_h,
                    1,
                    text_col,
                    true,
                );
            }
            next_y = y + pill_h + gap;
        }
    }

    let arrest = sanitize_unit(telemetry.arrest_progress);
    if arrest > 0.01 {
        let box_w = (240.0 * sc)
            .min((w * 0.62).max(16.0))
            .min((w - (12.0 * sc).max(4.0)).max(12.0))
            .max(12.0);
        let box_h = (34.0 * sc).min((h * 0.20).max(8.0)).max(8.0);
        let x = ((w - box_w) * 0.5).clamp(0.0, (w - box_w).max(0.0));
        let y = next_y.clamp(0.0, (h - box_h).max(0.0));
        let pad_x = (10.0 * sc).max(2.0);
        let pad_y = (5.0 * sc).max(1.5);

        gpu_fill_rect(
            batch,
            x + 2.0 * sc,
            y + 2.5 * sc,
            box_w,
            box_h,
            [0, 0, 0, 155],
        );
        gpu_fill_rect(batch, x, y, box_w, box_h, [34, 12, 24, 240]);
        let border_t = (1.8 * sc).max(1.0);
        gpu_stroke_rect(batch, x, y, box_w, box_h, border_t, COL_CRIMSON_BRIGHT);
        if box_w > 12.0 && box_h > 10.0 {
            gpu_stroke_rect(
                batch,
                x + border_t,
                y + border_t,
                (box_w - 2.0 * border_t).max(1.0),
                (box_h - 2.0 * border_t).max(1.0),
                (0.9 * sc).max(0.6),
                COL_BRASS_HIGHLIGHT,
            );
        }

        let bar_x = (x + pad_x).min(x + box_w);
        let bar_w = (box_w - 2.0 * pad_x).max(2.0);
        let bar_h = (9.0 * sc).max(2.5).min((box_h * 0.36).max(2.0));
        let bar_y = (y + box_h - pad_y - bar_h).clamp(y + 1.0, (y + box_h - bar_h).max(y));
        gpu_fill_rect(batch, bar_x, bar_y, bar_w, bar_h, COL_PANEL_RECESS);
        gpu_stroke_rect(
            batch,
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            1.0,
            COL_BRASS_OUTER,
        );

        let fill_w = (bar_w * arrest).max(1.0);
        let scroll = ((telemetry.fps_or_tick / 2) % 14) as f32;
        emit_gpu_striped_siren_bar(
            batch,
            bar_x,
            bar_y,
            fill_w,
            bar_h,
            14.0,
            0.5,
            scroll,
            COL_POLICE_SIREN_RED,
            COL_POLICE_SIREN_BLUE,
        );
        let hi_h = (2.0 * sc).max(1.0).min(bar_h * 0.4);
        gpu_fill_rect(batch, bar_x, bar_y, fill_w, hi_h, [255, 255, 255, 76]);

        if sc >= 0.45 {
            let label = "ZATČENÍ...";
            let line_h = (12.0 * sc).clamp(8.5, 42.0);
            let tw = measure_hud_text(label, font, line_h, 1);
            let tx = x + (box_w - tw) * 0.5;
            let ty = y + (pad_y * 0.65).max(1.0);
            emit_gpu_text(
                batch,
                tx,
                ty,
                label,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                COL_IVORY_BRIGHT,
                true,
            );
        }
    }
}

fn emit_gpu_mission_banner(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = mission_banner_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 2.5 * sc,
        geom.y + 2.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 145],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_MISSION_BANNER_BG);
    let outer_t = (2.0 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (1.8 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        gpu_fill_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_MISSION_BANNER_INNER,
        );
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    if geom.w >= 80.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.2 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        gpu_fill_diamond(
            batch,
            geom.x + (11.0 * sc).max(5.0),
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            NO_CLIP,
        );
        gpu_fill_diamond(
            batch,
            geom.x + geom.w - (11.0 * sc).max(5.0),
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            NO_CLIP,
        );
    }

    if sc >= 0.55 {
        let font = active_title_font(assets, atlas).map(|(f, _)| f);
        let line_h = if geom.text_scale >= 2 {
            (18.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            emit_gpu_text(
                batch,
                tx,
                ty,
                line,
                GpuTextFont::Title,
                assets,
                atlas,
                line_h,
                geom.text_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
    }
}

fn emit_gpu_chapter_banner(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = chapter_banner_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 2.5 * sc,
        geom.y + 3.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 152],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_CHAPTER_BANNER_BG);
    let outer_t = (2.0 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (2.0 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        gpu_fill_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_CHAPTER_BANNER_INNER,
        );
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    if geom.w >= 84.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.4 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        gpu_fill_diamond(
            batch,
            geom.x + (12.0 * sc).max(5.0),
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            NO_CLIP,
        );
        gpu_fill_diamond(
            batch,
            geom.x + geom.w - (12.0 * sc).max(5.0),
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            NO_CLIP,
        );
    }

    if sc >= 0.55 {
        let font = active_title_font(assets, atlas).map(|(f, _)| f);
        let line_h = if geom.text_scale >= 2 {
            (17.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            emit_gpu_text(
                batch,
                tx,
                ty,
                line,
                GpuTextFont::Title,
                assets,
                atlas,
                line_h,
                geom.text_scale,
                COL_BRASS_HIGHLIGHT,
                true,
            );
        }
    }
}

fn emit_gpu_status_toast(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(raw) = telemetry.status_toast.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);

    let radar_right = layout.radar_cx + layout.radar_outer_r + (10.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).max(w * 0.46);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_w = corridor_w.min((w - 2.0 * margin).max(12.0));

    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let line_h = (12.5 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x)
        .max((120.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));
    let mut y = (78.0 * sc).clamp(0.0, (h - pill_h).max(0.0));
    if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
        let below_status = top_bottom + (6.0 * sc).max(2.0);
        if below_status > y {
            y = below_status.clamp(0.0, (h - pill_h).max(0.0));
        }
    }
    if let Some(banner) = mission_banner_geometry(width, height, layout, telemetry) {
        let below_banner = banner.y + banner.h + (6.0 * sc).max(2.0);
        if below_banner > y {
            y = below_banner.clamp(0.0, (h - pill_h).max(0.0));
        }
    } else if let Some(chapter) = chapter_banner_geometry(width, height, layout, telemetry) {
        let below_chapter = chapter.y + chapter.h + (6.0 * sc).max(2.0);
        if below_chapter > y {
            y = below_chapter.clamp(0.0, (h - pill_h).max(0.0));
        }
    }

    gpu_fill_rect(
        batch,
        x + 2.0 * sc,
        y + 2.0 * sc,
        pill_w,
        pill_h,
        [0, 0, 0, 128],
    );
    gpu_fill_rect(batch, x, y, pill_w, pill_h, COL_TOAST_MAHOGANY);
    let border_t = (1.4 * sc).max(1.0);
    gpu_stroke_rect(batch, x, y, pill_w, pill_h, border_t, COL_BRASS_OUTER);
    if pill_w > 12.0 && pill_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            x + inset,
            y + inset,
            (pill_w - 2.0 * inset).max(1.0),
            (pill_h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let tx = x + (pill_w - text_w) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            &display,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_centered_text(
    batch: &mut HudSpriteBatch,
    text: &str,
    cx: f32,
    cy: f32,
    max_width: f32,
    height: f32,
    color: [u8; 4],
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    if height < 5.0 || max_width < 5.0 || text.is_empty() {
        return;
    }
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let mut px = (height / 8.0).floor().max(1.0) as i32;
    let mut h = height;
    let mut label = std::borrow::Cow::Borrowed(text);
    if let Some(f) = font {
        let measured = f.measure_width_px(text, h);
        if measured > max_width {
            h *= max_width / measured;
        }
    } else {
        while px > 1 && text_width_px(text, px) as f32 > max_width {
            px -= 1;
        }
        if text_width_px(text, px) as f32 > max_width {
            label = std::borrow::Cow::Owned(truncate_with_ellipsis(
                text,
                ((max_width + 1.0) / 6.0) as usize,
            ));
        }
        h = (7 * px) as f32;
    }
    let tw = measure_hud_text(&label, font, h, px);
    emit_gpu_text(
        batch,
        (cx - tw * 0.5).round(),
        (cy - h * 0.5).round(),
        &label,
        GpuTextFont::Hud,
        assets,
        atlas,
        h,
        px,
        color,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_notice_band(
    batch: &mut HudSpriteBatch,
    band_x: f32,
    band_y: f32,
    band_w: f32,
    sc: f32,
    viewport_h: f32,
    text: &str,
    urgent: bool,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let h = 34.0 * sc;
    let line_h = if urgent { 19.0 } else { 17.0 } * sc;
    let label = clean_hud_localized_text(text).replace('\n', " ");
    if label.is_empty() || band_w <= 0.0 || band_y + h > viewport_h {
        return;
    }
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let text_w = measure_hud_text(&label, font, line_h, (line_h / 8.0) as i32);
    let w = (text_w + 42.0 * sc).max(130.0 * sc).min(band_w);
    let x = band_x + (band_w - w) * 0.5;
    let bg = if urgent {
        [140, 21, 15, 250]
    } else {
        COL_TOAST_MAHOGANY
    };
    gpu_fill_rect(batch, x, band_y, w, h, bg);
    gpu_stroke_rect(batch, x, band_y, w, h, 1.3 * sc, COL_BRASS_HIGHLIGHT);
    emit_gpu_centered_text(
        batch,
        &label,
        x + w * 0.5,
        band_y + h * 0.5,
        w - 16.0 * sc,
        line_h,
        COL_IVORY_BRIGHT,
        assets,
        atlas,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_fire_warning(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    ms: u32,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let (w, h) = (width as f32, height as f32);
    let sc = race::scale(w, h);
    let gap = 8.0 * sc;
    let mut y = mission_banner_geometry(width, height, layout, telemetry)
        .map(|g| g.y + g.h)
        .or_else(|| chapter_banner_geometry(width, height, layout, telemetry).map(|g| g.y + g.h))
        .or_else(|| top_center_status_bottom(width, height, layout, telemetry))
        .map_or(16.0 * sc, |bottom| bottom + gap);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let objective = objective_card_geometry(width, height, layout, telemetry, font);
    let mut left = layout.radar_cx + layout.radar_outer_r + gap;
    let mut right = objective.as_ref().map_or(w - gap, |g| g.x - gap);
    if right - left < 320.0 * sc {
        y = y
            .max(radar_bottom + gap)
            .max(objective.map_or(0.0, |g| g.y + g.h + gap));
        left = gap;
        right = w - gap;
    }
    let band_w = (right - left).min(410.0 * sc);
    let band_x = ((w - band_w) * 0.5).min(right - band_w).max(left);
    let label = format!("VŮZ HOŘÍ!  VYSTUP!  {} s", ms.div_ceil(1000));
    emit_gpu_notice_band(batch, band_x, y, band_w, sc, h, &label, true, assets, atlas);
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_race_strip(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    champ: &ChampionshipHudOverlay,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let sc = layout.scale;
    let left_lim = layout.radar_cx + layout.radar_outer_r + 12.0 * sc;
    let w = (638.0 * sc).min(width as f32 - left_lim - 16.0 * sc);
    let x = ((width as f32 - w) * 0.5).max(left_lim);
    let y = 16.0 * sc;
    let h = race::strip_bottom(layout) - y;

    gpu_fill_rect(batch, x + 2.0 * sc, y + 3.0 * sc, w, h, COL_SHADOW);
    gpu_fill_rect(batch, x, y, w, h, [20, 17, 14, 237]);
    gpu_stroke_rect(batch, x, y, w, h, 1.6 * sc, COL_BRASS_HIGHLIGHT);

    if let Some(p) = champ.progress {
        let wide = w >= 600.0 * sc;
        let show_round = w >= 480.0 * sc;
        let base = if wide {
            638.0
        } else if show_round {
            508.0
        } else {
            426.0
        };
        let gate_dir = telemetry
            .traffic_blips
            .iter()
            .find(|b| b.kind == RadarBlipKind::Objective)
            .and_then(|target| {
                let [px, _, pz] = telemetry.player_pos;
                let delta = Vec2::from_array(target.world_xz) - Vec2::new(px, pz);
                let (sin, cos) = sanitize_finite(telemetry.player_yaw_rad).sin_cos();
                Vec2::new(
                    delta.x * cos - delta.y * sin,
                    -delta.x * sin - delta.y * cos,
                )
                .try_normalize()
            });

        let mut fields: Vec<(&str, String, f32, Option<Vec2>)> = Vec::with_capacity(6);
        if show_round {
            fields.push((
                "ZÁVOD",
                format!(
                    "{}/{}",
                    p.round,
                    crate::racing_championship::CHAMPIONSHIP_ROUND_COUNT
                ),
                82.0,
                None,
            ));
        }
        fields.push(("KOLO", format!("{}/{}", p.lap, p.laps), 76.0, None));
        fields.push((
            "POZICE",
            format!(
                "{}/{}",
                p.position,
                crate::racing_championship::CHAMPIONSHIP_COMPETITOR_COUNT
            ),
            84.0,
            None,
        ));
        fields.push((
            "ČAS KOLA",
            format_championship_lap_ms(Some(p.lap_ms)),
            130.0,
            None,
        ));
        if wide {
            fields.push(("NEJ. KOLO", champ.best_lap_label.clone(), 130.0, None));
        }
        let distance = telemetry
            .objective_distance_m
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map_or_else(|| "—".to_string(), |d| format!("{d:.0} m"));
        fields.push(("BRÁNA", distance, 136.0, gate_dir));

        // First emit dividers & arrow badge so solid quads coalesce cleanly.
        let mut cur_x = x;
        for (idx, &(_, _, units, arrow)) in fields.iter().enumerate() {
            let field_w = units * w / base;
            if idx > 0 {
                gpu_fill_rect(
                    batch,
                    cur_x,
                    y + 9.0 * sc,
                    sc,
                    h - 18.0 * sc,
                    COL_BRASS_SHADOW,
                );
            }
            if let Some(dir) = arrow {
                let center = Vec2::new(cur_x + field_w - 22.0 * sc, y + h * 0.5);
                gpu_fill_circle(batch, center.x, center.y, 15.0 * sc, COL_MISSION_BANNER_BG);
                emit_gpu_chevron(
                    batch,
                    center,
                    dir,
                    10.0 * sc,
                    COL_RADAR_OBJECTIVE_GOLD,
                    NO_CLIP,
                );
            }
            cur_x += field_w;
        }
        // Then emit all strip labels/values together in one font run.
        let mut cur_x = x;
        for (name, value, units, arrow) in &fields {
            let field_w = *units * w / base;
            let mut cx = cur_x + field_w * 0.5;
            let mut text_w = field_w - 12.0 * sc;
            if arrow.is_some() {
                cx -= 17.0 * sc;
                text_w -= 34.0 * sc;
            }
            emit_gpu_centered_text(
                batch,
                name,
                cx,
                y + 17.0 * sc,
                text_w,
                14.0 * sc,
                COL_BRASS_HIGHLIGHT,
                assets,
                atlas,
            );
            emit_gpu_centered_text(
                batch,
                value,
                cx,
                y + 41.0 * sc,
                text_w,
                24.0 * sc,
                COL_IVORY_BRIGHT,
                assets,
                atlas,
            );
            cur_x += field_w;
        }
    } else {
        emit_gpu_centered_text(
            batch,
            &champ.phase_label,
            x + w * 0.5,
            y + 20.0 * sc,
            w - 24.0 * sc,
            21.0 * sc,
            COL_IVORY_BRIGHT,
            assets,
            atlas,
        );
        emit_gpu_centered_text(
            batch,
            &champ.round_label,
            x + w * 0.5,
            y + 44.0 * sc,
            w - 24.0 * sc,
            15.0 * sc,
            COL_BRASS_HIGHLIGHT,
            assets,
            atlas,
        );
    }

    let mut notice_y = race::strip_bottom(layout) + 8.0 * sc;
    if let Some(ms) = telemetry.vehicle_fire_warning_ms {
        let label = format!("VŮZ HOŘÍ!  VYSTUP!  {} s", ms.div_ceil(1000));
        emit_gpu_notice_band(
            batch,
            x,
            notice_y,
            w,
            sc,
            height as f32,
            &label,
            true,
            assets,
            atlas,
        );
        return;
    }
    let banner = telemetry
        .mission_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .unwrap_or_default();
    if !banner.is_empty() {
        emit_gpu_notice_band(
            batch,
            x,
            notice_y,
            w,
            sc,
            height as f32,
            &banner,
            false,
            assets,
            atlas,
        );
        notice_y += 40.0 * sc;
    }
    if let Some(toast) = &telemetry.status_toast {
        if clean_hud_localized_text(toast).to_lowercase() != banner.to_lowercase() {
            emit_gpu_notice_band(
                batch,
                x,
                notice_y,
                w,
                sc,
                height as f32,
                toast,
                false,
                assets,
                atlas,
            );
        }
    }
}

fn emit_gpu_tram_riding_badge(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = tram_badge_geometry(width, height, layout, telemetry, assets) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 136],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, [16, 22, 28, 232]);
    let border_t = (1.5 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.2 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        gpu_fill_circle(
            batch,
            geom.x + (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
        gpu_fill_circle(
            batch,
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
    }

    if sc >= 0.50 {
        let label = "TRAMVAJ  [E] Vystoupit";
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn emit_gpu_lockpick_progress_bar(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = lockpick_bar_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;

    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 148],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, [26, 20, 15, 234]);
    let outer_t = (1.8 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            COL_BRASS_OUTER,
        );
    }

    gpu_fill_rect(
        batch,
        geom.track_x,
        geom.track_y,
        geom.track_w,
        geom.track_h,
        COL_PANEL_RECESS,
    );
    gpu_stroke_rect(
        batch,
        geom.track_x - 1.0,
        geom.track_y - 1.0,
        geom.track_w + 2.0,
        geom.track_h + 2.0,
        (1.0 * sc).max(0.8),
        COL_BRASS_SHADOW,
    );

    if geom.progress > 0.001 {
        let fill_w = (geom.track_w * geom.progress).clamp(1.0, geom.track_w);
        let segs = 8usize;
        let seg_w = fill_w / (segs as f32);
        for s in 0..segs {
            let t = ((s as f32 + 0.5) / segs as f32) * geom.progress;
            let col = [
                lerp_u8(186, 238, t),
                lerp_u8(28, 174, t),
                lerp_u8(22, 48, t),
                248,
            ];
            gpu_fill_rect(
                batch,
                geom.track_x + (s as f32) * seg_w,
                geom.track_y,
                seg_w + 0.25,
                geom.track_h,
                col,
            );
        }
        let hi_h = (2.0 * sc).max(1.0).min(geom.track_h * 0.35);
        gpu_fill_rect(
            batch,
            geom.track_x,
            geom.track_y,
            fill_w,
            hi_h,
            [255, 224, 152, 92],
        );
    }

    if sc >= 0.45 && geom.h >= 18.0 {
        let label = "PÁČENÍ ZÁMKU...";
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = (geom.x + (geom.w - tw) * 0.5)
            .clamp(geom.x + 2.0, (geom.x + geom.w - 2.0).max(geom.x + 2.0));
        let top_space = (geom.track_y - geom.y).max(line_h);
        let ty = if font.is_some() {
            geom.y + ((top_space - line_h) * 0.5).max(2.0 * sc)
        } else {
            geom.y + ((top_space - 7.0) * 0.5).max(2.0 * sc)
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            label,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_gpu_prompt_pill(
    batch: &mut HudSpriteBatch,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    display: &str,
    sc: f32,
    shadow_alpha: u8,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    gpu_fill_rect(
        batch,
        x + 2.0 * sc,
        y + 2.0 * sc,
        w,
        h,
        [0, 0, 0, shadow_alpha],
    );
    gpu_fill_rect(batch, x, y, w, h, COL_PROMPT_PILL_BG);
    let border_t = (1.5 * sc).max(1.0);
    gpu_stroke_rect(batch, x, y, w, h, border_t, COL_BRASS_HIGHLIGHT);
    if w > 12.0 && h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        gpu_stroke_rect(
            batch,
            x + inset,
            y + inset,
            (w - 2.0 * inset).max(1.0),
            (h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }
    if w >= 54.0 * sc && h >= 12.0 * sc {
        let pip_r = (2.0 * sc).max(0.9);
        let cy = y + h * 0.5;
        gpu_fill_circle(
            batch,
            x + (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
        gpu_fill_circle(
            batch,
            x + w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
    }
    if sc >= 0.55 {
        let font = active_hud_font(assets, atlas).map(|(f, _)| f);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let tw = measure_hud_text(display, font, line_h, 1);
        let tx = x + (w - tw) * 0.5;
        let ty = if font.is_some() {
            y + (h - line_h) * 0.5
        } else {
            y + (h - 7.0) * 0.5
        };
        emit_gpu_text(
            batch,
            tx,
            ty,
            display,
            GpuTextFont::Hud,
            assets,
            atlas,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn emit_gpu_interaction_prompt(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = interaction_prompt_geometry(width, height, layout, telemetry, assets) else {
        return;
    };
    emit_gpu_prompt_pill(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        &geom.display,
        layout.scale,
        138,
        assets,
        atlas,
    );
}

fn emit_gpu_city_service_prompt(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = city_service_prompt_geometry(width, height, layout, telemetry, assets) else {
        return;
    };
    emit_gpu_prompt_pill(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        &geom.display,
        layout.scale,
        142,
        assets,
        atlas,
    );
}

fn emit_gpu_subtitle_bar(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let Some(geom) = subtitle_bar_geometry(width, height, layout, telemetry) else {
        return;
    };
    let sc = layout.scale;

    // Movie-style subtitles when retail Czech MafiaBitmapFont is loaded.
    if let Some((font, _)) = active_hud_font(assets, atlas) {
        if sc < 0.45 {
            return;
        }
        let w = width as f32;
        let h = height as f32;
        let line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let total_h = line_h * (geom.lines.len() as f32)
            + line_gap * (geom.lines.len().saturating_sub(1) as f32);
        let margin_bottom = (20.0 * sc).max(4.0);
        let start_y = (h - margin_bottom - total_h).max(0.0);
        let sub_col = [245, 240, 224, 255];

        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            emit_gpu_text(
                batch,
                tx,
                ty,
                line,
                GpuTextFont::Hud,
                assets,
                atlas,
                line_h,
                1,
                sub_col,
                true,
            );
        }
        return;
    }

    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_SUBTITLE_BG);
    let outer_t = (1.5 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_OUTER,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let start_y = (geom.y + geom.pad_y).round();
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = text_width_px(line, geom.text_scale) as f32;
            let tx = (geom.x + (geom.w - lw) * 0.5).round();
            let ty = start_y + (idx as f32) * (geom.line_step as f32);
            emit_gpu_text(
                batch,
                tx,
                ty,
                line,
                GpuTextFont::Hud,
                None,
                atlas,
                (7 * geom.text_scale) as f32,
                geom.text_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
    }
}

fn emit_gpu_objective_card(
    batch: &mut HudSpriteBatch,
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
    atlas: &GpuHudAtlasCache,
) {
    let font = active_hud_font(assets, atlas).map(|(f, _)| f);
    let Some(geom) = objective_card_geometry(width, height, layout, telemetry, font) else {
        return;
    };
    let sc = geom.sc;

    gpu_fill_rect(
        batch,
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    gpu_fill_rect(batch, geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);
    let outer_t = (1.5 * sc).max(1.0);
    gpu_stroke_rect(
        batch,
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_BRASS_OUTER,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        gpu_stroke_rect(
            batch,
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    let rule_y = geom.y + geom.header_h;
    if rule_y + 1.0 < geom.y + geom.h {
        gpu_fill_rect(
            batch,
            geom.x + geom.pad_x,
            rule_y,
            (geom.w - 2.0 * geom.pad_x).max(1.0),
            (1.0 * sc).max(0.8),
            COL_BRASS_SHADOW,
        );
    }

    if sc < 0.55 {
        return;
    }

    let header_h = 13.0 * sc;
    let header_scale = ((header_h / 8.0).floor() as i32).max(1);
    let header_dy = if font.is_some() {
        0.0
    } else {
        (header_h - (7 * header_scale) as f32) * 0.5
    };
    let body_h = 16.0 * sc;
    let body_scale = ((body_h / 8.0).floor() as i32).max(1);
    let body_dy = if font.is_some() {
        0.0
    } else {
        (body_h - (7 * body_scale) as f32) * 0.5
    };

    let x = geom.x + geom.pad_x;
    let y = geom.y + 7.0 * sc;
    let inner_w = geom.w - 2.0 * geom.pad_x;
    if measure_hud_text(&geom.label, font, header_h, header_scale) <= inner_w {
        emit_gpu_text(
            batch,
            x,
            y + header_dy,
            &geom.label,
            GpuTextFont::Hud,
            assets,
            atlas,
            header_h,
            header_scale,
            COL_BRASS_HIGHLIGHT,
            true,
        );
    }
    if !geom.map_keys.is_empty() {
        let kw = measure_hud_text(geom.map_keys, font, header_h, header_scale);
        emit_gpu_text(
            batch,
            x + inner_w - kw,
            y + header_dy,
            geom.map_keys,
            GpuTextFont::Hud,
            assets,
            atlas,
            header_h,
            header_scale,
            COL_CREAM_MUTED,
            true,
        );
    }
    for (i, line) in geom.lines.iter().enumerate() {
        let ly = geom.y + geom.header_h + 7.0 * sc + (i as f32) * geom.line_step + body_dy;
        emit_gpu_text(
            batch,
            x,
            ly,
            line,
            GpuTextFont::Hud,
            assets,
            atlas,
            body_h,
            body_scale,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

#[cfg(test)]
mod gpu_hud_batch_tests {
    use super::*;
    use crate::session_hud_overlay::{
        CarcyclopediaHudCard, CreditsOverlay, RadarBlip, SceneSelectorOverlay,
    };
    use lhr_assets::{FontGlyph, FontMetrics};

    fn make_solid_asset_tex(w: u32, h: u32, rgba: [u8; 4]) -> lhr_assets::Texture {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            data.extend_from_slice(&rgba);
        }
        lhr_assets::Texture {
            width: w,
            height: h,
            rgba: data,
        }
    }

    fn make_synthetic_assets() -> MafiaHudAssets {
        let mut glyphs = Vec::with_capacity(256);
        for i in 0..256u32 {
            let col = i % 16;
            let row = i / 16;
            glyphs.push(FontGlyph {
                u_left: col as f32 / 16.0,
                v_top: row as f32 / 16.0,
                u_right: (col as f32 + 0.75) / 16.0,
                width: 0.6,
            });
        }
        let metrics = FontMetrics {
            raw_header: [0; 28],
            height_scale: 1.0,
            width_scale: 1.0,
            uv_height: 1.0 / 16.0,
            tracking: 0.05,
            baseline: 0.0,
            glyphs,
        };
        let font = MafiaBitmapFont {
            metrics,
            atlas: make_solid_asset_tex(64, 64, [255, 255, 255, 220]),
            language_map: std::array::from_fn(|i| i as u16),
        };
        MafiaHudAssets {
            int_hud: Some(make_solid_asset_tex(64, 256, [180, 40, 30, 255])),
            tachometer_day: Some(make_solid_asset_tex(256, 256, [210, 190, 140, 255])),
            tachometer_night: Some(make_solid_asset_tex(256, 256, [160, 150, 90, 255])),
            tachometer_day_mph: Some(make_solid_asset_tex(256, 256, [210, 190, 140, 255])),
            tachometer_night_mph: Some(make_solid_asset_tex(256, 256, [160, 150, 90, 255])),
            fuel_warning: Some(make_solid_asset_tex(32, 32, [240, 30, 20, 255])),
            numbers: Some(make_solid_asset_tex(128, 16, [245, 220, 140, 255])),
            police_icons: Some(make_solid_asset_tex(128, 256, [220, 210, 160, 255])),
            city_map: Some(make_solid_asset_tex(128, 128, [80, 95, 78, 255])),
            font_hud: Some(font.clone()),
            font_title: Some(font),
            ..MafiaHudAssets::default()
        }
    }

    fn assert_batch_valid(batch: &HudSpriteBatch) {
        assert!(!batch.is_empty(), "expected non-empty HUD batch");
        assert!(batch.quad_count() > 0);
        assert!(batch.run_count() > 0);
        assert_eq!(batch.indices.len(), batch.quad_count() * 6);
        assert_eq!(batch.vertices.len(), batch.quad_count() * 4);
        for v in &batch.vertices {
            assert!(v.position.iter().all(|x| x.is_finite()));
            assert!(v.uv.iter().all(|x| x.is_finite()));
            assert!(v
                .color
                .iter()
                .all(|x| x.is_finite() && (0.0..=1.0).contains(x)));
            assert!(v.clip_circle.iter().all(|x| x.is_finite()));
        }
        let mut covered = 0u32;
        for run in &batch.runs {
            assert_eq!(run.index_range.start, covered);
            assert!(run.index_range.end > run.index_range.start);
            assert!(run.index_range.end as usize <= batch.indices.len());
            covered = run.index_range.end;
        }
        assert_eq!(covered as usize, batch.indices.len());
        // Adjacent runs must actually differ in texture or filter (coalescing invariant).
        for pair in batch.runs.windows(2) {
            let same_tex = match (&pair[0].texture, &pair[1].texture) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            };
            assert!(
                !(same_tex && pair[0].filter == pair[1].filter),
                "adjacent runs failed to coalesce"
            );
        }
    }

    #[test]
    fn hud_uses_cpu_fallback_routes_modals_to_cpu_and_live_hud_to_gpu() {
        let base = LiveHudTelemetry::default();
        assert!(!hud_uses_cpu_fallback(&base, false));
        assert!(hud_uses_cpu_fallback(&base, true));

        // Normal driving, on-foot combat, police pursuit, and cutscenes stay 100% GPU.
        let driving = LiveHudTelemetry {
            in_car: true,
            speed_kmh: 72.0,
            police_alert: PoliceAlertKind::Wanted,
            police_tier: 2,
            ..LiveHudTelemetry::default()
        };
        assert!(!hud_uses_cpu_fallback(&driving, false));

        let cutscene = LiveHudTelemetry {
            cutscene_letterbox: true,
            cutscene_fade_alpha: 0.4,
            subtitle_text: Some("Vítejte v Lost Heaven.".into()),
            ..LiveHudTelemetry::default()
        };
        assert!(!hud_uses_cpu_fallback(&cutscene, false));

        let live_race = LiveHudTelemetry {
            championship_hud: Some(ChampionshipHudOverlay {
                show_modal: false,
                ..ChampionshipHudOverlay::default()
            }),
            ..LiveHudTelemetry::default()
        };
        assert!(!hud_uses_cpu_fallback(&live_race, false));

        // Rare/static fullscreen modals & overlays route to fingerprinted CPU fallback.
        let cpu_cases: Vec<LiveHudTelemetry> = vec![
            LiveHudTelemetry {
                carcyclopedia: Some(CarcyclopediaHudCard {
                    car_name: "Bolt Ace".into(),
                    manufacturer_class: "Sedan".into(),
                    index_label: "1 / 51".into(),
                    color_count: 3,
                    description_lines: vec![],
                    auto_rotate: true,
                    footer_hint: String::new(),
                }),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                credits_screen: Some(CreditsOverlay {
                    header: "CREDITS".into(),
                    lines: vec![],
                    scroll_y: 0.0,
                    total_height: 100.0,
                    footer_hint: String::new(),
                }),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                pause_menu: Some(PauseMenuOverlay::czech_default(0)),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                options_menu: Some(PauseMenuOverlay::czech_default(0)),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                scene_selector: Some(SceneSelectorOverlay {
                    title: "SCENES".into(),
                    items: vec!["mise01".into()],
                    selected_index: 0,
                    footer_hint: String::new(),
                }),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                full_map_open: true,
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                championship_hud: Some(ChampionshipHudOverlay {
                    show_modal: true,
                    ..ChampionshipHudOverlay::default()
                }),
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                sniper_scope_active: true,
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                game_over: true,
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                busted: true,
                ..LiveHudTelemetry::default()
            },
            LiveHudTelemetry {
                campaign_failed: true,
                ..LiveHudTelemetry::default()
            },
        ];
        for case in &cpu_cases {
            assert!(
                hud_uses_cpu_fallback(case, false),
                "expected CPU fallback for modal/overlay state"
            );
        }
    }

    #[test]
    fn gpu_hud_sprite_batch_driving_emits_clipped_radar_compass_and_speedometer_runs() {
        let assets = make_synthetic_assets();
        let atlas = GpuHudAtlasCache::from_assets(Some(&assets));
        let telemetry = LiveHudTelemetry {
            in_car: true,
            speed_kmh: 64.0,
            speedometer_mph: false,
            car_gear: 3,
            car_rpm_norm: 0.72,
            car_fuel: 0.14,
            car_health: 78.0,
            car_damage_bar: Some(0.35),
            headlights_on: true,
            is_night_mission: true,
            speed_limiter_on: true,
            cash_usd: Some(500),
            rain_intensity: 0.5,
            player_pos: [120.0, 2.0, -40.0],
            player_yaw_rad: 0.65,
            radar_cars: vec![[135.0, -20.0], [100.0, -55.0]],
            traffic_blips: vec![
                RadarBlip {
                    world_xz: [150.0, -10.0],
                    kind: RadarBlipKind::Objective,
                },
                RadarBlip {
                    world_xz: [128.0, -35.0],
                    kind: RadarBlipKind::TrafficCar,
                },
                RadarBlip {
                    world_xz: [115.0, -45.0],
                    kind: RadarBlipKind::Pursuer,
                },
            ],
            objective_text: Some("Odvez pasažéra k baru Salieri.".into()),
            objective_distance_m: Some(142.0),
            subtitle_text: Some("Šlápni na to, Tome!".into()),
            ..LiveHudTelemetry::default()
        };

        // 1. With retail assets + atlas.
        let batch = build_gpu_hud_sprite_batch(&telemetry, 1280, 720, Some(&assets), &atlas);
        assert_batch_valid(&batch);
        // Must contain circularly clipped radar quads (e.g. rotated 0mapar.bmp + blips).
        assert!(
            batch.vertices.iter().any(|v| v.clip_circle[2] > 20.0),
            "expected circularly clipped radar geometry"
        );
        // Must bind city_map, tachometer_night, fuel_warning, int_hud, numbers, and font_hud.
        let uses_tex = |target: &Arc<lhr_render::Texture>| {
            batch
                .runs
                .iter()
                .any(|r| r.texture.as_ref().is_some_and(|t| Arc::ptr_eq(t, target)))
        };
        assert!(uses_tex(atlas.city_map.as_ref().unwrap()));
        assert!(uses_tex(atlas.tachometer_night.as_ref().unwrap()));
        assert!(uses_tex(atlas.fuel_warning.as_ref().unwrap()));
        assert!(uses_tex(atlas.int_hud.as_ref().unwrap()));
        assert!(uses_tex(atlas.numbers.as_ref().unwrap()));
        assert!(uses_tex(atlas.font_hud.as_ref().unwrap()));
        // Coalescing should keep draw runs drastically smaller than quad count.
        assert!(
            batch.run_count() * 4 < batch.quad_count(),
            "expected strong run coalescing: runs={}, quads={}",
            batch.run_count(),
            batch.quad_count()
        );

        // 2. Fallback path without retail assets uses fallback_font_5x7 (Nearest).
        let fallback_atlas = GpuHudAtlasCache::default();
        let fallback_batch =
            build_gpu_hud_sprite_batch(&telemetry, 1280, 720, None, &fallback_atlas);
        assert_batch_valid(&fallback_batch);
        assert!(fallback_batch.runs.iter().any(|r| {
            r.filter == HudFilterMode::Nearest
                && r.texture
                    .as_ref()
                    .is_some_and(|t| Arc::ptr_eq(t, &fallback_atlas.fallback_font_5x7))
        }));
    }

    #[test]
    fn gpu_hud_sprite_batch_on_foot_combat_emits_crosshair_police_and_prompts() {
        let assets = make_synthetic_assets();
        let atlas = GpuHudAtlasCache::from_assets(Some(&assets));
        let telemetry = LiveHudTelemetry {
            in_car: false,
            health: 42,
            max_health: 100,
            weapon_label: Some("THOMPSON 1928".into()),
            weapon_ammo: Some((18, 120)),
            weapon_holstered: false,
            reloading: true,
            crouching: true,
            crosshair_spread: 0.35,
            crosshair_hit_flash: 0.85,
            damage_flash_alpha: 0.6,
            blood_splash_alpha: 0.7,
            police_alert: PoliceAlertKind::Wanted,
            police_tier: 2,
            police_progress: 0.65,
            police_prompt: Some("POLICIE — ZASTAVTE!".into()),
            arrest_progress: 0.45,
            hostile_blips: vec![[15.0, 20.0]],
            medkit_blip: Some([-8.0, 12.0]),
            interaction_prompt: Some("[G] Lékárnička (+50 HP)".into()),
            city_service_prompt: Some("[B] Zbrojnice Yellow Pete".into()),
            chapter_banner: Some("KAPITOLA 8 — KNĚZ".into()),
            status_toast: Some("Uloženo".into()),
            ..LiveHudTelemetry::default()
        };

        let batch = build_gpu_hud_sprite_batch(&telemetry, 1280, 720, Some(&assets), &atlas);
        assert_batch_valid(&batch);
        assert!(
            batch.runs.iter().any(|r| {
                r.texture
                    .as_ref()
                    .is_some_and(|t| Arc::ptr_eq(t, atlas.police_icons.as_ref().unwrap()))
            }),
            "expected police_icons texture run for active wanted alert"
        );
        // Verify crosshair ticks exist near viewport center (640, 360).
        let center_quads = batch
            .vertices
            .iter()
            .filter(|v| {
                (v.position[0] - 640.0).abs() < 35.0 && (v.position[1] - 360.0).abs() < 35.0
            })
            .count();
        assert!(
            center_quads >= 16,
            "expected crosshair geometry near center"
        );
    }

    #[test]
    fn gpu_hud_sprite_batch_cutscene_emits_letterbox_fade_overlay_and_subtitles() {
        let assets = make_synthetic_assets();
        let atlas = GpuHudAtlasCache::from_assets(Some(&assets));
        let overlay = Arc::new(make_solid_asset_tex(16, 16, [20, 15, 10, 180]));
        let telemetry = LiveHudTelemetry {
            cutscene_letterbox: true,
            cutscene_fade_alpha: 0.5,
            cutscene_fade_color: 0x0010_0804,
            cutscene_overlay_texture: Some(overlay),
            cutscene_overlay_opaque: true,
            subtitle_text: Some("Rok 1930, Lost Heaven.".into()),
            in_car: true,
            speed_kmh: 90.0,
            ..LiveHudTelemetry::default()
        };

        let batch = build_gpu_hud_sprite_batch(&telemetry, 1280, 720, Some(&assets), &atlas);
        assert_batch_valid(&batch);
        // Cutscene must suppress driving speedometer & radar textures!
        assert!(
            !batch.runs.iter().any(|r| {
                r.texture
                    .as_ref()
                    .is_some_and(|t| Arc::ptr_eq(t, atlas.tachometer_day.as_ref().unwrap()))
            }),
            "cutscene mode must suppress driving speedometer"
        );
        // Must include cutscene overlay texture run and subtitle font run.
        let overlay_tex_1 = batch
            .runs
            .iter()
            .find_map(|r| {
                r.texture
                    .as_ref()
                    .filter(|t| t.width == 16 && t.height == 16)
            })
            .expect("first frame must emit cutscene overlay texture")
            .clone();
        assert!(batch.runs.iter().any(|r| {
            r.texture
                .as_ref()
                .is_some_and(|t| Arc::ptr_eq(t, atlas.font_hud.as_ref().unwrap()))
        }));

        // Consecutive cutscene frames reuse the cached Arc<Texture> with stable Arc::as_ptr.
        let batch2 = build_gpu_hud_sprite_batch(&telemetry, 1280, 720, Some(&assets), &atlas);
        let overlay_tex_2 = batch2
            .runs
            .iter()
            .find_map(|r| {
                r.texture
                    .as_ref()
                    .filter(|t| t.width == 16 && t.height == 16)
            })
            .expect("second frame must emit cutscene overlay texture");
        assert!(
            Arc::ptr_eq(&overlay_tex_1, overlay_tex_2),
            "cutscene overlay texture Arc pointer must stay stable across frames"
        );
    }

    #[test]
    fn gpu_hud_sprite_batch_handles_zero_viewport_and_nonfinite_telemetry_safely() {
        let atlas = GpuHudAtlasCache::default();
        let empty = build_gpu_hud_sprite_batch(&LiveHudTelemetry::default(), 0, 720, None, &atlas);
        assert!(empty.is_empty());

        let bad = LiveHudTelemetry {
            in_car: true,
            speed_kmh: f32::NAN,
            car_rpm_norm: f32::INFINITY,
            car_fuel: f32::NEG_INFINITY,
            car_health: f32::NAN,
            player_pos: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            player_yaw_rad: f32::NAN,
            rain_intensity: f32::NAN,
            damage_flash_alpha: f32::INFINITY,
            blood_splash_alpha: f32::NAN,
            crosshair_spread: f32::NAN,
            police_alert: PoliceAlertKind::Wanted,
            police_progress: f32::NAN,
            arrest_progress: f32::INFINITY,
            lockpick_progress: Some(f32::NAN),
            ..LiveHudTelemetry::default()
        };
        let batch = build_gpu_hud_sprite_batch(&bad, 800, 600, None, &atlas);
        assert_batch_valid(&batch);
    }
}
