//! Speedometer/tachometer dial, headlights/speed-limiter pills, vehicle condition/fuel gauges, and cash badge.
#![forbid(unsafe_code)]

use super::bitmap_font::{hud_font, measure_hud_text, menu_font, text_width_px};
use super::software_widgets::{
    dial_angle_for_norm, dial_dir, displayed_speed, format_gear_badge, format_speed_readout,
    sanitize_non_negative, sanitize_unit, speed_dial_norm, Canvas, HudLayout, COL_BRASS_HIGHLIGHT,
    COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CREAM_MUTED, COL_CRIMSON_BRIGHT, COL_DIAL_FACE,
    COL_IVORY, COL_IVORY_BRIGHT, COL_PANEL_RECESS,
};
use super::telemetry::LiveHudTelemetry;
use super::widgets_combat::mafia_scale_800;
use crate::mafia_hud_assets::{blit_texture_region, MafiaHudAssets};
/// Select the best available retail speedometer texture (`2int*.tga`) for the
/// current day/night lighting and KM/H vs MPH unit setting, returning
/// `(texture, using_mph_dial)` where `using_mph_dial` is `true` iff an MPH dial
/// (`0..160 mph`) texture was selected.
pub(super) fn select_speedometer_dial(
    assets: Option<&MafiaHudAssets>,
    is_night_mission: bool,
    speedometer_mph: bool,
) -> Option<(&lhr_assets::Texture, bool)> {
    let a = assets?;
    match (is_night_mission, speedometer_mph) {
        (true, true) => a
            .tachometer_night_mph
            .as_ref()
            .map(|t| (t, true))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false))),
        (false, true) => a
            .tachometer_day_mph
            .as_ref()
            .map(|t| (t, true))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false))),
        (true, false) => a
            .tachometer_night
            .as_ref()
            .map(|t| (t, false))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true))),
        (false, false) => a
            .tachometer_day
            .as_ref()
            .map(|t| (t, false))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true))),
    }
}

pub(super) fn draw_speedometer_dial(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let cx = layout.speedo_cx;
    let cy = layout.speedo_cy;
    let r_out = layout.speedo_outer_r;
    let r_in = layout.speedo_inner_r;
    let sc = layout.scale;
    let px = sc.round().max(1.0) as i32;

    // Real Mafia 1 speedometer (`maps/2int.tga`, `2intnoc.tga`, `2intmph.tga`, `2intnocmph.tga`).
    if let Some((dial, using_mph_dial)) = select_speedometer_dial(
        assets,
        telemetry.is_night_mission,
        telemetry.speedometer_mph,
    ) {
        let vw = canvas.width as f32;
        let vh = canvas.height as f32;
        let dx0 = (cx - r_out).round() as i32;
        let dy0 = (cy - r_out).round() as i32;
        let dw = (r_out * 2.0).round().max(1.0) as i32;
        let dh = dw;
        let dial_src = if dial.width >= 256 && dial.height >= 256 {
            // Same UV bounds as IndicatorsState's tachometr_ciselnik_verts.
            // 180 is the instrument's layout size. The atlas cell is only
            // 160 texels wide, with other dials immediately left and below it.
            [95, 2, 160, 160]
        } else {
            [0, 0, dial.width, dial.height]
        };
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            dial,
            dial_src,
            [dx0, dy0, dw, dh],
            true,
            0.96,
        );

        // Use the same pivot and full sweep as the scene instruments.
        // Retail `2intmph.tga` / `2intnocmph.tga` print `0..160 MPH` across the same
        // 306° sweep as `2int.tga` / `2intnoc.tga` (`0..240 KM/H`).
        let unit = dw as f32 / 180.0;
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
        let speed_cx = dx0 as f32 + speed_def.x * unit;
        let speed_cy = dy0 as f32 + speed_def.y * unit;
        let needle = crate::indicators::compute_needle_corners(
            &speed_def,
            speed_val,
            [dx0 as f32, dy0 as f32],
            [unit; 2],
        );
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
        canvas.draw_tapered_segment_aa(
            [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
            [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
            tail_r + 0.3,
            tip_r + 0.2,
            [0, 0, 0, 145],
            Some((speed_cx, speed_cy, r_out)),
        );
        canvas.draw_tapered_segment_aa(
            tail,
            tip,
            tail_r,
            tip_r,
            needle_col,
            Some((speed_cx, speed_cy, r_out)),
        );
        let cap_r = (4.5 * sc).max(1.5);
        canvas.fill_circle_aa(speed_cx, speed_cy, cap_r, COL_BRASS_SHADOW);
        canvas.fill_circle_aa(speed_cx, speed_cy, cap_r * 0.68, COL_BRASS_HIGHLIGHT);

        // Analog Fuel needle inside the bottom `1/4  1/2  3/4` fuel arc of `2int.tga`
        // (`TACHOMETER_DEF_FUEL`: pivot `(90.5, 163.5)` in 180-unit dial coords, -45°..+45°).
        let fuel_norm = sanitize_unit(telemetry.car_fuel);
        let fuel_def = &crate::indicators::TACHOMETER_DEF_FUEL;
        let fuel_needle = crate::indicators::compute_needle_corners(
            fuel_def,
            fuel_norm,
            [dx0 as f32, dy0 as f32],
            [unit; 2],
        );
        let fuel_tail = midpoint(fuel_needle.tail_left, fuel_needle.tail_right);
        let fuel_tip = midpoint(fuel_needle.tip_left, fuel_needle.tip_right);
        let fuel_tail_r = (1.5 * sc).max(0.6);
        let fuel_tip_r = (0.65 * sc).max(0.35);
        canvas.draw_tapered_segment_aa(
            [fuel_tail[0] + 0.8 * sc, fuel_tail[1] + 1.0 * sc],
            [fuel_tip[0] + 0.8 * sc, fuel_tip[1] + 1.0 * sc],
            fuel_tail_r + 0.2,
            fuel_tip_r + 0.15,
            [0, 0, 0, 130],
            Some((speed_cx, speed_cy, r_out)),
        );
        canvas.draw_tapered_segment_aa(
            fuel_tail,
            fuel_tip,
            fuel_tail_r,
            fuel_tip_r,
            needle_col,
            Some((speed_cx, speed_cy, r_out)),
        );
        let fuel_cap_x = dx0 as f32 + fuel_def.x * unit;
        let fuel_cap_y = dy0 as f32 + fuel_def.y * unit;
        let fuel_cap_r = (2.3 * sc).max(1.0);
        canvas.fill_circle_aa(fuel_cap_x, fuel_cap_y, fuel_cap_r, COL_BRASS_SHADOW);
        canvas.fill_circle_aa(
            fuel_cap_x,
            fuel_cap_y,
            fuel_cap_r * 0.65,
            COL_BRASS_HIGHLIGHT,
        );

        // Low-fuel warning lamp when fuel <= 15% (`maps/2intbenal.tga` or glowing crimson fallback).
        if fuel_norm <= 0.15 {
            let warn_size = (16.0 * unit).max(4.0);
            let warn_x = (dx0 as f32 + 57.0 * unit).clamp(0.0, (vw - warn_size).max(0.0));
            let warn_y = (dy0 as f32 + 148.0 * unit).clamp(0.0, (vh - warn_size).max(0.0));
            let pulse_alpha = if (telemetry.fps_or_tick / 15).is_multiple_of(2) {
                1.0_f32
            } else {
                0.72_f32
            };
            if let Some(fuel_lamp) = assets.and_then(|a| a.fuel_warning.as_ref()) {
                blit_texture_region(
                    canvas.rgba,
                    canvas.width as u32,
                    canvas.height as u32,
                    fuel_lamp,
                    [0, 0, fuel_lamp.width, fuel_lamp.height],
                    [
                        warn_x.round() as i32,
                        warn_y.round() as i32,
                        warn_size.round().max(1.0) as i32,
                        warn_size.round().max(1.0) as i32,
                    ],
                    true,
                    pulse_alpha,
                );
            } else {
                let lcx = warn_x + warn_size * 0.5;
                let lcy = warn_y + warn_size * 0.5;
                let lr = (warn_size * 0.42).max(1.5);
                let a_halo = (110.0 * pulse_alpha).round() as u8;
                let a_core = (248.0 * pulse_alpha).round() as u8;
                canvas.fill_circle_aa(lcx, lcy, lr * 1.45, [224, 34, 24, a_halo]);
                canvas.fill_circle_aa(lcx, lcy, lr, [242, 46, 32, a_core]);
                canvas.fill_circle_aa(lcx, lcy, lr * 0.45, [255, 198, 130, a_core]);
            }
        }

        // Analog RPM tachometer sub-dial cleanly docked at bottom-left of the main speedometer
        // (`TACHOMETER_DEF_REVS`: 200°..520° sweep, matching stock retail Mafia layout).
        let rpm_r_out = (26.0 * sc).max(4.0);
        let rpm_bezel = (2.8 * sc).max(0.8);
        let rpm_r_in = (rpm_r_out - rpm_bezel).max(2.0);
        let rpm_cx = cx - r_out - rpm_r_out * 0.62;
        let rpm_cy = cy + r_out - rpm_r_out;
        if rpm_cx - rpm_r_out >= 0.0
            && rpm_cx + rpm_r_out <= vw
            && rpm_cy - rpm_r_out >= 0.0
            && rpm_cy + rpm_r_out <= vh
        {
            let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
            let rpm_face_col = if telemetry.is_night_mission {
                [30, 26, 17, 238]
            } else {
                [22, 20, 17, 232]
            };
            canvas.fill_circle_aa(
                rpm_cx + 1.5 * sc,
                rpm_cy + 1.8 * sc,
                rpm_r_out + 1.0 * sc,
                [0, 0, 0, 120],
            );
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_r_in + 0.5, rpm_face_col);
            let rpm_mid_r = rpm_r_in + rpm_bezel * 0.42;
            canvas.stroke_ring_aa(rpm_cx, rpm_cy, rpm_r_in, rpm_mid_r, COL_BRASS_SHADOW);
            canvas.stroke_ring_aa(rpm_cx, rpm_cy, rpm_mid_r, rpm_r_out, COL_BRASS_OUTER);

            // 9 radial RPM tick marks across TACHOMETER_DEF_REVS sweep (redline >= 75%).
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
                canvas.draw_tapered_segment_aa(
                    [rpm_cx + dx * t_in, rpm_cy + dy * t_in],
                    [rpm_cx + dx * t_out, rpm_cy + dy * t_out],
                    (0.75 * sc).max(0.4),
                    (0.75 * sc).max(0.4),
                    t_col,
                    Some((rpm_cx, rpm_cy, rpm_r_in)),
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
            canvas.draw_tapered_segment_aa(
                [rpm_tail[0] + 0.9 * sc, rpm_tail[1] + 1.1 * sc],
                [rpm_tip[0] + 0.9 * sc, rpm_tip[1] + 1.1 * sc],
                (1.5 * sc).max(0.6),
                (0.65 * sc).max(0.35),
                [0, 0, 0, 130],
                Some((rpm_cx, rpm_cy, rpm_r_in)),
            );
            canvas.draw_tapered_segment_aa(
                rpm_tail,
                rpm_tip,
                (1.4 * sc).max(0.6),
                (0.6 * sc).max(0.35),
                rpm_needle_col,
                Some((rpm_cx, rpm_cy, rpm_r_in)),
            );
            let rpm_cap_r = (2.6 * sc).max(1.0);
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_cap_r, COL_BRASS_SHADOW);
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_cap_r * 0.68, COL_BRASS_HIGHLIGHT);
        }

        // Authentic Mafia 1 top-right amber diamond speed-limiter lamp (`60` km/h / `40` mph)
        // when the speed limiter is engaged (`INDF_SPEED_LIMITER`, `g_indicators.cpp:3588`).
        if telemetry.speed_limiter_on {
            let lim_r = (13.5 * sc).max(3.0);
            let lim_cx = cx + r_out * 0.54;
            let lim_cy = cy - r_out - lim_r - 7.0 * sc;
            if lim_cx - lim_r >= 0.0
                && lim_cx + lim_r <= vw
                && lim_cy - lim_r >= 0.0
                && lim_cy + lim_r <= cy - r_out
            {
                canvas.fill_diamond_clipped_aa(
                    lim_cx + 1.2 * sc,
                    lim_cy + 1.5 * sc,
                    lim_r + 1.2 * sc,
                    [0, 0, 0, 125],
                    lim_cx + 1.2 * sc,
                    lim_cy + 1.5 * sc,
                    lim_r + 4.0 * sc,
                );
                canvas.fill_circle_aa(lim_cx, lim_cy, lim_r * 1.12, [244, 176, 44, 62]);
                canvas.fill_diamond_clipped_aa(
                    lim_cx,
                    lim_cy,
                    lim_r,
                    [44, 30, 10, 245],
                    lim_cx,
                    lim_cy,
                    lim_r + 2.0 * sc,
                );
                canvas.fill_diamond_clipped_aa(
                    lim_cx,
                    lim_cy,
                    (lim_r - (1.8 * sc).max(0.8)).max(1.0),
                    [232, 166, 46, 250],
                    lim_cx,
                    lim_cy,
                    lim_r + 2.0 * sc,
                );
                if sc >= 0.55 {
                    let lim_label = if telemetry.speedometer_mph {
                        "40"
                    } else {
                        "60"
                    };
                    let font = hud_font(assets);
                    let lim_line_h = (10.5 * sc).max(7.5);
                    let lw = measure_hud_text(lim_label, font, lim_line_h, 1);
                    let lx = lim_cx - lw * 0.5;
                    let ly = if font.is_some() {
                        lim_cy - lim_line_h * 0.5
                    } else {
                        lim_cy - 3.5
                    };
                    canvas.draw_hud_text(
                        lx,
                        ly,
                        lim_label,
                        font,
                        lim_line_h,
                        1,
                        [24, 16, 8, 255],
                        false,
                    );
                }
            }
        }

        // Retail transmission icon (`2intauto.tga` / `2intauton.tga`) or procedural `(A)`/`(M)` fallback.
        draw_transmission_badge(canvas, layout, telemetry, cx, cy, r_out, assets);

        if sc >= 0.55 {
            let font = hud_font(assets);
            // Draw only the compact gear letter (`1`, `2`, `3`, `R`, `N`) cleanly inside
            // the small center window of the dial — never overlap the `225 240` markings.
            let gear_h = (14.0 * unit).max(7.0);
            let gear_str = format_gear_badge(telemetry.car_gear);
            let gw = measure_hud_text(gear_str, font, gear_h, px);
            let gx = speed_cx - gw * 0.5;
            let glyph_h = if font.is_some() {
                gear_h
            } else {
                (7 * px) as f32
            };
            let gy = dy0 as f32 + 70.0 * unit - glyph_h * 0.5;
            let gear_col = if telemetry.car_gear < 0 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            canvas.draw_hud_text(gx, gy, gear_str, font, gear_h, px, gear_col, true);
        }
        return;
    }

    // Drop shadow + dark vintage dial face.
    canvas.fill_circle_aa(
        cx + 2.0 * sc,
        cy + 2.5 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 125],
    );
    canvas.fill_circle_aa(cx, cy, r_in + 0.5, COL_DIAL_FACE);

    // Subtle inner decorative brass hairline ring.
    canvas.stroke_ring_aa(
        cx,
        cy,
        (r_in * 0.62 - 0.6 * sc).max(0.5),
        r_in * 0.62 + 0.6 * sc,
        [140, 110, 58, 72],
    );

    // RPM live sweep arc + redline arc zone (0.75..=1.0).
    let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
    let rpm_r_in = (r_in - 6.5 * sc).max(1.0);
    let rpm_r_out = (r_in - 2.0 * sc).max(rpm_r_in + 0.8);
    // Static dark-crimson redline track.
    canvas.stroke_dial_arc_aa(cx, cy, rpm_r_in, rpm_r_out, 0.75, 1.0, [130, 22, 20, 185]);
    // Live RPM glow arc.
    if rpm_norm > 0.02 {
        let live_col = if rpm_norm >= 0.78 {
            COL_CRIMSON_BRIGHT
        } else {
            [208, 162, 70, 170]
        };
        canvas.stroke_dial_arc_aa(
            cx,
            cy,
            (rpm_r_in - 2.5 * sc).max(0.8),
            rpm_r_in,
            0.0,
            rpm_norm,
            live_col,
        );
    }

    // Stepped 1930s brass bezel.
    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
    canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
    canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);

    // 13 major ivory tick marks (0..=120) + 12 minor ticks.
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
        canvas.draw_tapered_segment_aa(
            [cx + dx * tick_in, cy + dy * tick_in],
            [cx + dx * tick_out, cy + dy * tick_out],
            tick_r,
            tick_r,
            tick_col,
            Some((cx, cy, r_in)),
        );
    }

    // Dial numerals (0, 60, 120) at normal viewport scales.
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
            let (dx, dy) = dial_dir(dial_angle_for_norm(norm));
            let lw = text_width_px(label, px) as f32;
            let tx = (cx + dx * num_r - lw * 0.5).round() as i32;
            let ty = (cy + dy * num_r - 3.5 * px as f32).round() as i32;
            canvas.draw_text(tx, ty, label, px, COL_CREAM_MUTED, true);
        }
    }

    // Digital speed readout & gear badge in the lower half of the dial.
    let badge_w = (18.0 * sc).max(5.0);
    let badge_h = (13.0 * sc).max(4.0);
    let badge_x = cx - badge_w * 0.5;
    let badge_y = cy + 12.0 * sc;
    canvas.fill_rect(badge_x, badge_y, badge_w, badge_h, COL_PANEL_RECESS);
    canvas.stroke_rect(
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        (1.0 * sc).max(0.75),
        COL_BRASS_OUTER,
    );

    if sc >= 0.55 {
        let gear_str = format_gear_badge(telemetry.car_gear);
        let gw = text_width_px(gear_str, px) as f32;
        let gx = (cx - gw * 0.5).round() as i32;
        let gy = (badge_y + (badge_h - (7 * px) as f32) * 0.5).round() as i32;
        let gear_col = if telemetry.car_gear < 0 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_text(gx, gy, gear_str, px, gear_col, true);

        let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
        let sw = text_width_px(&speed_str, px) as f32;
        let sx = (cx - sw * 0.5).round() as i32;
        let sy = (badge_y + badge_h + 5.0 * sc).round() as i32;
        canvas.draw_text(sx, sy, &speed_str, px, COL_IVORY_BRIGHT, true);
    }

    // Anti-aliased tapered crimson speedometer needle (drawn above markings).
    let speed_norm = speed_dial_norm(telemetry.speed_kmh, telemetry.speedometer_mph);
    let angle = dial_angle_for_norm(speed_norm);
    let (dx, dy) = dial_dir(angle);
    let tail = [cx - dx * 10.0 * sc, cy - dy * 10.0 * sc];
    let tip = [cx + dx * (r_in - 11.5 * sc), cy + dy * (r_in - 11.5 * sc)];
    let tail_r = (2.1 * sc).max(0.8);
    let tip_r = (0.75 * sc).max(0.4);
    // Needle drop shadow.
    canvas.draw_tapered_segment_aa(
        [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
        [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
        tail_r + 0.3,
        tip_r + 0.2,
        [0, 0, 0, 140],
        Some((cx, cy, r_in)),
    );
    // Crimson needle body.
    canvas.draw_tapered_segment_aa(
        tail,
        tip,
        tail_r,
        tip_r,
        COL_CRIMSON_BRIGHT,
        Some((cx, cy, r_in)),
    );

    // Burnished brass center pivot cap.
    let cap_r = (5.0 * sc).max(1.6);
    canvas.fill_circle_aa(cx, cy, cap_r, COL_BRASS_SHADOW);
    canvas.fill_circle_aa(cx, cy, cap_r * 0.72, COL_BRASS_HIGHLIGHT);

    // Retail transmission icon (`2intauto.tga` / `2intauton.tga`) or procedural `(A)`/`(M)` fallback.
    draw_transmission_badge(canvas, layout, telemetry, cx, cy, r_out, assets);
}

/// Select the best available retail transmission icon texture (`2intauto.tga` / `2intauton.tga`)
/// for day/night lighting.
fn select_transmission_icons(
    assets: Option<&MafiaHudAssets>,
    is_night_mission: bool,
) -> Option<&lhr_assets::Texture> {
    let a = assets?;
    if is_night_mission {
        a.icons_night.as_ref().or(a.icons_day.as_ref())
    } else {
        a.icons_day.as_ref().or(a.icons_night.as_ref())
    }
}

/// Retail Mafia 1 bottom-right transmission icon (`2intauto.tga` / `2intauton.tga`,
/// `g_indicators.cpp:2605-2672`), falling back to a procedural `(A)`/`(M)` circle when absent.
fn draw_transmission_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    speedo_cx: f32,
    speedo_cy: f32,
    speedo_r_out: f32,
    assets: Option<&MafiaHudAssets>,
) {
    let vw = canvas.width as f32;
    let vh = canvas.height as f32;
    let sc = layout.scale;

    if let Some(icons_tex) = select_transmission_icons(assets, telemetry.is_night_mission) {
        let scale_800 = mafia_scale_800(vw, vh);
        let icon_w = (32.0 * scale_800).max(1.0);
        let icon_h = (32.0 * scale_800).max(1.0);
        let ix = (vw - layout.safe_x - 42.0 * scale_800).clamp(0.0, (vw - icon_w).max(0.0));
        let iy = (vh - 42.0 * scale_800).clamp(0.0, (vh - icon_h).max(0.0));
        let half_w = (icons_tex.width / 2).max(1);
        let src_rect = if telemetry.manual_transmission {
            [0, 0, half_w, icons_tex.height.max(1)]
        } else {
            let sx = icons_tex.width / 2;
            [
                sx,
                0,
                icons_tex.width.saturating_sub(sx).max(1),
                icons_tex.height.max(1),
            ]
        };
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            icons_tex,
            src_rect,
            [
                ix.round() as i32,
                iy.round() as i32,
                icon_w.round().max(1.0) as i32,
                icon_h.round().max(1.0) as i32,
            ],
            true,
            1.0,
        );
        return;
    }

    let r_out = (12.0 * sc).max(3.5);
    let bezel = (1.6 * sc).max(0.7);
    let r_in = (r_out - bezel).max(1.5);
    let bx = (speedo_cx + speedo_r_out * 0.78).clamp(r_out, (vw - r_out).max(r_out));
    let by = (speedo_cy + speedo_r_out * 0.78).clamp(r_out, (vh - r_out).max(r_out));

    canvas.fill_circle_aa(
        bx + 1.2 * sc,
        by + 1.4 * sc,
        r_out + 0.8 * sc,
        [0, 0, 0, 128],
    );
    canvas.fill_circle_aa(bx, by, r_in + 0.4, [20, 17, 14, 236]);
    canvas.stroke_ring_aa(bx, by, r_in, r_out, COL_BRASS_OUTER);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let label = if telemetry.manual_transmission {
            "(M)"
        } else {
            "(A)"
        };
        let line_h = (10.5 * sc).clamp(7.5, 32.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = bx - tw * 0.5;
        let ty = if font.is_some() {
            by - line_h * 0.5
        } else {
            by - 3.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_BRASS_HIGHLIGHT, true);
    }
}

pub(super) fn draw_headlights_pill(
    _canvas: &mut Canvas<'_>,
    _layout: &HudLayout,
    _telemetry: &LiveHudTelemetry,
    _assets: Option<&MafiaHudAssets>,
) {
    // Retail Mafia 1 omits invented non-retail `[SVĚTLA]` boxes to the left of the speedometer.
}

pub(super) fn draw_speed_limiter_pill(
    _canvas: &mut Canvas<'_>,
    _layout: &HudLayout,
    _telemetry: &LiveHudTelemetry,
    _assets: Option<&MafiaHudAssets>,
) {
    // Retail Mafia 1 shows speed limiter state via the amber diamond `60`/`40` lamp on the dial.
}

/// Host rasterization of the two INDF_CAR_DAMAGE strips in
/// IndicatorsState::draw_all. Uses uniform scaling so 16:9 and ultrawide
/// viewports preserve the authentic 63:23 bar aspect ratio without stretching.
pub(super) fn draw_car_damage_bar(
    canvas: &mut Canvas<'_>,
    damage: f32,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let screens = if w > h * 3.0 {
        3.0
    } else if w > h * 2.0 {
        2.0
    } else {
        1.0
    };
    let scale = (w / (800.0 * screens)).min(h / 600.0);
    let width = (scale * 63.0).round().max(1.0);
    let height = (scale * 23.0).round().max(1.0);
    let x = (w * 0.5 - scale * 32.0)
        .round()
        .clamp(0.0, (w - width).max(0.0));
    let y = (h - scale * 32.0).round().clamp(0.0, (h - height).max(0.0));
    let fill = crate::indicators::car_damage_bar_fraction(damage).clamp(0.0, 1.0);
    if let Some(atlas) = assets
        .and_then(|assets| assets.int_hud.as_ref())
        .filter(|atlas| atlas.width >= 64 && atlas.height >= 256)
    {
        // The installed 1int.tga is 64 x 256. DrawAll uses normalized
        // UVs, so the 63/64 crop also works on a wider replacement.
        let strip = atlas.width as f32 * (63.0 / 64.0);
        let rows = atlas.height as f32 * (24.0 / 256.0);
        for (row, fraction) in [(2.0, 1.0), (1.0, fill)] {
            blit_texture_region(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                atlas,
                [
                    0,
                    (row * rows).round() as u32,
                    (strip * fraction).round() as u32,
                    rows.round() as u32,
                ],
                [
                    x as i32,
                    y as i32,
                    (width * fraction).round() as i32,
                    height as i32,
                ],
                true,
                1.0,
            );
        }
    } else {
        canvas.fill_rect(x, y, width, height, COL_PANEL_RECESS);
        canvas.fill_rect(x, y, width * fill, height, COL_CRIMSON_BRIGHT);
        canvas.stroke_rect(x, y, width, height, scale.max(1.0), COL_BRASS_OUTER);
    }
}

pub(super) fn draw_vehicle_gauges(
    _canvas: &mut Canvas<'_>,
    _layout: &HudLayout,
    _telemetry: &LiveHudTelemetry,
    _assets: Option<&MafiaHudAssets>,
) {
    // Fuel is integrated directly into the speedometer dial (analog fuel needle + low-fuel lamp);
    // retail Mafia 1 does not draw a separate `[AUTO / PALIVO]` box to the left of the dial.
}

/// Retail Mafia 1 top-right borderless white USD cash display with dark drop-shadow
/// (`bonus_text`, `g_indicators.cpp:2806`: `font_menu` / `font1`, right-aligned).
pub(super) fn draw_cash_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(cash) = telemetry.cash_usd else {
        return;
    };
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    if sc < 0.45 {
        return;
    }
    let scale_800 = mafia_scale_800(w, h);
    let label = format!("${}", cash.max(0));
    let font = menu_font(assets);
    let line_h = (28.0 * scale_800).clamp(11.0, 96.0);
    let fallback_scale = (sc * 1.5).round().clamp(1.0, 4.0) as i32;
    let text_w = measure_hud_text(&label, font, line_h, fallback_scale);
    let glyph_h = if font.is_some() {
        line_h
    } else {
        (7 * fallback_scale) as f32
    };
    let right = w - layout.safe_x - 36.0 * scale_800;
    let tx = (right - text_w).clamp(0.0, (w - text_w).max(0.0));
    let ty = (20.0 * scale_800).clamp(0.0, (h - glyph_h).max(0.0));

    canvas.draw_hud_text(
        tx,
        ty,
        &label,
        font,
        line_h,
        fallback_scale,
        [255, 255, 255, 255],
        true,
    );
}
