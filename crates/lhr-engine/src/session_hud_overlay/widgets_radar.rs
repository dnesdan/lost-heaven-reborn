//! Circular mini-radar, top compass dial, and fullscreen Lost Heaven city map overlay widgets.
#![forbid(unsafe_code)]

use super::bitmap_font::{hud_font, measure_hud_text, title_font};
use super::objectives;
use super::race;
use super::software_widgets::{
    dial_dir, hud_bitmap_text_scale, sanitize_finite, world_to_radar_offset, Canvas, HudLayout,
    COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CREAM_MUTED, COL_CRIMSON,
    COL_CRIMSON_BRIGHT, COL_IVORY, COL_IVORY_BRIGHT, COL_MODAL_BG, COL_MODAL_HEADER_BG,
    COL_MODAL_SCRIM, COL_RADAR_CAR_CYAN, COL_RADAR_CAR_GOLD, COL_RADAR_CROSSHAIR, COL_RADAR_DISC,
    COL_RADAR_GARAGE_BLUE, COL_RADAR_GAS_STATION_GREEN, COL_RADAR_GUNSHOP_CRIMSON,
    COL_RADAR_HOSTILE_CRIMSON, COL_RADAR_MEDKIT_EMERALD, COL_RADAR_OBJECTIVE_BORDER,
    COL_RADAR_OBJECTIVE_GOLD, COL_RADAR_PURSUER_CRIMSON, COL_RADAR_PURSUER_RING, COL_RADAR_RING,
    COL_RADAR_SERVICE_BORDER, COL_RADAR_TRAFFIC_AMBER, COL_RADAR_TRAM_BORDER,
    COL_RADAR_TRAM_STEEL_BLUE, COL_SHADOW,
};
use super::telemetry::{LiveHudTelemetry, RadarBlipKind, RADAR_WORLD_RANGE_METERS};
use crate::mafia_hud_assets::{blit_rotated_map_disc, blit_texture_region, MafiaHudAssets};
pub(super) fn draw_radar_widget(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if race::draw_map(canvas, layout, telemetry, false) {
        return;
    }
    // Missing course geometry still permits a local contact radar, never city streets.
    let assets =
        assets.filter(|_| telemetry.championship_hud.is_none() && telemetry.race_route.is_none());
    let cx = layout.radar_cx;
    let cy = layout.radar_cy;
    let r_out = layout.radar_outer_r;
    let r_in = layout.radar_inner_r;
    let sc = layout.scale;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);

    // Soft drop shadow halo.
    canvas.fill_circle_aa(
        cx + 1.5 * sc,
        cy + 2.0 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 110],
    );
    // Real Lost Heaven street map disc (`maps/0mapar.bmp`) rotated by player yaw,
    // or dark translucent procedural radar disc when assets are absent.
    if let Some(city_map) = assets.and_then(|a| a.city_map.as_ref()) {
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, [14, 18, 16, 224]);
        let map_u = 0.5 + sanitize_finite(telemetry.player_pos[0]) / 4400.0;
        let map_v = 0.5 - sanitize_finite(telemetry.player_pos[2]) / 4400.0;
        blit_rotated_map_disc(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            city_map,
            cx.round() as i32,
            cy.round() as i32,
            r_in.round().max(1.0) as i32,
            map_u,
            map_v,
            0.085,
            yaw,
            0.92,
        );
    } else {
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, COL_RADAR_DISC);
    }

    // Subtle concentric range ring and crosshairs inside the disc.
    canvas.stroke_ring_aa(
        cx,
        cy,
        (r_in * 0.5 - 0.6 * sc).max(0.5),
        r_in * 0.5 + 0.6 * sc,
        COL_RADAR_RING,
    );
    canvas.draw_tapered_segment_aa(
        [cx - r_in + 1.5 * sc, cy],
        [cx + r_in - 1.5 * sc, cy],
        (0.5 * sc).max(0.35),
        (0.5 * sc).max(0.35),
        COL_RADAR_CROSSHAIR,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        [cx, cy - r_in + 1.5 * sc],
        [cx, cy + r_in - 1.5 * sc],
        (0.5 * sc).max(0.35),
        (0.5 * sc).max(0.35),
        COL_RADAR_CROSSHAIR,
        Some((cx, cy, r_in)),
    );

    // Brass Art-Deco multi-stepped bezel.
    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
    canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
    canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);

    // Ambient living-city traffic & railway tram blips (drawn under mission cars, strictly clipped inside r_in).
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
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        traffic_r + 0.75 * sc,
                        [8, 8, 8, 190],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        traffic_r,
                        COL_RADAR_TRAFFIC_AMBER,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::MissionCar => {
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        blip_r + 0.75 * sc,
                        [8, 8, 8, 190],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(bx, by, blip_r, COL_RADAR_CAR_GOLD, cx, cy, r_in);
                }
                RadarBlipKind::RailwayTram => {
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        tram_half + (1.0 * sc).max(0.6),
                        COL_RADAR_TRAM_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        tram_half,
                        COL_RADAR_TRAM_STEEL_BLUE,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::GasStation => {
                    let svc_half = (3.1 * sc).max(1.3);
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GAS_STATION_GREEN,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Garage => {
                    let svc_half = (2.8 * sc).max(1.2);
                    canvas.fill_square_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_square_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GARAGE_BLUE,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Gunshop => {
                    let svc_half = (3.2 * sc).max(1.3);
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GUNSHOP_CRIMSON,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        (svc_half * 0.42).max(0.6),
                        COL_RADAR_OBJECTIVE_GOLD,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Objective | RadarBlipKind::Pursuer => {
                    // Rendered in the priority mission-contact pass above ambient traffic.
                }
            }
        }
    }

    // Radar mission car blips rotated by player_yaw_rad and strictly clipped inside r_in.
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
            canvas.fill_circle_clipped_aa(bx, by, blip_r + 1.0 * sc, [8, 8, 8, 220], cx, cy, r_in);
            canvas.fill_circle_clipped_aa(bx, by, blip_r, blip_color, cx, cy, r_in);
        }
    }

    // Priority mission contacts: Objective (gold diamond) & Pursuer (pulsing ringed crimson dot).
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
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        obj_half + (1.2 * sc).max(0.7),
                        COL_RADAR_OBJECTIVE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        obj_half,
                        COL_RADAR_OBJECTIVE_GOLD,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        (obj_half * 0.35).max(0.6),
                        COL_IVORY_BRIGHT,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Pursuer => {
                    let ring_r = pursuer_r * pursuer_pulse + (1.5 * sc).max(0.7);
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        ring_r + (0.9 * sc).max(0.5),
                        [12, 4, 4, 210],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        ring_r,
                        COL_RADAR_PURSUER_RING,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        pursuer_r + (0.6 * sc).max(0.35),
                        [24, 6, 6, 225],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        pursuer_r,
                        COL_RADAR_PURSUER_CRIMSON,
                        cx,
                        cy,
                        r_in,
                    );
                }
                _ => {}
            }
        }
    }

    // Hostile gangster/enemy blips: crisp crimson diamonds strictly clipped inside r_in.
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
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                hostile_half + (1.0 * sc).max(0.6),
                [18, 4, 4, 235],
                cx,
                cy,
                r_in,
            );
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                hostile_half,
                COL_RADAR_HOSTILE_CRIMSON,
                cx,
                cy,
                r_in,
            );
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                (hostile_half * 0.35).max(0.5),
                [255, 112, 96, 240],
                cx,
                cy,
                r_in,
            );
        }
    }

    // Nearby wall Medkit blip: bright emerald green cross (+) strictly clipped inside r_in.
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
            canvas.fill_circle_clipped_aa(
                bx,
                by,
                arm + (1.2 * sc).max(0.6),
                [8, 22, 12, 225],
                cx,
                cy,
                r_in,
            );
            canvas.draw_tapered_segment_aa(
                [bx - arm, by],
                [bx + arm, by],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                Some((cx, cy, r_in)),
            );
            canvas.draw_tapered_segment_aa(
                [bx, by - arm],
                [bx, by + arm],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                Some((cx, cy, r_in)),
            );
            canvas.fill_circle_clipped_aa(
                bx,
                by,
                (thick * 0.72).max(0.45),
                [196, 255, 214, 245],
                cx,
                cy,
                r_in,
            );
        }
    }

    // Keep north on the outer bezel, clear of the objective at the inner edge.
    let (sy, cy_yaw) = yaw.sin_cos();
    let north_r = r_out;
    let nx = cx + (-sy) * north_r;
    let ny = cy + (-cy_yaw) * north_r;
    let badge_r = (6.5 * sc).max(1.8);
    canvas.fill_circle_aa(nx, ny, badge_r, COL_CRIMSON);
    canvas.stroke_ring_aa(
        nx,
        ny,
        (badge_r - 1.0 * sc).max(0.5),
        badge_r,
        COL_BRASS_HIGHLIGHT,
    );
    if sc >= 0.55 {
        let tx = (nx - 2.5).round() as i32;
        let ty = (ny - 3.5).round() as i32;
        canvas.draw_text(tx, ty, "N", 1, COL_IVORY_BRIGHT, true);
    }

    // Keep an off-radar destination visible even if it is due north.
    objectives::draw_compass(layout, telemetry, |tip, end, radius, color| {
        canvas.draw_tapered_segment_aa(tip, end, radius, radius, color, Some((cx, cy, r_in)));
    });

    // Bright ivory player chevron pointing UP at radar center.
    let tip = [cx, cy - 6.5 * sc];
    let left_wing = [cx - 5.2 * sc, cy + 4.8 * sc];
    let right_wing = [cx + 5.2 * sc, cy + 4.8 * sc];
    let notch = [cx, cy + 1.8 * sc];
    let shadow_w = (2.1 * sc).max(0.8);
    let chev_w = (1.3 * sc).max(0.6);
    canvas.draw_tapered_segment_aa(
        tip,
        left_wing,
        shadow_w,
        shadow_w,
        COL_SHADOW,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        right_wing,
        shadow_w,
        shadow_w,
        COL_SHADOW,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        left_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        right_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        left_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        right_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        Some((cx, cy, r_in)),
    );
}

/// Screen-space bounds for the dedicated 50×50 Mafia 1 compass dial (`g_indicators.cpp:3248-3315`).
#[derive(Clone, Copy, Debug)]
pub(super) struct CompassDialGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) size: f32,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) outer_r: f32,
    pub(super) inner_r: f32,
}

fn active_compass_target_xz(telemetry: &LiveHudTelemetry) -> Option<[f32; 2]> {
    telemetry
        .traffic_blips
        .iter()
        .find(|blip| {
            blip.kind == RadarBlipKind::Objective
                && blip.world_xz[0].is_finite()
                && blip.world_xz[1].is_finite()
        })
        .map(|blip| blip.world_xz)
}

pub(super) fn compass_dial_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<CompassDialGeometry> {
    if width == 0 || height == 0 || telemetry.championship_hud.is_some() || telemetry.full_map_open
    {
        return None;
    }
    active_compass_target_xz(telemetry)?;
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let size = (50.0 * sc).min(w.min(h) * 0.45).max(8.0);
    let outer_r = size * 0.5;
    let bezel = (3.5 * sc).max(1.0).min(outer_r * 0.30);
    let inner_r = (outer_r - bezel).max(2.0);
    let gap = (8.0 * sc).max(2.0);
    let cash_offset = if telemetry.cash_usd.is_some() {
        let cash_gap = (7.0 * sc).max(2.0);
        let cash_h = (22.0 * sc).min((h * 0.14).max(6.0)).max(5.0);
        cash_gap + cash_h + gap
    } else {
        gap
    };
    let max_x = (w - size).max(0.0);
    let min_x = (2.0 * sc).min(max_x);
    let x = (layout.radar_cx - outer_r).clamp(min_x, max_x);
    let top_y = layout.radar_cy + layout.radar_outer_r + cash_offset;
    let max_y = (h - size).max(0.0);
    let y = top_y.clamp(0.0, max_y);
    Some(CompassDialGeometry {
        x,
        y,
        size,
        cx: x + outer_r,
        cy: y + outer_r,
        outer_r,
        inner_r,
    })
}

/// Exact Mafia 1 compass dial sub-rect from `maps/2int.tga` / `maps/2intnoc.tga`
/// (`G_IndicatorsClass::DrawAll` `INDF_COMPASS`, `g_indicators.cpp:3248-3288`:
/// `u = 187..255/256`, `v = 172..241/256` -> `[187, 172, 68, 69]` on a 256×256 atlas).
fn compass_dial_src_rect(dial: &lhr_assets::Texture) -> [u32; 4] {
    if dial.width >= 256 && dial.height >= 256 {
        let sx = (dial.width as f32 * (187.0 / 256.0)).round() as u32;
        let sy = (dial.height as f32 * (172.0 / 256.0)).round() as u32;
        let ex = (dial.width as f32 * (255.0 / 256.0)).round() as u32;
        let ey = (dial.height as f32 * (241.0 / 256.0)).round() as u32;
        let sx = sx.min(dial.width.saturating_sub(1));
        let sy = sy.min(dial.height.saturating_sub(1));
        let sw = ex.saturating_sub(sx).max(1).min(dial.width - sx);
        let sh = ey.saturating_sub(sy).max(1).min(dial.height - sy);
        [sx, sy, sw, sh]
    } else {
        [0, 0, dial.width, dial.height]
    }
}

fn select_compass_dial(
    assets: Option<&MafiaHudAssets>,
    is_night: bool,
) -> Option<&lhr_assets::Texture> {
    let a = assets?;
    if is_night {
        a.tachometer_night
            .as_ref()
            .or(a.tachometer_day.as_ref())
            .or(a.tachometer_night_mph.as_ref())
            .or(a.tachometer_day_mph.as_ref())
    } else {
        a.tachometer_day
            .as_ref()
            .or(a.tachometer_night.as_ref())
            .or(a.tachometer_day_mph.as_ref())
            .or(a.tachometer_night_mph.as_ref())
    }
}

/// Authentic dedicated 50×50 Mafia 1 Compass dial (`g_indicators.cpp:3248-3315`)
/// sliced from `2int.tga` / `2intnoc.tga` (`u = 187..255/256, v = 172..241/256`,
/// with procedural 1930s brass-bezel fallback) pointing toward the active
/// mission objective / taxi waypoint with a rotating crimson/gold needle and `N` tick.
pub(super) fn draw_compass_dial(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let Some(target_xz) = active_compass_target_xz(telemetry) else {
        return;
    };
    let Some(geom) =
        compass_dial_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };

    let sc = layout.scale;
    let cx = geom.cx;
    let cy = geom.cy;
    let r_out = geom.outer_r;
    let r_in = geom.inner_r;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);

    // 1. Compass face: authentic `2int.tga` / `2intnoc.tga` slice or procedural brass bezel.
    if let Some(dial) = select_compass_dial(assets, telemetry.is_night_mission) {
        let src_rect = compass_dial_src_rect(dial);
        let dx0 = geom.x.round() as i32;
        let dy0 = geom.y.round() as i32;
        let dim = geom.size.round().max(1.0) as i32;
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            dial,
            src_rect,
            [dx0, dy0, dim, dim],
            true,
            0.96,
        );
    } else {
        canvas.fill_circle_aa(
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
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, face_col);
        canvas.stroke_ring_aa(
            cx,
            cy,
            (r_in * 0.72 - 0.5 * sc).max(0.5),
            r_in * 0.72 + 0.5 * sc,
            COL_RADAR_RING,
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
            canvas.draw_tapered_segment_aa(
                [cx + tdx * t_in, cy + tdy * t_in],
                [cx + tdx * t_out, cy + tdy * t_out],
                (0.75 * sc).max(0.4),
                (0.75 * sc).max(0.4),
                t_col,
                Some((cx, cy, r_in)),
            );
        }
        let mid_r = r_in + (r_out - r_in) * 0.40;
        let hi_r = r_in + (r_out - r_in) * 0.75;
        canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
        canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
        canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);
    }

    // 2. Tiny rotating North tick & "N" marker on the dial rim.
    let (n_dx, n_dy) = dial_dir(-yaw);
    let n_tick_in = (r_in * 0.74).max(1.0);
    let n_tick_out = (r_in * 0.98).max(1.5);
    canvas.draw_tapered_segment_aa(
        [cx + n_dx * n_tick_in, cy + n_dy * n_tick_in],
        [cx + n_dx * n_tick_out, cy + n_dy * n_tick_out],
        (1.05 * sc).max(0.45),
        (1.05 * sc).max(0.45),
        COL_CRIMSON_BRIGHT,
        Some((cx, cy, r_out)),
    );
    if sc >= 0.75 {
        let n_pos_r = (r_in * 0.58).max(2.0);
        let tx = (cx + n_dx * n_pos_r - 2.5).round() as i32;
        let ty = (cy + n_dy * n_pos_r - 3.5).round() as i32;
        canvas.draw_text(tx, ty, "N", 1, COL_IVORY_BRIGHT, true);
    }

    // 3. Rotating crimson/gold objective needle (`atan2(dx, dz) - player_yaw`).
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

    // Subtle shadow underneath the needle.
    canvas.draw_tapered_segment_aa(
        [tail[0] + 1.0 * sc, tail[1] + 1.2 * sc],
        [tip[0] + 1.0 * sc, tip[1] + 1.2 * sc],
        hub_r,
        tip_r + 0.2,
        [0, 0, 0, 140],
        Some((cx, cy, r_in)),
    );
    // Gold counterweight tail.
    canvas.draw_tapered_segment_aa(
        [cx, cy],
        tail,
        hub_r * 0.85,
        tail_r,
        COL_BRASS_HIGHLIGHT,
        Some((cx, cy, r_in)),
    );
    // Crimson pointer half with gold highlight spine.
    let needle_crimson = if telemetry.is_night_mission {
        [244, 52, 40, 255]
    } else {
        [224, 34, 26, 255]
    };
    canvas.draw_tapered_segment_aa(
        [cx, cy],
        tip,
        hub_r,
        tip_r,
        needle_crimson,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        [cx + dir_x * (hub_r * 0.5), cy + dir_y * (hub_r * 0.5)],
        [cx + dir_x * (tip_len * 0.70), cy + dir_y * (tip_len * 0.70)],
        (0.8 * sc).max(0.35),
        (0.4 * sc).max(0.25),
        COL_RADAR_OBJECTIVE_GOLD,
        Some((cx, cy, r_in)),
    );

    // Center brass pivot cap.
    let cap_r = (2.9 * sc).max(1.0);
    canvas.fill_circle_aa(cx, cy, cap_r, COL_BRASS_SHADOW);
    canvas.fill_circle_aa(cx, cy, cap_r * 0.65, COL_BRASS_HIGHLIGHT);
}

/// Mafia 1's iconic full-screen Lost Heaven city map overlay (`M` / `Tab`),
/// centering `maps/0mapar.bmp` inside an ~82% viewport Art Deco frame with
/// Tommy's heading chevron and mission Objective / Pursuer markers.
pub(super) fn draw_full_city_map_overlay(
    canvas: &mut Canvas<'_>,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let msc = (w / 640.0).min(h / 360.0).clamp(0.18, 3.0);

    // 1. Fullscreen dark charcoal backdrop scrim.
    canvas.fill_rect(0.0, 0.0, w, h, COL_MODAL_SCRIM);

    // 2. Centered framed panel covering ~82% of the viewport.
    let panel_w = (w * 0.82).clamp(1.0, w);
    let panel_h = (h * 0.82).clamp(1.0, h);
    let panel_x = ((w - panel_w) * 0.5).max(0.0);
    let panel_y = ((h - panel_h) * 0.5).max(0.0);

    canvas.fill_rect(
        panel_x + 5.0 * msc,
        panel_y + 6.0 * msc,
        panel_w,
        panel_h,
        [0, 0, 0, 175],
    );
    canvas.fill_rect(panel_x, panel_y, panel_w, panel_h, COL_MODAL_BG);

    let header_h = (36.0 * msc).clamp(4.0, (panel_h * 0.16).max(4.0));
    let footer_h = (26.0 * msc).clamp(4.0, (panel_h * 0.12).max(4.0));
    canvas.fill_rect(panel_x, panel_y, panel_w, header_h, COL_MODAL_HEADER_BG);

    // Antique gold double border.
    let outer_t = (2.2 * msc.clamp(0.7, 1.2)).max(1.0);
    canvas.stroke_rect(
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        outer_t,
        COL_BRASS_HIGHLIGHT,
    );
    if panel_w > 18.0 && panel_h > 18.0 {
        let inset = outer_t + (3.0 * msc.clamp(0.7, 1.2)).max(1.5);
        canvas.stroke_rect(
            panel_x + inset,
            panel_y + inset,
            (panel_w - 2.0 * inset).max(1.0),
            (panel_h - 2.0 * inset).max(1.0),
            (1.1 * msc.clamp(0.7, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
        let cs = (4.5 * msc.clamp(0.7, 1.2)).max(2.0);
        canvas.fill_rect(
            panel_x + inset,
            panel_y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + panel_w - inset - cs,
            panel_y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + inset,
            panel_y + panel_h - inset - cs,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + panel_w - inset - cs,
            panel_y + panel_h - inset - cs,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
    }

    // Header & footer separator hairlines.
    let header_rule_y = panel_y + header_h;
    let footer_y = (panel_y + panel_h - footer_h).max(header_rule_y);
    canvas.fill_rect(
        panel_x + outer_t,
        header_rule_y,
        (panel_w - 2.0 * outer_t).max(1.0),
        (1.4 * msc.clamp(0.7, 1.2)).max(1.0),
        COL_BRASS_OUTER,
    );
    canvas.fill_rect(
        panel_x + outer_t,
        footer_y,
        (panel_w - 2.0 * outer_t).max(1.0),
        (1.0 * msc.clamp(0.7, 1.2)).max(0.8),
        COL_BRASS_SHADOW,
    );

    // 3. Header title `"MAPA LOST HEAVEN"` in `font_title`.
    if panel_w >= 48.0 && panel_h >= 36.0 {
        let t_font = title_font(assets);
        let title_h = (20.0 * msc).clamp(10.0, 72.0);
        let title_scale = if canvas.height >= 540 {
            hud_bitmap_text_scale(canvas.width as u32, msc * 0.5)
        } else {
            1
        };
        let title = "MAPA LOST HEAVEN";
        let tw = measure_hud_text(title, t_font, title_h, title_scale);
        let tx = panel_x + (panel_w - tw) * 0.5;
        let glyph_h = if t_font.is_some() {
            title_h
        } else {
            (7 * title_scale) as f32
        };
        let ty = panel_y + (header_h - glyph_h) * 0.5;
        canvas.draw_hud_text(
            tx,
            ty,
            title,
            t_font,
            title_h,
            title_scale,
            COL_IVORY_BRIGHT,
            true,
        );
    }

    // 4. Centered Lost Heaven city map (`maps/0mapar.bmp`) inside the map frame.
    let map_pad = (10.0 * msc).max(2.0);
    let avail_x = panel_x + map_pad;
    let avail_y = header_rule_y + map_pad;
    let avail_w = (panel_w - 2.0 * map_pad).max(1.0);
    let avail_h = (footer_y - header_rule_y - 2.0 * map_pad).max(1.0);
    let avail_w = objectives::draw_map_list(
        canvas,
        telemetry,
        hud_font(assets),
        [avail_x, avail_y, avail_w, avail_h],
    );

    let (draw_x, draw_y, draw_w, draw_h) =
        if let Some(city_map) = assets.and_then(|a| a.city_map.as_ref()) {
            let tex_aspect = (city_map.width.max(1) as f32) / (city_map.height.max(1) as f32);
            let box_aspect = avail_w / avail_h.max(1.0);
            let (dw, dh) = if box_aspect > tex_aspect {
                ((avail_h * tex_aspect).min(avail_w), avail_h)
            } else {
                (avail_w, (avail_w / tex_aspect).min(avail_h))
            };
            let dx = avail_x + (avail_w - dw) * 0.5;
            let dy = avail_y + (avail_h - dh) * 0.5;
            blit_texture_region(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                city_map,
                [0, 0, city_map.width, city_map.height],
                [
                    dx.round() as i32,
                    dy.round() as i32,
                    dw.round().max(1.0) as i32,
                    dh.round().max(1.0) as i32,
                ],
                false,
                0.98,
            );
            (dx, dy, dw, dh)
        } else {
            let side = avail_w.min(avail_h).max(1.0);
            let dx = avail_x + (avail_w - side) * 0.5;
            let dy = avail_y + (avail_h - side) * 0.5;
            canvas.fill_rect(dx, dy, side, side, [20, 26, 22, 240]);
            if side >= 32.0 {
                for step in 1..4 {
                    let frac = step as f32 * 0.25;
                    canvas.fill_rect(dx + side * frac, dy, 1.0, side, COL_RADAR_CROSSHAIR);
                    canvas.fill_rect(dx, dy + side * frac, side, 1.0, COL_RADAR_CROSSHAIR);
                }
            }
            (dx, dy, side, side)
        };

    if draw_w >= 4.0 && draw_h >= 4.0 {
        canvas.stroke_rect(draw_x, draw_y, draw_w, draw_h, 1.0, COL_BRASS_OUTER);
    }

    // 5. Map markers mapped via `(0.5 + x / 4400.0, 0.5 - z / 4400.0)`.
    let map_point = |wx: f32, wz: f32| -> (f32, f32) {
        let u = (0.5 + sanitize_finite(wx) / 4400.0).clamp(0.02, 0.98);
        let v = (0.5 - sanitize_finite(wz) / 4400.0).clamp(0.02, 0.98);
        (draw_x + u * draw_w, draw_y + v * draw_h)
    };
    let clip_cx = draw_x + draw_w * 0.5;
    let clip_cy = draw_y + draw_h * 0.5;
    let clip_r = (draw_w.hypot(draw_h) * 0.5).max(1.0);

    let obj_half = (6.0 * msc).max(1.5);
    let pursuer_r = (5.0 * msc).max(1.3);
    for blip in &telemetry.traffic_blips {
        match blip.kind {
            RadarBlipKind::Objective => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    obj_half + (1.5 * msc).max(0.7),
                    COL_RADAR_OBJECTIVE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    obj_half,
                    COL_RADAR_OBJECTIVE_GOLD,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    (obj_half * 0.35).max(0.6),
                    COL_IVORY_BRIGHT,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Pursuer => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                canvas.fill_circle_aa(
                    bx,
                    by,
                    pursuer_r + (2.0 * msc).max(0.8),
                    COL_RADAR_PURSUER_RING,
                );
                canvas.fill_circle_aa(bx, by, pursuer_r, COL_RADAR_PURSUER_CRIMSON);
            }
            RadarBlipKind::GasStation => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (5.2 * msc).max(1.4);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GAS_STATION_GREEN,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Garage => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (4.8 * msc).max(1.3);
                canvas.fill_square_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_square_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GARAGE_BLUE,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Gunshop => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (5.4 * msc).max(1.4);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GUNSHOP_CRIMSON,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    (svc_half * 0.42).max(0.6),
                    COL_RADAR_OBJECTIVE_GOLD,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            _ => {}
        }
    }

    // Tommy's position chevron rotated by player yaw (`0` = North / up).
    let (px, py) = map_point(telemetry.player_pos[0], telemetry.player_pos[2]);
    let yaw = sanitize_finite(telemetry.player_yaw_rad);
    let (sy, cy) = yaw.sin_cos();
    let fwd = [sy, -cy];
    let right = [cy, sy];
    let tip = [px + fwd[0] * 8.0 * msc, py + fwd[1] * 8.0 * msc];
    let left_wing = [
        px - fwd[0] * 5.5 * msc - right[0] * 5.8 * msc,
        py - fwd[1] * 5.5 * msc - right[1] * 5.8 * msc,
    ];
    let right_wing = [
        px - fwd[0] * 5.5 * msc + right[0] * 5.8 * msc,
        py - fwd[1] * 5.5 * msc + right[1] * 5.8 * msc,
    ];
    let notch = [px - fwd[0] * 2.0 * msc, py - fwd[1] * 2.0 * msc];
    let shadow_w = (2.4 * msc).max(0.9);
    let chev_w = (1.5 * msc).max(0.6);
    canvas.draw_tapered_segment_aa(tip, left_wing, shadow_w, shadow_w, COL_SHADOW, None);
    canvas.draw_tapered_segment_aa(tip, right_wing, shadow_w, shadow_w, COL_SHADOW, None);
    canvas.draw_tapered_segment_aa(tip, left_wing, chev_w, chev_w, COL_IVORY_BRIGHT, None);
    canvas.draw_tapered_segment_aa(tip, right_wing, chev_w, chev_w, COL_IVORY_BRIGHT, None);
    canvas.draw_tapered_segment_aa(
        left_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        None,
    );
    canvas.draw_tapered_segment_aa(
        right_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        None,
    );

    // 6. Centered footer hint `"TAB / M: ZAVŘÍT MAPU"`.
    if panel_w >= 48.0 && panel_h >= 36.0 {
        let h_font = hud_font(assets);
        let footer_h_px = (12.5 * msc).clamp(8.5, 15.0);
        let footer = if h_font.is_some() {
            "TAB / M: ZAVŘÍT MAPU"
        } else {
            "TAB / M: ZAVRIT MAPU"
        };
        let fw = measure_hud_text(footer, h_font, footer_h_px, 1);
        let fx = panel_x + (panel_w - fw) * 0.5;
        let glyph_h = if h_font.is_some() { footer_h_px } else { 7.0 };
        let fy = footer_y + (footer_h - glyph_h) * 0.5;
        canvas.draw_hud_text(
            fx,
            fy,
            footer,
            h_font,
            footer_h_px,
            1,
            COL_CREAM_MUTED,
            true,
        );
    }
}
