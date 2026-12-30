//! Health/ammo cards, police alert/pursuit badges, weapon card, reload pill, sniper scope, crosshair, and muzzle flash.
#![forbid(unsafe_code)]

use super::bitmap_font::{
    clean_hud_localized_text, fold_hud_char, hud_font, measure_hud_text, truncate_with_ellipsis,
};
use super::software_widgets::{
    health_bar_color, health_fraction, lerp_u8, sanitize_finite, sanitize_unit, Canvas, HudLayout,
    COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CREAM_MUTED, COL_CRIMSON,
    COL_CRIMSON_BRIGHT, COL_IVORY, COL_IVORY_BRIGHT, COL_PANEL_BG, COL_PANEL_RECESS,
    COL_POLICE_NAVY_BG, COL_POLICE_NAVY_WANTED_BG, COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED,
    COL_RELOAD_AMBER, COL_WEAPON_AMBER_ACCENT, COL_WEAPON_GRENADE_OLIVE, COL_WEAPON_HOLSTER_MUTED,
    COL_WEAPON_MOLOTOV_ORANGE, COL_WEAPON_PANEL_BG,
};
use super::telemetry::{LiveHudTelemetry, PoliceAlertKind};
use crate::mafia_hud_assets::{blit_texture_region, MafiaHudAssets};
/// Exact Tommy health plate sub-rect from `maps/1int.tga`
/// (`G_IndicatorsClass::_PridejWingPodklad`, `g_indicators.cpp:526-548`:
/// `u = 0..204/256`, `v = 73/256..96/256`).
///
/// On retail `64×256` `1int.tga` this slices `[0, 73, 51, 23]` (Tommy's portrait
/// and crimson health bar without bleeding into wingmen or gear digits); on a
/// synthetic `256×256` atlas it slices `[0, 73, 204, 23]`. Smaller placeholder
/// textures fall back to the full texture.
pub(super) fn int_hud_health_src_rect(int_hud: &lhr_assets::Texture) -> [u32; 4] {
    if int_hud.width >= 64 && int_hud.height >= 256 {
        let sy = (int_hud.height as f32 * (73.0 / 256.0)).round() as u32;
        let sw = (int_hud.width as f32 * (204.0 / 256.0)).round().max(1.0) as u32;
        let sh = (int_hud.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(int_hud.height.saturating_sub(1)),
            sw.min(int_hud.width),
            sh.min(int_hud.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, int_hud.width, int_hud.height]
    }
}

/// Exact ammo/weapon plate sub-rect from `maps/1int.tga`
/// (`G_IndicatorsClass::_PridejAmmoPodklad`, `g_indicators.cpp:551-573`:
/// `u = 0..252/256`, `v = 1/256..24/256`).
///
/// On retail `64×256` `1int.tga` this slices `[0, 1, 63, 23]`; on a synthetic
/// `256×256` atlas it slices `[0, 1, 252, 23]`. Smaller placeholder textures
/// fall back to the full texture.
pub(super) fn int_hud_ammo_src_rect(int_hud: &lhr_assets::Texture) -> [u32; 4] {
    if int_hud.width >= 64 && int_hud.height >= 256 {
        let sy = (int_hud.height as f32 * (1.0 / 256.0)).round() as u32;
        let sw = (int_hud.width as f32 * (252.0 / 256.0)).round().max(1.0) as u32;
        let sh = (int_hud.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(int_hud.height.saturating_sub(1)),
            sw.min(int_hud.width),
            sh.min(int_hud.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, int_hud.width, int_hud.height]
    }
}

pub(super) fn draw_health_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let sc = layout.scale;

    // Real Mafia 1 bottom-left health plate (`maps/1int.tga`, normalized
    // `u = 0..204/256, v = 73/256..96/256` -> `[0, 73, 51, 23]` on retail `64x256`)
    // + authentic `maps/1numbers.tga` health digits (`digit * 11, 0, 11, 16`, ITC_ALPHA).
    if let Some(int_hud) = assets.and_then(|a| a.int_hud.as_ref()) {
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let margin = (16.0 * sc).max(2.0);
        let plate_w = (196.0 * sc).min((w * 0.44).max(12.0));
        let plate_h = (32.0 * sc).min((h * 0.16).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (h - margin - plate_h).max(0.0);

        // Subtle drop shadow + dark recessed empty-bar track behind missing health.
        canvas.fill_rect(
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        canvas.fill_rect(px, py, plate_w, plate_h, [16, 10, 9, 205]);
        canvas.stroke_rect(
            px,
            py,
            plate_w,
            plate_h,
            (1.0 * sc).max(0.75),
            COL_BRASS_SHADOW,
        );

        // Render Tommy's portrait at full width and clip the single baked red health bar
        // inside `1int.tga` proportionally to `frac` (no second stacked red bar).
        let health_src = int_hud_health_src_rect(int_hud);
        let frac = health_fraction(telemetry.health, telemetry.max_health);
        const PORTRAIT_FRAC: f32 = 0.27;
        let portrait_src_w = ((health_src[2] as f32) * PORTRAIT_FRAC)
            .round()
            .clamp(1.0, health_src[2].max(1) as f32) as u32;
        let portrait_dst_w = (plate_w * PORTRAIT_FRAC).round().max(1.0).min(plate_w);
        let plate_h_i = plate_h.round().max(1.0) as i32;

        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            int_hud,
            [health_src[0], health_src[1], portrait_src_w, health_src[3]],
            [
                px.round() as i32,
                py.round() as i32,
                portrait_dst_w as i32,
                plate_h_i,
            ],
            true,
            0.96,
        );

        let bar_src_w = health_src[2].saturating_sub(portrait_src_w);
        let bar_dst_w = (plate_w - portrait_dst_w).max(0.0);
        if frac > 0.0 && bar_src_w > 0 && bar_dst_w >= 1.0 {
            let fill_src_w = ((bar_src_w as f32) * frac)
                .round()
                .clamp(1.0, bar_src_w as f32) as u32;
            let fill_dst_w = (bar_dst_w * frac).round().max(1.0);
            blit_texture_region(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                int_hud,
                [
                    health_src[0] + portrait_src_w,
                    health_src[1],
                    fill_src_w,
                    health_src[3],
                ],
                [
                    (px + portrait_dst_w).round() as i32,
                    py.round() as i32,
                    fill_dst_w as i32,
                    plate_h_i,
                ],
                true,
                0.96,
            );
        }

        // Authentic `maps/1numbers.tga` health digits right-aligned on the plate
        // (`G_IndicatorsClass::_PridejWingLives`: 11x16 texels per digit, ITC_ALPHA).
        let health_val = telemetry.health.clamp(0, telemetry.max_health.max(0)) as u32;
        if let Some(numbers_tex) = assets.and_then(|a| a.numbers.as_ref()) {
            let digit_w = (12.0 * sc).max(3.0).min(plate_w * 0.13);
            let digit_h = (19.0 * sc).max(4.0).min(plate_h * 0.64);
            let mut cursor_x = px + plate_w - (6.0 * sc).max(2.0) - digit_w;
            let digit_y = py + (plate_h - digit_h) * 0.5;
            let mut rem = health_val;
            for _ in 0..3 {
                let d = rem % 10;
                let src_rect = if numbers_tex.width >= 110 && numbers_tex.height >= 16 {
                    [d * 11, 0, 11, 16]
                } else {
                    let cell_w = (numbers_tex.width / 10).max(1);
                    [
                        (d * cell_w).min(numbers_tex.width.saturating_sub(1)),
                        0,
                        cell_w,
                        numbers_tex.height.max(1),
                    ]
                };
                blit_texture_region(
                    canvas.rgba,
                    canvas.width as u32,
                    canvas.height as u32,
                    numbers_tex,
                    src_rect,
                    [
                        cursor_x.round() as i32,
                        digit_y.round() as i32,
                        digit_w.round().max(1.0) as i32,
                        digit_h.round().max(1.0) as i32,
                    ],
                    false,
                    0.98,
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
            let font = hud_font(assets);
            let line_h = (13.5 * sc).clamp(9.0, 44.0);
            let health_str = format!("{health_val}");
            let hw = measure_hud_text(&health_str, font, line_h, 1);
            let rx = (px + plate_w - hw - 6.0 * sc).max(px + 4.0);
            let ry = py + (plate_h - line_h) * 0.5;
            let num_color = if frac < 0.28 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            canvas.draw_hud_text(rx, ry, &health_str, font, line_h, 1, num_color, true);
        }
        return;
    }

    let x = layout.card_x;
    let y = layout.card_y;
    let w = layout.card_w;
    let h = layout.card_h;

    // Shadow + dark translucent card interior.
    canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, w, h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, w, h, COL_PANEL_BG);

    // Double brass Art-Deco border.
    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(x, y, w, h, outer_t, COL_BRASS_OUTER);
    if w > 12.0 && h > 10.0 {
        let inset = outer_t + (1.5 * sc).max(1.0);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (w - 2.0 * inset).max(1.0),
            (h - 2.0 * inset).max(1.0),
            (1.0 * sc).max(0.7),
            COL_BRASS_SHADOW,
        );
    }

    // Recessed health bar track.
    canvas.fill_rect(
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        layout.bar_x - 1.0,
        layout.bar_y - 1.0,
        layout.bar_w + 2.0,
        layout.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );

    // Crimson-to-gold gradient fill across health bar.
    let frac = health_fraction(telemetry.health, telemetry.max_health);
    if frac > 0.0 {
        let fill_w = (layout.bar_w * frac).max(1.0);
        let ix0 = layout.bar_x.floor() as i32;
        let ix1 = (layout.bar_x + fill_w).ceil() as i32;
        let span = layout.bar_w.max(1.0);
        for px in ix0..ix1 {
            let local_t = ((px as f32 - layout.bar_x) / span).clamp(0.0, 1.0);
            let col = health_bar_color(local_t);
            canvas.fill_rect(px as f32, layout.bar_y, 1.0, layout.bar_h, col);
        }
        // Subtle top highlight strip along the filled bar.
        let hi_h = (2.5 * sc).max(1.0).min(layout.bar_h * 0.35);
        canvas.fill_rect(
            layout.bar_x,
            layout.bar_y,
            fill_w,
            hi_h,
            [255, 244, 212, 72],
        );
    }
    // Quarter tick dividers (25%, 50%, 75%) across the health bar.
    if layout.bar_w >= 24.0 {
        for q in 1..4 {
            let qx = layout.bar_x + layout.bar_w * (q as f32 * 0.25);
            canvas.fill_rect(qx, layout.bar_y, 1.0, layout.bar_h, [18, 14, 12, 130]);
        }
    }

    // Crisp typography when panel is large enough to host readable text.
    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let label_x = layout.bar_x;
        let top_y = if font.is_some() {
            y + 5.0 * sc
        } else {
            y + 9.0 * sc
        };
        let health_label = if font.is_some() { "ZDRAVÍ" } else { "HEALTH" };
        canvas.draw_hud_text(
            label_x,
            top_y,
            health_label,
            font,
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
        canvas.draw_hud_text(
            right_x,
            top_y,
            &health_str,
            font,
            line_h,
            1,
            num_color,
            true,
        );

        // Bottom row: mission label + ON FOOT / DRIVING + camera mode.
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
        canvas.draw_hud_text(
            label_x,
            bot_y,
            &status_left,
            font,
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
                canvas.draw_hud_text(
                    cam_x,
                    bot_y,
                    &cam_clean,
                    font,
                    bot_h,
                    1,
                    COL_BRASS_OUTER,
                    true,
                );
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct PoliceAlertGeometry {
    pub(super) kind: PoliceAlertKind,
    pub(super) label: &'static str,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_x: f32,
    pub(super) pad_y: f32,
    pub(super) bar_x: f32,
    pub(super) bar_y: f32,
    pub(super) bar_w: f32,
    pub(super) bar_h: f32,
    pub(super) progress: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ThrowableWeaponKind {
    Molotov,
    Grenade,
}

fn classify_throwable_weapon(label: &str) -> Option<ThrowableWeaponKind> {
    let folded: String = label.chars().map(fold_hud_char).collect();
    if folded.contains("MOLOTOV") {
        Some(ThrowableWeaponKind::Molotov)
    } else if folded.contains("GRANAT") || folded.contains("GRENADE") {
        Some(ThrowableWeaponKind::Grenade)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub(super) struct WeaponCardGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) pad_x: f32,
    pub(super) pad_y: f32,
    pub(super) weapon_name: String,
    pub(super) status_text: String,
    pub(super) holstered: bool,
    pub(super) empty_mag: bool,
    pub(super) throwable: Option<ThrowableWeaponKind>,
}

pub(super) fn police_alert_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<PoliceAlertGeometry> {
    let label = match telemetry.police_alert {
        PoliceAlertKind::None => return None,
        PoliceAlertKind::Speeding => "POLICIE - RYCHLOST",
        PoliceAlertKind::Wanted => "POLICIE - HLEDANY",
    };
    if width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (10.0 * sc).max(2.0);
    let pad_y = (6.0 * sc).max(2.0);
    let badge_w = (176.0 * sc)
        .min((w * 0.44).max(14.0))
        .min((w - 2.0 * margin).max(8.0));
    let badge_h = (34.0 * sc).min((h * 0.22).max(8.0));
    let x = ((w - badge_w) * 0.5).clamp(0.0, (w - badge_w).max(0.0));
    let y = margin.clamp(0.0, (h - badge_h).max(0.0));

    let bar_x = (x + pad_x).min(x + badge_w);
    let bar_w = (badge_w - 2.0 * pad_x).max(2.0);
    let bar_h = (5.0 * sc).max(2.0).min((badge_h * 0.28).max(1.0));
    let bar_y = (y + badge_h - pad_y - bar_h).clamp(y + 1.0, (y + badge_h - bar_h).max(y));
    let progress = sanitize_unit(telemetry.police_progress);

    Some(PoliceAlertGeometry {
        kind: telemetry.police_alert,
        label,
        x,
        y,
        w: badge_w,
        h: badge_h,
        pad_x,
        pad_y,
        bar_x,
        bar_y,
        bar_w,
        bar_h,
        progress,
    })
}

/// Exact police alert icon sub-rect from `maps/0textura.tga`
/// (`G_IndicatorsClass::DrawAll` `INDF_SYMBOL`, `g_indicators.cpp:2138-2258` and
/// `C_shvestky.cpp:715-745`):
/// - Speeding / Ticket (`symbol 1`): `u = 48/256..206/256`, `v = 149/256..219/256`
///   (`128×256` retail: `[24, 149, 79, 70]`).
/// - Wanted / Arrest / Handcuffs (`symbol 2`): `u = 0..234/256`, `v = 0..59/256`
///   (`128×256` retail: `[0, 0, 117, 59]`).
/// - Shootout / Gun (`symbol 3`): `u = 0..128/256`, `v = 61/256..132/256`
///   (`128×256` retail: `[0, 61, 64, 71]`).
///
/// Smaller placeholder textures fall back to the full texture.
pub(super) fn police_icon_src_rect(
    police_tex: &lhr_assets::Texture,
    alert: PoliceAlertKind,
    police_tier: u8,
) -> [u32; 4] {
    if police_tex.width < 128 || police_tex.height < 256 {
        return [0, 0, police_tex.width, police_tex.height];
    }
    let (u0, v0, u1, v1) = if police_tier >= 3 {
        // Symbol 3: Colt 1911 pistol (Shootout / Kill)
        (0.0_f32, 61.0 / 256.0, 128.0 / 256.0, 132.0 / 256.0)
    } else if police_tier == 2 || alert == PoliceAlertKind::Wanted {
        // Symbol 2: Handcuffs (Wanted / Arrest)
        (0.0_f32, 0.0_f32, 234.0 / 256.0, 59.0 / 256.0)
    } else {
        // Symbol 1: Citation ticket pad (Speeding / Fine)
        (48.0 / 256.0, 149.0 / 256.0, 206.0 / 256.0, 219.0 / 256.0)
    };
    let w = police_tex.width as f32;
    let h = police_tex.height as f32;
    let sx = (u0 * w).round() as u32;
    let sy = (v0 * h).round() as u32;
    let ex = (u1 * w).round() as u32;
    let ey = (v1 * h).round() as u32;
    let sw = ex
        .saturating_sub(sx)
        .max(1)
        .min(police_tex.width.saturating_sub(sx));
    let sh = ey
        .saturating_sub(sy)
        .max(1)
        .min(police_tex.height.saturating_sub(sy));
    [sx, sy, sw, sh]
}

pub(super) fn draw_police_alert_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        police_alert_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;
    let is_wanted = geom.kind == PoliceAlertKind::Wanted;
    let siren_flip = (telemetry.fps_or_tick / 12).is_multiple_of(2);

    // Soft drop shadow + 1930s dark-navy police badge backing.
    canvas.fill_rect(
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
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, bg_col);

    // Gold brass Art-Deco outer frame + inner accent hairline.
    let outer_t = (1.8 * sc).max(1.0);
    let outer_col = if is_wanted {
        COL_BRASS_HIGHLIGHT
    } else {
        COL_BRASS_OUTER
    };
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, outer_col);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if is_wanted {
            COL_CRIMSON
        } else {
            COL_BRASS_SHADOW
        };
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    // Authentic PC Mafia 1 police badge icon (`maps/0textura.tga`, ITC_ALPHA)
    // sliced to the active pursuit symbol (Ticket / Handcuffs / Gun).
    if let Some(police_tex) = assets.and_then(|a| a.police_icons.as_ref()) {
        let src_rect = police_icon_src_rect(police_tex, geom.kind, telemetry.police_tier);
        let max_h = (26.0 * sc).max(1.0);
        let icon_h = (geom.h - 4.0 * sc).clamp(max_h.min(8.0), max_h);
        let aspect = (src_rect[2] as f32 / src_rect[3].max(1) as f32).clamp(0.5, 2.2);
        let radar_right = layout.radar_cx + layout.radar_outer_r;
        let max_w = (geom.x - radar_right - 8.0 * sc).max(icon_h).min(54.0 * sc);
        let icon_w = (icon_h * aspect).clamp(1.0, max_w.max(1.0));
        let icon_w_i = icon_w.round().max(1.0) as i32;
        let icon_h_i = icon_h.round().max(1.0) as i32;
        let icon_x = (geom.x - icon_w - 4.0 * sc).max(2.0).round() as i32;
        let icon_y = (geom.y + (geom.h - icon_h) * 0.5).round() as i32;
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            police_tex,
            src_rect,
            [icon_x, icon_y, icon_w_i, icon_h_i],
            false,
            0.96,
        );
    }

    // Flanking police siren indicator pips in the header row.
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
        canvas.fill_circle_aa(left_pip_x, pip_y, pip_r, left_col);
        canvas.fill_circle_aa(right_pip_x, pip_y, pip_r, right_col);
    }

    // Crisp Czech Mafia police banner text.
    if sc >= 0.55 {
        let font = hud_font(assets);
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
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, text_col, true);
    }

    // Thin animated red/blue police progress bar underneath.
    canvas.fill_rect(
        geom.bar_x,
        geom.bar_y,
        geom.bar_w,
        geom.bar_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        geom.bar_x - 1.0,
        geom.bar_y - 1.0,
        geom.bar_w + 2.0,
        geom.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );
    if geom.progress > 0.0 {
        let fill_w = (geom.bar_w * geom.progress).max(1.0);
        let ix0 = geom.bar_x.floor() as i32;
        let ix1 = (geom.bar_x + fill_w).ceil() as i32;
        let scroll = (telemetry.fps_or_tick / 2) % 16;
        for px in ix0..ix1 {
            let local = ((px - ix0).max(0) as u64 + scroll) % 16;
            let bar_col = if is_wanted {
                if local < 8 {
                    COL_POLICE_SIREN_RED
                } else {
                    COL_POLICE_SIREN_BLUE
                }
            } else if local < 10 {
                COL_POLICE_SIREN_BLUE
            } else {
                COL_POLICE_SIREN_RED
            };
            canvas.fill_rect(px as f32, geom.bar_y, 1.0, geom.bar_h, bar_col);
        }
        let hi_h = (1.5 * sc).max(1.0).min(geom.bar_h * 0.4);
        canvas.fill_rect(geom.bar_x, geom.bar_y, fill_w, hi_h, [255, 255, 255, 58]);
    }
}

/// Draw crisp crimson-blue brass-framed police prompt pill (Tier 1/2/3) and
/// prominent `"ZATČENÍ..."` Tier 2 arrest progress bar cleanly below the
/// top-center police badge.
pub(super) fn draw_police_pursuit_overlay(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 || telemetry.busted {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let gap = (6.0 * sc).max(2.0);
    let badge_bottom =
        police_alert_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
            .map_or((16.0 * sc).max(2.0), |g| g.y + g.h + gap);
    let mut next_y = badge_bottom;
    let siren_flip = (telemetry.fps_or_tick / 10).is_multiple_of(2);

    // 1. Police prompt pill (e.g. "POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)").
    if let Some(prompt_raw) = telemetry.police_prompt.as_deref() {
        let prompt = clean_hud_localized_text(prompt_raw);
        if !prompt.is_empty() {
            let font = hud_font(assets);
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
            canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, pill_w, pill_h, [0, 0, 0, 145]);
            canvas.fill_rect(x, y, pill_w, pill_h, bg_col);
            let border_t = (1.6 * sc).max(1.0);
            canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_BRASS_HIGHLIGHT);

            // Flanking crimson & police-blue vertical accent strips.
            let accent_w = (3.5 * sc).max(1.5).min((pill_w * 0.12).max(1.0));
            let inner_h = (pill_h - 2.0 * border_t).max(1.0);
            let (left_col, right_col) = if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            };
            canvas.fill_rect(x + border_t, y + border_t, accent_w, inner_h, left_col);
            canvas.fill_rect(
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
                canvas.draw_hud_text(tx, ty, &label, font, line_h, 1, text_col, true);
            }
            next_y = y + pill_h + gap;
        }
    }

    // 2. Prominent Tier 2 "ZATČENÍ..." crimson/blue progress bar when arrest_progress > 0.01.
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

        canvas.fill_rect(x + 2.0 * sc, y + 2.5 * sc, box_w, box_h, [0, 0, 0, 155]);
        canvas.fill_rect(x, y, box_w, box_h, [34, 12, 24, 240]);
        let border_t = (1.8 * sc).max(1.0);
        canvas.stroke_rect(x, y, box_w, box_h, border_t, COL_CRIMSON_BRIGHT);
        if box_w > 12.0 && box_h > 10.0 {
            canvas.stroke_rect(
                x + border_t,
                y + border_t,
                (box_w - 2.0 * border_t).max(1.0),
                (box_h - 2.0 * border_t).max(1.0),
                (0.9 * sc).max(0.6),
                COL_BRASS_HIGHLIGHT,
            );
        }

        if sc >= 0.45 {
            let font = hud_font(assets);
            let label = "ZATČENÍ...";
            let line_h = (12.0 * sc).clamp(8.5, 42.0);
            let tw = measure_hud_text(label, font, line_h, 1);
            let tx = x + (box_w - tw) * 0.5;
            let ty = y + (pad_y * 0.65).max(1.0);
            canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
        }

        let bar_x = (x + pad_x).min(x + box_w);
        let bar_w = (box_w - 2.0 * pad_x).max(2.0);
        let bar_h = (9.0 * sc).max(2.5).min((box_h * 0.36).max(2.0));
        let bar_y = (y + box_h - pad_y - bar_h).clamp(y + 1.0, (y + box_h - bar_h).max(y));
        canvas.fill_rect(bar_x, bar_y, bar_w, bar_h, COL_PANEL_RECESS);
        canvas.stroke_rect(
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            1.0,
            COL_BRASS_OUTER,
        );

        let fill_w = (bar_w * arrest).max(1.0);
        let ix0 = bar_x.floor() as i32;
        let ix1 = (bar_x + fill_w).ceil() as i32;
        let scroll = (telemetry.fps_or_tick / 2) % 14;
        for px in ix0..ix1 {
            let local = ((px - ix0).max(0) as u64 + scroll) % 14;
            let stripe_col = if local < 7 {
                COL_POLICE_SIREN_RED
            } else {
                COL_POLICE_SIREN_BLUE
            };
            canvas.fill_rect(px as f32, bar_y, 1.0, bar_h, stripe_col);
        }
        let hi_h = (2.0 * sc).max(1.0).min(bar_h * 0.4);
        canvas.fill_rect(bar_x, bar_y, fill_w, hi_h, [255, 255, 255, 76]);
    }
}

pub(super) fn weapon_card_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<WeaponCardGeometry> {
    if telemetry.championship_hud.is_some() {
        return None;
    }
    let raw = telemetry.weapon_label.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let avail_h = (layout.card_y - radar_bottom - 2.0 * gap).max(0.0);
    let desired_h = (38.0 * sc).max(6.0);
    let card_h = if avail_h >= 6.0 {
        desired_h.min(avail_h)
    } else {
        desired_h.min((h * 0.22).max(4.0))
    };
    let card_w = layout.card_w.min((w - layout.card_x).max(6.0)).max(6.0);
    let x = layout.card_x.clamp(0.0, (w - card_w).max(0.0));
    let max_y = (layout.card_y - card_h).max(0.0);
    let y = (layout.card_y - gap - card_h)
        .max(radar_bottom + gap)
        .min(max_y)
        .clamp(0.0, (h - card_h).max(0.0));

    let pad_x = (12.0 * sc).max(3.0);
    let pad_y = (7.0 * sc).max(2.0);
    let inner_w = (card_w - pad_x - (10.0 * sc).max(2.0)).max(6.0);
    let max_chars = ((inner_w / 6.0).floor() as usize).max(6);
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let weapon_name = truncate_with_ellipsis(first_line, max_chars);
    let throwable = classify_throwable_weapon(&cleaned);

    let (status_text, empty_mag) = if telemetry.weapon_holstered {
        ("POUZDRO".to_string(), false)
    } else if let Some((loaded, reserve)) = telemetry.weapon_ammo {
        if throwable.is_some() && reserve == 0 {
            (format!("{loaded} KS"), loaded == 0)
        } else {
            (format!("{loaded} / {reserve}"), loaded == 0)
        }
    } else {
        ("PRIPRAVENO".to_string(), false)
    };

    Some(WeaponCardGeometry {
        x,
        y,
        w: card_w,
        h: card_h,
        pad_x,
        pad_y,
        weapon_name,
        status_text,
        holstered: telemetry.weapon_holstered,
        empty_mag,
        throwable,
    })
}

pub(super) fn draw_weapon_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let sc = layout.scale;
    let is_reloading = telemetry.reloading && !telemetry.weapon_holstered;
    let Some(geom) =
        weapon_card_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        if is_reloading && canvas.width > 0 && canvas.height > 0 {
            draw_standalone_reload_pill(canvas, layout, assets);
        }
        return;
    };

    // Compact Mafia 1 ammo/weapon strip (`maps/1int.tga`, `src_rect = [0, 1, 252, 23]`)
    // neatly docked above Tommy's health plate when `1int.tga` is loaded.
    if let Some(int_hud) = assets.and_then(|a| a.int_hud.as_ref()) {
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let margin = (16.0 * sc).max(2.0);
        let gap = (4.0 * sc).max(2.0);
        let health_plate_h = (32.0 * sc).min((h * 0.16).max(10.0));
        let health_plate_y = (h - margin - health_plate_h).max(0.0);
        let radar_bottom = layout.radar_cy + layout.radar_outer_r;

        let plate_w = (196.0 * sc).min((w * 0.44).max(14.0));
        let plate_h = (26.0 * sc).min((h * 0.14).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (health_plate_y - gap - plate_h)
            .max(radar_bottom + gap)
            .min((health_plate_y - plate_h).max(0.0))
            .clamp(0.0, (h - plate_h).max(0.0));

        // Drop shadow + dark backing strip so MafiaBitmapFont text stays crisp.
        canvas.fill_rect(
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        canvas.fill_rect(px, py, plate_w, plate_h, [14, 11, 9, 185]);

        let ammo_src = int_hud_ammo_src_rect(int_hud);
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            int_hud,
            ammo_src,
            [
                px.round() as i32,
                py.round() as i32,
                plate_w.round().max(1.0) as i32,
                plate_h.round().max(1.0) as i32,
            ],
            true,
            0.86,
        );

        if let Some(kind) = geom.throwable {
            if !geom.holstered && !geom.empty_mag {
                let accent = match kind {
                    ThrowableWeaponKind::Molotov => COL_WEAPON_MOLOTOV_ORANGE,
                    ThrowableWeaponKind::Grenade => COL_WEAPON_GRENADE_OLIVE,
                };
                let bar_w = (3.0 * sc).max(1.0);
                canvas.fill_rect(
                    px + (2.0 * sc).max(1.0),
                    py + (3.0 * sc).max(1.0),
                    bar_w,
                    (plate_h - (6.0 * sc).max(2.0)).max(1.0),
                    accent,
                );
            }
        }

        if sc >= 0.55 {
            let font = hud_font(assets);
            let line_h = (12.0 * sc).clamp(9.0, 42.0);
            let pad_x = (10.0 * sc).max(3.0);
            let text_y = if font.is_some() {
                py + (plate_h - line_h) * 0.5
            } else {
                py + (plate_h - 7.0) * 0.5
            };
            canvas.draw_hud_text(
                px + pad_x,
                text_y,
                &geom.weapon_name,
                font,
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
                canvas.draw_hud_text(
                    right_x, text_y, status_str, font, line_h, 1, status_col, true,
                );
            }
        }
        return;
    }

    // Soft drop shadow + warm dark-amber 1930s card backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_WEAPON_PANEL_BG);

    // Double brass/amber Art-Deco frame.
    let outer_t = (1.6 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if geom.holstered {
            COL_BRASS_SHADOW
        } else {
            COL_WEAPON_AMBER_ACCENT
        };
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    // Left vertical status stripe (warm amber when holstered, bright gold/crimson when drawn).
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
    canvas.fill_rect(stripe_x, stripe_y, stripe_w, stripe_h, stripe_col);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (12.0 * sc).clamp(9.0, 42.0);
        let text_x = stripe_x + stripe_w + (6.0 * sc).max(2.0);
        let top_y = if font.is_some() {
            geom.y + (geom.pad_y - 2.0 * sc).max(1.0)
        } else {
            geom.y + geom.pad_y
        };
        canvas.draw_hud_text(
            text_x,
            top_y,
            &geom.weapon_name,
            font,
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
        canvas.draw_hud_text(text_x, bot_y, status_str, font, line_h, 1, status_col, true);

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
                canvas.draw_hud_text(tag_x, bot_y, tag, font, line_h, 1, COL_CREAM_MUTED, true);
            }
        }
    }
}

fn draw_standalone_reload_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    assets: Option<&MafiaHudAssets>,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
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

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, pill_w, pill_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, pill_w, pill_h, COL_WEAPON_PANEL_BG);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_RELOAD_AMBER);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let label = "PŘEBÍJENÍ...";
        let lw = measure_hud_text(label, font, line_h, 1);
        let tx = x + (pill_w - lw) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_RELOAD_AMBER, true);
    }
}

/// Authentic 1930s Mafia 1 dark circular telescopic sniper rifle scope overlay:
/// opaque dark matte outside radius `0.42 * min(w, h)`, thin aged brass/steel
/// bezel ring, fine horizontal + vertical black hairlines with mil-dot
/// rangefinder ticks along the lower vertical post, and crisp center aiming
/// intersection.
pub fn draw_sniper_scope_overlay(rgba: &mut [u8], width: u32, height: u32) {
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

    let w = width as f32;
    let h = height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let min_dim = w.min(h);
    let r_aperture = (0.42 * min_dim).max(1.0);
    let bezel_w = (min_dim * 0.012).clamp(1.5, 10.0);
    let r_bezel_outer = r_aperture + bezel_w;
    let r_vignette_inner = r_aperture * 0.86;
    let r_vignette_inner_sq = r_vignette_inner * r_vignette_inner;
    let r_aperture_sq = r_aperture * r_aperture;
    let r_bezel_outer_sq = r_bezel_outer * r_bezel_outer;
    let r_bezel_inner_end = r_aperture + bezel_w * 0.25;
    let r_bezel_inner_end_sq = r_bezel_inner_end * r_bezel_inner_end;
    let r_bezel_brass_end = r_aperture + bezel_w * 0.72;
    let r_bezel_brass_end_sq = r_bezel_brass_end * r_bezel_brass_end;
    let inv_vignette_sq_span = 1.0 / (r_aperture_sq - r_vignette_inner_sq).max(1.0);

    let matte_outer: [u8; 4] = [6, 6, 8, 255];
    let bezel_steel: [u8; 4] = [32, 30, 28, 255];
    let bezel_brass: [u8; 4] = [132, 108, 66, 255];
    let bezel_inner: [u8; 4] = [16, 15, 14, 255];

    let buf = &mut rgba[..byte_len];
    for y in 0..height {
        let dy = (y as f32 + 0.5) - cy;
        let dy2 = dy * dy;
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let dx = (x as f32 + 0.5) - cx;
            let dist_sq = dx * dx + dy2;
            if dist_sq <= r_vignette_inner_sq {
                // Preserve clear center optical aperture untouched.
                continue;
            }
            let idx = row_off + (x as usize) * 4;
            if dist_sq >= r_bezel_outer_sq {
                buf[idx..idx + 4].copy_from_slice(&matte_outer);
            } else if dist_sq >= r_aperture_sq {
                let col = if dist_sq < r_bezel_inner_end_sq {
                    bezel_inner
                } else if dist_sq < r_bezel_brass_end_sq {
                    bezel_brass
                } else {
                    bezel_steel
                };
                buf[idx..idx + 4].copy_from_slice(&col);
            } else {
                // Subtle optical edge vignette just inside the bezel rim using
                // squared-distance ratio (zero per-pixel sqrt()).
                let edge_t =
                    ((dist_sq - r_vignette_inner_sq) * inv_vignette_sq_span).clamp(0.0, 1.0);
                let dark_a = edge_t * edge_t * 0.52;
                let keep = 1.0 - dark_a;
                buf[idx] = ((buf[idx] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 1] = ((buf[idx + 1] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 2] = ((buf[idx + 2] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 3] = buf[idx + 3].max((dark_a * 255.0).round() as u8);
            }
        }
    }

    // Fine black crosshairs, heavier 1930s outer stadia posts, and mil-dot
    // rangefinder ticks along the lower vertical post.
    let mut canvas = Canvas {
        rgba: buf,
        width: width as i32,
        height: height as i32,
    };
    let hairline_t = (min_dim * 0.0025).clamp(1.0, 3.0).ceil();
    let post_t = (min_dim * 0.0065).clamp(2.0, 8.0);
    let hairline_col: [u8; 4] = [8, 8, 8, 245];
    let post_col: [u8; 4] = [10, 10, 10, 252];

    // Pixel-aligned full-diameter horizontal & vertical hairlines meeting crisply at center.
    let hx = cx.floor() - ((hairline_t - 1.0) * 0.5).floor();
    let hy = cy.floor() - ((hairline_t - 1.0) * 0.5).floor();
    canvas.fill_rect(
        cx - r_aperture,
        hy,
        r_aperture * 2.0,
        hairline_t,
        hairline_col,
    );
    canvas.fill_rect(
        hx,
        cy - r_aperture,
        hairline_t,
        r_aperture * 2.0,
        hairline_col,
    );

    // Classic 1930s thicker outer stadia posts (left, right, bottom).
    let post_start = r_aperture * 0.52;
    let post_len = (r_aperture - post_start).max(1.0);
    canvas.fill_rect(
        cx - r_aperture,
        cy - post_t * 0.5,
        post_len,
        post_t,
        post_col,
    );
    canvas.fill_rect(
        cx + post_start,
        cy - post_t * 0.5,
        post_len,
        post_t,
        post_col,
    );
    canvas.fill_rect(
        cx - post_t * 0.5,
        cy + post_start,
        post_t,
        post_len,
        post_col,
    );

    // Mil-dot rangefinder ticks along the lower vertical post.
    let tick_t = (min_dim * 0.0020).clamp(1.0, 2.5);
    let dot_r = (min_dim * 0.0032).clamp(1.0, 3.5);
    for (idx, frac) in [0.12_f32, 0.24, 0.36, 0.48].iter().enumerate() {
        let ty = cy + r_aperture * *frac;
        let half_w = r_aperture * if idx % 2 == 1 { 0.036 } else { 0.022 };
        canvas.fill_rect(
            cx - half_w,
            ty - tick_t * 0.5,
            half_w * 2.0,
            tick_t,
            post_col,
        );
        canvas.fill_circle_aa(cx, ty, dot_r, post_col);
    }

    // Subtle horizontal windage ticks on either side of center.
    let wind_half_h = (r_aperture * 0.018).max(2.0);
    for frac in [0.15_f32, 0.30] {
        for sign in [-1.0_f32, 1.0] {
            let tx = cx + sign * r_aperture * frac;
            canvas.fill_rect(
                tx - tick_t * 0.5,
                cy - wind_half_h,
                tick_t,
                wind_half_h * 2.0,
                hairline_col,
            );
        }
    }
}

/// Authentic 1930s Mafia 1 dynamic on-foot aim crosshair centered on the
/// viewport with warm ivory/brass ticks, dark contrast outline, recoil/movement
/// spread bloom, and a crimson 4-diagonal X hit-marker flash.
pub(super) fn draw_aim_crosshair(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    if telemetry.in_car
        || telemetry.weapon_holstered
        || telemetry.sniper_scope_active
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }

    let sc = layout.scale;
    let cx = canvas.width as f32 * 0.5;
    let cy = canvas.height as f32 * 0.5;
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
        // Left tick
        (
            cx - gap - tick_len,
            cy - tick_thick * 0.5,
            tick_len,
            tick_thick,
        ),
        // Right tick
        (cx + gap, cy - tick_thick * 0.5, tick_len, tick_thick),
        // Top tick
        (
            cx - tick_thick * 0.5,
            cy - gap - tick_len,
            tick_thick,
            tick_len,
        ),
        // Bottom tick
        (cx - tick_thick * 0.5, cy + gap, tick_thick, tick_len),
    ];

    for (rx, ry, rw, rh) in ticks {
        canvas.fill_rect(
            rx - outline_pad,
            ry - outline_pad,
            rw + 2.0 * outline_pad,
            rh + 2.0 * outline_pad,
            outline_col,
        );
        canvas.fill_rect(rx, ry, rw, rh, tick_col);
    }

    // Crisp center pip with 1 px dark outline.
    let pip_size = (2.0 * sc).max(1.0);
    let pip_x = cx - pip_size * 0.5;
    let pip_y = cy - pip_size * 0.5;
    canvas.fill_rect(
        pip_x - outline_pad,
        pip_y - outline_pad,
        pip_size + 2.0 * outline_pad,
        pip_size + 2.0 * outline_pad,
        outline_col,
    );
    canvas.fill_rect(pip_x, pip_y, pip_size, pip_size, tick_col);

    // Subtle crimson 4-diagonal X hit-marker around center on hit flash.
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
            canvas.draw_tapered_segment_aa(p0, p1, hit_r + 0.9, hit_r + 0.9, hit_outline, None);
            canvas.draw_tapered_segment_aa(p0, p1, hit_r, hit_r, hit_col, None);
        }
    }
}

/// Subtle warm golden-orange radial muzzle flash glow near bottom-center/lower-right.
pub(super) fn draw_muzzle_flash(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha_in = sanitize_finite(telemetry.muzzle_flash_alpha);
    if alpha_in <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let peak_a = alpha_in.clamp(0.0, 1.0) * 0.45;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.58;
    let cy = h * 0.78;
    let rx = (w * 0.24).max(2.0);
    let ry = (h * 0.26).max(2.0);

    let ix0 = ((cx - rx).floor() as i32).max(0);
    let iy0 = ((cy - ry).floor() as i32).max(0);
    let ix1 = ((cx + rx).ceil() as i32).min(canvas.width);
    let iy1 = ((cy + ry).ceil() as i32).min(canvas.height);

    for y in iy0..iy1 {
        let ny = ((y as f32 + 0.5) - cy) / ry;
        let ny2 = ny * ny;
        for x in ix0..ix1 {
            let nx = ((x as f32 + 0.5) - cx) / rx;
            let dist_sq = nx * nx + ny2;
            if dist_sq >= 1.0 {
                continue;
            }
            let dist = dist_sq.sqrt();
            let falloff = (1.0 - dist) * (1.0 - dist);
            let cov = falloff * peak_a;
            if cov > 0.002 {
                let col = [
                    255,
                    lerp_u8(152, 226, falloff),
                    lerp_u8(36, 118, falloff * falloff),
                    255,
                ];
                canvas.blend_pixel(x, y, col, cov);
            }
        }
    }
}
