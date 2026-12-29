//! GPU 2D HUD overlay vertex/quad batch builder and fullscreen overlay texture/mesh builders.
#![forbid(unsafe_code)]

use super::objectives;
use super::software_widgets::{
    composite_hud_rgba8_with_assets, dial_angle_for_norm, dial_dir, health_bar_color,
    health_fraction, rgba_u8_to_f32, sanitize_finite, sanitize_unit, speed_dial_norm,
    world_to_radar_offset, Canvas, HudLayout, COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER,
    COL_BRASS_SHADOW, COL_CRIMSON, COL_CRIMSON_BRIGHT, COL_DIAL_FACE, COL_HEADLIGHT_IVORY_BORDER,
    COL_HEADLIGHT_IVORY_GLOW, COL_HEADLIGHT_PILL_BG, COL_IVORY, COL_IVORY_BRIGHT,
    COL_MISSION_BANNER_BG, COL_MODAL_BG, COL_MODAL_SCRIM, COL_PANEL_BG, COL_PANEL_RECESS,
    COL_PARCHMENT_BG, COL_POLICE_NAVY_BG, COL_POLICE_NAVY_WANTED_BG, COL_POLICE_SIREN_BLUE,
    COL_POLICE_SIREN_RED, COL_RADAR_CAR_CYAN, COL_RADAR_CAR_GOLD, COL_RADAR_CROSSHAIR,
    COL_RADAR_DISC, COL_RADAR_GARAGE_BLUE, COL_RADAR_GAS_STATION_GREEN, COL_RADAR_GUNSHOP_CRIMSON,
    COL_RADAR_HOSTILE_CRIMSON, COL_RADAR_MEDKIT_EMERALD, COL_RADAR_OBJECTIVE_BORDER,
    COL_RADAR_OBJECTIVE_GOLD, COL_RADAR_PURSUER_CRIMSON, COL_RADAR_PURSUER_RING,
    COL_RADAR_SERVICE_BORDER, COL_RADAR_TRAFFIC_AMBER, COL_RADAR_TRAM_BORDER,
    COL_RADAR_TRAM_STEEL_BLUE, COL_SUBTITLE_BG, COL_WEAPON_AMBER_ACCENT, COL_WEAPON_PANEL_BG,
};
use super::telemetry::{
    LiveHudTelemetry, PauseMenuOverlay, PoliceAlertKind, RadarBlipKind, RADAR_WORLD_RANGE_METERS,
};
use super::widgets_banners::{
    mission_banner_geometry, objective_card_geometry, subtitle_bar_geometry,
};
use super::widgets_combat::{police_alert_geometry, weapon_card_geometry};
use super::widgets_modals::{
    carcyclopedia_plate_geometry, draw_pause_menu_overlay, modal_menu_geometry,
};
use super::widgets_speedometer::headlights_pill_geometry;
use crate::mafia_hud_assets::MafiaHudAssets;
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
