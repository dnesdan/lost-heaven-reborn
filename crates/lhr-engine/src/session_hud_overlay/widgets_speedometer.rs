//! Speedometer/tachometer dial, headlights/speed-limiter pills, vehicle condition/fuel gauges, and cash badge.
#![forbid(unsafe_code)]

use super::bitmap_font::{hud_font, measure_hud_text, text_width_px};
use super::software_widgets::{
    dial_angle_for_norm, dial_dir, displayed_speed, format_gear_badge, format_speed_readout,
    lerp_u8, sanitize_finite, sanitize_non_negative, sanitize_unit, speed_dial_norm, Canvas,
    HudLayout, COL_BRASS_HIGHLIGHT, COL_BRASS_OUTER, COL_BRASS_SHADOW, COL_CASH_GOLD,
    COL_CREAM_MUTED, COL_CRIMSON_BRIGHT, COL_DIAL_FACE, COL_FUEL_GOLD, COL_HEADLIGHT_IVORY_BORDER,
    COL_HEADLIGHT_IVORY_GLOW, COL_HEADLIGHT_PILL_BG, COL_IVORY, COL_IVORY_BRIGHT, COL_PANEL_BG,
    COL_PANEL_RECESS,
};
use super::telemetry::LiveHudTelemetry;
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

        // Analog RPM tachometer sub-dial cleanly docked above-left of the main speedometer
        // (`TACHOMETER_DEF_REVS`: 200°..520° sweep, zero overlap with left pills or main dial).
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

            // Sleek Czech `KM/H` or `MPH` readout pill cleanly to the left of the dial (no overlap).
            let pill_w = (84.0 * sc).min((vw * 0.26).max(12.0)).max(8.0);
            let pill_h = (20.0 * sc).min((vh * 0.14).max(6.0)).max(4.0);
            let gap = (8.0 * sc).max(2.0);
            let pill_x = (cx - r_out - gap - pill_w).clamp(0.0, (vw - pill_w).max(0.0));
            let py = (cy + 16.0 * sc).clamp(0.0, (vh - pill_h).max(0.0));

            canvas.fill_rect(
                pill_x + 1.5 * sc,
                py + 1.5 * sc,
                pill_w,
                pill_h,
                [0, 0, 0, 120],
            );
            canvas.fill_rect(pill_x, py, pill_w, pill_h, COL_PANEL_BG);
            canvas.stroke_rect(
                pill_x,
                py,
                pill_w,
                pill_h,
                (1.3 * sc).max(1.0),
                COL_BRASS_OUTER,
            );

            let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
            let line_h = (11.5 * sc).max(8.5);
            let sw = measure_hud_text(&speed_str, font, line_h, px);
            let sx = pill_x + (pill_w - sw) * 0.5;
            let sy = if font.is_some() {
                py + (pill_h - line_h) * 0.5
            } else {
                py + (pill_h - (7 * px) as f32) * 0.5
            };
            canvas.draw_hud_text(sx, sy, &speed_str, font, line_h, px, COL_IVORY_BRIGHT, true);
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
}

#[derive(Clone, Copy, Debug)]
pub(super) struct HeadlightsPillGeometry {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

pub(super) fn headlights_pill_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<HeadlightsPillGeometry> {
    if !telemetry.show_vehicle_instruments()
        || !telemetry.headlights_on
        || width == 0
        || height == 0
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let pill_w = (64.0 * sc).min((w * 0.24).max(10.0)).max(6.0);
    let pill_h = (20.0 * sc).min((h * 0.14).max(6.0)).max(4.0);
    let gap = (8.0 * sc).max(2.0);
    let x =
        (layout.speedo_cx - layout.speedo_outer_r - gap - pill_w).clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.speedo_cy - layout.speedo_outer_r * 0.55).clamp(0.0, (h - pill_h).max(0.0));

    Some(HeadlightsPillGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
    })
}

pub(super) fn draw_headlights_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        headlights_pill_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + warm dark-charcoal pill backing.
    canvas.fill_rect(
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_HEADLIGHT_PILL_BG);

    // Subtle warm-ivory hairline border.
    let border_t = (1.2 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_HEADLIGHT_IVORY_BORDER,
    );

    // Glowing warm-ivory headlamp icon + light beams on the left side of the pill.
    let bulb_r = (3.0 * sc).max(1.2).min((geom.h * 0.28).max(1.0));
    let bulb_cx = geom.x + border_t + (6.5 * sc).max(2.0);
    let bulb_cy = geom.y + geom.h * 0.5;
    canvas.fill_circle_aa(bulb_cx, bulb_cy, bulb_r + 1.0 * sc, [252, 245, 214, 72]);
    canvas.fill_circle_aa(bulb_cx, bulb_cy, bulb_r, COL_HEADLIGHT_IVORY_GLOW);
    if sc >= 0.55 {
        // Three subtle headlamp beam dashes to the left of the bulb.
        let ray_x = (bulb_cx - bulb_r - 3.5 * sc).max(geom.x + border_t + 1.0);
        let ray_w = (2.5 * sc).max(1.0);
        let ray_h = (1.0 * sc).max(1.0);
        for dy_off in [-2.5_f32, 0.0, 2.5] {
            canvas.fill_rect(
                ray_x,
                bulb_cy + dy_off * sc - ray_h * 0.5,
                ray_w,
                ray_h,
                COL_HEADLIGHT_IVORY_GLOW,
            );
        }

        let font = hud_font(assets);
        let line_h = (11.5 * sc).max(8.5);
        let label = if font.is_some() { "SVĚTLA" } else { "SVETLA" };
        let tx = bulb_cx + bulb_r + (5.0 * sc).max(2.0);
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            label,
            font,
            line_h,
            1,
            COL_HEADLIGHT_IVORY_GLOW,
            true,
        );
    }
}

pub(super) fn draw_speed_limiter_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if !telemetry.show_vehicle_instruments()
        || !telemetry.speed_limiter_on
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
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

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, pill_w, pill_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, pill_w, pill_h, bg_col);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, border_col);

    // Amber indicator lamp dot on left side of the speed limiter badge.
    let dot_r = (2.8 * sc).max(1.1).min((pill_h * 0.26).max(1.0));
    let dot_cx = x + border_t + (6.0 * sc).max(2.0);
    let dot_cy = y + pill_h * 0.5;
    canvas.fill_circle_aa(dot_cx, dot_cy, dot_r + 1.0 * sc, [246, 178, 48, 80]);
    canvas.fill_circle_aa(dot_cx, dot_cy, dot_r, border_col);

    if sc >= 0.55 {
        let font = hud_font(assets);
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
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, text_col, true);
    }
}

/// Green -> warm amber -> crimson color ramp for normalized vehicle condition `0.0..=1.0`.
fn car_condition_color(norm: f32) -> [u8; 4] {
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

/// Compact 1930s dark-brass bordered Vehicle Condition (`AUTO`) & Fuel (`PALIVO`)
/// bars neatly stacked to the left of the speedometer dial (below the KM/H badge).
pub(super) fn draw_vehicle_gauges(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if !telemetry.show_vehicle_instruments()
        || telemetry.full_map_open
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let panel_w = (114.0 * sc).min((w * 0.30).max(12.0)).max(8.0);
    let panel_h = (28.0 * sc).min((h * 0.16).max(8.0)).max(6.0);
    let x = (layout.speedo_cx - layout.speedo_outer_r - gap - panel_w)
        .clamp(0.0, (w - panel_w).max(0.0));
    let y = (layout.speedo_cy + 39.0 * sc).clamp(0.0, (h - panel_h).max(0.0));

    // Soft drop shadow + dark vintage panel backing + brass border.
    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, panel_w, panel_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, panel_w, panel_h, COL_PANEL_BG);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, panel_w, panel_h, border_t, COL_BRASS_OUTER);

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
        ("AUTO", health_norm, car_condition_color(health_norm)),
        ("PALIVO", fuel_norm, COL_FUEL_GOLD),
    ];

    let font = hud_font(assets);
    let line_h = (9.5 * sc).max(7.5);

    for (idx, (label, frac, fill_col)) in rows.iter().enumerate() {
        let ry = y + pad_y + (idx as f32) * (row_h + row_gap);
        if sc >= 0.55 {
            let ty = if font.is_some() {
                ry + (row_h - line_h) * 0.5
            } else {
                ry + (row_h - 7.0) * 0.5
            };
            canvas.draw_hud_text(x + pad_x, ty, label, font, line_h, 1, COL_CREAM_MUTED, true);
        }

        // Recessed bar track + brass hairline frame.
        canvas.fill_rect(bar_x, ry, bar_w, row_h, COL_PANEL_RECESS);
        canvas.stroke_rect(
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
        let fill_w = fill_max_w * (*frac);
        if fill_w > 0.25 {
            canvas.fill_rect(bar_x + inset, ry + inset, fill_w, fill_h, *fill_col);
            // Subtle warm top sheen for authentic 1930s enamel finish.
            if fill_h >= 3.0 {
                canvas.fill_rect(
                    bar_x + inset,
                    ry + inset,
                    fill_w,
                    (1.2 * sc).max(1.0),
                    [255, 248, 224, 70],
                );
            }
        }
    }
}

/// Antique-gold 1930s USD cash counter badge neatly below the top-left radar.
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
    let label = format!("${}", cash.max(0));
    let font = hud_font(assets);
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

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, badge_w, badge_h, [0, 0, 0, 128]);
    canvas.fill_rect(x, y, badge_w, badge_h, [16, 12, 9, 232]);
    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(x, y, badge_w, badge_h, border_t, COL_BRASS_OUTER);
    if badge_w > 12.0 && badge_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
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
        canvas.draw_hud_text(tx, ty, &label, font, line_h, 1, COL_CASH_GOLD, true);
    }
}
