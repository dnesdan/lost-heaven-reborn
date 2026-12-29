//! Screen-space weather, exhaust/engine smoke, ballistics, explosions/fire, blood splash, and damage flash FX.
#![forbid(unsafe_code)]

use super::software_widgets::{lerp_u8, sanitize_finite, sanitize_unit, Canvas, HudLayout};
use super::telemetry::LiveHudTelemetry;
use std::f32::consts::TAU;
/// Deterministic 1930s atmospheric diagonal silver-blue rain streaks across the
/// viewport, smoothly animated by `particle_tick` with zero heap allocations.
pub(super) fn draw_rain_streaks(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let intensity = sanitize_finite(telemetry.rain_intensity).clamp(0.0, 1.0);
    if intensity <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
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
        canvas.draw_tapered_segment_aa([x0, y0], [x1, y1], r0, r1, col, None);
    }
}

/// Soft translucent warm-grey exhaust smoke puffs rising gently near lower-center
/// behind the player's car tailpipe (`x ~ 0.48..0.52 * w`, `y ~ 0.72..0.82 * h`).
pub(super) fn draw_exhaust_smoke(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    if !telemetry.in_car || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let alpha_in = sanitize_finite(telemetry.exhaust_smoke_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let tick = (telemetry.particle_tick % 100_000) as f32;
    let min_dim = w.min(h);

    for i in 0..4usize {
        let phase = (tick * 0.022 + (i as f32) * 0.25).fract();
        let env = (phase * 4.0).min(1.0) * (1.0 - phase).powf(0.85);
        let puff_alpha = alpha_in * env * 0.38;
        if puff_alpha <= 0.004 {
            continue;
        }

        let sway = (phase * TAU + (i as f32) * 1.7).sin() * 0.007 * w;
        let cx = w * (0.486 + 0.026 * phase) + sway;
        let cy = h * (0.815 - 0.090 * phase);
        let radius = (min_dim * (0.018 + 0.026 * phase)).clamp(1.0, 48.0);

        let smoke_col = [
            lerp_u8(168, 198, phase),
            lerp_u8(162, 192, phase),
            lerp_u8(152, 182, phase),
            255,
        ];

        let ix0 = ((cx - radius).floor() as i32).max(0);
        let iy0 = ((cy - radius).floor() as i32).max(0);
        let ix1 = ((cx + radius).ceil() as i32).min(canvas.width);
        let iy1 = ((cy + radius).ceil() as i32).min(canvas.height);

        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5) - cy) / radius;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5) - cx) / radius;
                let dist_sq = dx * dx + dy2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * puff_alpha;
                if cov > 0.002 {
                    canvas.blend_pixel(x, y, smoke_col, cov);
                }
            }
        }
    }
}

/// Dark charcoal-grey hood engine damage smoke wisps rising near the front car
/// hood (`x ~ 0.47..0.53 * w`, `y ~ 0.46..0.58 * h`), animated by
/// `telemetry.particle_tick` and distinct from lower tailpipe exhaust.
pub(super) fn draw_engine_damage_smoke(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    if !telemetry.in_car
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let alpha_in = sanitize_finite(telemetry.engine_smoke_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let tick = (telemetry.particle_tick % 100_000) as f32;
    let min_dim = w.min(h);

    for i in 0..4usize {
        let phase = (tick * 0.026 + (i as f32) * 0.25).fract();
        let env = (phase * 4.0).min(1.0) * (1.0 - phase).powf(0.80);
        let puff_alpha = alpha_in * env * 0.58;
        if puff_alpha <= 0.004 {
            continue;
        }

        let lane_offset = ((i as f32) - 1.5) * 0.0065 * w;
        let sway = (phase * TAU + (i as f32) * 1.45).sin() * 0.0085 * w;
        let cx = (w * 0.50 + lane_offset + sway).clamp(w * 0.47, w * 0.53);
        let cy = h * (0.58 - 0.12 * phase);
        let radius = (min_dim * (0.016 + 0.024 * phase)).clamp(1.0, 44.0);

        // Dark charcoal-grey engine smoke (thick soot near hood, softer grey as it rises).
        let smoke_col = [
            lerp_u8(28, 62, phase),
            lerp_u8(26, 58, phase),
            lerp_u8(24, 56, phase),
            255,
        ];

        let ix0 = ((cx - radius).floor() as i32).max(0);
        let iy0 = ((cy - radius).floor() as i32).max(0);
        let ix1 = ((cx + radius).ceil() as i32).min(canvas.width);
        let iy1 = ((cy + radius).ceil() as i32).min(canvas.height);

        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5) - cy) / radius;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5) - cx) / radius;
                let dist_sq = dx * dx + dy2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * puff_alpha;
                if cov > 0.002 {
                    canvas.blend_pixel(x, y, smoke_col, cov);
                }
            }
        }
    }
}

/// Screen-space gunfire ballistics FX: 8-point star muzzle flash, bullet and
/// buckshot tracers, tumbling ejected brass casings / crimson shotgun hulls,
/// and glowing impact sparks.
pub(super) fn draw_ballistics_fx(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    if canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.in_car
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
    {
        return;
    }

    let fx = &telemetry.ballistics_fx;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = if layout.scale.is_finite() {
        layout.scale.clamp(0.14, 3.0)
    } else {
        1.0
    };

    // 1. Player bullet & buckshot tracers (warm white-gold AA streaks;
    // incoming enemy tracers are rendered in hot crimson-orange by `draw_explosions_and_fire_fx`).
    for tracer in &fx.tracers {
        if tracer.is_enemy {
            continue;
        }
        if !tracer.start_x.is_finite()
            || !tracer.start_y.is_finite()
            || !tracer.end_x.is_finite()
            || !tracer.end_y.is_finite()
        {
            continue;
        }
        if !(-2.0..=3.0).contains(&tracer.start_x)
            || !(-2.0..=3.0).contains(&tracer.start_y)
            || !(-2.0..=3.0).contains(&tracer.end_x)
            || !(-2.0..=3.0).contains(&tracer.end_y)
        {
            continue;
        }
        let alpha = sanitize_unit(tracer.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let p0 = [tracer.start_x * w, tracer.start_y * h];
        let p1 = [tracer.end_x * w, tracer.end_y * h];
        let core_a = (240.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let glow_a = (105.0 * alpha).round().clamp(1.0, 220.0) as u8;
        let (r0, r1) = if tracer.is_pellet {
            ((1.15 * sc).max(0.45), (0.55 * sc).max(0.30))
        } else {
            ((1.55 * sc).max(0.55), (0.75 * sc).max(0.35))
        };
        canvas.draw_tapered_segment_aa(p0, p1, r0 * 1.9, r1 * 1.7, [255, 198, 92, glow_a], None);
        canvas.draw_tapered_segment_aa(p0, p1, r0, r1, [255, 242, 185, core_a], None);
    }

    // 2. 8-point Star Muzzle Flash (4 primary cardinal + 4 secondary diagonal rays).
    let star_alpha = sanitize_unit(fx.muzzle_star_alpha());
    if star_alpha > 0.01 {
        let cx = 0.54 * w;
        let cy = 0.55 * h;
        let raw_scale = if fx.muzzle_star_scale.is_finite() {
            fx.muzzle_star_scale
        } else {
            1.0
        };
        let radius = raw_scale.clamp(0.5, 2.5) * sc * 18.0;
        let halo_a = (112.0 * star_alpha).round().clamp(1.0, 255.0) as u8;
        let outer_a = (225.0 * star_alpha).round().clamp(1.0, 255.0) as u8;
        let core_a = (252.0 * star_alpha).round().clamp(1.0, 255.0) as u8;

        canvas.fill_circle_aa(cx, cy, (radius * 0.55).max(0.8), [255, 152, 36, halo_a]);

        // 4 primary cardinal rays (0, 90, 180, 270 deg).
        let primary_base_r = (radius * 0.19).max(0.6);
        let primary_tip_r = (0.45 * sc).max(0.25);
        for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let tip = [cx + dx * radius, cy + dy * radius];
            let inner_tip = [cx + dx * (radius * 0.84), cy + dy * (radius * 0.84)];
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                tip,
                primary_base_r * 1.25,
                primary_tip_r,
                [255, 174, 48, outer_a],
                None,
            );
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                inner_tip,
                primary_base_r * 0.72,
                primary_tip_r * 0.7,
                [255, 248, 214, core_a],
                None,
            );
        }

        // 4 secondary diagonal rays (45, 135, 225, 315 deg).
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let diag_len = radius * 0.72;
        let diag_base_r = (radius * 0.14).max(0.5);
        let diag_tip_r = (0.38 * sc).max(0.20);
        for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let dx = sx * inv_sqrt2;
            let dy = sy * inv_sqrt2;
            let tip = [cx + dx * diag_len, cy + dy * diag_len];
            let inner_tip = [cx + dx * (diag_len * 0.82), cy + dy * (diag_len * 0.82)];
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                tip,
                diag_base_r * 1.2,
                diag_tip_r,
                [255, 166, 44, outer_a],
                None,
            );
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                inner_tip,
                diag_base_r * 0.68,
                diag_tip_r * 0.65,
                [255, 244, 198, core_a],
                None,
            );
        }

        canvas.fill_circle_aa(cx, cy, (radius * 0.25).max(0.6), [255, 253, 236, core_a]);
    }

    // 3. Ejected brass shell casings & crimson 12-gauge shotgun hulls.
    for casing in &fx.casings {
        if !casing.x_norm.is_finite()
            || !casing.y_norm.is_finite()
            || !casing.vx_norm.is_finite()
            || !casing.vy_norm.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&casing.x_norm) || !(-0.5..=1.5).contains(&casing.y_norm) {
            continue;
        }
        let alpha = sanitize_unit(casing.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let cx = casing.x_norm * w;
        let cy = casing.y_norm * h;
        let spin_rate = if casing.is_shotgun_hull {
            0.013_f32
        } else {
            0.022_f32
        };
        let vel_angle = casing.vy_norm.atan2(casing.vx_norm);
        let angle = if vel_angle.is_finite() {
            (casing.age_ms as f32) * spin_rate + vel_angle
        } else {
            (casing.age_ms as f32) * spin_rate
        };
        let (sin_a, cos_a) = angle.sin_cos();
        let body_a = (245.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let outline_a = (195.0 * alpha).round().clamp(1.0, 220.0) as u8;
        let glint_a = (165.0 * alpha).round().clamp(1.0, 230.0) as u8;

        if casing.is_shotgun_hull {
            let half_len = (4.6 * sc).max(1.2);
            let rad = (2.1 * sc).max(0.65);
            let p_back = [cx - cos_a * half_len, cy - sin_a * half_len];
            let p_front = [cx + cos_a * half_len, cy + sin_a * half_len];
            let p_mid = [
                cx - cos_a * (half_len * 0.28),
                cy - sin_a * (half_len * 0.28),
            ];
            canvas.draw_tapered_segment_aa(
                p_back,
                p_front,
                rad + 0.65,
                rad + 0.65,
                [22, 14, 10, outline_a],
                None,
            );
            // Crimson plastic hull body.
            canvas.draw_tapered_segment_aa(p_mid, p_front, rad, rad, [198, 44, 34, body_a], None);
            // Gleaming brass head/base.
            canvas.draw_tapered_segment_aa(p_back, p_mid, rad, rad, [236, 198, 88, body_a], None);
            canvas.draw_tapered_segment_aa(
                p_back,
                p_mid,
                rad * 0.42,
                rad * 0.42,
                [255, 236, 160, glint_a],
                None,
            );
        } else {
            let half_len = (3.4 * sc).max(1.0);
            let rad = (1.55 * sc).max(0.55);
            let p0 = [cx - cos_a * half_len, cy - sin_a * half_len];
            let p1 = [cx + cos_a * half_len, cy + sin_a * half_len];
            canvas.draw_tapered_segment_aa(
                p0,
                p1,
                rad + 0.6,
                rad + 0.6,
                [24, 18, 10, outline_a],
                None,
            );
            canvas.draw_tapered_segment_aa(p0, p1, rad, rad, [236, 198, 88, body_a], None);
            canvas.draw_tapered_segment_aa(
                p0,
                p1,
                rad * 0.45,
                rad * 0.45,
                [255, 236, 160, glint_a],
                None,
            );
        }
    }

    // 4. Glowing orange-gold impact sparks.
    for spark in &fx.sparks {
        if !spark.x_norm.is_finite()
            || !spark.y_norm.is_finite()
            || !spark.vx_norm.is_finite()
            || !spark.vy_norm.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&spark.x_norm) || !(-0.5..=1.5).contains(&spark.y_norm) {
            continue;
        }
        let alpha = sanitize_unit(spark.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let cx = spark.x_norm * w;
        let cy = spark.y_norm * h;
        let max_tail = (14.0 * sc).max(2.0);
        let tail_dx = (-spark.vx_norm * 0.022 * w).clamp(-max_tail, max_tail);
        let tail_dy = (-spark.vy_norm * 0.022 * h).clamp(-max_tail, max_tail);
        let streak_a = (220.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let core_a = (250.0 * alpha).round().clamp(1.0, 255.0) as u8;
        canvas.draw_tapered_segment_aa(
            [cx, cy],
            [cx + tail_dx, cy + tail_dy],
            (1.4 * sc).max(0.5),
            (0.4 * sc).max(0.25),
            [255, 168, 42, streak_a],
            None,
        );
        canvas.fill_circle_aa(cx, cy, (1.8 * sc).max(0.6), [255, 232, 138, core_a]);
    }
}

/// Screen-projected combat pyrotechnics & incoming fire FX:
/// 1. Blazing Molotov fire pools (layered flickering gold/orange/crimson flame tongues
///    + rising dark charcoal smoke wisps).
/// 2. Expanding `NewExplosion` fireballs (blinding white-gold core -> fiery orange ring
///    -> dark billowing blast smoke halo).
/// 3. Flying Molotov bottles (amber glass silhouette + glowing burning rag tip) & dark
///    olive Frag Grenades.
/// 4. Incoming enemy tracers rendered in hot crimson-orange (distinct from Tommy's bright
///    golden tracers).
pub(super) fn draw_explosions_and_fire_fx(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    if canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
    {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let min_dim = w.min(h);
    let sc = if layout.scale.is_finite() {
        layout.scale.clamp(0.14, 3.0)
    } else {
        1.0
    };

    // 1. Blazing Molotov fire pools (rising dark charcoal smoke + flickering gold/orange/crimson flames).
    for zone in &telemetry.fire_zones {
        if !zone.screen_x_norm.is_finite()
            || !zone.screen_y_norm.is_finite()
            || !zone.radius_norm.is_finite()
            || !zone.intensity.is_finite()
            || !zone.phase.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&zone.screen_x_norm)
            || !(-0.5..=1.5).contains(&zone.screen_y_norm)
            || zone.radius_norm <= 0.001
        {
            continue;
        }
        let intensity = zone.intensity.clamp(0.0, 1.0);
        if intensity <= 0.01 {
            continue;
        }

        let cx = zone.screen_x_norm * w;
        let cy = zone.screen_y_norm * h;
        let max_pool_r = (min_dim * 0.55).max(0.5);
        let radius_px = (zone.radius_norm.clamp(0.002, 0.55) * min_dim).clamp(0.5, max_pool_r);
        let phase = zone.phase.rem_euclid(TAU * 64.0);

        // Rising dark charcoal smoke wisps above the burning pool.
        let max_smoke_r = (min_dim * 0.30).max(0.5);
        for i in 0..5usize {
            let p = ((phase * 0.18 + (i as f32) * 0.20).fract()).clamp(0.0, 1.0);
            let env = (p * 3.5).min(1.0) * (1.0 - p).powf(0.85);
            let smoke_a = intensity * env * 0.58;
            if smoke_a <= 0.01 {
                continue;
            }
            let spread = ((i as f32) - 2.0) * 0.24 * radius_px;
            let sway = (phase * 1.7 + (i as f32) * 1.45).sin() * radius_px * 0.16;
            let sx = cx + spread + sway;
            let sy = cy - radius_px * (0.28 + 1.18 * p);
            let sr = (radius_px * (0.22 + 0.34 * p)).clamp(0.5, max_smoke_r);
            let shade = lerp_u8(22, 48, p);
            canvas.fill_soft_disc_aa(
                sx,
                sy,
                sr,
                sr * 0.86,
                [shade, shade.saturating_sub(2), shade.saturating_sub(4), 255],
                smoke_a,
            );
        }

        // Ground molten heat bed (crimson-orange outer glow + hot orange-gold center).
        canvas.fill_soft_disc_aa(
            cx,
            cy,
            radius_px * 1.12,
            (radius_px * 0.46).max(1.2),
            [216, 48, 16, 255],
            intensity * 0.62,
        );
        canvas.fill_soft_disc_aa(
            cx,
            cy,
            radius_px * 0.72,
            (radius_px * 0.30).max(1.0),
            [255, 146, 28, 255],
            intensity * 0.78,
        );

        // 7 layered flickering flame tongues (crimson -> fiery orange -> bright gold core).
        for i in 0..7usize {
            let u = (i as f32 / 6.0) * 2.0 - 1.0;
            let arch = (1.0 - 0.42 * u * u).max(0.35);
            let flicker =
                0.72 + 0.28 * (phase * (3.1 + (i as f32) * 0.62) + (i as f32) * 1.85).sin();
            let sway = (phase * 2.4 + (i as f32) * 2.05).cos() * radius_px * 0.14;
            let bx = cx + u * radius_px * 0.74;
            let by = cy + radius_px * 0.06 * (1.0 - u.abs());
            let fh = radius_px * (0.72 + 0.56 * arch) * flicker * (0.55 + 0.45 * intensity);
            let base_r = (radius_px * 0.20 * arch).max(1.0);
            let tip_r = (radius_px * 0.045).max(0.45);

            let a_crimson = (212.0 * intensity).round().clamp(1.0, 255.0) as u8;
            let a_orange = (232.0 * intensity).round().clamp(1.0, 255.0) as u8;
            let a_gold = (242.0 * intensity).round().clamp(1.0, 255.0) as u8;

            // Outer crimson tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway, by - fh],
                base_r,
                tip_r,
                [226, 36, 18, a_crimson],
                None,
            );
            // Mid fiery orange tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway * 0.75, by - fh * 0.80],
                base_r * 0.74,
                tip_r * 0.8,
                [255, 132, 22, a_orange],
                None,
            );
            // Inner bright gold core tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway * 0.48, by - fh * 0.54],
                base_r * 0.46,
                tip_r * 0.6,
                [255, 232, 98, a_gold],
                None,
            );
        }
    }

    // 2. Expanding `NewExplosion` fireballs (dark smoke halo -> fiery orange ring -> white-gold core).
    for exp in &telemetry.explosions {
        if !exp.screen_x_norm.is_finite()
            || !exp.screen_y_norm.is_finite()
            || !exp.radius_norm.is_finite()
            || !exp.progress.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&exp.screen_x_norm)
            || !(-0.5..=1.5).contains(&exp.screen_y_norm)
            || exp.radius_norm <= 0.001
            || exp.progress < 0.0
            || exp.progress >= 1.0
        {
            continue;
        }

        let p = exp.progress.clamp(0.0, 1.0);
        let cx = exp.screen_x_norm * w;
        let cy = exp.screen_y_norm * h;
        let max_exp_r = (min_dim * 0.70).max(0.5);
        let max_r = (exp.radius_norm.clamp(0.004, 0.70) * min_dim).clamp(0.5, max_exp_r);
        let expand = 0.28 + 0.72 * (1.0 - (1.0 - p) * (1.0 - p));
        let cur_r = (max_r * expand).max(2.0);

        // Outermost dark billowing blast smoke halo + 8 perimeter smoke billows.
        let smoke_a = ((0.42 + 0.58 * p) * (1.0 - p * 0.82)).clamp(0.0, 1.0) * 0.78;
        if smoke_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 1.18,
                cur_r * 1.18,
                [28, 24, 22, 255],
                smoke_a * 0.75,
            );
            for i in 0..8usize {
                let ang = (i as f32) * (TAU / 8.0) + p * 0.55;
                let (sa, ca) = ang.sin_cos();
                let dist = cur_r * (0.68 + 0.14 * ((i % 2) as f32));
                let bx = cx + ca * dist;
                let by = cy + sa * dist - cur_r * 0.12 * p;
                let br = (cur_r * 0.38).max(1.5);
                let shade = if i % 2 == 0 { 26 } else { 42 };
                canvas.fill_soft_disc_aa(
                    bx,
                    by,
                    br,
                    br,
                    [shade, shade.saturating_sub(2), shade.saturating_sub(4), 255],
                    smoke_a * 0.72,
                );
            }
        }

        // Fiery orange-crimson blast body & expanding shockwave ring.
        let fire_a = ((1.0 - p / 0.86).clamp(0.0, 1.0)).powf(0.72);
        if fire_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.88,
                cur_r * 0.88,
                [232, 54, 18, 255],
                fire_a * 0.82,
            );
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.70,
                cur_r * 0.70,
                [255, 134, 26, 255],
                fire_a * 0.90,
            );
            let ring_a = (232.0 * fire_a).round().clamp(1.0, 255.0) as u8;
            let ring_in = (cur_r * 0.66).max(0.5);
            let ring_out = (cur_r * 0.86).max(ring_in + 1.0);
            canvas.stroke_ring_aa(cx, cy, ring_in, ring_out, [255, 128, 24, ring_a]);
        }

        // Blinding white-gold blast core & outward incandescent sparks.
        let core_a = ((1.0 - p / 0.65).clamp(0.0, 1.0)).powf(0.58);
        if core_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.50,
                cur_r * 0.50,
                [255, 224, 102, 255],
                core_a * 0.95,
            );
            let core_u8 = (252.0 * core_a).round().clamp(1.0, 255.0) as u8;
            canvas.fill_circle_aa(cx, cy, (cur_r * 0.26).max(1.0), [255, 252, 224, core_u8]);

            let spark_a = (225.0 * core_a).round().clamp(1.0, 255.0) as u8;
            for i in 0..6usize {
                let ang = (i as f32) * (TAU / 6.0) + 0.35;
                let (sa, ca) = ang.sin_cos();
                let r0 = cur_r * 0.28;
                let r1 = cur_r * (0.78 + 0.25 * p);
                canvas.draw_tapered_segment_aa(
                    [cx + ca * r0, cy + sa * r0],
                    [cx + ca * r1, cy + sa * r1],
                    (1.6 * sc).max(0.6),
                    (0.45 * sc).max(0.25),
                    [255, 232, 132, spark_a],
                    None,
                );
            }
        }
    }

    // 3. Flying Molotov bottles (amber glass + glowing burning rag tip) & dark olive Frag Grenades.
    for proj in &telemetry.thrown_projectiles {
        if !proj.screen_x_norm.is_finite()
            || !proj.screen_y_norm.is_finite()
            || !proj.scale.is_finite()
            || !proj.spin_rad.is_finite()
        {
            continue;
        }
        if !(-0.25..=1.25).contains(&proj.screen_x_norm)
            || !(-0.25..=1.25).contains(&proj.screen_y_norm)
            || proj.scale <= 0.01
        {
            continue;
        }

        let cx = proj.screen_x_norm * w;
        let cy = proj.screen_y_norm * h;
        let s = (proj.scale.clamp(0.15, 3.0) * sc).max(0.28);
        let (sin_a, cos_a) = proj.spin_rad.rem_euclid(TAU).sin_cos();
        let ux = cos_a;
        let uy = sin_a;
        let px = -sin_a;
        let py = cos_a;

        if proj.is_molotov {
            let base = [cx - ux * 6.5 * s, cy - uy * 6.5 * s];
            let shoulder = [cx + ux * 2.5 * s, cy + uy * 2.5 * s];
            let mouth = [cx + ux * 7.6 * s, cy + uy * 7.6 * s];
            let rag_wave = (proj.spin_rad * 2.0).sin() * 2.2 * s;
            let flame_tip = [
                cx + ux * 11.8 * s + px * rag_wave,
                cy + uy * 11.8 * s + py * rag_wave,
            ];

            // Dark bottle outline.
            canvas.draw_tapered_segment_aa(
                base,
                shoulder,
                4.3 * s,
                4.0 * s,
                [22, 14, 8, 230],
                None,
            );
            canvas.draw_tapered_segment_aa(
                shoulder,
                mouth,
                2.5 * s,
                2.1 * s,
                [22, 14, 8, 230],
                None,
            );

            // Amber glass bottle silhouette + specular glass highlight.
            canvas.draw_tapered_segment_aa(
                base,
                shoulder,
                3.3 * s,
                3.0 * s,
                [182, 98, 24, 248],
                None,
            );
            canvas.draw_tapered_segment_aa(
                shoulder,
                mouth,
                1.7 * s,
                1.4 * s,
                [158, 82, 20, 246],
                None,
            );
            let glint_p0 = [base[0] + px * 1.1 * s, base[1] + py * 1.1 * s];
            let glint_p1 = [shoulder[0] + px * 1.0 * s, shoulder[1] + py * 1.0 * s];
            canvas.draw_tapered_segment_aa(
                glint_p0,
                glint_p1,
                0.85 * s,
                0.65 * s,
                [242, 184, 82, 210],
                None,
            );

            // Burning cloth rag + glowing fire tip.
            canvas.draw_tapered_segment_aa(
                mouth,
                flame_tip,
                1.2 * s,
                0.8 * s,
                [220, 202, 170, 235],
                None,
            );
            canvas.fill_soft_disc_aa(
                flame_tip[0],
                flame_tip[1],
                7.0 * s,
                7.0 * s,
                [255, 86, 18, 255],
                0.58,
            );
            canvas.fill_circle_aa(
                flame_tip[0],
                flame_tip[1],
                (3.4 * s).max(1.0),
                [255, 148, 24, 238],
            );
            canvas.fill_circle_aa(
                flame_tip[0],
                flame_tip[1],
                (1.8 * s).max(0.6),
                [255, 246, 178, 252],
            );
        } else {
            // Dark olive-drab segmented Frag Grenade + steel spoon & brass pull-ring.
            let bot = [cx - ux * 2.2 * s, cy - uy * 2.2 * s];
            let top = [cx + ux * 2.2 * s, cy + uy * 2.2 * s];
            let fuse = [cx + ux * 6.2 * s, cy + uy * 6.2 * s];
            let spoon = [
                cx + ux * 4.2 * s + px * 3.8 * s,
                cy + uy * 4.2 * s + py * 3.8 * s,
            ];
            let ring_c = [
                cx + ux * 6.8 * s - px * 2.6 * s,
                cy + uy * 6.8 * s - py * 2.6 * s,
            ];

            // Dark contrast outline + olive body.
            canvas.draw_tapered_segment_aa(bot, top, 5.5 * s, 5.5 * s, [14, 18, 10, 238], None);
            canvas.draw_tapered_segment_aa(bot, top, 4.4 * s, 4.4 * s, [76, 92, 48, 248], None);
            // Segmented pineapple-grenade olive highlights.
            let h0 = [cx - px * 2.6 * s, cy - py * 2.6 * s];
            let h1 = [cx + px * 2.6 * s, cy + py * 2.6 * s];
            canvas.draw_tapered_segment_aa(h0, h1, 0.7 * s, 0.7 * s, [114, 132, 74, 190], None);
            canvas.draw_tapered_segment_aa(bot, top, 0.85 * s, 0.85 * s, [114, 132, 74, 180], None);
            // Steel fuse neck & lever spoon.
            canvas.draw_tapered_segment_aa(top, fuse, 1.9 * s, 1.5 * s, [138, 144, 136, 245], None);
            canvas.draw_tapered_segment_aa(
                fuse,
                spoon,
                1.1 * s,
                0.85 * s,
                [156, 162, 152, 240],
                None,
            );
            // Brass safety pin ring.
            canvas.stroke_ring_aa(
                ring_c[0],
                ring_c[1],
                (0.9 * s).max(0.4),
                (1.9 * s).max(0.9),
                [218, 188, 92, 240],
            );
        }
    }

    // 4. Incoming enemy tracers rendered in hot crimson-orange (vs Tommy's warm white-gold).
    for tracer in &telemetry.ballistics_fx.tracers {
        if !tracer.is_enemy {
            continue;
        }
        if !tracer.start_x.is_finite()
            || !tracer.start_y.is_finite()
            || !tracer.end_x.is_finite()
            || !tracer.end_y.is_finite()
        {
            continue;
        }
        if !(-2.0..=3.0).contains(&tracer.start_x)
            || !(-2.0..=3.0).contains(&tracer.start_y)
            || !(-2.0..=3.0).contains(&tracer.end_x)
            || !(-2.0..=3.0).contains(&tracer.end_y)
        {
            continue;
        }
        let alpha = sanitize_unit(tracer.alpha());
        if alpha <= 0.01 {
            continue;
        }

        let p0 = [tracer.start_x * w, tracer.start_y * h];
        let p1 = [tracer.end_x * w, tracer.end_y * h];
        let glow_a = (135.0 * alpha).round().clamp(1.0, 235.0) as u8;
        let core_a = (248.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let r0 = (1.65 * sc).max(0.6);
        let r1 = (0.85 * sc).max(0.4);

        canvas.draw_tapered_segment_aa(p0, p1, r0 * 2.1, r1 * 1.9, [232, 34, 18, glow_a], None);
        canvas.draw_tapered_segment_aa(p0, p1, r0, r1, [255, 92, 32, core_a], None);
        canvas.fill_circle_aa(p1[0], p1[1], (r0 * 1.15).max(0.7), [255, 162, 78, core_a]);
    }
}

/// Authentic Mafia 1 (`C_human.cpp:3897`) arterial crimson blood droplets splashed
/// around the viewport perimeter when Tommy takes damage, keeping the aiming center clear.
pub(super) fn draw_blood_splash(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    let alpha_in = sanitize_finite(telemetry.blood_splash_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01
        || canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
    {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let min_dim = w.min(h);
    let _sc = layout.scale;

    // Deterministic perimeter blood droplets: (x_norm, y_norm, radius_frac, drip_len_frac).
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

        // Subtle gravity drip streak trailing below larger crimson droplets.
        if drip >= 1.5 {
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                [cx, cy + drip],
                (r * 0.44).max(0.5),
                (r * 0.14).max(0.3),
                [124, 10, 12, rim_a],
                None,
            );
        }

        // Clotted dark arterial rim + rich Mafia 1 crimson droplet body + glossy specular glint.
        canvas.fill_circle_aa(cx, cy, r * 1.12, [96, 8, 10, rim_a]);
        canvas.fill_circle_aa(cx, cy, r, [172, 14, 16, body_a]);
        if r >= 2.2 {
            canvas.fill_circle_aa(
                cx - r * 0.28,
                cy - r * 0.28,
                (r * 0.28).max(0.5),
                [232, 74, 68, spec_a],
            );
            // Satellite micro-droplet beside alternating splatters.
            let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
            canvas.fill_circle_aa(
                cx + side * r * 1.55,
                cy - r * 0.45,
                (r * 0.34).max(0.6),
                [154, 12, 14, body_a],
            );
        }
    }
}

/// Subtle crimson border vignette around the screen edges on player damage.
pub(super) fn draw_damage_flash(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha_in = sanitize_finite(telemetry.damage_flash_alpha);
    if alpha_in <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let peak_a = alpha_in.clamp(0.0, 1.0) * 0.55;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let edge_x = (w * 0.14).max(2.0);
    let edge_y = (h * 0.14).max(2.0);

    let inner_x0 = (edge_x.ceil() as i32).min(canvas.width);
    let inner_x1 = ((w - edge_x).floor() as i32).max(0);
    let inner_y0 = (edge_y.ceil() as i32).min(canvas.height);
    let inner_y1 = ((h - edge_y).floor() as i32).max(0);
    let crimson = [198, 22, 20, 255];

    for y in 0..canvas.height {
        let py = y as f32 + 0.5;
        let dy = py.min(h - py);
        let ty = (1.0 - dy / edge_y).clamp(0.0, 1.0);
        let in_mid_y = y >= inner_y0 && y < inner_y1;

        for x in 0..canvas.width {
            if in_mid_y && x >= inner_x0 && x < inner_x1 {
                continue;
            }
            let px = x as f32 + 0.5;
            let dx = px.min(w - px);
            let tx = (1.0 - dx / edge_x).clamp(0.0, 1.0);
            let edge_t = 1.0 - (1.0 - tx) * (1.0 - ty);
            let cov = edge_t * edge_t * peak_a;
            if cov > 0.002 {
                canvas.blend_pixel(x, y, crimson, cov);
            }
        }
    }
}
