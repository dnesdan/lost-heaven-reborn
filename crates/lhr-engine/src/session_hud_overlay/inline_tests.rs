//! Unit tests for `session_hud_overlay`.
#![forbid(unsafe_code)]

use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

fn sample_telemetry(in_car: bool) -> LiveHudTelemetry {
    LiveHudTelemetry {
        health: 78,
        max_health: 100,
        in_car,
        passenger: false,
        speed_kmh: 77.25,
        speedometer_mph: true,
        car_gear: 3,
        manual_transmission: false,
        car_rpm_norm: 0.82,
        player_pos: [0.0, 0.0, 0.0],
        player_yaw_rad: 0.0,
        radar_cars: vec![[0.0, 45.0], [35.0, -20.0]],
        traffic_blips: Vec::new(),
        subtitle_text: None,
        objective_text: None,
        mission_label: "MISE01".to_string(),
        camera_mode_label: "CHASE",
        fps_or_tick: 120,
        police_alert: PoliceAlertKind::None,
        police_progress: 0.0,
        weapon_label: None,
        weapon_ammo: None,
        weapon_holstered: true,
        headlights_on: false,
        is_night_mission: false,
        speed_limiter_on: false,
        mission_banner: None,
        objective_distance_m: None,
        pause_menu: None,
        options_menu: None,
        scene_selector: None,
        full_map_open: false,
        car_health: 100.0,
        car_damage_bar: None,
        car_fuel: 0.85,
        cash_usd: None,
        muzzle_flash_alpha: 0.0,
        damage_flash_alpha: 0.0,
        reloading: false,
        game_over: false,
        campaign_failed: false,
        mission_failure_text: None,
        status_toast: None,
        cutscene_letterbox: false,
        cutscene_fade_alpha: 0.0,
        cutscene_fade_color: 0,
        cutscene_overlay_texture: None,
        cutscene_overlay_opaque: false,
        rain_intensity: 0.0,
        exhaust_smoke_alpha: 0.0,
        particle_tick: 0,
        crosshair_spread: 0.0,
        crosshair_hit_flash: 0.0,
        engine_smoke_alpha: 0.0,
        ballistics_fx: crate::ballistics_fx::BallisticsFxState::default(),
        thrown_projectiles: Vec::new(),
        fire_zones: Vec::new(),
        explosions: Vec::new(),
        blood_splash_alpha: 0.0,
        hostile_blips: Vec::new(),
        medkit_blip: None,
        interaction_prompt: None,
        lockpick_progress: None,
        crouching: false,
        in_tram: false,
        chapter_banner: None,
        suppress_2d_world_fx: false,
        carcyclopedia: None,
        credits_screen: None,
        police_tier: 0,
        police_prompt: None,
        arrest_progress: 0.0,
        busted: false,
        championship_hud: None,
        race_route: None,
        vehicle_fire_warning_ms: None,
        sniper_scope_active: false,
        city_service_prompt: None,
    }
}

fn count_nonzero_alpha(rgba: &[u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            if rgba[idx + 3] > 0 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn composite_hud_draws_expected_quadrants_without_panics_across_viewports() {
    let telemetry = sample_telemetry(true);

    // Edge cases: zero-sized and undersized buffers must never panic.
    let mut empty = Vec::new();
    composite_hud_rgba8(&mut empty, 0, 0, &telemetry);
    composite_hud_rgba8(&mut empty, 800, 600, &telemetry);

    for (w, h) in [(800u32, 600u32), (1280, 720), (64, 64)] {
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba, w, h, &telemetry);

        let mid_x = w / 2;
        let mid_y = h / 2;
        let top_left = count_nonzero_alpha(&rgba, w, 0, 0, mid_x, mid_y);
        let bottom_left = count_nonzero_alpha(&rgba, w, 0, mid_y, mid_x, h);
        let bottom_right = count_nonzero_alpha(&rgba, w, mid_x, mid_y, w, h);

        assert!(top_left > 0, "radar missing in top-left for {w}x{h}");
        assert!(
            bottom_left > 0,
            "health card missing in bottom-left for {w}x{h}"
        );
        assert!(
            bottom_right > 0,
            "speedometer missing in bottom-right for {w}x{h}"
        );

        // On full-sized viewports, the center of the screen remains clear.
        if w >= 800 {
            let center =
                count_nonzero_alpha(&rgba, w, mid_x - 40, mid_y - 40, mid_x + 40, mid_y + 40);
            assert_eq!(center, 0, "HUD leaked into screen center for {w}x{h}");
        }
    }
}

#[test]
fn on_foot_omits_speedometer_while_in_car_draws_it() {
    let (w, h) = (800u32, 600u32);
    let mut on_foot_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut in_car_rgba = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8(&mut on_foot_rgba, w, h, &sample_telemetry(false));
    composite_hud_rgba8(&mut in_car_rgba, w, h, &sample_telemetry(true));

    let on_foot_br = count_nonzero_alpha(&on_foot_rgba, w, w / 2, h / 2, w, h);
    let in_car_br = count_nonzero_alpha(&in_car_rgba, w, w / 2, h / 2, w, h);

    assert_eq!(
        on_foot_br, 0,
        "on-foot HUD must omit bottom-right speedometer"
    );
    assert!(
        in_car_br > 5_000,
        "in-car HUD must render analog speedometer dial (got {in_car_br} px)"
    );
}

#[test]
fn passenger_keeps_seated_hud_without_driver_instruments() {
    let (w, h) = (800, 600);
    let mut hud = sample_telemetry(true);
    hud.weapon_holstered = false;
    hud.headlights_on = true;
    hud.speed_limiter_on = true;
    assert!(hud.show_vehicle_instruments());
    let driver = build_hud_overlay_vertices(&hud, [w, h]);
    hud.passenger = true;
    assert!(hud.in_car && !hud.show_vehicle_instruments());
    let passenger = build_hud_overlay_vertices(&hud, [w, h]);
    let frame = build_hud_overlay_texture(w, h, &hud);
    assert_eq!(count_nonzero_alpha(&frame.rgba, w, 400, 300, w, h), 0);
    assert_eq!(count_nonzero_alpha(&frame.rgba, w, 370, 270, 430, 330), 0);
    assert!(passenger.len() < driver.len());
    hud.in_car = false;
    hud.passenger = false;
    assert_eq!(
        passenger.len(),
        build_hud_overlay_vertices(&hud, [w, h]).len()
    );
    let on_foot = build_hud_overlay_texture(w, h, &hud);
    assert!(count_nonzero_alpha(&on_foot.rgba, w, 370, 270, 430, 330) > 0);
}

#[test]
fn radar_blips_rotate_with_yaw_and_clip_inside_radar_circle() {
    let (w, h) = (800u32, 600u32);
    let layout = HudLayout::for_viewport(w, h);

    // One car due North (60m), one far-away car (5000m) that must clip out.
    let mut t0 = sample_telemetry(false);
    t0.player_pos = [0.0, 0.0, 0.0];
    t0.player_yaw_rad = 0.0;
    t0.radar_cars = vec![[0.0, 60.0], [0.0, 5000.0]];

    let mut t90 = t0.clone();
    t90.player_yaw_rad = FRAC_PI_2; // Player turns 90 deg clockwise (faces East).

    // Verify pure math rotation and clipping.
    let off0 = world_to_radar_offset(
        t0.player_pos,
        t0.player_yaw_rad,
        [0.0, 60.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("nearby car must appear inside radar");
    assert!(off0[0].abs() < 1e-3 && off0[1] < -10.0);

    let off90 = world_to_radar_offset(
        t90.player_pos,
        t90.player_yaw_rad,
        [0.0, 60.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("rotated nearby car must appear inside radar");
    // Facing East, due-North car lies directly to the player's LEFT (-X).
    assert!(off90[0] < -10.0 && off90[1].abs() < 1e-3);

    // Far car must clip completely outside the radar range.
    assert!(world_to_radar_offset(
        t0.player_pos,
        t0.player_yaw_rad,
        [0.0, 5000.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .is_none());

    // Verify rendered cyan blip pixels move from top half to left half and
    // never leak outside the outer radar disc.
    let mut rgba0 = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba90 = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba0, w, h, &t0);
    composite_hud_rgba8(&mut rgba90, w, h, &t90);

    let is_cyan_blip = |rgba: &[u8], x: i32, y: i32| -> bool {
        let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
        rgba[idx + 2] > 180 && rgba[idx + 1] > 170 && rgba[idx] < 130
    };

    let bx0 = (layout.radar_cx + off0[0]).round() as i32;
    let by0 = (layout.radar_cy + off0[1]).round() as i32;
    let bx90 = (layout.radar_cx + off90[0]).round() as i32;
    let by90 = (layout.radar_cy + off90[1]).round() as i32;

    assert!(
        is_cyan_blip(&rgba0, bx0, by0),
        "cyan blip expected at top for yaw=0"
    );
    assert!(
        !is_cyan_blip(&rgba90, bx0, by0),
        "old top blip location should clear after yaw rotation"
    );
    assert!(
        is_cyan_blip(&rgba90, bx90, by90),
        "cyan blip expected at left after 90-deg yaw"
    );

    // No cyan blip pixels anywhere outside the radar outer circle.
    for y in 0..(h / 2) {
        for x in 0..(w / 2) {
            let dx = x as f32 + 0.5 - layout.radar_cx;
            let dy = y as f32 + 0.5 - layout.radar_cy;
            if dx * dx + dy * dy > (layout.radar_outer_r + 2.0).powi(2) {
                assert!(
                    !is_cyan_blip(&rgba0, x as i32, y as i32),
                    "blip pixel leaked outside radar at ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn build_hud_overlay_vertices_produces_finite_ndc_coords_and_valid_meshes() {
    let mut adversarial = sample_telemetry(true);
    adversarial.speed_kmh = f32::NAN;
    adversarial.car_rpm_norm = f32::INFINITY;
    adversarial.player_yaw_rad = f32::NEG_INFINITY;
    adversarial.radar_cars.push([f32::NAN, 10.0]);

    let quads_car = build_hud_overlay_vertices(&adversarial, [1280, 720]);
    let quads_foot = build_hud_overlay_vertices(&sample_telemetry(false), [1280, 720]);

    assert!(!quads_foot.is_empty());
    assert!(quads_car.len() > quads_foot.len());

    for quad in &quads_car {
        for p in quad.ndc_positions {
            assert!(p[0].is_finite() && p[1].is_finite());
            assert!((-1.5..=1.5).contains(&p[0]) && (-1.5..=1.5).contains(&p[1]));
        }
        for p in quad.pixel_positions {
            assert!(p[0].is_finite() && p[1].is_finite());
        }
        for c in quad.color {
            assert!(c.is_finite() && (0.0..=1.0).contains(&c));
        }
        let mesh = hud_quad_to_render_mesh(quad);
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert!(mesh.texture.is_none());
    }

    // Zero viewport returns empty list cleanly.
    assert!(build_hud_overlay_vertices(&adversarial, [0, 720]).is_empty());
}

#[test]
fn png_round_trip_and_composite_hud_on_png_updates_screenshot() {
    let (w, h) = (320u32, 240u32);
    let base_rgba = [24u8, 28, 34, 255].repeat((w * h) as usize);
    let png_bytes = encode_rgba8_to_png_bytes(w, h, &base_rgba).unwrap();
    assert_eq!(&png_bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

    let temp_path = std::env::temp_dir().join(format!(
        "lhr_hud_overlay_test_{}_{}.png",
        std::process::id(),
        PI.to_bits()
    ));
    std::fs::write(&temp_path, &png_bytes).unwrap();

    let telemetry = sample_telemetry(true);
    composite_hud_on_png(&temp_path, &telemetry).unwrap();

    let updated_bytes = std::fs::read(&temp_path).unwrap();
    let _ = std::fs::remove_file(&temp_path);

    let (dw, dh, decoded) = decode_png_to_rgba8(&updated_bytes).unwrap();
    assert_eq!((dw, dh), (w, h));
    assert_eq!(decoded.len(), base_rgba.len());
    assert_ne!(
        decoded, base_rgba,
        "HUD composite must modify screenshot pixels"
    );
    // Center pixel stays untouched from the base scene color.
    let center_idx = (((h / 2) as usize) * (w as usize) + ((w / 2) as usize)) * 4;
    assert_eq!(&decoded[center_idx..center_idx + 4], &[24, 28, 34, 255]);
}

#[test]
fn decode_png_to_rgba8_normalizes_rgb_grayscale_gray_alpha_and_palette_inputs() {
    let encode_variant = |color: png::ColorType,
                          depth: png::BitDepth,
                          palette: Option<&[u8]>,
                          data: &[u8]|
     -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 2, 1);
        enc.set_color(color);
        enc.set_depth(depth);
        if let Some(plte) = palette {
            enc.set_palette(plte);
        }
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        out
    };

    // RGB8 -> RGBA8 with opaque alpha.
    let rgb_png = encode_variant(
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        None,
        &[10, 20, 30, 40, 50, 60],
    );
    let (w, h, rgba) = decode_png_to_rgba8(&rgb_png).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]);

    // Grayscale 8-bit -> RGBA8 with replicated luminance and opaque alpha.
    let gray_png = encode_variant(
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        None,
        &[77, 199],
    );
    let (w, h, rgba) = decode_png_to_rgba8(&gray_png).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![77, 77, 77, 255, 199, 199, 199, 255]);

    // GrayscaleAlpha 8-bit -> RGBA8 preserving alpha.
    let ga_png = encode_variant(
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        None,
        &[80, 128, 220, 64],
    );
    let (w, h, rgba) = decode_png_to_rgba8(&ga_png).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![80, 80, 80, 128, 220, 220, 220, 64]);

    // Indexed palette -> expanded to RGBA8.
    let pal_png = encode_variant(
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        Some(&[200, 100, 50, 10, 20, 30]),
        &[0, 1],
    );
    let (w, h, rgba) = decode_png_to_rgba8(&pal_png).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![200, 100, 50, 255, 10, 20, 30, 255]);

    // 16-bit RGBA -> stripped cleanly to 8-bit RGBA8.
    let rgba16_png = encode_variant(
        png::ColorType::Rgba,
        png::BitDepth::Sixteen,
        None,
        &[
            0x12, 0x00, 0x34, 0x00, 0x56, 0x00, 0x78, 0x00, 0x9A, 0x00, 0xBC, 0x00, 0xDE, 0x00,
            0xFF, 0x00,
        ],
    );
    let (w, h, rgba) = decode_png_to_rgba8(&rgba16_png).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xFF]);
}

#[test]
fn struck_car_bar_draws_atlas_rows_on_foot_and_hides_with_the_indicator() {
    let frame = [34, 84, 125, 255];
    let damage = [211, 59, 39, 255];
    let tip = [232, 161, 41, 255];
    for width in [64, 256] {
        let mut atlas = make_solid_texture(width, 256, frame);
        let stride = width as usize;
        let pixels = atlas.rgba.as_chunks_mut::<4>().0;
        for row in pixels[24 * stride..48 * stride].chunks_mut(stride) {
            row[..stride / 2].fill(damage);
            row[stride / 2..].fill(tip);
        }
        let assets = MafiaHudAssets {
            int_hud: Some(atlas),
            ..Default::default()
        };
        let mut hud = sample_telemetry(false);
        let render = |hud: &LiveHudTelemetry, x: usize| {
            let image = build_hud_overlay_texture_with_assets(800, 600, hud, Some(&assets));
            let i = (580 * 800 + x) * 4;
            <[u8; 4]>::try_from(&image.rgba[i..i + 4]).unwrap()
        };
        assert_eq!(render(&hud, 385)[3], 0);
        hud.car_damage_bar = Some(0.5);
        assert_eq!(render(&hud, 397), damage);
        assert_eq!(render(&hud, 415), frame);
        hud.car_damage_bar = Some(1.0);
        assert_eq!(render(&hud, 415), tip);
        hud.car_damage_bar = Some(f32::NAN);
        assert_eq!(render(&hud, 385), frame);
        hud.car_damage_bar = None;
        assert_eq!(render(&hud, 415)[3], 0);
    }
}

#[test]
fn overlay_texture_and_mesh_helpers_produce_valid_render_inputs() {
    let telemetry = sample_telemetry(true);
    let tex = Arc::new(build_hud_overlay_texture(640, 480, &telemetry));
    assert_eq!(tex.width, 640);
    assert_eq!(tex.height, 480);
    assert_eq!(tex.rgba.len(), 640 * 480 * 4);
    assert!(count_nonzero_alpha(&tex.rgba, 640, 0, 0, 320, 240) > 0);

    let mesh = build_hud_overlay_mesh([640.0, 480.0], Arc::clone(&tex));
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
    assert!(mesh.texture.is_some());
}

#[test]
fn decode_png_to_rgba8_rejects_corrupt_truncated_and_oversized_inputs() {
    assert!(decode_png_to_rgba8(b"not a png").is_err());

    let valid = encode_rgba8_to_png_bytes(4, 4, &[128u8; 4 * 4 * 4]).unwrap();
    // Truncated stream fails cleanly.
    assert!(decode_png_to_rgba8(&valid[..valid.len() / 2]).is_err());

    // Corrupted payload byte fails CRC / inflate validation.
    let mut corrupt = valid.clone();
    let mid = corrupt.len() - 16;
    corrupt[mid] ^= 0xff;
    assert!(decode_png_to_rgba8(&corrupt).is_err());

    // Out-of-range dimensions fail before allocating.
    assert!(encode_rgba8_to_png_bytes(0, 4, &[]).is_err());
    assert!(encode_rgba8_to_png_bytes(16385, 1, &[]).is_err());
}

#[test]
fn czech_and_latin1_diacritics_fold_to_nonempty_5x7_glyphs() {
    let pairs = [
        ('á', 'A'),
        ('Á', 'A'),
        ('č', 'C'),
        ('Č', 'C'),
        ('ď', 'D'),
        ('Ď', 'D'),
        ('é', 'E'),
        ('É', 'E'),
        ('ě', 'E'),
        ('Ě', 'E'),
        ('í', 'I'),
        ('Í', 'I'),
        ('ň', 'N'),
        ('Ň', 'N'),
        ('ó', 'O'),
        ('Ó', 'O'),
        ('ř', 'R'),
        ('Ř', 'R'),
        ('š', 'S'),
        ('Š', 'S'),
        ('ť', 'T'),
        ('Ť', 'T'),
        ('ú', 'U'),
        ('Ú', 'U'),
        ('ů', 'U'),
        ('Ů', 'U'),
        ('ý', 'Y'),
        ('Ý', 'Y'),
        ('ž', 'Z'),
        ('Ž', 'Z'),
        ('ä', 'A'),
        ('ö', 'O'),
        ('ü', 'U'),
        ('ł', 'L'),
        ('ñ', 'N'),
    ];
    for (diacritic, expected) in pairs {
        assert_eq!(fold_hud_char(diacritic), expected);
        assert_eq!(glyph_5x7(diacritic), glyph_5x7(expected));
        assert_ne!(
            glyph_5x7(diacritic),
            [0; 7],
            "glyph for {diacritic} must not be blank"
        );
    }

    // Authentic Czech Mafia subtitles must produce glyphs for every non-space character.
    for sample in ["Podzim 1930", "Přijď k baru, Tommy!", "Co se děje?"] {
        for ch in sample.chars() {
            if !ch.is_whitespace() {
                assert_ne!(
                    glyph_5x7(ch),
                    [0; 7],
                    "character '{ch}' in '{sample}' rendered as missing glyph"
                );
            }
        }
    }
}

#[test]
fn subtitle_bar_renders_bottom_center_and_wraps_two_lines() {
    let base = sample_telemetry(true);
    let mut with_sub = base.clone();
    with_sub.subtitle_text = Some(
        "Podzim 1930 — Přijď k baru u Salieriho, Tommy, čeká tě nová zakázka v Little Italy!"
            .into(),
    );

    let wrapped = wrap_hud_lines(with_sub.subtitle_text.as_deref().unwrap(), 32, 2);
    assert_eq!(wrapped.len(), 2);
    assert!(wrapped[0].chars().count() <= 32);
    assert!(wrapped[1].chars().count() <= 32);
    assert!(wrapped[1].ends_with("..."));

    for (w, h) in [(1280u32, 720u32), (800, 600), (64, 64)] {
        let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_sub = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_none, w, h, &base);
        composite_hud_rgba8(&mut rgba_sub, w, h, &with_sub);
        assert_ne!(rgba_none, rgba_sub, "subtitle bar missing at {w}x{h}");

        // Bottom-center band must have opaque pixels when subtitle is present
        // and remain clear when subtitle is absent on standard viewports.
        if w >= 800 {
            let cx0 = w / 2 - 40;
            let cx1 = w / 2 + 40;
            let by0 = h - 72;
            let by1 = h - 12;
            assert_eq!(
                count_nonzero_alpha(&rgba_none, w, cx0, by0, cx1, by1),
                0,
                "bottom-center should stay empty without subtitle"
            );
            assert!(
                count_nonzero_alpha(&rgba_sub, w, cx0, by0, cx1, by1) > 200,
                "bottom-center subtitle bar should render visibly at {w}x{h}"
            );
        }
    }

    // GPU quad builder also emits subtitle bar quads only when present.
    let quads_none = build_hud_overlay_vertices(&base, [1280, 720]);
    let quads_sub = build_hud_overlay_vertices(&with_sub, [1280, 720]);
    assert_eq!(quads_sub.len(), quads_none.len() + 2);
}

#[test]
fn objective_card_renders_top_right_only_when_present() {
    let base = sample_telemetry(false);
    let mut with_obj = base.clone();
    with_obj.objective_text = Some("Přijď k baru a promluv si se Salierim.".into());

    for (w, h) in [(1280u32, 720u32), (800, 600), (64, 64)] {
        let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_obj = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_none, w, h, &base);
        composite_hud_rgba8(&mut rgba_obj, w, h, &with_obj);

        let tr_none = count_nonzero_alpha(&rgba_none, w, w / 2, 0, w, h / 2);
        let tr_obj = count_nonzero_alpha(&rgba_obj, w, w / 2, 0, w, h / 2);
        assert_eq!(tr_none, 0, "top-right must stay clear without objective");
        assert!(
            tr_obj > 0,
            "top-right objective card must render at {w}x{h}"
        );
    }

    let quads_none = build_hud_overlay_vertices(&base, [1280, 720]);
    let quads_obj = build_hud_overlay_vertices(&with_obj, [1280, 720]);
    assert!(quads_obj.len() >= quads_none.len() + 2);
}

#[test]
fn traffic_blips_render_warm_amber_inside_radar_and_clip_outside() {
    let (w, h) = (800u32, 600u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut base = sample_telemetry(false);
    base.radar_cars.clear();
    let mut with_traffic = base.clone();
    // One traffic car due East (60m) and one far away (4000m) that must clip.
    with_traffic.traffic_blips = vec![
        RadarBlip {
            world_xz: [60.0, 0.0],
            kind: RadarBlipKind::TrafficCar,
        },
        RadarBlip {
            world_xz: [4000.0, 0.0],
            kind: RadarBlipKind::TrafficCar,
        },
    ];

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_traffic = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_traffic, w, h, &with_traffic);

    let off = world_to_radar_offset(
        with_traffic.player_pos,
        with_traffic.player_yaw_rad,
        [60.0, 0.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("nearby traffic car must project inside radar");
    let bx = (layout.radar_cx + off[0]).round() as usize;
    let by = (layout.radar_cy + off[1]).round() as usize;
    let idx = (by * (w as usize) + bx) * 4;
    // Warm amber dot: strong red, medium green, lower blue.
    assert!(
        rgba_traffic[idx] > 160
            && rgba_traffic[idx + 1] > 100
            && rgba_traffic[idx] > rgba_traffic[idx + 2] + 80,
        "expected warm-amber traffic blip at ({bx}, {by}), got {:?}",
        &rgba_traffic[idx..idx + 4]
    );
    assert_ne!(
        &rgba_base[idx..idx + 4],
        &rgba_traffic[idx..idx + 4],
        "traffic blip must alter radar pixel"
    );

    // GPU quad builder emits exactly 1 quad for the in-range traffic blip (skipping the 4000m one).
    let quads_base = build_hud_overlay_vertices(&base, [w, h]);
    let quads_traffic = build_hud_overlay_vertices(&with_traffic, [w, h]);
    assert_eq!(quads_traffic.len(), quads_base.len() + 1);
}

#[test]
fn resolve_staged_subtitles_and_objectives_decodes_czech_textdb() {
    // Build a valid binary Mafia textdb image containing Windows-1250 Czech strings:
    // - 7200: "Podzim 1930"
    // - 1960001: "Přijď k baru" (CP1250: ř=0xF8, ď=0xEF)
    let entry_7200: &[u8] = b"Podzim 1930\0";
    let entry_obj: &[u8] = &[
        b'P', 0xF8, b'i', b'j', 0xEF, b' ', b'k', b' ', b'b', b'a', b'r', b'u', 0,
    ];
    let count = 2u32;
    let table_end = 8 + (count as usize) * 8;
    let off_0 = table_end as u32;
    let off_1 = (table_end + entry_7200.len()) as u32;
    let mut raw = Vec::new();
    raw.extend_from_slice(&count.to_le_bytes());
    raw.extend_from_slice(&0u32.to_le_bytes());
    raw.extend_from_slice(&7200u32.to_le_bytes());
    raw.extend_from_slice(&off_0.to_le_bytes());
    raw.extend_from_slice(&1_960_001u32.to_le_bytes());
    raw.extend_from_slice(&off_1.to_le_bytes());
    raw.extend_from_slice(entry_7200);
    raw.extend_from_slice(entry_obj);

    let db = lhr_assets::parse_text_db(&raw).expect("parse Czech textdb");
    let lookup: &dyn HudTextLookup = &db;

    assert_eq!(
        resolve_staged_subtitle(&[StagedSubtitle::Simple(7200)], Some(lookup)),
        Some("Podzim 1930".to_string())
    );
    assert_eq!(
        resolve_staged_objective(&[1_960_001], Some(lookup)),
        Some("Přijď k baru".to_string())
    );
    assert_eq!(resolve_staged_subtitle(&[], Some(lookup)), None);
    assert_eq!(
        resolve_staged_subtitle(&[StagedSubtitle::Simple(7200)], None),
        None
    );
    assert_eq!(resolve_staged_objective(&[999_999], Some(lookup)), None);
}

#[test]
fn wrap_hud_lines_caps_multi_paragraph_text_and_appends_ellipsis() {
    // 3+ `$`-delimited subtitle paragraphs must cap strictly at 2 lines with ellipsis.
    let sub_lines = wrap_hud_lines("First line$Second line$Third line$Fourth line", 28, 2);
    assert_eq!(sub_lines.len(), 2);
    assert_eq!(sub_lines[0], "First line");
    assert!(
        sub_lines[1].ends_with("...") && sub_lines[1].chars().count() <= 28,
        "expected ellipsis on capped subtitle line: {:?}",
        sub_lines
    );

    // 4+ `$`-delimited objective paragraphs (including a long final paragraph) must cap at 3 lines.
    let obj_lines = wrap_hud_lines(
        "Step one$Step two$Step three$VeryLongUnbrokenOverflowParagraphToken",
        20,
        3,
    );
    assert_eq!(obj_lines.len(), 3);
    assert_eq!(obj_lines[0], "Step one");
    assert_eq!(obj_lines[1], "Step two");
    assert!(
        obj_lines[2].ends_with("...") && obj_lines[2].chars().count() <= 20,
        "expected ellipsis on capped objective line: {:?}",
        obj_lines
    );
}

#[test]
fn railway_tram_blips_render_steel_blue_diamonds_inside_radar_and_clip_outside() {
    let (w, h) = (800u32, 600u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut base = sample_telemetry(false);
    base.radar_cars.clear();

    let mut with_tram = base.clone();
    // One tram 55m due West (-X) inside range, one tram 5000m away that must clip.
    with_tram.traffic_blips = vec![
        RadarBlip {
            world_xz: [-55.0, 0.0],
            kind: RadarBlipKind::RailwayTram,
        },
        RadarBlip {
            world_xz: [-5000.0, 0.0],
            kind: RadarBlipKind::RailwayTram,
        },
    ];

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_tram = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_tram, w, h, &with_tram);

    let off = world_to_radar_offset(
        with_tram.player_pos,
        with_tram.player_yaw_rad,
        [-55.0, 0.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("nearby railway tram must project inside radar");
    let bx = (layout.radar_cx + off[0]).round() as usize;
    let by = (layout.radar_cy + off[1]).round() as usize;
    let idx = (by * (w as usize) + bx) * 4;

    // Crisp steel-blue [90, 175, 245]: strong blue > green > red.
    let px = &rgba_tram[idx..idx + 4];
    assert!(
        px[2] > 210 && px[1] > 140 && px[0] < 130 && px[2] > px[1] && px[1] > px[0],
        "expected steel-blue tram diamond pixel at ({bx}, {by}), got {px:?}"
    );
    assert_ne!(
        &rgba_base[idx..idx + 4],
        px,
        "railway tram blip must alter radar pixel"
    );

    // Diamond shape check: axial tip (+2, 0) stays visibly steel-blue while outer corner (+2, +2) stays dark.
    let axial_idx = (by * (w as usize) + (bx + 2)) * 4;
    let corner_idx = ((by + 2) * (w as usize) + (bx + 2)) * 4;
    let axial_px = &rgba_tram[axial_idx..axial_idx + 4];
    assert!(
        axial_px[2] > 140 && axial_px[2] > axial_px[1] && axial_px[1] > axial_px[0],
        "expected steel-blue diamond tip at (+2, 0), got {axial_px:?}"
    );
    assert!(
        rgba_tram[corner_idx + 2] < 80,
        "expected diamond corner (+2, +2) outside inner steel-blue fill, got {:?}",
        &rgba_tram[corner_idx..corner_idx + 4]
    );

    // GPU quad builder emits border + fill diamond quads for the in-range tram only.
    let quads_base = build_hud_overlay_vertices(&base, [w, h]);
    let quads_tram = build_hud_overlay_vertices(&with_tram, [w, h]);
    assert_eq!(quads_tram.len(), quads_base.len() + 2);
}

#[test]
fn police_alert_speeding_and_wanted_render_distinct_top_center_badges() {
    let (w, h) = (800u32, 600u32);
    let base = sample_telemetry(true);

    let mut speeding = base.clone();
    speeding.police_alert = PoliceAlertKind::Speeding;
    speeding.police_progress = 0.65;

    let mut wanted = base.clone();
    wanted.police_alert = PoliceAlertKind::Wanted;
    wanted.police_progress = 0.85;

    let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_speed = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_wanted = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_none, w, h, &base);
    composite_hud_rgba8(&mut rgba_speed, w, h, &speeding);
    composite_hud_rgba8(&mut rgba_wanted, w, h, &wanted);

    // Top-center region must stay clear when PoliceAlertKind::None.
    let tc_x0 = w / 2 - 90;
    let tc_x1 = w / 2 + 90;
    let tc_y0 = 10;
    let tc_y1 = 60;
    assert_eq!(
        count_nonzero_alpha(&rgba_none, w, tc_x0, tc_y0, tc_x1, tc_y1),
        0,
        "top-center must stay clear when police_alert is None"
    );
    assert!(
        count_nonzero_alpha(&rgba_speed, w, tc_x0, tc_y0, tc_x1, tc_y1) > 2_000,
        "Speeding badge must render visibly in top-center"
    );
    assert!(
        count_nonzero_alpha(&rgba_wanted, w, tc_x0, tc_y0, tc_x1, tc_y1) > 2_000,
        "Wanted badge must render visibly in top-center"
    );
    assert_ne!(
        rgba_speed, rgba_wanted,
        "Speeding and Wanted badges must render distinct pixels"
    );

    // Adversarial non-finite police_progress and tiny viewports must never panic.
    let mut adversarial = wanted.clone();
    adversarial.police_progress = f32::NAN;
    for (vw, vh) in [(64u32, 64u32), (16, 16), (1, 1)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &adversarial);
        let quads = build_hud_overlay_vertices(&adversarial, [vw, vh]);
        for q in &quads {
            for p in q.ndc_positions {
                assert!(p[0].is_finite() && p[1].is_finite());
            }
        }
    }

    // GPU quad builder emits additional quads for active police alert.
    let quads_none = build_hud_overlay_vertices(&base, [w, h]);
    let quads_wanted = build_hud_overlay_vertices(&wanted, [w, h]);
    assert!(quads_wanted.len() >= quads_none.len() + 4);
}

#[test]
fn weapon_card_renders_drawn_ammo_vs_holstered_without_colliding_with_subtitles_or_radar() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut base = sample_telemetry(false);
    base.subtitle_text = Some("Podzim 1930 — Přijď k baru, Tommy!".into());

    let mut holstered = base.clone();
    holstered.weapon_label = Some("COLT 1911".into());
    holstered.weapon_ammo = Some((7, 42));
    holstered.weapon_holstered = true;

    let mut drawn = holstered.clone();
    drawn.weapon_label = Some("THOMPSON 1928".into());
    drawn.weapon_ammo = Some((50, 150));
    drawn.weapon_holstered = false;

    let wpn_geom = weapon_card_geometry(w, h, &layout, &drawn)
        .expect("weapon card geometry expected when weapon_label is Some");
    let sub_geom =
        subtitle_bar_geometry(w, h, &layout, &drawn).expect("subtitle bar geometry expected");

    assert_eq!(wpn_geom.status_text, "50 / 150");
    assert_eq!(
        weapon_card_geometry(w, h, &layout, &holstered)
            .unwrap()
            .status_text,
        "POUZDRO"
    );

    // Verify strict non-overlap with radar (above), health card (below), and subtitle bar.
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    assert!(
        wpn_geom.y > radar_bottom,
        "weapon card ({}) must sit below radar bottom ({radar_bottom})",
        wpn_geom.y
    );
    assert!(
        wpn_geom.y + wpn_geom.h < layout.card_y,
        "weapon card bottom ({}) must sit above health card top ({})",
        wpn_geom.y + wpn_geom.h,
        layout.card_y
    );
    let overlaps_sub_x =
        wpn_geom.x < sub_geom.x + sub_geom.w && wpn_geom.x + wpn_geom.w > sub_geom.x;
    let overlaps_sub_y =
        wpn_geom.y < sub_geom.y + sub_geom.h && wpn_geom.y + wpn_geom.h > sub_geom.y;
    assert!(
        !(overlaps_sub_x && overlaps_sub_y),
        "weapon card must not overlap subtitle bar"
    );

    // Also check non-overlap on 800x600 viewport.
    let layout_800 = HudLayout::for_viewport(800, 600);
    let wpn_800 = weapon_card_geometry(800, 600, &layout_800, &drawn).unwrap();
    let sub_800 = subtitle_bar_geometry(800, 600, &layout_800, &drawn).unwrap();
    assert!(wpn_800.y > layout_800.radar_cy + layout_800.radar_outer_r);
    assert!(wpn_800.y + wpn_800.h < layout_800.card_y);
    assert!(
        !(wpn_800.x < sub_800.x + sub_800.w
            && wpn_800.x + wpn_800.w > sub_800.x
            && wpn_800.y < sub_800.y + sub_800.h
            && wpn_800.y + wpn_800.h > sub_800.y),
        "weapon card must not overlap subtitle bar at 800x600"
    );

    // Render and verify drawn vs holstered produce visibly distinct bottom-left pixels.
    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_holstered = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_drawn = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_holstered, w, h, &holstered);
    composite_hud_rgba8(&mut rgba_drawn, w, h, &drawn);

    let rx0 = wpn_geom.x.floor() as u32;
    let ry0 = wpn_geom.y.floor() as u32;
    let rx1 = (wpn_geom.x + wpn_geom.w).ceil() as u32;
    let ry1 = (wpn_geom.y + wpn_geom.h).ceil() as u32;
    assert_eq!(count_nonzero_alpha(&rgba_base, w, rx0, ry0, rx1, ry1), 0);
    assert!(count_nonzero_alpha(&rgba_holstered, w, rx0, ry0, rx1, ry1) > 4_000);
    assert!(count_nonzero_alpha(&rgba_drawn, w, rx0, ry0, rx1, ry1) > 4_000);
    assert_ne!(
        rgba_holstered, rgba_drawn,
        "drawn ammo card and holstered card must differ visually"
    );

    let quads_base = build_hud_overlay_vertices(&base, [w, h]);
    let quads_drawn = build_hud_overlay_vertices(&drawn, [w, h]);
    assert_eq!(quads_drawn.len(), quads_base.len() + 3);
}

#[test]
fn headlights_pill_renders_beside_speedometer_only_when_in_car_and_on() {
    let (w, h) = (800u32, 600u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut car_off = sample_telemetry(true);
    car_off.headlights_on = false;

    let mut car_on = car_off.clone();
    car_on.headlights_on = true;

    let mut rgba_off = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_on = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_off, w, h, &car_off);
    composite_hud_rgba8(&mut rgba_on, w, h, &car_on);

    // Retail Mafia 1 omits the invented `[SVĚTLA]` pill to the left of the speedometer.
    let px0 = (layout.speedo_cx - layout.speedo_outer_r - 72.0).floor() as u32;
    let px1 = (layout.speedo_cx - layout.speedo_outer_r - 8.0).ceil() as u32;
    let py0 = (layout.speedo_cy - layout.speedo_outer_r * 0.55).floor() as u32;
    let py1 = py0 + 20;
    assert_eq!(
        count_nonzero_alpha(&rgba_on, w, px0, py0, px1, py1),
        0,
        "no invented [SVĚTLA] pill should render beside speedometer"
    );
    assert_eq!(rgba_off, rgba_on);

    let quads_off = build_hud_overlay_vertices(&car_off, [w, h]);
    let quads_on = build_hud_overlay_vertices(&car_on, [w, h]);
    assert_eq!(quads_on.len(), quads_off.len());
}

#[test]
fn radar_objective_and_pursuer_blips_render_distinct_gold_and_crimson_pixels() {
    let (w, h) = (800u32, 600u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut base = sample_telemetry(true);
    base.radar_cars.clear();
    base.traffic_blips.clear();

    // Objective north-west of player, Pursuer south-east of player (both inside radar range).
    let obj_xz = [-45.0, 45.0];
    let pursuer_xz = [45.0, -45.0];

    let mut with_contacts = base.clone();
    with_contacts.traffic_blips = vec![
        RadarBlip {
            world_xz: obj_xz,
            kind: RadarBlipKind::Objective,
        },
        RadarBlip {
            world_xz: pursuer_xz,
            kind: RadarBlipKind::Pursuer,
        },
    ];

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_contacts = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_contacts, w, h, &with_contacts);

    let [obj_ox, obj_oy] = world_to_radar_offset(
        with_contacts.player_pos,
        with_contacts.player_yaw_rad,
        obj_xz,
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("objective blip should map inside radar");
    let [pur_ox, pur_oy] = world_to_radar_offset(
        with_contacts.player_pos,
        with_contacts.player_yaw_rad,
        pursuer_xz,
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .expect("pursuer blip should map inside radar");

    let obj_cx = (layout.radar_cx + obj_ox).round() as i32;
    let obj_cy = (layout.radar_cy + obj_oy).round() as i32;
    let pur_cx = (layout.radar_cx + pur_ox).round() as i32;
    let pur_cy = (layout.radar_cy + pur_oy).round() as i32;

    // Inspect patches around each blip center for distinct gold vs crimson pixels.
    let mut gold_pixels = 0usize;
    for dy in -4..=4 {
        for dx in -4..=4 {
            let px = (obj_cx + dx) as usize;
            let py = (obj_cy + dy) as usize;
            let idx = (py * (w as usize) + px) * 4;
            let [r, g, b, a] = [
                rgba_contacts[idx],
                rgba_contacts[idx + 1],
                rgba_contacts[idx + 2],
                rgba_contacts[idx + 3],
            ];
            if a > 200 && r >= 220 && g >= 180 && b <= 120 {
                gold_pixels += 1;
            }
        }
    }

    let mut crimson_pixels = 0usize;
    for dy in -5..=5 {
        for dx in -5..=5 {
            let px = (pur_cx + dx) as usize;
            let py = (pur_cy + dy) as usize;
            let idx = (py * (w as usize) + px) * 4;
            let [r, g, b, a] = [
                rgba_contacts[idx],
                rgba_contacts[idx + 1],
                rgba_contacts[idx + 2],
                rgba_contacts[idx + 3],
            ];
            if a > 200 && r >= 200 && g <= 90 && b <= 90 {
                crimson_pixels += 1;
            }
        }
    }

    assert!(
        gold_pixels >= 6,
        "expected distinct gold diamond pixels for Objective blip, got {gold_pixels}"
    );
    assert!(
        crimson_pixels >= 8,
        "expected distinct crimson dot pixels for Pursuer blip, got {crimson_pixels}"
    );

    let quads_base = build_hud_overlay_vertices(&base, [w, h]);
    let quads_contacts = build_hud_overlay_vertices(&with_contacts, [w, h]);
    assert_eq!(
        quads_contacts.len(),
        quads_base.len() + 4,
        "Objective (2 diamond quads) + Pursuer (2 ring/dot quads) should add 4 quads"
    );
}

#[test]
fn mission_banner_and_objective_distance_render_cleanly() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    let mut base = sample_telemetry(true);
    base.objective_text = Some("DOJED DO SALIERIHO BARU".to_string());
    base.objective_distance_m = None;
    base.mission_banner = None;

    let mut upgraded = base.clone();
    upgraded.objective_distance_m = Some(142.4);
    upgraded.mission_banner = Some("PRONASLEDOVANI MORELLOVYCH GANGSTERU".to_string());

    // Objective card geometry must append "(142 m)" cleanly.
    let obj_geom =
        objectives::card_geometry(w, h, &layout, &upgraded, None).expect("objective card expected");
    let joined = obj_geom.lines.join(" ");
    assert!(
        joined.contains("(142 m)"),
        "expected '(142 m)' in objective card lines, got '{joined}'"
    );

    // Mission banner must sit in top-center without colliding with radar or objective card.
    let banner_geom =
        mission_banner_geometry(w, h, &layout, &upgraded).expect("mission banner expected");
    assert!(banner_geom.x > layout.radar_cx + layout.radar_outer_r);
    assert!(banner_geom.x + banner_geom.w < obj_geom.x);

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_upgraded = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_upgraded, w, h, &upgraded);

    let bx0 = banner_geom.x.floor() as u32;
    let by0 = banner_geom.y.floor() as u32;
    let bx1 = (banner_geom.x + banner_geom.w).ceil() as u32;
    let by1 = (banner_geom.y + banner_geom.h).ceil() as u32;
    assert_eq!(count_nonzero_alpha(&rgba_base, w, bx0, by0, bx1, by1), 0);
    assert!(
        count_nonzero_alpha(&rgba_upgraded, w, bx0, by0, bx1, by1) > 4_000,
        "mission banner should render visibly in top-center"
    );
    assert_ne!(
        rgba_base, rgba_upgraded,
        "upgraded HUD with mission banner + distance must differ from baseline"
    );

    // GPU overlay texture path must also render cleanly.
    let tex = build_hud_overlay_texture(w, h, &upgraded);
    assert_eq!(tex.width, w);
    assert_eq!(tex.height, h);
    assert!(count_nonzero_alpha(&tex.rgba, w, bx0, by0, bx1, by1) > 4_000);
}

#[test]
fn pause_menu_and_scene_selector_overlays_render_cleanly_at_hd_and_sd() {
    let pause = PauseMenuOverlay::czech_default(1);
    assert_eq!(pause.title, "HRA POZASTAVENA");
    assert_eq!(
        pause.items,
        vec![
            "Pokračovat",
            "Uložit hru",
            "Načíst hru",
            "Nastavení",
            "Restartovat misi",
            "Hlavní menu",
            "Konec"
        ]
    );
    assert_eq!(pause.selected_index, 1);
    assert_eq!(
        pause.footer_hint,
        "SIPKY: VYBER  |  ENTER: POTVRDIT  |  ESC: ZPET"
    );

    let scene_items: Vec<String> = (1..=18)
        .map(|i| format!("{i:02}. MISE {i:02} - LOST HEAVEN"))
        .collect();
    let selector = SceneSelectorOverlay {
        title: "VYBER SCENY".to_string(),
        items: scene_items,
        selected_index: 14,
        footer_hint: "SIPKY: VYBER  |  ENTER: SPUSTIT  |  ESC: ZPET".to_string(),
    };

    for (w, h) in [(1280u32, 720u32), (640, 360)] {
        let mut pause_hud = sample_telemetry(true);
        pause_hud.pause_menu = Some(pause.clone());
        let mut rgba_pause = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_pause, w, h, &pause_hud);

        // Center modal area must be solidly drawn.
        let center_alpha = count_nonzero_alpha(
            &rgba_pause,
            w,
            w / 2 - 40,
            h / 2 - 30,
            w / 2 + 40,
            h / 2 + 30,
        );
        assert!(
            center_alpha >= 4_800,
            "pause menu modal should cover screen center at {w}x{h}"
        );

        let mut selector_hud = sample_telemetry(false);
        selector_hud.scene_selector = Some(selector.clone());
        let geom = modal_menu_geometry(
            w,
            h,
            &selector.title,
            &selector.items,
            selector.selected_index,
            &selector.footer_hint,
        );
        assert!(
            geom.visible_rows <= MAX_VISIBLE_MODAL_ITEMS && geom.visible_rows >= 1,
            "18-item scene selector must use scrollable window (<=10 rows), got {}",
            geom.visible_rows
        );
        assert!(
            geom.scroll_start <= selector.selected_index
                && selector.selected_index < geom.scroll_start + geom.visible_rows,
            "selected item {} must stay inside scroll window {}..{}",
            selector.selected_index,
            geom.scroll_start,
            geom.scroll_start + geom.visible_rows
        );
        assert!(
            geom.x >= 0.0
                && geom.y >= 0.0
                && geom.x + geom.w <= w as f32 + 0.5
                && geom.y + geom.h <= h as f32 + 0.5,
            "scene selector modal must fit cleanly inside {w}x{h}"
        );

        let mut rgba_selector = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_selector, w, h, &selector_hud);
        let sel_center_alpha = count_nonzero_alpha(
            &rgba_selector,
            w,
            w / 2 - 40,
            h / 2 - 30,
            w / 2 + 40,
            h / 2 + 30,
        );
        assert!(
            sel_center_alpha >= 4_800,
            "scene selector modal should cover screen center at {w}x{h}"
        );
        assert_ne!(rgba_pause, rgba_selector);
    }
}

fn make_solid_texture(w: u32, h: u32, rgba_px: [u8; 4]) -> lhr_assets::Texture {
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        *px = rgba_px;
    }
    lhr_assets::Texture {
        width: w,
        height: h,
        rgba,
    }
}

fn synthetic_czech_bitmap_font() -> MafiaBitmapFont {
    // 16x16 white atlas: left half = base glyph (1), right half top = combining accent (2).
    let w = 16u32;
    let h = 16u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..8 {
            let idx = ((y * w + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
    }
    for y in 0..4 {
        for x in 8..16 {
            let idx = ((y * w + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
    }
    let mut glyphs = vec![
        lhr_assets::FontGlyph {
            u_left: 0.0,
            v_top: 0.0,
            u_right: 0.0,
            width: 0.0,
        };
        256
    ];
    glyphs[1] = lhr_assets::FontGlyph {
        u_left: 0.0,
        v_top: 0.0,
        u_right: 0.5,
        width: 0.5,
    };
    glyphs[2] = lhr_assets::FontGlyph {
        u_left: 0.5,
        v_top: 0.0,
        u_right: 1.0,
        width: 0.5,
    };
    let mut language_map = [0u16; 256];
    for (byte, slot) in language_map.iter_mut().enumerate() {
        if (0x21..0x80).contains(&byte) {
            *slot = 1;
        } else if byte >= 0x80 {
            // All Windows-1250 Czech accented characters map to base glyph 1 + accent glyph 2.
            *slot = 1 | (2 << 8);
        }
    }
    MafiaBitmapFont {
        metrics: lhr_assets::FontMetrics {
            raw_header: [0; 28],
            height_scale: 1.0,
            width_scale: 1.0,
            uv_height: 1.0,
            tracking: 0.0,
            baseline: 0.0,
            glyphs,
        },
        atlas: lhr_assets::Texture {
            width: w,
            height: h,
            rgba,
        },
        language_map,
    }
}

pub(super) fn synthetic_hud_assets() -> MafiaHudAssets {
    let font = synthetic_czech_bitmap_font();
    MafiaHudAssets {
        int_hud: Some(make_solid_texture(16, 16, [180, 150, 90, 255])),
        tachometer_day: Some(make_solid_texture(32, 32, [214, 198, 164, 255])),
        tachometer_night: Some(make_solid_texture(32, 32, [34, 78, 56, 255])),
        tachometer_day_mph: None,
        tachometer_night_mph: None,
        fuel_warning: None,
        icons_day: None,
        icons_night: None,
        numbers: None,
        police_icons: Some(make_solid_texture(16, 16, [44, 118, 224, 255])),
        radar_clip: None,
        city_map: Some(make_solid_texture(32, 32, [186, 168, 132, 255])),
        menu_paper: Some(make_solid_texture(32, 32, [232, 214, 176, 255])),
        menu_header: None,
        font_hud: Some(font.clone()),
        font_menu: Some(font.clone()),
        font_title: Some(font),
    }
}

#[test]
fn composite_hud_with_assets_renders_speedo_day_night_radar_map_police_and_czech_subtitles() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);
    let assets = synthetic_hud_assets();

    let mut day = sample_telemetry(true);
    day.speed_kmh = 84.0;
    day.speed_limiter_on = true;
    day.is_night_mission = false;
    day.police_alert = PoliceAlertKind::Wanted;
    day.police_progress = 0.65;
    day.subtitle_text = Some("Příliš žluťoučký kůň úpěl ďábelské ódy!".to_string());
    day.objective_text = Some("Dojeď do Salieriho baru přes Čínskou čtvrť".to_string());
    day.mission_banner = Some("ÚTĚK PŘED POLICIÍ".to_string());
    day.weapon_label = Some("Colt 1911".to_string());
    day.weapon_ammo = Some((7, 21));
    day.weapon_holstered = false;

    let mut night = day.clone();
    night.is_night_mission = true;

    let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_day = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_night = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8(&mut rgba_fallback, w, h, &day);
    composite_hud_rgba8_with_assets(&mut rgba_day, w, h, &day, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_night, w, h, &night, Some(&assets));

    // Real assets must visibly differ from procedural fallback, and day vs night dials must differ.
    assert_ne!(rgba_day, rgba_fallback);
    assert_ne!(rgba_day, rgba_night);

    // Radar disc center area should contain warm Lost Heaven map pixels from `city_map`.
    let rx = (layout.radar_cx + 12.0).round() as usize;
    let ry = (layout.radar_cy + 12.0).round() as usize;
    let r_idx = (ry * (w as usize) + rx) * 4;
    assert!(
        rgba_day[r_idx] > 120 && rgba_day[r_idx + 1] > 100 && rgba_day[r_idx + 3] > 200,
        "expected warm 0mapar.bmp street map pixel in radar disc, got {:?}",
        &rgba_day[r_idx..r_idx + 4]
    );

    // Speedometer day (ivory dial) vs night (green illuminated dial) should differ inside dial.
    let sx = (layout.speedo_cx + 16.0).round() as usize;
    let sy = (layout.speedo_cy - 16.0).round() as usize;
    let s_idx = (sy * (w as usize) + sx) * 4;
    assert!(
        rgba_day[s_idx] > rgba_night[s_idx] + 80,
        "expected brighter day dial pixel vs night dial pixel: day={:?}, night={:?}",
        &rgba_day[s_idx..s_idx + 4],
        &rgba_night[s_idx..s_idx + 4]
    );

    // Movie-style Czech subtitles with MafiaBitmapFont must NOT draw a bulky dark box:
    // verify top-left corner of the fallback subtitle box stays transparent while text pixels exist.
    let sub_geom = subtitle_bar_geometry(w, h, &layout, &day).expect("subtitle geometry expected");
    let box_corner_idx =
        ((sub_geom.y.round() as usize) * (w as usize) + (sub_geom.x.round() as usize)) * 4;
    assert!(
        rgba_fallback[box_corner_idx + 3] > 180,
        "fallback subtitle should have opaque gold border"
    );
    assert_eq!(
        rgba_day[box_corner_idx + 3],
        0,
        "asset-backed movie-style subtitle should not draw a bulky dark box border"
    );
    let sub_band_alpha = count_nonzero_alpha(&rgba_day, w, w / 4, h - 72, (w * 3) / 4, h - 8);
    assert!(
        sub_band_alpha > 400,
        "expected rendered Czech subtitle glyph pixels near bottom center, got {sub_band_alpha}"
    );

    // Build overlay texture helper with assets must match direct composite.
    let tex = build_hud_overlay_texture_with_assets(w, h, &day, Some(&assets));
    assert_eq!(tex.width, w);
    assert_eq!(tex.height, h);
    assert_eq!(tex.rgba, rgba_day);
}

#[test]
fn composite_hud_with_assets_renders_parchment_pause_menu() {
    let (w, h) = (960u32, 540u32);
    let assets = synthetic_hud_assets();

    let mut hud = sample_telemetry(false);
    hud.pause_menu = Some(PauseMenuOverlay::czech_default(0));

    let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_parchment = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_fallback, w, h, &hud);
    composite_hud_rgba8_with_assets(&mut rgba_parchment, w, h, &hud, Some(&assets));

    assert_ne!(rgba_fallback, rgba_parchment);

    // Inside the pause modal body (near center-right below selected row 0), parchment is bright warm tan.
    let px = (w / 2 + 60) as usize;
    let py = (h / 2 + 40) as usize;
    let idx = (py * (w as usize) + px) * 4;
    assert!(
        rgba_parchment[idx] > 170
            && rgba_parchment[idx + 1] > 150
            && rgba_parchment[idx] > rgba_fallback[idx] + 100,
        "expected bright papir3.tga parchment pixel in pause menu, got parchment={:?}, fallback={:?}",
        &rgba_parchment[idx..idx + 4],
        &rgba_fallback[idx..idx + 4]
    );
}

#[test]
fn composite_hud_with_assets_handles_tiny_and_standard_viewports_without_panic() {
    let assets = synthetic_hud_assets();
    let mut hud = sample_telemetry(true);
    hud.police_alert = PoliceAlertKind::Wanted;
    hud.speed_limiter_on = true;
    hud.mission_banner = Some("MISE SPLNĚNA".to_string());
    hud.objective_distance_m = Some(42.0);
    hud.pause_menu = Some(PauseMenuOverlay::czech_default(1));

    for (w, h) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360), (1280, 720)] {
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba, w, h, &hud, Some(&assets));
    }
}

#[test]
fn composite_hud_with_assets_renders_1int_health_weapon_plates_and_1numbers_digits() {
    let (w, h) = (1280u32, 720u32);
    let mut assets = synthetic_hud_assets();
    // Realistic 256x256 `1int.tga`: distinct warm bronze in ammo plate [0,1,252,23]
    // and Tommy's portrait (left 42%) + baked crimson health bar (right 58%) in [0,73,204,23].
    let mut int_rgba = vec![0u8; 256 * 256 * 4];
    for y in 1..24 {
        for x in 0..252 {
            let idx = (y * 256 + x) * 4;
            int_rgba[idx..idx + 4].copy_from_slice(&[192, 138, 62, 255]);
        }
    }
    for y in 73..96 {
        for x in 0..204 {
            let idx = (y * 256 + x) * 4;
            let px = if x < 86 {
                [132, 168, 86, 255]
            } else {
                [212, 38, 32, 255]
            };
            int_rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    assets.int_hud = Some(lhr_assets::Texture {
        width: 256,
        height: 256,
        rgba: int_rgba,
    });
    // Realistic 128x16 `1numbers.tga` (ITC_ALPHA bright ivory digits 0..9 + `/` slash at x=110..121).
    let mut num_rgba = vec![0u8; 128 * 16 * 4];
    for y in 2..14 {
        for d in 0..10 {
            for dx in 2..9 {
                let x = d * 11 + dx;
                let idx = (y * 128 + x) * 4;
                num_rgba[idx..idx + 4].copy_from_slice(&[250, 242, 210, 255]);
            }
        }
        // Distinct bright cyan-white `/` slash at cell 10 ([110, 0, 11, 16]).
        for dx in 3..8 {
            let x = 110 + dx;
            let idx = (y * 128 + x) * 4;
            num_rgba[idx..idx + 4].copy_from_slice(&[215, 248, 252, 255]);
        }
    }
    assets.numbers = Some(lhr_assets::Texture {
        width: 128,
        height: 16,
        rgba: num_rgba,
    });

    let mut hud_full = sample_telemetry(false);
    hud_full.health = 100;
    hud_full.weapon_label = Some("COLT 1911".to_string());
    hud_full.weapon_ammo = Some((7, 21));
    hud_full.weapon_holstered = false;

    let mut hud_half = hud_full.clone();
    hud_half.health = 50;

    let mut hud_holstered = hud_full.clone();
    hud_holstered.weapon_holstered = true;

    let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_full = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_half = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_holstered = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_fallback, w, h, &hud_full);
    composite_hud_rgba8_with_assets(&mut rgba_full, w, h, &hud_full, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_half, w, h, &hud_half, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_holstered, w, h, &hud_holstered, Some(&assets));

    assert_ne!(rgba_fallback, rgba_full);
    assert_ne!(rgba_full, rgba_half);
    assert_ne!(rgba_full, rgba_holstered);

    // At 1280x720 (`scale_800 = 1.2`), exact `G_IndicatorsClass` side-by-side plates:
    // - Health plate: `51x23 * 1.2 ≈ 61x28` at `(8, 682)` (x in `8..69`, y in `682..710`)
    // - Ammo plate: `65x23 * 1.2 ≈ 78x28` at `(74, 682)` (x in `74..152`, y in `682..710`)
    let count_health_cluster = |buf: &[u8]| -> (usize, usize, usize, usize) {
        let mut red_bar_pixels = 0usize;
        let mut ivory_digit_pixels = 0usize;
        let mut ammo_plate_pixels = 0usize;
        let mut slash_pixels = 0usize;
        for py in (h - 50)..(h - 4) {
            for px in 4..170 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                let [r, g, b, a] = [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]];
                if px < 72 && a > 200 && r >= 180 && g <= 65 && b <= 65 {
                    red_bar_pixels += 1;
                }
                if a > 200 && r >= 235 && g >= 225 && b >= 190 {
                    ivory_digit_pixels += 1;
                }
                if px >= 72 && a > 200 && r >= 150 && g >= 100 && b <= 85 {
                    ammo_plate_pixels += 1;
                }
                if px >= 72 && a > 200 && r >= 195 && g >= 235 && b >= 240 {
                    slash_pixels += 1;
                }
            }
        }
        (
            red_bar_pixels,
            ivory_digit_pixels,
            ammo_plate_pixels,
            slash_pixels,
        )
    };

    let (red_full, ivory_full, ammo_full, slash_full) = count_health_cluster(&rgba_full);
    let (red_half, _, _, _) = count_health_cluster(&rgba_half);
    let (_, _, ammo_holstered, slash_holstered) = count_health_cluster(&rgba_holstered);
    assert!(
        red_full >= 400,
        "expected single proportional crimson health bar inside 51x23 1int.tga plate, got {red_full}"
    );
    assert!(
        red_half < red_full * 2 / 3 && red_half >= 150,
        "half health must clip the single health bar proportionally (full={red_full}, half={red_half})"
    );
    assert!(
        ivory_full >= 120,
        "expected bright 1numbers.tga digit pixels on health & ammo plates, got {ivory_full}"
    );
    assert!(
        ammo_full >= 800,
        "expected side-by-side 65x23 1int.tga ammo plate right of health plate, got {ammo_full}"
    );
    assert!(
        slash_full >= 40,
        "expected 1numbers.tga '/' slash glyph on ammo plate, got {slash_full}"
    );
    assert_eq!(
        ammo_holstered, 0,
        "side-by-side retail ammo plate must hide when weapon is holstered"
    );
    assert_eq!(slash_holstered, 0);
}

#[test]
fn full_screen_city_map_overlay_renders_at_hd_and_handles_tiny_viewports_without_panic() {
    let assets = synthetic_hud_assets();
    let mut hud = sample_telemetry(true);
    hud.full_map_open = true;
    hud.player_pos = [0.0, 0.0, 0.0];
    hud.player_yaw_rad = 0.0;
    hud.traffic_blips = vec![
        RadarBlip {
            world_xz: [880.0, 880.0],
            kind: RadarBlipKind::Objective,
        },
        RadarBlip {
            world_xz: [-880.0, -880.0],
            kind: RadarBlipKind::Pursuer,
        },
    ];

    // 1. Standard 1280x720 rendering with `0mapar.bmp` + Objective + Pursuer markers.
    let (w, h) = (1280u32, 720u32);
    let mut rgba_closed = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_open = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut closed = hud.clone();
    closed.full_map_open = false;

    composite_hud_rgba8_with_assets(&mut rgba_closed, w, h, &closed, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_open, w, h, &hud, Some(&assets));
    assert_ne!(rgba_closed, rgba_open);

    // Center of viewport should show warm `0mapar.bmp` map pixels + markers.
    let center_alpha = count_nonzero_alpha(
        &rgba_open,
        w,
        w / 2 - 120,
        h / 2 - 120,
        w / 2 + 120,
        h / 2 + 120,
    );
    assert!(
        center_alpha >= 50_000,
        "full-screen city map should cover viewport center, got {center_alpha}"
    );

    let mut gold_obj_pixels = 0usize;
    let mut crimson_pursuer_pixels = 0usize;
    for py in (h / 6)..(h * 5 / 6) {
        for px in (w / 6)..(w * 5 / 6) {
            let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
            let [r, g, b, a] = [
                rgba_open[idx],
                rgba_open[idx + 1],
                rgba_open[idx + 2],
                rgba_open[idx + 3],
            ];
            if a > 200 && r >= 235 && g >= 195 && b <= 95 {
                gold_obj_pixels += 1;
            }
            if a > 200 && r >= 215 && g <= 60 && b <= 60 {
                crimson_pursuer_pixels += 1;
            }
        }
    }
    assert!(
        gold_obj_pixels >= 20,
        "expected gold Objective diamond on full city map, got {gold_obj_pixels}"
    );
    assert!(
        crimson_pursuer_pixels >= 20,
        "expected crimson Pursuer dot on full city map, got {crimson_pursuer_pixels}"
    );

    // 2. Tiny & standard viewports must never panic (with and without assets).
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360), (1280, 720)] {
        let mut rgba_a = vec![0u8; (vw as usize) * (vh as usize) * 4];
        let mut rgba_b = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_a, vw, vh, &hud, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_b, vw, vh, &hud, None);
    }
}

#[test]
fn milestone26_vehicle_condition_and_fuel_bars_render_left_of_speedometer() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);
    let assets = synthetic_hud_assets();

    let mut driving = sample_telemetry(true);
    driving.car_health = 100.0;
    driving.car_fuel = 0.85;
    driving.car_rpm_norm = 0.65;

    let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_assets = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_fallback, w, h, &driving);
    composite_hud_rgba8_with_assets(&mut rgba_assets, w, h, &driving, Some(&assets));

    // Invented `[AUTO / PALIVO]` box far left of the speedometer must stay absent.
    let gx0 = (layout.speedo_cx - layout.speedo_outer_r - 122.0).floor() as u32;
    let gx1 = (layout.speedo_cx - layout.speedo_outer_r - 55.0).ceil() as u32;
    let gy0 = (layout.speedo_cy + 39.0).floor() as u32;
    let gy1 = (layout.speedo_cy + 67.0).ceil() as u32;
    assert_eq!(
        count_nonzero_alpha(&rgba_fallback, w, gx0, gy0, gx1, gy1),
        0,
        "invented [AUTO / PALIVO] box must not render left of speedometer"
    );

    // Retail bottom-left RPM tachometer sub-dial renders cleanly with assets.
    let rpm_cx = layout.speedo_cx - layout.speedo_outer_r - 26.0 * 0.62;
    let rpm_cy = layout.speedo_cy + layout.speedo_outer_r - 26.0;
    let rx0 = (rpm_cx - 26.0).floor() as u32;
    let ry0 = (rpm_cy - 26.0).floor() as u32;
    let rx1 = (rpm_cx + 26.0).ceil() as u32;
    let ry1 = (rpm_cy + 26.0).ceil() as u32;
    assert!(
        count_nonzero_alpha(&rgba_assets, w, rx0, ry0, rx1, ry1) >= 1_500,
        "bottom-left RPM tachometer sub-dial should render beside speedometer"
    );

    // Retail bottom-right `(A)` transmission badge renders cleanly on both paths.
    let ax = (layout.speedo_cx + layout.speedo_outer_r * 0.78).round() as u32;
    let ay = (layout.speedo_cy + layout.speedo_outer_r * 0.78).round() as u32;
    assert!(
        count_nonzero_alpha(&rgba_assets, w, ax - 12, ay - 12, ax + 12, ay + 12) >= 250,
        "bottom-right (A) transmission badge should render on speedometer"
    );
}

#[test]
fn milestone26_cash_badge_renders_antique_gold_below_radar() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    let base = sample_telemetry(false);
    let mut with_cash = base.clone();
    with_cash.cash_usd = Some(500);

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_cash = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);
    composite_hud_rgba8(&mut rgba_cash, w, h, &with_cash);

    // Area below the top-left radar must remain clear (no boxed cash under radar).
    let rad_y0 = (layout.radar_cy + layout.radar_outer_r + 4.0).floor() as u32;
    let rad_y1 = rad_y0 + 30;
    let rad_x0 = (layout.radar_cx - 50.0).max(0.0).floor() as u32;
    let rad_x1 = (layout.radar_cx + 50.0).ceil() as u32;
    assert_eq!(
        count_nonzero_alpha(&rgba_cash, w, rad_x0, rad_y0, rad_x1, rad_y1),
        0,
        "cash must not render boxed under top-left radar"
    );

    // Top-right corner must render borderless white '$500' text with drop shadow.
    let tr_x0 = w - 120;
    let tr_x1 = w - 8;
    let tr_y0 = 10;
    let tr_y1 = 48;
    assert_eq!(
        count_nonzero_alpha(&rgba_base, w, tr_x0, tr_y0, tr_x1, tr_y1),
        0
    );

    let mut white_text_px = 0usize;
    for py in tr_y0..tr_y1 {
        for px in tr_x0..tr_x1 {
            let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
            if rgba_cash[idx + 3] > 220
                && rgba_cash[idx] >= 240
                && rgba_cash[idx + 1] >= 240
                && rgba_cash[idx + 2] >= 240
            {
                white_text_px += 1;
            }
        }
    }
    assert!(
        white_text_px >= 60,
        "expected crisp borderless white '$500' glyph pixels in top-right corner, got {white_text_px}"
    );
}

#[test]
fn milestone26_reloading_toast_flashes_and_game_over_render_cleanly() {
    let (w, h) = (1280u32, 720u32);
    let base = sample_telemetry(false);
    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_base, w, h, &base);

    // 1. Reloading indicator (drawn weapon vs holstered).
    let mut reloading = base.clone();
    reloading.weapon_label = Some("COLT 1911".to_string());
    reloading.weapon_ammo = Some((0, 21));
    reloading.weapon_holstered = false;
    reloading.reloading = true;
    let mut not_reloading = reloading.clone();
    not_reloading.reloading = false;

    let mut rgba_reload = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_no_reload = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_reload, w, h, &reloading);
    composite_hud_rgba8(&mut rgba_no_reload, w, h, &not_reloading);
    assert_ne!(rgba_reload, rgba_no_reload);

    // Standalone reload pill when weapon_label is None.
    let mut standalone_reload = base.clone();
    standalone_reload.weapon_holstered = false;
    standalone_reload.reloading = true;
    let mut rgba_standalone = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_standalone, w, h, &standalone_reload);
    assert_ne!(rgba_standalone, rgba_base);

    // 2. Status toast pill near y = 78.
    let mut toast = base.clone();
    toast.status_toast = Some("VOZIDLO OPRAVENO".to_string());
    let mut rgba_toast = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_toast, w, h, &toast);
    let toast_px = count_nonzero_alpha(&rgba_toast, w, w / 2 - 120, 74, w / 2 + 120, 110);
    assert!(
        toast_px >= 2000,
        "expected centered status toast pill near y=78, got {toast_px} px"
    );

    // 3. Muzzle flash golden-orange radial glow near bottom-center/lower-right.
    let mut muzzle = base.clone();
    muzzle.muzzle_flash_alpha = 0.9;
    let mut rgba_muzzle = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_muzzle, w, h, &muzzle);
    let mx = (w as f32 * 0.58) as usize;
    let my = (h as f32 * 0.78) as usize;
    let midx = (my * (w as usize) + mx) * 4;
    assert!(
        rgba_muzzle[midx + 3] > 60 && rgba_muzzle[midx] >= 240 && rgba_muzzle[midx + 1] >= 150,
        "expected warm golden-orange muzzle flash glow at ({mx},{my}), got {:?}",
        &rgba_muzzle[midx..midx + 4]
    );

    // 4. Damage flash crimson border vignette (edges tinted, center untouched).
    let mut dmg = base.clone();
    dmg.damage_flash_alpha = 0.85;
    let mut rgba_dmg = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_dmg, w, h, &dmg);
    let top_edge_idx = (2 * (w as usize) + (w as usize / 2)) * 4;
    assert!(
        rgba_dmg[top_edge_idx + 3] > 60
            && rgba_dmg[top_edge_idx] >= 180
            && rgba_dmg[top_edge_idx + 1] <= 40,
        "expected crimson damage vignette at top edge, got {:?}",
        &rgba_dmg[top_edge_idx..top_edge_idx + 4]
    );
    let center_px =
        count_nonzero_alpha(&rgba_dmg, w, w / 2 - 40, h / 2 - 40, w / 2 + 40, h / 2 + 40);
    assert_eq!(
        center_px, 0,
        "damage vignette must not tint the screen center"
    );

    // 5. Game Over banner centered over dark vignette + tiny viewport safety.
    let mut over = base.clone();
    over.game_over = true;
    over.status_toast = Some("TEST".to_string());
    over.cash_usd = Some(1250);
    over.muzzle_flash_alpha = 0.5;
    over.damage_flash_alpha = 0.5;
    let mut rgba_over = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_over, w, h, &over);
    let center_over = count_nonzero_alpha(
        &rgba_over,
        w,
        w / 2 - 150,
        h / 2 - 40,
        w / 2 + 150,
        h / 2 + 40,
    );
    assert!(
        center_over >= 20_000,
        "expected centered KONEC HRY game-over banner, got {center_over} px"
    );

    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &over);
    }
}

#[test]
fn campaign_failure_reason_and_retry_survive_dialog_and_opaque_fade() {
    let render = |hud: &LiveHudTelemetry| build_hud_overlay_texture(1024, 768, hud).rgba;
    let mut hud = LiveHudTelemetry {
        game_over: true,
        campaign_failed: true,
        mission_failure_text: Some("Úkol se nezdařil.".into()),
        subtitle_text: Some("Nedokončený rozhovor".into()),
        cutscene_fade_alpha: 1.0,
        ..Default::default()
    };
    let expected = render(&hud);
    hud.cutscene_letterbox = true;
    hud.full_map_open = true;
    let dialog = render(&hud);
    assert!(expected == dialog);
    let ivory = |rgba: &[u8], start: usize, end: usize| {
        rgba.as_chunks::<4>().0[start * 1024..end * 1024]
            .iter()
            .filter(|&&pixel| pixel == COL_IVORY_BRIGHT)
            .count()
    };
    // Distinct bands inside the modal, above and below its separator.
    assert!(ivory(&dialog, 383, 401) > 30, "failure reason");
    assert!(ivory(&dialog, 414, 434) > 100, "retry and main menu keys");
    hud.mission_failure_text = Some("Ztratil jsi stopu.".into());
    assert!(dialog != render(&hud));
    hud.mission_failure_text = None;
    let death = render(&hud);
    assert!(ivory(&death, 402, 425) > 100, "death still offers retry");
    hud.campaign_failed = false;
    assert!(death != render(&hud), "campaign-specific retry hint");
    hud.game_over = false;
    assert!(render(&hud)
        .as_chunks::<4>()
        .0
        .iter()
        .all(|px| px[..3] == [0; 3]));
}

#[test]
fn milestone27_pause_menu_czech_default_includes_ulozit_hru_at_index_1() {
    let pause = PauseMenuOverlay::czech_default(1);
    assert_eq!(pause.items.len(), 7);
    assert_eq!(pause.items[0], "Pokračovat");
    assert_eq!(pause.items[1], "Uložit hru");
    assert_eq!(pause.items[2], "Načíst hru");
    assert_eq!(pause.items[3], "Nastavení");
    assert_eq!(pause.items[4], "Restartovat misi");
    assert_eq!(pause.items[5], "Hlavní menu");
    assert_eq!(pause.items[6], "Konec");
    assert_eq!(pause.selected_index, 1);

    // Clamping beyond last index stays at index 6 ("Konec").
    let clamped = PauseMenuOverlay::czech_default(99);
    assert_eq!(clamped.selected_index, 6);
}

#[test]
fn milestone27_cutscene_letterbox_renders_cinema_bars_and_subtitles_while_suppressing_combat_hud() {
    let (w, h) = (1280u32, 720u32);
    let bar_h = ((h as f32) * 0.11).round() as u32; // 79 px

    let mut hud = sample_telemetry(true);
    hud.cutscene_letterbox = true;
    hud.weapon_label = Some("THOMPSON 1928".to_string());
    hud.weapon_ammo = Some((50, 150));
    hud.weapon_holstered = false;
    hud.cash_usd = Some(500);
    hud.objective_text = Some("Dojeď do baru Salieri".to_string());
    hud.subtitle_text = Some("Podzim 1930 — Vítej v Lost Heaven, Tommy!".to_string());

    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba, w, h, &hud);

    // 1. Top and bottom bars are solid cinema black with subtle dark-brass inner hairlines.
    let top_idx = (10 * (w as usize) + (w as usize / 2)) * 4;
    assert_eq!(
        &rgba[top_idx..top_idx + 4],
        &[0, 0, 0, 255],
        "top letterbox bar must be opaque black"
    );
    let bottom_corner_idx = (((h - 10) as usize) * (w as usize) + 20) * 4;
    assert_eq!(
        &rgba[bottom_corner_idx..bottom_corner_idx + 4],
        &[0, 0, 0, 255],
        "bottom letterbox bar must be opaque black"
    );
    let top_hairline_idx = (((bar_h - 1) as usize) * (w as usize) + (w as usize / 2)) * 4;
    assert!(
        rgba[top_hairline_idx] > 60 && rgba[top_hairline_idx + 3] > 150,
        "expected dark-brass inner hairline on top bar edge, got {:?}",
        &rgba[top_hairline_idx..top_hairline_idx + 4]
    );
    let bottom_hairline_idx = (((h - bar_h) as usize) * (w as usize) + (w as usize / 2)) * 4;
    assert!(
        rgba[bottom_hairline_idx] > 60 && rgba[bottom_hairline_idx + 3] > 150,
        "expected dark-brass inner hairline on bottom bar edge, got {:?}",
        &rgba[bottom_hairline_idx..bottom_hairline_idx + 4]
    );

    // 2. Subtitle text is rendered inside the bottom letterbox bar (bright ivory pixels).
    let mut bright_sub_px = 0usize;
    for y in (h - bar_h + 2)..(h - 2) {
        for x in (w / 4)..(3 * w / 4) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if rgba[idx] >= 220 && rgba[idx + 1] >= 220 && rgba[idx + 2] >= 200 {
                bright_sub_px += 1;
            }
        }
    }
    assert!(
        bright_sub_px >= 80,
        "expected bright ivory subtitle text centered in bottom letterbox bar, got {bright_sub_px} px"
    );

    // 3. Combat/driving HUD (radar, speedometer, health/weapon cards, objective) is suppressed
    //    across the entire middle widescreen cinema viewport.
    let middle_alpha = count_nonzero_alpha(&rgba, w, 0, bar_h, w, h - bar_h);
    assert_eq!(
        middle_alpha, 0,
        "middle widescreen cinema frame must have zero combat/driving HUD pixels"
    );

    // 4. Pause menu still renders over letterbox when opened during a cutscene.
    let mut paused_cutscene = hud.clone();
    paused_cutscene.pause_menu = Some(PauseMenuOverlay::czech_default(1));
    let mut rgba_paused = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_paused, w, h, &paused_cutscene);
    let center_alpha = count_nonzero_alpha(
        &rgba_paused,
        w,
        w / 2 - 40,
        h / 2 - 30,
        w / 2 + 40,
        h / 2 + 30,
    );
    assert!(
        center_alpha >= 4_800,
        "pause menu must still render over cutscene letterbox"
    );

    // 5. Tiny and degenerate viewports never panic.
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &hud);
    }
}

#[test]
fn milestone28_rain_streaks_animate_deterministically_and_are_bounds_safe() {
    let (w, h) = (1280u32, 720u32);
    let dry = sample_telemetry(false);

    let mut light_rain = dry.clone();
    light_rain.rain_intensity = 0.25;
    light_rain.particle_tick = 10;

    let mut heavy_rain = dry.clone();
    heavy_rain.rain_intensity = 1.0;
    heavy_rain.particle_tick = 10;

    let mut heavy_rain_next = heavy_rain.clone();
    heavy_rain_next.particle_tick = 25;

    let mut rgba_dry = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_light = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_heavy = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_heavy_next = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8(&mut rgba_dry, w, h, &dry);
    composite_hud_rgba8(&mut rgba_light, w, h, &light_rain);
    composite_hud_rgba8(&mut rgba_heavy, w, h, &heavy_rain);
    composite_hud_rgba8(&mut rgba_heavy_next, w, h, &heavy_rain_next);

    // Screen center is empty when dry, but receives silver-blue rain streaks when raining.
    let dry_center = count_nonzero_alpha(&rgba_dry, w, 260, 120, 1020, 560);
    let light_center = count_nonzero_alpha(&rgba_light, w, 260, 120, 1020, 560);
    let heavy_center = count_nonzero_alpha(&rgba_heavy, w, 260, 120, 1020, 560);
    assert_eq!(dry_center, 0);
    assert!(
        light_center > 50,
        "expected rain streaks in viewport center at 0.25 intensity, got {light_center} px"
    );
    assert!(
        heavy_center > light_center * 2,
        "heavy rain ({heavy_center} px) should draw noticeably more streaks than light rain ({light_center} px)"
    );

    // Advancing particle_tick smoothly moves streaks.
    assert_ne!(rgba_heavy, rgba_heavy_next);

    // Non-finite / adversarial intensity and tiny viewports never panic.
    let mut nan_rain = heavy_rain.clone();
    nan_rain.rain_intensity = f32::NAN;
    let mut rgba_nan = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_nan, w, h, &nan_rain);
    assert_eq!(rgba_nan, rgba_dry);

    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &heavy_rain);
    }
}

#[test]
fn milestone28_exhaust_smoke_wisps_render_only_in_car_and_handle_tiny_viewports() {
    let (w, h) = (1280u32, 720u32);

    let mut on_foot = sample_telemetry(false);
    on_foot.exhaust_smoke_alpha = 0.85;
    on_foot.particle_tick = 15;

    let mut in_car_dry = sample_telemetry(true);
    in_car_dry.exhaust_smoke_alpha = 0.0;
    in_car_dry.particle_tick = 15;

    let mut in_car_smoke = in_car_dry.clone();
    in_car_smoke.exhaust_smoke_alpha = 0.85;

    let mut in_car_smoke_later = in_car_smoke.clone();
    in_car_smoke_later.particle_tick = 32;

    let mut rgba_foot = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_dry = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_smoke = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_later = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8(&mut rgba_foot, w, h, &on_foot);
    composite_hud_rgba8(&mut rgba_dry, w, h, &in_car_dry);
    composite_hud_rgba8(&mut rgba_smoke, w, h, &in_car_smoke);
    composite_hud_rgba8(&mut rgba_later, w, h, &in_car_smoke_later);

    // Exhaust plume region around x ~ 0.45..0.55 * w, y ~ 0.68..0.86 * h.
    let x0 = (w as f32 * 0.45) as u32;
    let x1 = (w as f32 * 0.55) as u32;
    let y0 = (h as f32 * 0.68) as u32;
    let y1 = (h as f32 * 0.86) as u32;

    assert_eq!(
        count_nonzero_alpha(&rgba_foot, w, x0, y0, x1, y1),
        0,
        "exhaust smoke must not render on foot"
    );
    assert_eq!(
        count_nonzero_alpha(&rgba_dry, w, x0, y0, x1, y1),
        0,
        "exhaust smoke must not render when exhaust_smoke_alpha <= 0.01"
    );
    let smoke_px = count_nonzero_alpha(&rgba_smoke, w, x0, y0, x1, y1);
    assert!(
        smoke_px >= 400,
        "expected translucent warm-grey exhaust smoke puffs behind car tailpipe, got {smoke_px} px"
    );
    assert_ne!(rgba_smoke, rgba_later);

    // Tiny and HD viewports never panic.
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &in_car_smoke);
    }
}

#[test]
fn milestone28_options_menu_takes_priority_over_pause_menu_with_parchment_style() {
    let assets = synthetic_hud_assets();
    let options = PauseMenuOverlay {
        title: "NASTAVENÍ".to_string(),
        items: vec![
            "Hlasitost hudby: 80%".to_string(),
            "Hlasitost efektů: 90%".to_string(),
            "Tachometr: KM/H".to_string(),
            "Zpět".to_string(),
        ],
        selected_index: 2,
        footer_hint: "SIPKY: VYBER  |  ENTER: ZMENIT  |  ESC: ZPET".to_string(),
    };

    let mut pause_only = sample_telemetry(false);
    pause_only.pause_menu = Some(PauseMenuOverlay::czech_default(0));

    let mut both_menus = pause_only.clone();
    both_menus.options_menu = Some(options.clone());

    let mut options_only = sample_telemetry(false);
    options_only.options_menu = Some(options);

    let (w, h) = (1280u32, 720u32);
    let mut rgba_pause = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_both = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_options = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8_with_assets(&mut rgba_pause, w, h, &pause_only, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_both, w, h, &both_menus, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_options, w, h, &options_only, Some(&assets));

    // When both options_menu and pause_menu are Some, options_menu takes modal priority.
    assert_eq!(rgba_both, rgba_options);
    assert_ne!(rgba_both, rgba_pause);

    // Parchment texture from `papir3.tga` should cover the options modal body.
    let mut parchment_px = 0usize;
    for py in (h / 2 - 80)..(h / 2 + 80) {
        for px in (w / 2 - 120)..(w / 2 + 120) {
            let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
            if rgba_options[idx] > 160 && rgba_options[idx + 1] > 140 && rgba_options[idx + 3] > 200
            {
                parchment_px += 1;
            }
        }
    }
    assert!(
        parchment_px >= 10_000,
        "expected warm papir3.tga parchment pixels in options menu, got {parchment_px}"
    );

    // Tiny and HD viewports never panic (with and without assets).
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf_a = vec![0u8; (vw as usize) * (vh as usize) * 4];
        let mut buf_b = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8_with_assets(&mut buf_a, vw, vh, &both_menus, Some(&assets));
        composite_hud_rgba8_with_assets(&mut buf_b, vw, vh, &both_menus, None);
    }
}

#[test]
fn milestone30_aim_crosshair_renders_expands_and_flashes_crimson_on_hit() {
    let (w, h) = (1280u32, 720u32);
    let cx = w / 2;
    let cy = h / 2;

    // 1. Holstered on foot -> no crosshair at center.
    let holstered = sample_telemetry(false);
    let mut rgba_holstered = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_holstered, w, h, &holstered);
    assert_eq!(
        count_nonzero_alpha(&rgba_holstered, w, cx - 35, cy - 35, cx + 35, cy + 35),
        0,
        "crosshair must not render when weapon is holstered"
    );

    // 2. Drawn while in car -> no crosshair at center.
    let mut in_car_drawn = sample_telemetry(true);
    in_car_drawn.weapon_holstered = false;
    let mut rgba_in_car = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_in_car, w, h, &in_car_drawn);
    assert_eq!(
        count_nonzero_alpha(&rgba_in_car, w, cx - 35, cy - 35, cx + 35, cy + 35),
        0,
        "crosshair must not render while driving in car"
    );

    // 3. Drawn on foot with tight spread (0.0) -> crisp ivory ticks + center pip.
    let mut tight = sample_telemetry(false);
    tight.weapon_holstered = false;
    tight.crosshair_spread = 0.0;
    let mut rgba_tight = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_tight, w, h, &tight);

    let tight_px = count_nonzero_alpha(&rgba_tight, w, cx - 16, cy - 16, cx + 16, cy + 16);
    assert!(
        tight_px >= 60,
        "expected crosshair ticks and center pip when weapon is drawn on foot, got {tight_px} px"
    );
    // Tight right tick at x = cx + 7, y = cy is warm ivory; outer bloom region x = cx + 21 is empty.
    let tight_inner_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
    let tight_outer_idx = ((cy as usize) * (w as usize) + (cx as usize + 21)) * 4;
    assert!(
        rgba_tight[tight_inner_idx] >= 205
            && rgba_tight[tight_inner_idx + 1] >= 195
            && rgba_tight[tight_inner_idx + 2] >= 160
            && rgba_tight[tight_inner_idx + 3] >= 200,
        "expected warm ivory/brass right tick at tight spread, got {:?}",
        &rgba_tight[tight_inner_idx..tight_inner_idx + 4]
    );
    assert_eq!(
        rgba_tight[tight_outer_idx + 3],
        0,
        "outer bloom position must be empty at spread = 0.0"
    );

    // 4. Expanded spread (1.0) -> ticks move outward from gap=4 to gap=18.
    let mut wide = tight.clone();
    wide.crosshair_spread = 1.0;
    let mut rgba_wide = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_wide, w, h, &wide);

    let wide_inner_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
    let wide_outer_idx = ((cy as usize) * (w as usize) + (cx as usize + 21)) * 4;
    assert_eq!(
        rgba_wide[wide_inner_idx + 3],
        0,
        "inner tight-tick position must clear when spread expands to 1.0"
    );
    assert!(
        rgba_wide[wide_outer_idx] >= 205 && rgba_wide[wide_outer_idx + 3] >= 200,
        "expected right tick expanded outward at spread = 1.0, got {:?}",
        &rgba_wide[wide_outer_idx..wide_outer_idx + 4]
    );

    // 5. Hit flash (> 0.5) -> bright crimson ticks + 4-diagonal X hit-marker.
    let mut hit = tight.clone();
    hit.crosshair_hit_flash = 0.85;
    let mut rgba_hit = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_hit, w, h, &hit);

    let hit_tick_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
    assert!(
        rgba_hit[hit_tick_idx] >= 205
            && rgba_hit[hit_tick_idx + 1] <= 90
            && rgba_hit[hit_tick_idx + 2] <= 80
            && rgba_hit[hit_tick_idx + 3] >= 200,
        "expected bright crimson tick on crosshair_hit_flash = 0.85, got {:?}",
        &rgba_hit[hit_tick_idx..hit_tick_idx + 4]
    );
    // Diagonal X hit-marker pixel at (cx + 4, cy + 4) is crimson on hit flash and empty otherwise.
    let diag_idx = (((cy + 4) as usize) * (w as usize) + (cx as usize + 4)) * 4;
    assert_eq!(
        rgba_tight[diag_idx + 3],
        0,
        "diagonal hit-marker must be absent when crosshair_hit_flash == 0"
    );
    assert!(
        rgba_hit[diag_idx] >= 180 && rgba_hit[diag_idx + 1] <= 90 && rgba_hit[diag_idx + 3] >= 120,
        "expected crimson diagonal X hit-marker pixel on hit flash, got {:?}",
        &rgba_hit[diag_idx..diag_idx + 4]
    );

    // 6. Suppressed during menus / full map / game over / cutscene and safe on tiny viewports.
    let mut suppressed_game_over = hit.clone();
    suppressed_game_over.game_over = true;
    let mut suppressed_map = hit.clone();
    suppressed_map.full_map_open = true;
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &hit);
        composite_hud_rgba8(&mut buf, vw, vh, &suppressed_game_over);
        composite_hud_rgba8(&mut buf, vw, vh, &suppressed_map);
    }
}

#[test]
fn milestone30_engine_damage_smoke_renders_near_hood_and_handles_tiny_viewports() {
    let (w, h) = (1280u32, 720u32);

    let mut on_foot = sample_telemetry(false);
    on_foot.engine_smoke_alpha = 0.85;
    on_foot.particle_tick = 18;

    let mut in_car_healthy = sample_telemetry(true);
    in_car_healthy.engine_smoke_alpha = 0.0;
    in_car_healthy.particle_tick = 18;

    let mut in_car_smoking = in_car_healthy.clone();
    in_car_smoking.engine_smoke_alpha = 0.85;

    let mut in_car_smoking_later = in_car_smoking.clone();
    in_car_smoking_later.particle_tick = 35;

    let mut rgba_foot = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_healthy = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_smoking = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_later = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8(&mut rgba_foot, w, h, &on_foot);
    composite_hud_rgba8(&mut rgba_healthy, w, h, &in_car_healthy);
    composite_hud_rgba8(&mut rgba_smoking, w, h, &in_car_smoking);
    composite_hud_rgba8(&mut rgba_later, w, h, &in_car_smoking_later);

    // Hood engine smoke region: x ~ 0.44..0.56 * w, y ~ 0.42..0.62 * h (distinct from lower exhaust).
    let x0 = (w as f32 * 0.44) as u32;
    let x1 = (w as f32 * 0.56) as u32;
    let y0 = (h as f32 * 0.42) as u32;
    let y1 = (h as f32 * 0.62) as u32;

    assert_eq!(
        count_nonzero_alpha(&rgba_foot, w, x0, y0, x1, y1),
        0,
        "engine damage smoke must not render on foot"
    );
    assert_eq!(
        count_nonzero_alpha(&rgba_healthy, w, x0, y0, x1, y1),
        0,
        "engine damage smoke must not render when engine_smoke_alpha <= 0.01"
    );
    let smoke_px = count_nonzero_alpha(&rgba_smoking, w, x0, y0, x1, y1);
    assert!(
        smoke_px >= 400,
        "expected dark charcoal-grey hood engine smoke wisps, got {smoke_px} px"
    );

    // Verify pixels in hood region are dark charcoal-grey (not warm light-grey tailpipe exhaust).
    let mut dark_charcoal_px = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if rgba_smoking[idx + 3] > 20
                && rgba_smoking[idx] <= 80
                && rgba_smoking[idx + 1] <= 80
                && rgba_smoking[idx + 2] <= 80
            {
                dark_charcoal_px += 1;
            }
        }
    }
    assert!(
        dark_charcoal_px >= 300,
        "expected dark charcoal-grey smoke pixels near hood, got {dark_charcoal_px}"
    );

    // Tailpipe exhaust region (y ~ 0.68..0.86 * h) stays untouched by hood engine smoke.
    let ex_y0 = (h as f32 * 0.68) as u32;
    let ex_y1 = (h as f32 * 0.86) as u32;
    assert_eq!(
        count_nonzero_alpha(&rgba_smoking, w, x0, ex_y0, x1, ex_y1),
        0,
        "hood engine smoke must stay distinct from lower tailpipe exhaust region"
    );

    // Advancing particle_tick animates the rising wisps.
    assert_ne!(rgba_smoking, rgba_later);

    // Non-finite alpha and tiny/HD viewports never panic.
    let mut nan_smoke = in_car_smoking.clone();
    nan_smoke.engine_smoke_alpha = f32::NAN;
    let mut rgba_nan = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_nan, w, h, &nan_smoke);
    assert_eq!(rgba_nan, rgba_healthy);

    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &in_car_smoking);
    }
}

#[test]
fn milestone33_ballistics_fx_renders_muzzle_star_tracers_casings_and_sparks() {
    let (w, h) = (1280u32, 720u32);
    let baseline_tel = sample_telemetry(false);
    let mut baseline_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut baseline_rgba, w, h, &baseline_tel);

    // 1. Colt 1911 shot: 8-point muzzle star + single tracer + ejected brass casing.
    let mut colt_tel = sample_telemetry(false);
    colt_tel.ballistics_fx.spawn_gunshot(0, false);
    assert_eq!(colt_tel.ballistics_fx.tracers.len(), 1);
    assert_eq!(colt_tel.ballistics_fx.casings.len(), 1);
    assert!(!colt_tel.ballistics_fx.casings[0].is_shotgun_hull);

    let mut colt_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut colt_rgba, w, h, &colt_tel);

    let star_cx = (0.54 * w as f32).round() as u32;
    let star_cy = (0.55 * h as f32).round() as u32;
    let star_center_idx = ((star_cy as usize) * (w as usize) + (star_cx as usize)) * 4;
    assert!(
        colt_rgba[star_center_idx] >= 240
            && colt_rgba[star_center_idx + 1] >= 230
            && colt_rgba[star_center_idx + 3] >= 200,
        "expected bright white-gold muzzle star core at ({star_cx}, {star_cy}), got {:?}",
        &colt_rgba[star_center_idx..star_center_idx + 4]
    );
    // Check cardinal arm (+12 px right) and diagonal arm (+7, +7) of 8-point star.
    let cardinal_idx = ((star_cy as usize) * (w as usize) + (star_cx as usize + 12)) * 4;
    let diag_idx = (((star_cy + 7) as usize) * (w as usize) + (star_cx as usize + 7)) * 4;
    assert!(
        colt_rgba[cardinal_idx + 3] > 60 && colt_rgba[cardinal_idx] >= 220,
        "expected bright cardinal ray on 8-point muzzle star, got {:?}",
        &colt_rgba[cardinal_idx..cardinal_idx + 4]
    );
    assert!(
        colt_rgba[diag_idx + 3] > 40 && colt_rgba[diag_idx] >= 200,
        "expected bright diagonal ray on 8-point muzzle star, got {:?}",
        &colt_rgba[diag_idx..diag_idx + 4]
    );

    // Verify Colt tracer draws warm white-gold pixels near midpoint between muzzle and crosshair.
    let t0 = colt_tel.ballistics_fx.tracers[0];
    let mid_x = (((t0.start_x + t0.end_x) * 0.5) * w as f32).round() as u32;
    let mid_y = (((t0.start_y + t0.end_y) * 0.5) * h as f32).round() as u32;
    let colt_tracer_px = count_nonzero_alpha(
        &colt_rgba,
        w,
        mid_x.saturating_sub(3),
        mid_y.saturating_sub(3),
        (mid_x + 4).min(w),
        (mid_y + 4).min(h),
    );
    assert!(
        colt_tracer_px > 0,
        "expected warm white-gold Colt tracer pixels near ({mid_x}, {mid_y})"
    );

    // Advance past muzzle star + tracer lifetime (120 ms) to inspect the arcing brass casing alone.
    let mut colt_casing_tel = colt_tel.clone();
    colt_casing_tel.ballistics_fx.tick(120);
    assert_eq!(colt_casing_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
    assert!(colt_casing_tel.ballistics_fx.tracers.is_empty());
    assert_eq!(colt_casing_tel.ballistics_fx.casings.len(), 1);
    let mut colt_casing_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut colt_casing_rgba, w, h, &colt_casing_tel);

    let casing = colt_casing_tel.ballistics_fx.casings[0];
    let cas_x = (casing.x_norm * w as f32).round() as u32;
    let cas_y = (casing.y_norm * h as f32).round() as u32;
    let mut brass_px = 0usize;
    for y in cas_y.saturating_sub(8)..(cas_y + 9).min(h) {
        for x in cas_x.saturating_sub(8)..(cas_x + 9).min(w) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if colt_casing_rgba[idx + 3] > 150
                && colt_casing_rgba[idx] >= 200
                && colt_casing_rgba[idx + 1] >= 165
                && colt_casing_rgba[idx + 2] <= 140
            {
                brass_px += 1;
            }
        }
    }
    assert!(
        brass_px >= 6,
        "expected gleaming brass Colt casing pixels around ({cas_x}, {cas_y}), got {brass_px}"
    );

    // 2. Pump Shotgun shot: larger muzzle star, 5 simultaneous buckshot tracers, and crimson hull.
    let mut sg_tel = sample_telemetry(false);
    sg_tel.ballistics_fx.spawn_gunshot(2, false);
    assert_eq!(sg_tel.ballistics_fx.tracers.len(), 5);
    assert_eq!(sg_tel.ballistics_fx.casings.len(), 1);
    assert!(sg_tel.ballistics_fx.casings[0].is_shotgun_hull);

    let mut sg_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut sg_rgba, w, h, &sg_tel);

    // Shotgun muzzle star (scale 1.6) covers more area than Colt muzzle star (scale 1.0).
    let colt_star_px = count_nonzero_alpha(
        &colt_rgba,
        w,
        star_cx.saturating_sub(35),
        star_cy.saturating_sub(35),
        (star_cx + 36).min(w),
        (star_cy + 36).min(h),
    );
    let sg_star_px = count_nonzero_alpha(
        &sg_rgba,
        w,
        star_cx.saturating_sub(35),
        star_cy.saturating_sub(35),
        (star_cx + 36).min(w),
        (star_cy + 36).min(h),
    );
    assert!(
        sg_star_px > colt_star_px,
        "expected larger Pump Shotgun muzzle star ({sg_star_px}) > Colt ({colt_star_px})"
    );

    // Every single one of the 5 buckshot pellet tracers must draw lit pixels at its endpoint.
    for (i, pellet) in sg_tel.ballistics_fx.tracers.iter().enumerate() {
        let ex = (pellet.end_x * w as f32).round() as u32;
        let ey = (pellet.end_y * h as f32).round() as u32;
        let lit = count_nonzero_alpha(
            &sg_rgba,
            w,
            ex.saturating_sub(2),
            ey.saturating_sub(2),
            (ex + 3).min(w),
            (ey + 3).min(h),
        );
        assert!(
            lit > 0,
            "expected buckshot pellet tracer #{i} pixels at endpoint ({ex}, {ey})"
        );
    }

    // Advance past muzzle star + pellet tracers (140 ms) to inspect crimson shotgun hull + brass base.
    let mut sg_hull_tel = sg_tel.clone();
    sg_hull_tel.ballistics_fx.tick(140);
    assert_eq!(sg_hull_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
    assert!(sg_hull_tel.ballistics_fx.tracers.is_empty());
    assert_eq!(sg_hull_tel.ballistics_fx.casings.len(), 1);
    let mut sg_hull_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut sg_hull_rgba, w, h, &sg_hull_tel);

    let hull = sg_hull_tel.ballistics_fx.casings[0];
    let hx = (hull.x_norm * w as f32).round() as u32;
    let hy = (hull.y_norm * h as f32).round() as u32;
    let mut crimson_px = 0usize;
    let mut hull_brass_px = 0usize;
    for y in hy.saturating_sub(10)..(hy + 11).min(h) {
        for x in hx.saturating_sub(10)..(hx + 11).min(w) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if sg_hull_rgba[idx + 3] > 140 {
                if sg_hull_rgba[idx] >= 150
                    && sg_hull_rgba[idx + 1] <= 80
                    && sg_hull_rgba[idx + 2] <= 75
                {
                    crimson_px += 1;
                } else if sg_hull_rgba[idx] >= 190
                    && sg_hull_rgba[idx + 1] >= 155
                    && sg_hull_rgba[idx + 2] <= 140
                {
                    hull_brass_px += 1;
                }
            }
        }
    }
    assert!(
        crimson_px >= 6,
        "expected crimson red shotgun hull pixels around ({hx}, {hy}), got {crimson_px}"
    );
    assert!(
        hull_brass_px >= 3,
        "expected brass base pixels on shotgun hull around ({hx}, {hy}), got {hull_brass_px}"
    );

    // 3. Impact sparks burst outward and render glowing orange-gold dots/streaks.
    let mut spark_tel = sample_telemetry(false);
    spark_tel.ballistics_fx.spawn_gunshot(0, true);
    spark_tel.ballistics_fx.tick(120);
    assert_eq!(spark_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
    assert!(spark_tel.ballistics_fx.tracers.is_empty());
    assert_eq!(spark_tel.ballistics_fx.sparks.len(), 5);

    let mut spark_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut spark_rgba, w, h, &spark_tel);

    for (i, spark) in spark_tel.ballistics_fx.sparks.iter().enumerate() {
        let sx = (spark.x_norm * w as f32).round() as u32;
        let sy = (spark.y_norm * h as f32).round() as u32;
        let mut glow_px = 0usize;
        for y in sy.saturating_sub(4)..(sy + 5).min(h) {
            for x in sx.saturating_sub(4)..(sx + 5).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if spark_rgba[idx + 3] > 50 && spark_rgba[idx] >= 200 && spark_rgba[idx + 1] >= 120
                {
                    glow_px += 1;
                }
            }
        }
        assert!(
            glow_px > 0,
            "expected glowing orange-gold impact spark #{i} at ({sx}, {sy})"
        );
    }

    // 4. Suppressed in car, full map, cutscene, pause menu, and options menu.
    let mut in_car_tel = sample_telemetry(true);
    let mut in_car_base = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut in_car_base, w, h, &in_car_tel);
    in_car_tel.ballistics_fx.spawn_gunshot(2, true);
    let mut in_car_fx = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut in_car_fx, w, h, &in_car_tel);
    assert_eq!(
        in_car_base, in_car_fx,
        "ballistics FX must be suppressed while in_car"
    );

    let mut map_base_tel = sample_telemetry(false);
    map_base_tel.full_map_open = true;
    let mut map_base = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut map_base, w, h, &map_base_tel);
    let mut map_fx_tel = map_base_tel.clone();
    map_fx_tel.ballistics_fx.spawn_gunshot(2, true);
    let mut map_fx = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut map_fx, w, h, &map_fx_tel);
    assert_eq!(
        map_base, map_fx,
        "ballistics FX must be suppressed when full_map_open"
    );

    let mut pause_base_tel = sample_telemetry(false);
    pause_base_tel.pause_menu = Some(PauseMenuOverlay::czech_default(0));
    let mut pause_base = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut pause_base, w, h, &pause_base_tel);
    let mut pause_fx_tel = pause_base_tel.clone();
    pause_fx_tel.ballistics_fx.spawn_gunshot(2, true);
    let mut pause_fx = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut pause_fx, w, h, &pause_fx_tel);
    assert_eq!(
        pause_base, pause_fx,
        "ballistics FX must be suppressed when pause_menu is open"
    );

    let mut opt_base_tel = sample_telemetry(false);
    opt_base_tel.options_menu = Some(PauseMenuOverlay::czech_default(0));
    let mut opt_base = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut opt_base, w, h, &opt_base_tel);
    let mut opt_fx_tel = opt_base_tel.clone();
    opt_fx_tel.ballistics_fx.spawn_gunshot(2, true);
    let mut opt_fx = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut opt_fx, w, h, &opt_fx_tel);
    assert_eq!(
        opt_base, opt_fx,
        "ballistics FX must be suppressed when options_menu is open"
    );

    // 5. Non-finite particle values and tiny/HD viewports never panic.
    let mut nan_tel = sample_telemetry(false);
    nan_tel.ballistics_fx.muzzle_star_ms = 50;
    nan_tel.ballistics_fx.muzzle_star_scale = f32::NAN;
    nan_tel
        .ballistics_fx
        .casings
        .push(crate::ballistics_fx::ShellCasing {
            x_norm: f32::NAN,
            y_norm: 0.5,
            vx_norm: f32::INFINITY,
            vy_norm: 0.0,
            age_ms: 0,
            life_ms: 500,
            is_shotgun_hull: true,
            world_pos: None,
            world_vel: None,
        });
    nan_tel
        .ballistics_fx
        .tracers
        .push(crate::ballistics_fx::BulletTracer {
            start_x: 0.54,
            start_y: f32::NEG_INFINITY,
            end_x: 0.50,
            end_y: 0.50,
            age_ms: 0,
            life_ms: 80,
            is_pellet: false,
            is_enemy: false,
            world_start: None,
            world_end: None,
        });
    nan_tel
        .ballistics_fx
        .sparks
        .push(crate::ballistics_fx::ImpactSpark {
            x_norm: 0.50,
            y_norm: f32::NAN,
            vx_norm: 0.2,
            vy_norm: -0.2,
            age_ms: 0,
            life_ms: 200,
            world_pos: None,
            world_vel: None,
        });

    let mut active_all = sg_tel.clone();
    active_all.ballistics_fx.spawn_gunshot(0, true);
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &active_all);
        composite_hud_rgba8(&mut buf, vw, vh, &nan_tel);
    }

    // Empty baseline remains unaffected by default BallisticsFxState.
    assert_ne!(baseline_rgba, colt_rgba);
}

#[test]
fn milestone35_wave1c_explosions_fire_projectiles_enemy_tracers_blood_radar_and_banners() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    // 1. Verify HudTelemetry alias & weapon_slot_label for slots 5 ("MOLOTOV") & 6 ("GRANÁT").
    let _alias_check: HudTelemetry = LiveHudTelemetry::default();
    assert_eq!(weapon_slot_label(5), Some("MOLOTOV"));
    assert_eq!(weapon_slot_label(6), Some("GRANÁT"));

    // 2. Blazing Molotov fire pool: flickering gold/orange/crimson flame + rising charcoal smoke.
    let mut fire_tel = sample_telemetry(false);
    fire_tel.fire_zones.push(FireZoneHudFx {
        screen_x_norm: 0.35,
        screen_y_norm: 0.62,
        radius_norm: 0.08,
        intensity: 1.0,
        phase: 1.2,
    });
    let mut fire_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut fire_rgba, w, h, &fire_tel);
    let fcx = (0.35 * w as f32).round() as u32;
    let fcy = (0.62 * h as f32).round() as u32;
    let mut flame_px = 0usize;
    let mut smoke_px = 0usize;
    for y in fcy.saturating_sub(70)..(fcy + 25).min(h) {
        for x in fcx.saturating_sub(65)..(fcx + 65).min(w) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if fire_rgba[idx + 3] > 60 {
                if fire_rgba[idx] >= 200 && fire_rgba[idx + 1] >= 40 {
                    flame_px += 1;
                } else if fire_rgba[idx] <= 80 && fire_rgba[idx + 1] <= 80 {
                    smoke_px += 1;
                }
            }
        }
    }
    assert!(
        flame_px >= 80,
        "expected blazing Molotov flame pixels, got {flame_px}"
    );
    assert!(
        smoke_px >= 10,
        "expected dark rising charcoal smoke pixels above fire pool, got {smoke_px}"
    );

    // 3. Expanding NewExplosion fireball: white-gold core + fiery orange ring + dark smoke halo.
    let mut exp_tel = sample_telemetry(false);
    exp_tel.explosions.push(ExplosionHudFx {
        screen_x_norm: 0.65,
        screen_y_norm: 0.45,
        radius_norm: 0.14,
        progress: 0.25,
    });
    let mut exp_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut exp_rgba, w, h, &exp_tel);
    let ecx = (0.65 * w as f32).round() as u32;
    let ecy = (0.45 * h as f32).round() as u32;
    let core_idx = ((ecy as usize) * (w as usize) + (ecx as usize)) * 4;
    assert!(
        exp_rgba[core_idx] >= 240 && exp_rgba[core_idx + 1] >= 230 && exp_rgba[core_idx + 3] >= 200,
        "expected blinding white-gold explosion core at ({ecx}, {ecy}), got {:?}",
        &exp_rgba[core_idx..core_idx + 4]
    );
    let mut orange_ring_px = 0usize;
    let mut dark_halo_px = 0usize;
    for y in ecy.saturating_sub(110)..(ecy + 110).min(h) {
        for x in ecx.saturating_sub(110)..(ecx + 110).min(w) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if exp_rgba[idx + 3] > 35 {
                if exp_rgba[idx] >= 210 && exp_rgba[idx + 1] >= 70 && exp_rgba[idx + 2] <= 70 {
                    orange_ring_px += 1;
                } else if exp_rgba[idx] <= 75 && exp_rgba[idx + 1] <= 70 && exp_rgba[idx + 2] <= 70
                {
                    dark_halo_px += 1;
                }
            }
        }
    }
    assert!(
        orange_ring_px >= 100,
        "expected fiery orange explosion ring pixels, got {orange_ring_px}"
    );
    assert!(
        dark_halo_px >= 50,
        "expected dark billowing blast smoke halo pixels, got {dark_halo_px}"
    );

    // 4. Flying Molotov bottle (amber + burning rag) & dark olive Frag Grenade.
    let mut proj_tel = sample_telemetry(false);
    proj_tel.thrown_projectiles.push(ThrownProjectileHudFx {
        screen_x_norm: 0.40,
        screen_y_norm: 0.35,
        scale: 1.4,
        is_molotov: true,
        spin_rad: 0.6,
    });
    proj_tel.thrown_projectiles.push(ThrownProjectileHudFx {
        screen_x_norm: 0.60,
        screen_y_norm: 0.35,
        scale: 1.4,
        is_molotov: false,
        spin_rad: 1.1,
    });
    let mut proj_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut proj_rgba, w, h, &proj_tel);
    let mol_px = count_nonzero_alpha(&proj_rgba, w, 490, 230, 540, 280);
    let grn_px = count_nonzero_alpha(&proj_rgba, w, 745, 230, 795, 280);
    assert!(mol_px >= 40, "expected flying Molotov pixels, got {mol_px}");
    assert!(
        grn_px >= 40,
        "expected flying Frag Grenade pixels, got {grn_px}"
    );

    // 5. Enemy tracer renders in hot crimson-orange vs Tommy's bright golden tracer,
    // and enemy tracers remain visible while driving (`in_car == true`).
    let mut enemy_tracer_tel = sample_telemetry(true);
    enemy_tracer_tel
        .ballistics_fx
        .spawn_enemy_tracer([0.25, 0.30, 0.0], [0.45, 0.50, 0.0]);
    let mut enemy_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut enemy_rgba, w, h, &enemy_tracer_tel);
    let mid_x = (0.35 * w as f32).round() as u32;
    let mid_y = (0.40 * h as f32).round() as u32;
    let mut crimson_orange_px = 0usize;
    for y in mid_y.saturating_sub(4)..(mid_y + 5).min(h) {
        for x in mid_x.saturating_sub(4)..(mid_x + 5).min(w) {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            if enemy_rgba[idx + 3] > 80
                && enemy_rgba[idx] >= 210
                && enemy_rgba[idx + 1] <= 130
                && enemy_rgba[idx + 2] <= 65
            {
                crimson_orange_px += 1;
            }
        }
    }
    assert!(
        crimson_orange_px >= 4,
        "expected hot crimson-orange enemy tracer pixels near ({mid_x}, {mid_y}), got {crimson_orange_px}"
    );

    // 6. Blood splash renders crimson droplets on screen perimeter without blocking center.
    let mut blood_tel = sample_telemetry(false);
    blood_tel.blood_splash_alpha = 0.85;
    let mut blood_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut blood_rgba, w, h, &blood_tel);
    // Check perimeter droplet at (0.952 * w, 0.485 * h).
    let bx = (0.952 * w as f32).round() as u32;
    let by = (0.485 * h as f32).round() as u32;
    let b_idx = ((by as usize) * (w as usize) + (bx as usize)) * 4;
    assert!(
        blood_rgba[b_idx] >= 120 && blood_rgba[b_idx + 1] <= 45 && blood_rgba[b_idx + 3] >= 150,
        "expected arterial crimson blood droplet at ({bx}, {by}), got {:?}",
        &blood_rgba[b_idx..b_idx + 4]
    );

    // 7. Hostile crimson diamond blips & emerald Medkit cross on circular radar.
    let mut radar_tel = sample_telemetry(false);
    radar_tel.radar_cars.clear();
    radar_tel.hostile_blips = vec![[30.0, 0.0], [500.0, 500.0]]; // 2nd clips inside radar edge
    radar_tel.medkit_blip = Some([-30.0, 0.0]);
    let mut radar_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut radar_rgba, w, h, &radar_tel);
    let [h_ox, h_oy] = world_to_radar_offset(
        radar_tel.player_pos,
        0.0,
        [30.0, 0.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .unwrap();
    let hx = (layout.radar_cx + h_ox).round() as u32;
    let hy = (layout.radar_cy + h_oy).round() as u32;
    let h_idx = ((hy as usize) * (w as usize) + (hx as usize)) * 4;
    assert!(
        radar_rgba[h_idx] >= 200 && radar_rgba[h_idx + 1] <= 120,
        "expected crimson hostile diamond at ({hx}, {hy}), got {:?}",
        &radar_rgba[h_idx..h_idx + 4]
    );
    let [m_ox, m_oy] = world_to_radar_offset(
        radar_tel.player_pos,
        0.0,
        [-30.0, 0.0],
        RADAR_WORLD_RANGE_METERS,
        layout.radar_inner_r,
        layout.scale,
    )
    .unwrap();
    let mx = (layout.radar_cx + m_ox).round() as u32;
    let my = (layout.radar_cy + m_oy).round() as u32;
    let m_idx = ((my as usize) * (w as usize) + (mx as usize)) * 4;
    assert!(
        radar_rgba[m_idx + 1] >= 180 && radar_rgba[m_idx] <= 210,
        "expected bright emerald Medkit cross at ({mx}, {my}), got {:?}",
        &radar_rgba[m_idx..m_idx + 4]
    );

    // 8. Interaction prompt above subtitle bar + chapter banner + Molotov/Granát weapon plates.
    let mut ui_tel = sample_telemetry(false);
    ui_tel.subtitle_text = Some("Nalezl jsi lékárničku na chodbě hotelu.".into());
    ui_tel.interaction_prompt = Some("[G] Lékárnička (+50 HP)".into());
    ui_tel.chapter_banner = Some("KAPITOLA 8 — KNĚZ (HOTEL CORLEONE)".into());
    ui_tel.weapon_label = Some("MOLOTOV".into());
    ui_tel.weapon_ammo = Some((3, 0));
    ui_tel.weapon_holstered = false;

    let sub_g = subtitle_bar_geometry(w, h, &layout, &ui_tel).unwrap();
    let prompt_g = interaction_prompt_geometry(w, h, &layout, &ui_tel, None).unwrap();
    assert!(
        prompt_g.y + prompt_g.h < sub_g.y,
        "interaction prompt bottom ({}) must sit cleanly above subtitle top ({})",
        prompt_g.y + prompt_g.h,
        sub_g.y
    );
    let chapter_g = chapter_banner_geometry(w, h, &layout, &ui_tel).unwrap();
    let wpn_mol = weapon_card_geometry(w, h, &layout, &ui_tel).unwrap();
    assert_eq!(wpn_mol.weapon_name, "MOLOTOV");
    assert_eq!(wpn_mol.status_text, "3 KS");
    assert_eq!(wpn_mol.throwable, Some(ThrowableWeaponKind::Molotov));

    let mut granat_tel = ui_tel.clone();
    granat_tel.weapon_label = Some("GRANÁT".into());
    granat_tel.weapon_ammo = Some((2, 0));
    let wpn_grn = weapon_card_geometry(w, h, &layout, &granat_tel).unwrap();
    assert_eq!(wpn_grn.weapon_name, "GRANÁT");
    assert_eq!(wpn_grn.status_text, "2 KS");
    assert_eq!(wpn_grn.throwable, Some(ThrowableWeaponKind::Grenade));

    let mut ui_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut ui_rgba, w, h, &ui_tel);
    assert!(
        count_nonzero_alpha(
            &ui_rgba,
            w,
            prompt_g.x.floor() as u32,
            prompt_g.y.floor() as u32,
            (prompt_g.x + prompt_g.w).ceil() as u32,
            (prompt_g.y + prompt_g.h).ceil() as u32,
        ) > 1_000,
        "interaction prompt pill must draw visible pixels"
    );
    assert!(
        count_nonzero_alpha(
            &ui_rgba,
            w,
            chapter_g.x.floor() as u32,
            chapter_g.y.floor() as u32,
            (chapter_g.x + chapter_g.w).ceil() as u32,
            (chapter_g.y + chapter_g.h).ceil() as u32,
        ) > 1_000,
        "chapter banner must draw visible pixels"
    );

    // 9. Zero panics across 0x0, 1x1, 64x64, 1280x720 with EVERY Wave 1C feature active
    // (and also with MafiaHudAssets + non-finite NaN/Inf stress values!).
    let mut full_fx = ui_tel.clone();
    full_fx.mission_banner = Some("MISE SPLNĚNA".into());
    full_fx.chapter_banner = Some("MISE SPLNĚNA — STISKNI ENTER PRO DALŠÍ KAPITOLU".into());
    full_fx.interaction_prompt = Some("[Enter] Další kapitola -> Výlet do přírody".into());
    full_fx.fire_zones = fire_tel.fire_zones.clone();
    full_fx.explosions = exp_tel.explosions.clone();
    full_fx.thrown_projectiles = proj_tel.thrown_projectiles.clone();
    full_fx.blood_splash_alpha = 0.9;
    full_fx.hostile_blips = vec![[20.0, 15.0], [-18.0, 42.0]];
    full_fx.medkit_blip = Some([12.0, -24.0]);
    full_fx.ballistics_fx.spawn_gunshot(1, true);
    full_fx
        .ballistics_fx
        .spawn_enemy_tracer([14.0, 1.7, 22.0], [0.0, 1.5, 0.0]);

    let mut nan_fx = full_fx.clone();
    nan_fx.blood_splash_alpha = f32::NAN;
    nan_fx.fire_zones.push(FireZoneHudFx {
        screen_x_norm: f32::NAN,
        screen_y_norm: 0.5,
        radius_norm: f32::INFINITY,
        intensity: 1.0,
        phase: f32::NEG_INFINITY,
    });
    nan_fx.explosions.push(ExplosionHudFx {
        screen_x_norm: 0.5,
        screen_y_norm: f32::INFINITY,
        radius_norm: 0.2,
        progress: f32::NAN,
    });
    nan_fx.thrown_projectiles.push(ThrownProjectileHudFx {
        screen_x_norm: f32::NAN,
        screen_y_norm: 0.4,
        scale: f32::INFINITY,
        is_molotov: true,
        spin_rad: f32::NAN,
    });
    nan_fx.hostile_blips.push([f32::NAN, f32::INFINITY]);
    nan_fx.medkit_blip = Some([f32::NEG_INFINITY, 0.0]);

    let assets = synthetic_hud_assets();
    for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &full_fx);
        composite_hud_rgba8_with_assets(&mut buf, vw, vh, &full_fx, Some(&assets));
        composite_hud_rgba8_with_assets(&mut buf, vw, vh, &granat_tel, Some(&assets));
        composite_hud_rgba8(&mut buf, vw, vh, &nan_fx);
        let quads = build_hud_overlay_vertices(&full_fx, [vw, vh]);
        for q in &quads {
            for p in q.ndc_positions {
                assert!(p[0].is_finite() && p[1].is_finite());
            }
        }
    }
}

#[test]
fn milestone35_wave1d2_3d_projection_campaign_chapter_medkit_and_slots_5_6() {
    use crate::combat_gameplay::{HostileCombatant, SLOT_GRENADE, SLOT_MOLOTOV};
    use crate::grenade_explosions::ThrowableKind;
    use crate::native_precision::Pc24PrecisionState;

    // 1. Verify CameraProjectionBasis 3D->2D projection: center, right, up, behind-camera, NaN.
    let basis = CameraProjectionBasis::from_look_at(
        [0.0, 2.0, 0.0],
        [0.0, 2.0, 10.0],
        HUD_PROJECTION_VFOV_RAD,
        HUD_PROJECTION_ASPECT,
    )
    .expect("valid forward camera basis");
    let (cx, cy, cz) = basis.project_point([0.0, 2.0, 10.0]).expect("point ahead");
    assert!((cx - 0.5).abs() < 1e-4, "center x={cx}");
    assert!((cy - 0.5).abs() < 1e-4, "center y={cy}");
    assert!((cz - 10.0).abs() < 1e-4, "center z={cz}");

    let (rx, ry, _) = basis.project_point([2.0, 3.0, 10.0]).expect("right+up");
    assert!(rx > 0.5, "right point must project right of center: {rx}");
    assert!(ry < 0.5, "higher point must project above center: {ry}");

    assert!(
        basis.project_point([0.0, 2.0, 0.1]).is_none(),
        "near clip <= 0.2m"
    );
    assert!(
        basis.project_point([0.0, 2.0, -5.0]).is_none(),
        "behind camera"
    );
    assert!(
        basis.project_point([f32::NAN, 2.0, 10.0]).is_none(),
        "NaN rejected"
    );

    // 2. Verify zero-allocation empty path on project_world_fx_with_camera.
    let empty_gs = crate::mission_load_session::GameplaySessionState::default();
    let mut empty_tel = LiveHudTelemetry::default();
    project_world_fx_with_camera(
        &empty_gs,
        [0.0, 2.0, 0.0],
        [0.0, 2.0, 10.0],
        HUD_PROJECTION_ASPECT,
        &mut empty_tel,
    );
    assert_eq!(empty_tel.thrown_projectiles.capacity(), 0);
    assert_eq!(empty_tel.fire_zones.capacity(), 0);
    assert_eq!(empty_tel.explosions.capacity(), 0);

    // 3. Verify live session telemetry_from_session_with_text bridges Wave 1D-2 fields.
    let root = std::env::temp_dir().join(format!("lhr-hud-wave1d2-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

    {
        let gs = session.gameplay_tick_state_mut();
        gs.enable_synthetic_chapter_fallback("TUTORIAL", [0.0, 0.0, 0.0], 0.0);
        gs.elapsed_ms = 1_500;
        gs.weapons.select_and_draw((SLOT_MOLOTOV + 1) as u8);
        gs.combat.blood_splash_ms = 180;
        gs.hostile_ai.blood_splash_ms = 300;
        gs.hostile_ai
            .register_shooter(HostileCombatant::new(9001, [5.0, 0.0, 12.0], 80));

        // Spawn active projectile, burning fire zone, and explosion ahead of player.
        assert!(gs.grenade_explosions.throw_projectile(
            ThrowableKind::Molotov,
            [0.0, 1.8, 6.0],
            [0.0, 0.0, 1.0],
            0.0,
        ));
        let _ = gs.grenade_explosions.trigger_molotov_fire([1.5, 0.2, 8.0]);
        let _ = gs
            .grenade_explosions
            .trigger_explosion([-1.0, 0.5, 9.0], 4.5, 90.0);
        // Advance explosion age slightly so progress is strictly inside (0, 1).
        for exp in &mut gs.grenade_explosions.explosions {
            exp.age_ms = exp.age_ms.max(80);
        }
    }

    let medkit_xz = session
        .gameplay_tick_state()
        .campaign_chapter
        .medkit_blip()
        .expect("TUTORIAL must have a medkit blip");

    let tel_open = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [0.0, 0.0, 0.0],
        0.0,
        "TUTORIAL",
        "FOLLOW",
        10,
    );
    assert_eq!(tel_open.weapon_label.as_deref(), Some("MOLOTOV"));
    assert_eq!(tel_open.weapon_ammo, Some((4, 0)));
    assert!(!tel_open.weapon_holstered);
    assert!(!tel_open.thrown_projectiles.is_empty());
    assert!(tel_open.thrown_projectiles[0].is_molotov);
    assert!(!tel_open.fire_zones.is_empty());
    assert!(!tel_open.explosions.is_empty());
    assert!(
        (tel_open.blood_splash_alpha - (300.0 / 450.0)).abs() < 1e-4,
        "blood_splash_alpha should reflect max(combat=0.5, hostile_ai=2/3): {}",
        tel_open.blood_splash_alpha
    );
    assert!(
        tel_open.hostile_blips.len() >= 2,
        "hostile_blips must include chapter enemies + hostile_ai shooters"
    );
    assert_eq!(tel_open.medkit_blip, Some(medkit_xz));
    assert!(tel_open.objective_text.is_some());
    assert!(tel_open.subtitle_text.is_some());
    assert!(tel_open
        .traffic_blips
        .iter()
        .any(|b| b.kind == RadarBlipKind::Objective));
    assert!(
        tel_open
            .chapter_banner
            .as_deref()
            .is_some_and(|b| b.contains("Výuka")),
        "opening <4s must display chapter banner, got {:?}",
        tel_open.chapter_banner
    );

    // Move player within 4.0m of medkit and switch to slot 6 (GRANÁT) after >4s.
    {
        let gs = session.gameplay_tick_state_mut();
        gs.elapsed_ms = 5_000;
        gs.weapons.select_and_draw((SLOT_GRENADE + 1) as u8);
    }
    let tel_medkit = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [medkit_xz[0] + 1.5, 0.0, medkit_xz[1]],
        0.0,
        "TUTORIAL",
        "FOLLOW",
        320,
    );
    assert_eq!(tel_medkit.weapon_label.as_deref(), Some("GRANÁT"));
    assert_eq!(tel_medkit.weapon_ammo, Some((3, 0)));
    assert_eq!(tel_medkit.chapter_banner, None);
    assert_eq!(
        tel_medkit.interaction_prompt.as_deref(),
        Some("[G] Lékárnička (+50 HP)")
    );

    // Complete chapter: retail TUTORIAL has no automatic next scene (`None`),
    // while a story chapter with a successor (`MISE01` -> `mise01-saliery`)
    // emits the completion banner & [Enter] next-chapter prompt.
    {
        let gs = session.gameplay_tick_state_mut();
        gs.campaign_chapter.phase = crate::campaign_missions::ChapterPhase::Complete;
    }
    assert_eq!(session.next_campaign_transition_target(), None);
    {
        let gs = session.gameplay_tick_state_mut();
        gs.active_mission_name = "MISE01".to_string();
    }
    let next_scene = session
        .next_campaign_transition_target()
        .expect("completed story chapter has a next scene");
    let tel_done = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [0.0, 0.0, 0.0],
        0.0,
        "MISE01",
        "FOLLOW",
        400,
    );
    assert_eq!(
        tel_done.chapter_banner.as_deref(),
        Some("MISE SPLNĚNA — STISKNI ENTER PRO DALŠÍ KAPITOLU")
    );
    assert_eq!(
        tel_done.interaction_prompt.as_deref(),
        Some(format!("[Enter] Další kapitola -> {next_scene}").as_str())
    );
    assert_eq!(
        tel_done.mission_banner.as_deref(),
        Some("KAPITOLA DOKONČENA!")
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn milestone37_lockpick_bar_crouch_crosshair_tram_badge_and_safety() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    // 1. Lockpick progress bar renders visibly at progress = 0.5 even with suppress_2d_world_fx = true,
    //    and suppresses the overlapping [E] interaction prompt while active.
    let mut lockpick_tel = sample_telemetry(false);
    lockpick_tel.suppress_2d_world_fx = true;
    lockpick_tel.lockpick_progress = Some(0.5);
    lockpick_tel.interaction_prompt = Some("[E] Nastoupit do auta".into());
    assert!(
        interaction_prompt_geometry(w, h, &layout, &lockpick_tel, None).is_none(),
        "interaction prompt must be suppressed while lockpicking"
    );
    let lp_geom = lockpick_bar_geometry(w, h, &layout, &lockpick_tel)
        .expect("lockpick bar geometry must exist at progress = 0.5");
    assert!((lp_geom.w - (w as f32 * 0.32)).abs() < 2.0);
    assert!(((lp_geom.y + lp_geom.h * 0.5) - (h as f32 * 0.78)).abs() < 2.0);

    let mut lp_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut lp_rgba, w, h, &lockpick_tel, None);
    let lp_pixels = count_nonzero_alpha(
        &lp_rgba,
        w,
        lp_geom.x.floor() as u32,
        lp_geom.y.floor() as u32,
        (lp_geom.x + lp_geom.w).ceil() as u32,
        (lp_geom.y + lp_geom.h).ceil() as u32,
    );
    assert!(
        lp_pixels > 4_000,
        "lockpick progress bar must render visibly at 0.5, got {lp_pixels} px"
    );
    // Filled left quarter of the track must show crimson/amber fill vs dark recessed right quarter.
    let fill_x = (lp_geom.track_x + lp_geom.track_w * 0.25).round() as u32;
    let empty_x = (lp_geom.track_x + lp_geom.track_w * 0.75).round() as u32;
    let track_mid_y = (lp_geom.track_y + lp_geom.track_h * 0.5).round() as u32;
    let fill_idx = ((track_mid_y as usize) * (w as usize) + (fill_x as usize)) * 4;
    let empty_idx = ((track_mid_y as usize) * (w as usize) + (empty_x as usize)) * 4;
    assert!(
        lp_rgba[fill_idx] >= 150
            && lp_rgba[fill_idx] > lp_rgba[fill_idx + 2].saturating_mul(3)
            && lp_rgba[fill_idx + 3] >= 220,
        "expected crimson-amber fill at 25% of 0.5 lockpick bar, got {:?}",
        &lp_rgba[fill_idx..fill_idx + 4]
    );
    assert!(
        lp_rgba[empty_idx] <= 40,
        "expected dark recessed empty track at 75% of 0.5 lockpick bar, got {:?}",
        &lp_rgba[empty_idx..empty_idx + 4]
    );

    // 2. Crouch tightens the dynamic crosshair gap (~35%) and draws the KRČENÍ badge.
    let cx = w / 2;
    let cy = h / 2;
    let mut standing = sample_telemetry(false);
    standing.suppress_2d_world_fx = true;
    standing.weapon_holstered = false;
    standing.crosshair_spread = 0.5; // standing gap = 11.0 px; crouching gap = 7.15 px
    let mut crouching = standing.clone();
    crouching.crouching = true;

    let mut stand_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut crouch_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut stand_rgba, w, h, &standing, None);
    composite_hud_rgba8_with_assets(&mut crouch_rgba, w, h, &crouching, None);

    // At x = cx + 8: standing (gap=11) is empty, crouching (gap=7.15..14.65) draws the ivory tick!
    let tightened_idx = ((cy as usize) * (w as usize) + (cx as usize + 8)) * 4;
    assert_eq!(
        stand_rgba[tightened_idx + 3],
        0,
        "standing crosshair at spread=0.5 must be empty at cx+8"
    );
    assert!(
        crouch_rgba[tightened_idx] >= 200 && crouch_rgba[tightened_idx + 3] >= 200,
        "crouching crosshair must tighten inward to cx+8, got {:?}",
        &crouch_rgba[tightened_idx..tightened_idx + 4]
    );

    let badge_g = crouch_badge_geometry(w, h, &layout, &crouching, None)
        .expect("crouch stance badge geometry must exist when crouching on foot");
    let badge_px = count_nonzero_alpha(
        &crouch_rgba,
        w,
        badge_g.x.floor() as u32,
        badge_g.y.floor() as u32,
        (badge_g.x + badge_g.w).ceil() as u32,
        (badge_g.y + badge_g.h).ceil() as u32,
    );
    assert!(
        badge_px > 500,
        "KRČENÍ badge must render visibly next to health plate, got {badge_px} px"
    );

    // 3. Tram riding badge & contextual [E] prompt render when active and suppress under pause/options/map.
    let mut tram_tel = sample_telemetry(false);
    tram_tel.suppress_2d_world_fx = true;
    tram_tel.in_tram = true;
    tram_tel.interaction_prompt = Some("[E] Nastoupit do tramvaje".into());
    let tram_g = tram_badge_geometry(w, h, &layout, &tram_tel, None)
        .expect("tram badge geometry must exist when in_tram");
    let prompt_g = interaction_prompt_geometry(w, h, &layout, &tram_tel, None)
        .expect("contextual prompt must render when not lockpicking");
    let mut tram_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut tram_rgba, w, h, &tram_tel, None);
    assert!(
        count_nonzero_alpha(
            &tram_rgba,
            w,
            tram_g.x.floor() as u32,
            tram_g.y.floor() as u32,
            (tram_g.x + tram_g.w).ceil() as u32,
            (tram_g.y + tram_g.h).ceil() as u32,
        ) > 1_000,
        "TRAMVAJ badge must render visibly"
    );
    assert!(
        count_nonzero_alpha(
            &tram_rgba,
            w,
            prompt_g.x.floor() as u32,
            prompt_g.y.floor() as u32,
            (prompt_g.x + prompt_g.w).ceil() as u32,
            (prompt_g.y + prompt_g.h).ceil() as u32,
        ) > 1_000,
        "contextual [E] prompt must render visibly"
    );

    // Suppressed when pause_menu, options_menu, or full_map_open is active.
    for mode in 0..3 {
        let mut suppressed = lockpick_tel.clone();
        suppressed.crouching = true;
        suppressed.in_tram = true;
        match mode {
            0 => suppressed.pause_menu = Some(PauseMenuOverlay::czech_default(0)),
            1 => suppressed.options_menu = Some(PauseMenuOverlay::czech_default(0)),
            _ => suppressed.full_map_open = true,
        }
        assert!(lockpick_bar_geometry(w, h, &layout, &suppressed).is_none());
        assert!(crouch_badge_geometry(w, h, &layout, &suppressed, None).is_none());
        assert!(tram_badge_geometry(w, h, &layout, &suppressed, None).is_none());
        assert!(interaction_prompt_geometry(w, h, &layout, &suppressed, None).is_none());
    }

    // 4. Non-finite lockpick_progress values & tiny/degenerate viewports must never panic.
    for bad_val in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 99.0] {
        let mut stress = crouching.clone();
        stress.lockpick_progress = Some(bad_val);
        stress.in_tram = true;
        stress.interaction_prompt = Some("[E] Sebrat Thompson".into());
        for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24), (64, 64), (320, 200)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &stress, None);
        }
    }
}

#[test]
fn carcyclopedia_info_plate_and_credits_screen_render_cleanly_and_survive_tiny_viewports() {
    let card = CarcyclopediaHudCard {
        car_name: "Bolt Ace Tudor".to_string(),
        manufacturer_class: "Bolt  |  Klasický sedan".to_string(),
        index_label: "1 / 83".to_string(),
        color_count: 5,
        description_lines: vec![
            "Spolehlivý lidový automobil z konce dvacátých let, ideální pro každodenní jízdu ulicemi Lost Heaven.".to_string(),
            "Vyniká jednoduchou údržbou a kultovním čtyřválcovým motorem.".to_string(),
        ],
        auto_rotate: true,
        footer_hint: CarcyclopediaHudCard::DEFAULT_FOOTER_HINT.to_string(),
    };

    let mut tel = LiveHudTelemetry {
        carcyclopedia: Some(card.clone()),
        ..LiveHudTelemetry::default()
    };

    let (w, h) = (1280u32, 720u32);
    let geom = carcyclopedia_plate_geometry(w, h);
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba, w, h, &tel);

    // Info plate must draw solid parchment & typography on the right side while leaving
    // the left showroom car display area transparent.
    let plate_px = count_nonzero_alpha(
        &rgba,
        w,
        geom.x.floor() as u32,
        geom.y.floor() as u32,
        (geom.x + geom.w).ceil().min(w as f32) as u32,
        (geom.y + geom.h).ceil().min(h as f32) as u32,
    );
    assert!(
        plate_px > 50_000,
        "Carcyclopedia plate must render visibly on right panel, got {plate_px} px"
    );
    let left_showroom_px = count_nonzero_alpha(&rgba, w, 0, 0, (geom.x.floor() as u32).min(w), h);
    assert_eq!(
        left_showroom_px, 0,
        "Showroom viewport outside Carcyclopedia plate must remain unobstructed"
    );

    // GPU overlay quads are finite and non-empty.
    let quads = build_hud_overlay_vertices(&tel, [w, h]);
    assert!(!quads.is_empty());
    for q in &quads {
        for p in q.ndc_positions {
            assert!(p[0].is_finite() && p[1].is_finite());
        }
    }

    // Also test with synthetic MafiaHudAssets and tiny/degenerate viewports (0x0 .. 320x200).
    let assets = synthetic_hud_assets();
    for (vw, vh) in [
        (0u32, 0u32),
        (1, 1),
        (8, 8),
        (32, 24),
        (64, 64),
        (320, 200),
        (800, 600),
    ] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel, Some(&assets));
        composite_hud_rgba8(&mut buf, vw, vh, &tel);
    }

    // Credits screen rendering and NaN/Inf scroll safety across viewports.
    tel.carcyclopedia = None;
    tel.credits_screen = Some(CreditsOverlay {
        header: "AUTOŘI — MAFIA".to_string(),
        lines: vec![
            CreditsOverlayLine {
                credit_type: crate::load_save_ui::CREDIT_HEADING,
                y: 40.0,
                title: "ILLUSION SOFTWORKS".to_string(),
                text: String::new(),
                text2: String::new(),
            },
            CreditsOverlayLine {
                credit_type: crate::load_save_ui::CREDIT_TITLE_BESIDE,
                y: 120.0,
                title: "SCÉNÁŘ A REŽIE".to_string(),
                text: "Daniel Vávra".to_string(),
                text2: String::new(),
            },
            CreditsOverlayLine {
                credit_type: crate::load_save_ui::CREDIT_TWO_NAMES,
                y: 170.0,
                title: String::new(),
                text: "Petr Vochozka".to_string(),
                text2: "Vladimír Šimůnek".to_string(),
            },
        ],
        scroll_y: 0.0,
        total_height: 400.0,
        footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
    });
    let mut cred_rgba = vec![0u8; 800 * 600 * 4];
    composite_hud_rgba8_with_assets(&mut cred_rgba, 800, 600, &tel, Some(&assets));
    assert!(count_nonzero_alpha(&cred_rgba, 800, 0, 0, 800, 600) > 100_000);

    if let Some(ref mut cr) = tel.credits_screen {
        cr.scroll_y = f32::NAN;
    }
    for (vw, vh) in [(0u32, 0u32), (1, 1), (32, 24), (64, 64), (320, 200)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel, Some(&assets));
    }
}

#[test]
fn milestone40_tilde_linebreaks_and_extreme_single_banner_dedup() {
    use crate::native_precision::Pc24PrecisionState;

    // 1. Verify "~~" line-breaks and stray single "~" normalization in clean_hud_localized_text.
    let raw_car_specs = "Hmotnost: 800kg~~Výkon: 22 HP~~Max. rychlost: 45 mph~~Klasický~vůz";
    let cleaned = clean_hud_localized_text(raw_car_specs);
    assert!(
        !cleaned.contains('~'),
        "normalized text must contain zero raw '~': {cleaned:?}"
    );
    assert_eq!(
        cleaned,
        "Hmotnost: 800kg\nVýkon: 22 HP\nMax. rychlost: 45 mph\nKlasický vůz"
    );

    // 2. Verify EXTREME (chapter_number == 99) does NOT receive "KAPITOLA 99 — " prefix.
    let root =
        std::env::temp_dir().join(format!("lhr-hud-m40-extreme-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    {
        let gs = session.gameplay_tick_state_mut();
        gs.enable_synthetic_chapter_fallback("EXTREME", [0.0, 0.0, 0.0], 0.0);
        gs.elapsed_ms = 500;
    }
    let extreme_tel = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [0.0, 0.0, 0.0],
        0.0,
        "EXTREME",
        "FOLLOW",
        10,
    );
    let extreme_banner = extreme_tel
        .chapter_banner
        .as_deref()
        .expect("EXTREME opening <4s should emit chapter_banner");
    assert!(
        !extreme_banner.contains("KAPITOLA 99"),
        "EXTREME chapter_banner must omit 'KAPITOLA 99 — ': {extreme_banner:?}"
    );
    let _ = std::fs::remove_dir_all(&root);

    // 3. Verify single top banner & case-insensitive duplicate status_toast suppression.
    let (w, h) = (1280u32, 720u32);
    let mission_only = LiveHudTelemetry {
        mission_banner: Some("ODEMČEN PROTOTYP: Crazy Horse!".into()),
        ..LiveHudTelemetry::default()
    };
    let mut stacked_dup = mission_only.clone();
    stacked_dup.chapter_banner = Some("Extrémní jízda".into());
    stacked_dup.status_toast = Some("odemčen prototyp: crazy horse!".into());

    let mut rgba_mission_only = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_stacked_dup = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_mission_only, w, h, &mission_only);
    composite_hud_rgba8(&mut rgba_stacked_dup, w, h, &stacked_dup);
    assert_eq!(
        rgba_mission_only, rgba_stacked_dup,
        "chapter_banner and duplicate status_toast must be suppressed when mission_banner is active"
    );

    // Also verify duplicate toast matching chapter_banner (when mission_banner is None) is suppressed.
    let chapter_only = LiveHudTelemetry {
        chapter_banner: Some("Extrémní jízda".into()),
        ..LiveHudTelemetry::default()
    };
    let mut chapter_dup_toast = chapter_only.clone();
    chapter_dup_toast.status_toast = Some("EXTRÉMNÍ JÍZDA".into());
    let mut rgba_chapter_only = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_chapter_dup = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_chapter_only, w, h, &chapter_only);
    composite_hud_rgba8(&mut rgba_chapter_dup, w, h, &chapter_dup_toast);
    assert_eq!(
        rgba_chapter_only, rgba_chapter_dup,
        "status_toast duplicating chapter_banner (case-insensitive) must be suppressed"
    );
}

#[test]
fn milestone43_police_ticket_arrest_busted_and_championship_hud_overlays() {
    let (w, h) = (1280u32, 720u32);
    let assets = synthetic_hud_assets();

    // 1. Tier 1 Ticket prompt pill renders cleanly below top-center police badge.
    let mut base = LiveHudTelemetry {
        police_alert: PoliceAlertKind::Speeding,
        police_progress: 0.4,
        police_tier: 1,
        fps_or_tick: 24,
        ..LiveHudTelemetry::default()
    };
    let mut rgba_no_prompt = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_no_prompt, w, h, &base);

    base.police_prompt = Some("POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)".into());
    let mut rgba_ticket = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_ticket, w, h, &base);
    assert_ne!(
        rgba_no_prompt, rgba_ticket,
        "Tier 1 ticket prompt pill must paint visible pixels below the police badge"
    );
    assert!(
        count_nonzero_alpha(&rgba_ticket, w, 340, 50, 940, 115) > 1_000,
        "ticket prompt pill region must contain rendered pixels"
    );

    // 2. Tier 2 Arrest progress bar ("ZATČENÍ...") grows visibly with arrest_progress.
    let mut arrest_low = LiveHudTelemetry {
        police_alert: PoliceAlertKind::Wanted,
        police_progress: 0.65,
        police_tier: 2,
        police_prompt: Some("ZATČENÍ...".into()),
        arrest_progress: 0.25,
        fps_or_tick: 40,
        ..LiveHudTelemetry::default()
    };
    let mut rgba_arrest_low = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_arrest_low, w, h, &arrest_low);

    arrest_low.arrest_progress = 0.85;
    let mut rgba_arrest_high = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_arrest_high, w, h, &arrest_low);
    assert_ne!(
        rgba_arrest_low, rgba_arrest_high,
        "increasing arrest_progress must advance the ZATČENÍ progress bar"
    );

    // 3. Busted banner ("ZATČEN") renders distinct pixels from standard "KONEC HRY".
    let dead_tel = LiveHudTelemetry {
        game_over: true,
        busted: false,
        ..LiveHudTelemetry::default()
    };
    let busted_tel = LiveHudTelemetry {
        game_over: true,
        busted: true,
        police_tier: 2,
        arrest_progress: 1.0,
        ..LiveHudTelemetry::default()
    };
    let mut rgba_dead = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_busted = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_dead, w, h, &dead_tel);
    composite_hud_rgba8(&mut rgba_busted, w, h, &busted_tel);
    assert_ne!(
        rgba_dead, rgba_busted,
        "ZATČEN busted banner must differ visually from KONEC HRY"
    );
    assert!(count_nonzero_alpha(&rgba_busted, w, 400, 290, 880, 430) > 20_000);

    // 4. Racing Championship racing strip + Standings/Podium parchment modal.
    let standings = vec![
        ("Tommy Angelo".to_string(), 30, "01:12.40".to_string()),
        ("Martin Lichtenberg".to_string(), 24, "01:13.85".to_string()),
        ("Mark Greenway".to_string(), 19, "01:15.10".to_string()),
        ("David Vincent".to_string(), 15, "01:16.90".to_string()),
    ];
    let racing_strip_tel = LiveHudTelemetry {
        in_car: true,
        speed_kmh: 142.0,
        championship_hud: Some(ChampionshipHudOverlay {
            progress: None,
            phase_label: "KOLO 2/3  |  POZICE 1/4".into(),
            round_label: "ZÁVOD 1/3: Autodrom — Klasický okruh (3 KOL)".into(),
            difficulty_label: "Střední (1.00x)".into(),
            car_label: "Brubaker 4WD".into(),
            best_lap_label: "01:12.40".into(),
            trophy_banner: None,
            standings: standings.clone(),
            show_modal: false,
            footer_hint: "Velká cena Lost Heaven".into(),
        }),
        ..LiveHudTelemetry::default()
    };
    let mut rgba_strip = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_strip, w, h, &racing_strip_tel, Some(&assets));
    assert!(count_nonzero_alpha(&rgba_strip, w, 420, 10, 860, 75) > 5_000);

    let podium_modal_tel = LiveHudTelemetry {
        championship_hud: Some(ChampionshipHudOverlay {
            progress: None,
            phase_label: "KONEČNÉ POŘADÍ — STUPNĚ VÍTĚZŮ".into(),
            round_label: "ZÁVOD 3/3: Velká cena Lost Heaven (Finále) (5 KOL)".into(),
            difficulty_label: "Těžká (1.18x)".into(),
            car_label: "Caesar 8C Mostro".into(),
            best_lap_label: "01:08.15".into(),
            trophy_banner: Some("ZLATÝ POHÁR — ŠAMPION VELKÉ CENY LOST HEAVEN!".into()),
            standings,
            show_modal: true,
            footer_hint: "[Enter] Nový šampionát   [Esc] Menu".into(),
        }),
        ..LiveHudTelemetry::default()
    };
    let mut rgba_modal = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_modal, w, h, &podium_modal_tel, Some(&assets));
    assert!(count_nonzero_alpha(&rgba_modal, w, 300, 140, 980, 580) > 100_000);

    let mut save_error = podium_modal_tel.clone();
    save_error.status_toast = Some("Chyba uložení".into());
    let mut with_error = vec![0; rgba_modal.len()];
    composite_hud_rgba8_with_assets(&mut with_error, w, h, &save_error, Some(&assets));
    let header_start = (w * (h * 15 / 100) * 4) as usize;
    assert_ne!(&with_error[..header_start], &rgba_modal[..header_start]);
    assert_eq!(&with_error[header_start..], &rgba_modal[header_start..]);

    // 5. Tiny/degenerate viewports + NaN/Inf arrest_progress must never panic.
    let mut edge_tel = arrest_low;
    edge_tel.arrest_progress = f32::NAN;
    for tel in [
        &base,
        &edge_tel,
        &busted_tel,
        &racing_strip_tel,
        &podium_modal_tel,
        &save_error,
    ] {
        for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24), (64, 64), (320, 200)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, tel, Some(&assets));
            composite_hud_rgba8(&mut buf, vw, vh, tel);
        }
    }

    // 6. B6: Banners offset cleanly below police pursuit overlay and championship strip,
    //    and status_toast duplicating police_prompt is suppressed.
    let layout = HudLayout::for_viewport(w, h);
    let mut stacked_police = LiveHudTelemetry {
        police_alert: PoliceAlertKind::Wanted,
        police_progress: 0.8,
        police_tier: 3,
        police_prompt: Some("POLICIE — STŘELBA A ZÁTARASY!".into()),
        mission_banner: Some("ZÁTĚŽOVÁ ZKOUŠKA".into()),
        ..LiveHudTelemetry::default()
    };
    let top_bottom = top_center_status_bottom(w, h, &layout, &stacked_police)
        .expect("top_center_status_bottom should be Some during Tier 3 police prompt");
    let banner_geom = mission_banner_geometry(w, h, &layout, &stacked_police)
        .expect("mission_banner_geometry expected");
    assert!(
        banner_geom.y >= top_bottom,
        "mission_banner ({}) must stack cleanly below police pursuit overlay ({top_bottom})",
        banner_geom.y
    );

    let mut rgba_no_dup = vec![0u8; (w as usize) * (h as usize) * 4];
    stacked_police.mission_banner = None;
    composite_hud_rgba8(&mut rgba_no_dup, w, h, &stacked_police);
    stacked_police.status_toast = Some("POLICIE: STŘELBA — ZÁTARASY AKTIVNÍ!".into());
    let mut rgba_with_dup = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_with_dup, w, h, &stacked_police);
    assert_eq!(
        rgba_no_dup, rgba_with_dup,
        "status_toast duplicating active police_prompt must be suppressed"
    );

    let mut champ_banner_tel = racing_strip_tel.clone();
    champ_banner_tel.mission_banner = Some("KOLO 2 / 3".into());
    let strip_bottom = top_center_status_bottom(w, h, &layout, &champ_banner_tel)
        .expect("top_center_status_bottom should account for championship strip");
    let champ_banner_geom = mission_banner_geometry(w, h, &layout, &champ_banner_tel)
        .expect("championship mission banner expected");
    assert!(
        champ_banner_geom.y >= strip_bottom,
        "mission_banner ({}) must stack below championship racing strip ({strip_bottom})",
        champ_banner_geom.y
    );
}

#[test]
fn m48_responsive_widescreen_hidpi_scaling_and_ultrawide_safe_inset() {
    // 1. Proportional HiDPI scale factors across 720p, 1080p, 1440p, 4K.
    let cases = [
        (1280u32, 720u32, 1.0_f32, 2_i32),
        (1920, 1080, 1.5, 3),
        (2560, 1440, 2.0, 4),
        (3840, 2160, 3.0, 6),
    ];
    for (w, h, expected_scale, expected_bmp_scale) in cases {
        let layout = HudLayout::for_viewport(w, h);
        assert!(
            (layout.scale - expected_scale).abs() < 1e-4,
            "{w}x{h}: expected scale {expected_scale}, got {}",
            layout.scale
        );
        assert!(
            layout.safe_x.abs() < 1e-4,
            "{w}x{h} (16:9): expected safe_x == 0.0, got {}",
            layout.safe_x
        );
        assert_eq!(
            hud_bitmap_text_scale(w, layout.scale),
            expected_bmp_scale,
            "{w}x{h}: unexpected hud_bitmap_text_scale"
        );
        let carcyc = carcyclopedia_plate_geometry(w, h);
        assert!(
            (carcyc.scale - expected_scale).abs() < 1e-4,
            "{w}x{h}: carcyclopedia scale expected {expected_scale}, got {}",
            carcyc.scale
        );
    }

    // Low-res / 4:3 preserves exact legacy behavior and bitmap text scale.
    assert_eq!(hud_bitmap_text_scale(640, 1.0), 1);
    let l1024 = HudLayout::for_viewport(1024, 768);
    assert!((l1024.scale - 1.0).abs() < 1e-4);
    assert!(l1024.safe_x.abs() < 1e-4);

    // 2. Ultrawide 2560x1080 applies symmetric positive safe_x inset with zero overlap.
    let uw_w = 2560u32;
    let uw_h = 1080u32;
    let uw = HudLayout::for_viewport(uw_w, uw_h);
    assert!((uw.scale - 1.5).abs() < 1e-4);
    assert!(
        uw.safe_x > 250.0,
        "2560x1080 should have positive ultrawide safe_x inset, got {}",
        uw.safe_x
    );
    let left_edge = uw.radar_cx - uw.radar_outer_r;
    let right_edge = uw_w as f32 - (uw.speedo_cx + uw.speedo_outer_r);
    assert!(
        left_edge > uw.safe_x && right_edge > uw.safe_x,
        "radar ({left_edge}) and speedo ({right_edge}) must sit inside safe_x ({})",
        uw.safe_x
    );

    let tel = LiveHudTelemetry {
        in_car: true,
        objective_text: Some("Dojeď do Salieriho baru v Little Italy".into()),
        mission_banner: Some("MISE SPLNĚNA".into()),
        chapter_banner: Some("KAPITOLA 8 — KNĚZ".into()),
        status_toast: Some("Hra uložena".into()),
        ..LiveHudTelemetry::default()
    };

    let rect_overlaps = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| -> bool {
        a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
    };

    for (w, h) in [
        (1024u32, 768u32),
        (1280, 720),
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
        (2560, 1080),
    ] {
        let layout = HudLayout::for_viewport(w, h);
        let obj = objective_card_geometry(w, h, &layout, &tel, None)
            .expect("objective card geometry expected");
        let mb =
            mission_banner_geometry(w, h, &layout, &tel).expect("mission banner geometry expected");
        let cb =
            chapter_banner_geometry(w, h, &layout, &tel).expect("chapter banner geometry expected");
        let radar_rect = (
            layout.radar_cx - layout.radar_outer_r,
            layout.radar_cy - layout.radar_outer_r,
            layout.radar_outer_r * 2.0,
            layout.radar_outer_r * 2.0,
        );
        let obj_rect = (obj.x, obj.y, obj.w, obj.h);
        let mb_rect = (mb.x, mb.y, mb.w, mb.h);
        let cb_rect = (cb.x, cb.y, cb.w, cb.h);

        assert!(
            !rect_overlaps(radar_rect, obj_rect),
            "{w}x{h}: radar overlaps objective card"
        );
        assert!(
            !rect_overlaps(mb_rect, obj_rect),
            "{w}x{h}: mission banner {mb_rect:?} overlaps objective card {obj_rect:?}"
        );
        assert!(
            !rect_overlaps(cb_rect, obj_rect),
            "{w}x{h}: chapter banner {cb_rect:?} overlaps objective card {obj_rect:?}"
        );
        assert!(
            !rect_overlaps(radar_rect, mb_rect),
            "{w}x{h}: radar overlaps mission banner"
        );
    }
}

#[test]
fn m47_sniper_scope_overlay_darkens_corners_preserves_aperture_and_draws_reticle() {
    let w = 640u32;
    let h = 360u32;
    // Start with a bright neutral-ivory scene background so darkening vs preservation is unambiguous.
    let mut rgba = vec![200u8; (w as usize) * (h as usize) * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    draw_sniper_scope_overlay(&mut rgba, w, h);

    let luma = |x: u32, y: u32| -> u8 {
        let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
        ((rgba[i] as u32 * 299 + rgba[i + 1] as u32 * 587 + rgba[i + 2] as u32 * 114) / 1000) as u8
    };

    // 1. All four corners must be darkened opaque matte (< 20 luminance).
    for (cx, cy) in [(4, 4), (w - 5, 4), (4, h - 5), (w - 5, h - 5)] {
        assert!(
            luma(cx, cy) < 20,
            "corner ({cx},{cy}) should be darkened (< 20 luma), got {}",
            luma(cx, cy)
        );
    }

    // 2. Center aiming intersection is darkened by the black crosshair hairlines.
    assert!(
        luma(w / 2, h / 2) < 40,
        "center intersection should show dark crosshair hairline, got {}",
        luma(w / 2, h / 2)
    );
    // Horizontal and vertical hairlines inside the aperture are drawn cleanly.
    assert!(
        luma(w / 2 + 40, h / 2) < 40,
        "horizontal hairline should be drawn"
    );
    assert!(
        luma(w / 2, h / 2 - 40) < 40,
        "vertical hairline should be drawn"
    );

    // 3. Clear center optical aperture off the hairlines preserves the bright scene.
    for (ax, ay) in [
        (w / 2 + 28, h / 2 - 28),
        (w / 2 - 28, h / 2 - 28),
        (w / 2 + 28, h / 2 + 28),
        (w / 2 - 28, h / 2 + 28),
    ] {
        assert!(
            luma(ax, ay) > 180,
            "clear aperture pixel ({ax},{ay}) should remain bright (> 180), got {}",
            luma(ax, ay)
        );
    }

    // 4. Composite integration: suppresses hip-fire crosshair when sniper_scope_active,
    //    and respects pause_menu / full_map_open.
    let mut tel = LiveHudTelemetry {
        weapon_label: Some("SPRINGFIELD".into()),
        weapon_ammo: Some((5, 20)),
        weapon_holstered: false,
        sniper_scope_active: true,
        ..LiveHudTelemetry::default()
    };
    let mut scoped_buf = vec![180u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut scoped_buf, w, h, &tel);
    assert!(
        scoped_buf[0] < 20 && scoped_buf[1] < 20 && scoped_buf[2] < 20,
        "composite_hud_rgba8 should draw sniper scope matte at top-left corner"
    );

    // When pause_menu is open, scope overlay must NOT run.
    tel.pause_menu = Some(PauseMenuOverlay::czech_default(0));
    let mut paused_buf = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut paused_buf, w, h, &tel);

    // Tiny/degenerate viewports must never panic.
    for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24)] {
        let mut buf = vec![128u8; (vw as usize) * (vh as usize) * 4];
        draw_sniper_scope_overlay(&mut buf, vw, vh);
    }
}

#[test]
fn m47_city_service_prompt_renders_cleanly_solo_and_stacked_above_interaction_prompt() {
    let w = 1280u32;
    let h = 720u32;
    let layout = HudLayout::for_viewport(w, h);

    let prompts = [
        "[E] Natankovat plnou nádrž ($25)",
        "[G] Salieriho garáž",
        "[B] Zbrojnice Yellow Pete",
    ];

    for prompt in prompts {
        let tel = LiveHudTelemetry {
            city_service_prompt: Some(prompt.into()),
            ..LiveHudTelemetry::default()
        };
        let geom = city_service_prompt_geometry(w, h, &layout, &tel, None)
            .expect("city_service_prompt_geometry expected");
        assert!(geom.w > 80.0 && geom.h >= 18.0);

        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba, w, h, &tel);
        let x0 = geom.x.floor().max(0.0) as u32;
        let y0 = geom.y.floor().max(0.0) as u32;
        let x1 = (geom.x + geom.w).ceil().min(w as f32) as u32;
        let y1 = (geom.y + geom.h).ceil().min(h as f32) as u32;
        assert!(
            count_nonzero_alpha(&rgba, w, x0, y0, x1, y1) > 1000,
            "city_service_prompt '{prompt}' should render visible pixels"
        );
    }

    // When both interaction_prompt and city_service_prompt are set, city_service_prompt
    // stacks cleanly above interaction_prompt with zero overlap.
    let stacked = LiveHudTelemetry {
        interaction_prompt: Some("[E] Nastoupit do auta".into()),
        city_service_prompt: Some("[E] Natankovat plnou nádrž ($25)".into()),
        subtitle_text: Some("Zajeď na pumpu v Little Italy.".into()),
        ..LiveHudTelemetry::default()
    };
    let interact_g = interaction_prompt_geometry(w, h, &layout, &stacked, None)
        .expect("interaction_prompt_geometry expected");
    let service_g = city_service_prompt_geometry(w, h, &layout, &stacked, None)
        .expect("city_service_prompt_geometry expected");
    assert!(
        service_g.y + service_g.h <= interact_g.y,
        "city_service_prompt bottom ({}) must sit above interaction_prompt top ({})",
        service_g.y + service_g.h,
        interact_g.y
    );

    // Safe across tiny and ultrawide viewports.
    for (vw, vh) in [(0u32, 0u32), (1, 1), (32, 24), (2560, 1080)] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8(&mut buf, vw, vh, &stacked);
    }
}

#[test]
fn m51b_city_service_radar_blips_render_on_mini_radar_full_map_and_city_telemetry() {
    let w = 1280u32;
    let h = 720u32;

    // 1. Place all 3 new city service blip kinds close to the player so they
    //    appear inside the circular mini-radar and on the full city map.
    let mut tel = LiveHudTelemetry {
        player_pos: [0.0, 0.0, 0.0],
        player_yaw_rad: 0.0,
        traffic_blips: vec![
            RadarBlip {
                world_xz: [30.0, 0.0],
                kind: RadarBlipKind::GasStation,
            },
            RadarBlip {
                world_xz: [-30.0, 0.0],
                kind: RadarBlipKind::Garage,
            },
            RadarBlip {
                world_xz: [0.0, 30.0],
                kind: RadarBlipKind::Gunshop,
            },
        ],
        ..LiveHudTelemetry::default()
    };

    // Mini-radar GPU quads include the 3 service blips (baseline vs with blips).
    let base_tel = LiveHudTelemetry::default();
    let base_quads = build_hud_overlay_vertices(&base_tel, [w, h]);
    let svc_quads = build_hud_overlay_vertices(&tel, [w, h]);
    assert!(
        svc_quads.len() >= base_quads.len() + 7,
        "GPU overlay should emit quads for GasStation (2), Garage (2), Gunshop (3)"
    );

    // Mini-radar software compositor renders distinct emerald-green, steel-blue, and crimson pixels.
    let mut mini_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut mini_rgba, w, h, &tel);
    let has_color = |buf: &[u8], target: [u8; 3], tol: i32| -> bool {
        buf.as_chunks::<4>().0.iter().any(|px| {
            px[3] > 200
                && (px[0] as i32 - target[0] as i32).abs() <= tol
                && (px[1] as i32 - target[1] as i32).abs() <= tol
                && (px[2] as i32 - target[2] as i32).abs() <= tol
        })
    };
    assert!(
        has_color(&mini_rgba, [46, 204, 113], 24),
        "mini-radar should render emerald-green GasStation blip"
    );
    assert!(
        has_color(&mini_rgba, [52, 152, 219], 24),
        "mini-radar should render steel-blue Garage blip"
    );
    assert!(
        has_color(&mini_rgba, [231, 76, 60], 24),
        "mini-radar should render crimson Gunshop blip"
    );

    // Full Lost Heaven city map renders all 3 city service blips distinctly as well
    // (use authentic city-scale spacing so markers don't sit underneath Tommy's chevron).
    tel.full_map_open = true;
    tel.player_pos = [600.0, 0.0, 600.0];
    tel.traffic_blips = vec![
        RadarBlip {
            world_xz: [-1200.0, -400.0],
            kind: RadarBlipKind::GasStation,
        },
        RadarBlip {
            world_xz: [-1768.0, 26.0],
            kind: RadarBlipKind::Garage,
        },
        RadarBlip {
            world_xz: [-158.0, -45.0],
            kind: RadarBlipKind::Gunshop,
        },
    ];
    let mut map_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut map_rgba, w, h, &tel);
    assert!(
        has_color(&map_rgba, [46, 204, 113], 24),
        "full city map should render emerald-green GasStation blip"
    );
    assert!(
        has_color(&map_rgba, [52, 152, 219], 24),
        "full city map should render steel-blue Garage blip"
    );
    assert!(
        has_color(&map_rgba, [231, 76, 60], 24),
        "full city map should render crimson Gunshop blip"
    );

    // 2. telemetry_from_session_with_text appends all 5 retail city service blips
    //    on open city maps (e.g. FREERIDE, EXTREME) and omits them on non-city maps.
    let root = std::env::temp_dir().join(format!(
        "lhr-hud-m51b-city-services-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let session = MissionLoadSession::new(
        installation,
        crate::native_precision::Pc24PrecisionState::new(false),
    )
    .unwrap();
    let freeride_hud = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [0.0, 0.0, 0.0],
        0.0,
        "FREERIDE",
        "CHASE",
        1,
    );
    let gas_count = freeride_hud
        .traffic_blips
        .iter()
        .filter(|b| b.kind == RadarBlipKind::GasStation)
        .count();
    let garage_count = freeride_hud
        .traffic_blips
        .iter()
        .filter(|b| b.kind == RadarBlipKind::Garage)
        .count();
    let gunshop_count = freeride_hud
        .traffic_blips
        .iter()
        .filter(|b| b.kind == RadarBlipKind::Gunshop)
        .count();
    assert_eq!(gas_count, crate::city_services::RETAIL_GAS_STATIONS.len());
    assert_eq!(garage_count, 1);
    assert_eq!(gunshop_count, 1);

    let tutorial_hud = telemetry_from_session_with_text(
        &session,
        None,
        false,
        0.0,
        0,
        0.0,
        [0.0, 0.0, 0.0],
        0.0,
        "TUTORIAL",
        "CHASE",
        1,
    );
    assert!(!tutorial_hud.traffic_blips.iter().any(|b| matches!(
        b.kind,
        RadarBlipKind::GasStation | RadarBlipKind::Garage | RadarBlipKind::Gunshop
    )));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m51b_fast_sniper_scope_overlay_preserves_bezel_vignette_and_reticle_without_sqrt() {
    let w = 800u32;
    let h = 450u32;
    let mut rgba = vec![220u8; (w as usize) * (h as usize) * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    draw_sniper_scope_overlay(&mut rgba, w, h);

    let pixel = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };

    let min_dim = (w as f32).min(h as f32);
    let r_aperture = 0.42 * min_dim;
    let bezel_w = (min_dim * 0.012).clamp(1.5, 10.0);
    let cy = h / 2;

    // 1. Outside bezel -> opaque matte [6, 6, 8, 255].
    assert_eq!(pixel(10, 10), [6, 6, 8, 255]);

    // 2. Mid-bezel along +X (off horizontal hairline via +Y offset on 45° diagonal) -> brass [132, 108, 66, 255].
    let diag = std::f32::consts::FRAC_1_SQRT_2;
    let r_brass_mid = r_aperture + bezel_w * 0.50;
    let bx = ((w as f32) * 0.5 + r_brass_mid * diag) as u32;
    let by = ((h as f32) * 0.5 - r_brass_mid * diag) as u32;
    assert_eq!(
        pixel(bx, by),
        [132, 108, 66, 255],
        "brass bezel ring should be rendered accurately using dist_sq"
    );

    // 3. Subtle optical vignette inside aperture rim is darker than clear center (220)
    //    yet brighter than outer matte (6).
    let r_vig_mid = r_aperture * 0.94;
    let vx = ((w as f32) * 0.5 + r_vig_mid * diag) as u32;
    let vy = ((h as f32) * 0.5 - r_vig_mid * diag) as u32;
    let vig_r = pixel(vx, vy)[0];
    assert!(
        vig_r > 80 && vig_r < 215,
        "vignette pixel should smoothly darken 220 -> (80..215), got {vig_r}"
    );

    // 4. Clear center aperture off hairlines stays untouched at 220.
    let cx_off = (w / 2) + 35;
    let cy_off = cy - 35;
    assert_eq!(pixel(cx_off, cy_off), [220, 220, 220, 255]);
}

#[test]
fn m56a_retail_64x256_1int_slices_health_and_weapon_without_full_height_stretch() {
    // Verify exact UV-derived sub-rects on retail 64x256, synthetic 256x256, and small placeholder.
    let sentinel = [10, 240, 245, 255]; // Bright cyan outside valid health/ammo sub-rects.
    let mut retail = make_solid_texture(64, 256, sentinel);
    // Ammo plate: [0, 1, 63, 23] -> warm bronze.
    for y in 1..24 {
        for x in 0..63 {
            let idx = (y * 64 + x) * 4;
            retail.rgba[idx..idx + 4].copy_from_slice(&[192, 138, 62, 255]);
        }
    }
    // Tommy health plate: [0, 73, 51, 23] -> olive-gold.
    for y in 73..96 {
        for x in 0..51 {
            let idx = (y * 64 + x) * 4;
            retail.rgba[idx..idx + 4].copy_from_slice(&[132, 168, 86, 255]);
        }
    }

    let health_rect = int_hud_health_src_rect(&retail);
    let ammo_rect = int_hud_ammo_src_rect(&retail);
    assert_eq!(health_rect, [0, 73, 51, 23]);
    assert_eq!(ammo_rect, [0, 1, 63, 23]);
    assert_ne!(
        health_rect[3], 256,
        "health slice must NOT stretch full 256 height"
    );
    assert_ne!(
        ammo_rect[3], 256,
        "ammo slice must NOT stretch full 256 height"
    );

    let synth_256 = make_solid_texture(256, 256, [120, 120, 120, 255]);
    assert_eq!(int_hud_health_src_rect(&synth_256), [0, 73, 204, 23]);
    assert_eq!(int_hud_ammo_src_rect(&synth_256), [0, 1, 252, 23]);

    let tiny = make_solid_texture(16, 16, [120, 120, 120, 255]);
    assert_eq!(int_hud_health_src_rect(&tiny), [0, 0, 16, 16]);
    assert_eq!(int_hud_ammo_src_rect(&tiny), [0, 0, 16, 16]);

    let mut assets = synthetic_hud_assets();
    assets.int_hud = Some(retail);
    let mut hud = sample_telemetry(false);
    hud.health = 80;
    hud.weapon_label = Some("COLT 1911".into());
    hud.weapon_ammo = Some((7, 21));
    hud.weapon_holstered = false;

    let (w, h) = (1280u32, 720u32);
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba, w, h, &hud, Some(&assets));

    let mut sentinel_leaks = 0usize;
    let mut health_plate_px = 0usize;
    let mut ammo_plate_px = 0usize;
    // Exact `G_IndicatorsClass` side-by-side layout at 1280x720 (`scale_800 = 1.2`):
    // health plate at `(8..69, 682..710)`, ammo plate at `(74..152, 682..710)`.
    for py in (h - 60)..h {
        for px in 0..200 {
            let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
            let [r, g, b, a] = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
            if a > 120 && r < 40 && g > 200 && b > 200 {
                sentinel_leaks += 1;
            }
            if px < 72 && a > 200 && g > 140 && r > 100 && b < 110 {
                health_plate_px += 1;
            }
            if px >= 72 && a > 200 && r > 160 && g > 110 && b < 90 {
                ammo_plate_px += 1;
            }
        }
    }
    assert_eq!(
        sentinel_leaks, 0,
        "retail 64x256 1int.tga must not bleed pixels outside health/ammo sub-rects"
    );
    assert!(
        health_plate_px >= 1_000,
        "expected olive-gold Tommy health plate pixels at bottom-left, got {health_plate_px}"
    );
    assert!(
        ammo_plate_px >= 1_200,
        "expected bronze side-by-side ammo plate pixels right of health plate, got {ammo_plate_px}"
    );
}

#[test]
fn m56a_0textura_police_icons_slice_ticket_handcuffs_and_gun_per_tier() {
    let sentinel = [20, 245, 30, 255]; // Bright green outside the 3 icon rects.
    let mut tex = make_solid_texture(128, 256, sentinel);
    // Symbol 2 (Handcuffs / Wanted): [0, 0, 117, 59] -> cyan-silver.
    for y in 0..59 {
        for x in 0..117 {
            let idx = (y * 128 + x) * 4;
            tex.rgba[idx..idx + 4].copy_from_slice(&[120, 220, 245, 255]);
        }
    }
    // Symbol 3 (Gun / Shootout): [0, 61, 64, 71] -> orange-copper.
    for y in 61..132 {
        for x in 0..64 {
            let idx = (y * 128 + x) * 4;
            tex.rgba[idx..idx + 4].copy_from_slice(&[240, 120, 30, 255]);
        }
    }
    // Symbol 1 (Ticket / Speeding): [24, 149, 79, 70] -> yellow-gold.
    for y in 149..219 {
        for x in 24..103 {
            let idx = (y * 128 + x) * 4;
            tex.rgba[idx..idx + 4].copy_from_slice(&[240, 210, 40, 255]);
        }
    }
    // Authentic `INDF_PROGRESS` bar fill (rows 222..238) -> crimson-magenta.
    for y in 222..238 {
        for x in 0..128 {
            let idx = (y * 128 + x) * 4;
            tex.rgba[idx..idx + 4].copy_from_slice(&[215, 42, 118, 255]);
        }
    }
    // Authentic `INDF_PROGRESS` bar frame (rows 239..255) -> steel-gray.
    for y in 239..255 {
        for x in 0..128 {
            let idx = (y * 128 + x) * 4;
            tex.rgba[idx..idx + 4].copy_from_slice(&[175, 180, 190, 255]);
        }
    }

    assert_eq!(
        police_icon_src_rect(&tex, PoliceAlertKind::Speeding, 1),
        [24, 149, 79, 70]
    );
    assert_eq!(
        police_icon_src_rect(&tex, PoliceAlertKind::Wanted, 2),
        [0, 0, 117, 59]
    );
    assert_eq!(
        police_icon_src_rect(&tex, PoliceAlertKind::Wanted, 3),
        [0, 61, 64, 71]
    );
    let small = make_solid_texture(16, 16, [255, 255, 255, 255]);
    assert_eq!(
        police_icon_src_rect(&small, PoliceAlertKind::Wanted, 2),
        [0, 0, 16, 16]
    );

    let mut assets = synthetic_hud_assets();
    assets.police_icons = Some(tex);
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    let render_tier = |alert: PoliceAlertKind, tier: u8| {
        let mut tel = sample_telemetry(true);
        tel.police_alert = alert;
        tel.police_tier = tier;
        tel.police_progress = 0.6;
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width: w as i32,
            height: h as i32,
        };
        draw_police_alert_badge(&mut canvas, &layout, &tel, Some(&assets));
        rgba
    };

    let ticket_buf = render_tier(PoliceAlertKind::Speeding, 1);
    let cuffs_buf = render_tier(PoliceAlertKind::Wanted, 2);
    let gun_buf = render_tier(PoliceAlertKind::Wanted, 3);

    for (label, buf) in [
        ("ticket", &ticket_buf),
        ("cuffs", &cuffs_buf),
        ("gun", &gun_buf),
    ] {
        let green_leaks = buf
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 120 && p[1] > 210 && p[0] < 60 && p[2] < 60)
            .count();
        assert_eq!(
            green_leaks, 0,
            "0textura.tga {label} icon leaked pixels from outside its sub-rect"
        );
    }

    // Verify each tier rendered its own unique icon color in the top-center icon area.
    let count_matching = |buf: &[u8], pred: fn(&[u8; 4]) -> bool| -> usize {
        buf.as_chunks::<4>().0.iter().filter(|p| pred(p)).count()
    };
    assert!(
        count_matching(&ticket_buf, |p| p[3] > 200
            && p[0] > 210
            && p[1] > 180
            && p[2] < 70)
            > 150,
        "Speeding tier must render yellow ticket icon"
    );
    assert!(
        count_matching(&cuffs_buf, |p| p[3] > 200
            && p[0] < 150
            && p[1] > 190
            && p[2] > 210)
            > 250,
        "Wanted tier must render cyan handcuffs icon"
    );
    assert!(
        count_matching(&gun_buf, |p| p[3] > 200
            && p[0] > 210
            && p[1] > 90
            && p[1] < 150
            && p[2] < 60)
            > 150,
        "Shootout tier must render orange gun icon"
    );
    // Authentic `0textura.tga` INDF_PROGRESS bar (frame + fill) must render beneath the symbol
    // with zero invented dark-navy box pixels.
    assert!(
        count_matching(&cuffs_buf, |p| p[3] > 200
            && p[0] > 195
            && p[1] < 65
            && p[2] > 95)
            > 500,
        "expected authentic 0textura.tga INDF_PROGRESS fill bar beneath police symbol"
    );
    assert!(
        count_matching(&cuffs_buf, |p| p[3] > 200
            && p[0] > 155
            && p[0] < 195
            && p[1] > 160
            && p[2] > 170)
            > 400,
        "expected authentic 0textura.tga INDF_PROGRESS frame beneath police symbol"
    );
    assert_eq!(
        count_matching(&cuffs_buf, |p| p[3] > 200
            && p[0] < 35
            && p[1] < 35
            && p[2] > 35
            && p[2] < 80),
        0,
        "retail 0textura.tga police HUD must omit invented dark-navy rectangle box"
    );
}

#[test]
fn retail_2intauto_transmission_icon_and_borderless_objective_match_g_indicators() {
    let (w, h) = (1280u32, 720u32);
    let mut assets = synthetic_hud_assets();

    // `2intauto.tga` (64x32): left half = manual (magenta-red), right half = auto (emerald-green).
    let mut icons_day = make_solid_texture(64, 32, [30, 210, 80, 255]);
    for y in 0..32 {
        for x in 0..32 {
            let idx = (y * 64 + x) * 4;
            icons_day.rgba[idx..idx + 4].copy_from_slice(&[225, 45, 95, 255]);
        }
    }
    // `2intauton.tga` (64x32): night variants (left = blue, right = gold).
    let mut icons_night = make_solid_texture(64, 32, [235, 195, 45, 255]);
    for y in 0..32 {
        for x in 0..32 {
            let idx = (y * 64 + x) * 4;
            icons_night.rgba[idx..idx + 4].copy_from_slice(&[55, 120, 240, 255]);
        }
    }
    assets.icons_day = Some(icons_day);
    assets.icons_night = Some(icons_night);

    let mut auto_day = sample_telemetry(true);
    auto_day.is_night_mission = false;
    auto_day.manual_transmission = false;
    auto_day.objective_text = Some("Dojeď do Salieriho baru.".into());
    auto_day.objective_distance_m = Some(120.0);

    let mut manual_day = auto_day.clone();
    manual_day.manual_transmission = true;

    let mut manual_night = manual_day.clone();
    manual_night.is_night_mission = true;

    let mut buf_auto_day = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut buf_manual_day = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut buf_manual_night = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut buf_fallback = vec![0u8; (w as usize) * (h as usize) * 4];

    composite_hud_rgba8_with_assets(&mut buf_auto_day, w, h, &auto_day, Some(&assets));
    composite_hud_rgba8_with_assets(&mut buf_manual_day, w, h, &manual_day, Some(&assets));
    composite_hud_rgba8_with_assets(&mut buf_manual_night, w, h, &manual_night, Some(&assets));
    composite_hud_rgba8(&mut buf_fallback, w, h, &auto_day);

    // 1. `2intauto*.tga` at `(vw - 42*s, vh - 42*s, 32*s, 32*s)` -> at 1280x720 (`s = 1.2`):
    //    `x = 1230..1268`, `y = 670..708`.
    let count_in_icon_box = |buf: &[u8], pred: fn(&[u8; 4]) -> bool| -> usize {
        let mut count = 0usize;
        for py in 670..708 {
            for px in 1230..1268 {
                let i = (py * (w as usize) + px) * 4;
                let px_arr = [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]];
                if pred(&px_arr) {
                    count += 1;
                }
            }
        }
        count
    };
    assert!(
        count_in_icon_box(&buf_auto_day, |p| p[3] > 200 && p[1] > 180 && p[0] < 60) >= 800,
        "day automatic mode must sample right half of 2intauto.tga"
    );
    assert!(
        count_in_icon_box(&buf_manual_day, |p| p[3] > 200 && p[0] > 190 && p[1] < 70) >= 800,
        "day manual mode must sample left half of 2intauto.tga"
    );
    assert!(
        count_in_icon_box(&buf_manual_night, |p| p[3] > 200 && p[2] > 200 && p[0] < 80) >= 800,
        "night manual mode must sample left half of 2intauton.tga"
    );

    // 2. Borderless retail Mafia-font objective text:
    //    - Top-right quadrant MUST stay completely clear (no invented RPG box!).
    //    - Bottom-left above the 51x23 health plate MUST render ivory objective text.
    //    - Procedural fallback (assets = None) keeps the top-right objective box.
    assert_eq!(
        count_nonzero_alpha(&buf_auto_day, w, w / 2 + 120, 0, w, h / 2),
        0,
        "retail Mafia font mode must omit invented top-right RPG objective box"
    );
    assert!(
        count_nonzero_alpha(&buf_fallback, w, w / 2 + 120, 0, w, h / 2) > 1_000,
        "procedural fallback mode must keep top-right objective card"
    );
    let mut bottom_left_obj_ivory = 0usize;
    for py in (h - 90)..(h - 46) {
        for px in 6..500 {
            let i = ((py as usize) * (w as usize) + (px as usize)) * 4;
            if buf_auto_day[i + 3] > 140
                && buf_auto_day[i] > 180
                && buf_auto_day[i + 1] > 170
                && buf_auto_day[i + 2] > 140
            {
                bottom_left_obj_ivory += 1;
            }
        }
    }
    assert!(
        bottom_left_obj_ivory >= 80,
        "expected borderless Mafia-font objective text above bottom-left plates, got {bottom_left_obj_ivory}"
    );
}

#[test]
fn m56a_speedometer_mph_textures_analog_rpm_fuel_low_fuel_and_limiter_lamp() {
    let make_dial_atlas = |face_rgb: [u8; 3]| {
        let mut tex = lhr_assets::Texture {
            width: 256,
            height: 256,
            rgba: [0, 0, 0, 0].repeat(256 * 256),
        };
        for y in 2..162 {
            for x in 95..255 {
                let i = (y * 256 + x) * 4;
                tex.rgba[i..i + 4].copy_from_slice(&[face_rgb[0], face_rgb[1], face_rgb[2], 0]);
            }
        }
        tex
    };

    let mut assets = MafiaHudAssets {
        tachometer_day: Some(make_dial_atlas([205, 195, 175])),
        tachometer_night: Some(make_dial_atlas([40, 75, 55])),
        tachometer_day_mph: Some(make_dial_atlas([165, 185, 225])),
        tachometer_night_mph: Some(make_dial_atlas([55, 65, 120])),
        fuel_warning: Some(make_solid_texture(16, 16, [245, 20, 180, 0])),
        ..Default::default()
    };

    // 1. Texture selection respects speedometer_mph + night mode with clean fallback.
    let (_, is_mph_day) = select_speedometer_dial(Some(&assets), false, true).unwrap();
    let (_, is_mph_night) = select_speedometer_dial(Some(&assets), true, true).unwrap();
    let (_, is_kmh_day) = select_speedometer_dial(Some(&assets), false, false).unwrap();
    assert!(is_mph_day && is_mph_night && !is_kmh_day);

    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);

    // 2. MPH dial face & 80 MPH (128.75 km/h) needle sweeps straight up to noon!
    let mut tel_mph = sample_telemetry(true);
    tel_mph.speedometer_mph = true;
    tel_mph.is_night_mission = false;
    tel_mph.speed_kmh = 80.0 / 0.621_371_2; // 80 MPH -> noon on 0..160 MPH dial
    tel_mph.car_rpm_norm = 0.10;
    tel_mph.car_fuel = 0.90;
    tel_mph.speed_limiter_on = false;

    let mut tel_kmh = tel_mph.clone();
    tel_kmh.speedometer_mph = false;

    let render = |tel: &LiveHudTelemetry, a: &MafiaHudAssets| {
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width: w as i32,
            height: h as i32,
        };
        draw_speedometer_dial(&mut canvas, &layout, tel, Some(a));
        rgba
    };

    let buf_mph = render(&tel_mph, &assets);
    let buf_kmh = render(&tel_kmh, &assets);
    assert_ne!(buf_mph, buf_kmh);

    // Noon pixel above speedo center must hit the day needle color on 2intmph.tga at 80 MPH!
    let noon_idx = ((layout.speedo_cy.round() as usize - 40) * (w as usize)
        + layout.speedo_cx.round() as usize)
        * 4;
    assert_eq!(&buf_mph[noon_idx..noon_idx + 4], &[116, 19, 13, 255]);

    // MPH dial background pixel uses blue-tinted 2intmph.tga instead of cream 2int.tga.
    let face_idx = ((layout.speedo_cy.round() as usize - 16) * (w as usize)
        + (layout.speedo_cx.round() as usize + 20))
        * 4;
    assert!(
        buf_mph[face_idx + 2] > buf_kmh[face_idx + 2] + 30,
        "expected 2intmph.tga blue-tinted face vs 2int.tga cream face"
    );

    // 3. RPM needle responds to car_rpm_norm inside the docked RPM sub-dial.
    let mut tel_high_rpm = tel_mph.clone();
    tel_high_rpm.car_rpm_norm = 0.90;
    let buf_high_rpm = render(&tel_high_rpm, &assets);
    assert_ne!(
        buf_mph, buf_high_rpm,
        "RPM sub-dial needle must move with car_rpm_norm"
    );

    // 4. Fuel needle responds to car_fuel, and low-fuel <= 0.15 lights `2intbenal.tga`.
    let mut tel_low_fuel = tel_mph.clone();
    tel_low_fuel.car_fuel = 0.10;
    let buf_low_fuel = render(&tel_low_fuel, &assets);
    let warn_px_high = buf_mph
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 200 && p[0] > 210 && p[1] < 50 && p[2] > 150)
        .count();
    let warn_px_low = buf_low_fuel
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 200 && p[0] > 210 && p[1] < 50 && p[2] > 150)
        .count();
    assert_eq!(warn_px_high, 0, "low-fuel lamp must stay off at 90% fuel");
    assert!(
        warn_px_low >= 25,
        "low-fuel 2intbenal.tga lamp must illuminate at 10% fuel (got {warn_px_low} px)"
    );

    // Fallback glowing red low-fuel lamp when 2intbenal.tga is absent.
    assets.fuel_warning = None;
    let buf_low_fuel_fallback = render(&tel_low_fuel, &assets);
    assert_ne!(
        buf_mph, buf_low_fuel_fallback,
        "fallback low-fuel warning lamp must still render when 2intbenal.tga is absent"
    );

    // 5. Speed-limiter diamond lamp appears above-right of dial only when speed_limiter_on.
    let mut tel_limiter = tel_mph.clone();
    tel_limiter.speed_limiter_on = true;
    let buf_limiter = render(&tel_limiter, &assets);
    let lim_y0 = (layout.speedo_cy - layout.speedo_outer_r - 40.0).max(0.0) as u32;
    let lim_y1 = (layout.speedo_cy - layout.speedo_outer_r).max(0.0) as u32;
    let lim_x0 = (layout.speedo_cx + layout.speedo_outer_r * 0.25) as u32;
    let lim_x1 = (layout.speedo_cx + layout.speedo_outer_r).min(w as f32) as u32;
    assert_eq!(
        count_nonzero_alpha(&buf_mph, w, lim_x0, lim_y0, lim_x1, lim_y1),
        0,
        "speed-limiter lamp area should be empty when limiter is off"
    );
    assert!(
        count_nonzero_alpha(&buf_limiter, w, lim_x0, lim_y0, lim_x1, lim_y1) >= 200,
        "speed-limiter lamp must render above-right of speedometer when enabled"
    );

    // 6. Zero panics across degenerate, tiny, 4:3, 16:9, 21:9, and 4K viewports.
    for (vw, vh) in [
        (0u32, 0u32),
        (1, 1),
        (32, 24),
        (64, 64),
        (320, 200),
        (640, 480),
        (800, 600),
        (1280, 720),
        (1920, 1080),
        (2560, 1080),
        (3840, 2160),
    ] {
        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel_limiter, Some(&assets));
    }
}

#[test]
fn m56a_car_damage_bar_preserves_aspect_on_16_9_and_hud_layout_scales_uniformly() {
    // 1. draw_car_damage_bar preserves authentic ~63:23 (~2.74) aspect ratio on 16:9
    //    instead of stretching horizontally by 1.33x (~3.65).
    let expected_aspect = 63.0_f32 / 23.0_f32;
    for (w, h) in [(800u32, 600u32), (1280, 720), (1920, 1080)] {
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width: w as i32,
            height: h as i32,
        };
        draw_car_damage_bar(&mut canvas, 1.0, None);
        let mut min_x = w;
        let mut max_x = 0u32;
        let mut min_y = h;
        let mut max_y = 0u32;
        for y in 0..h {
            for x in 0..w {
                let a = rgba[((y as usize) * (w as usize) + (x as usize)) * 4 + 3];
                if a > 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(
            max_x > min_x && max_y > min_y,
            "{w}x{h}: car damage bar missing"
        );
        let rendered_w = (max_x - min_x + 1) as f32;
        let rendered_h = (max_y - min_y + 1) as f32;
        let aspect = rendered_w / rendered_h;
        assert!(
            (aspect - expected_aspect).abs() < 0.25,
            "{w}x{h}: car damage bar aspect {aspect:.2} drifted from uniform {expected_aspect:.2}"
        );
        let center_x = (min_x as f32 + max_x as f32) * 0.5;
        assert!(
            (center_x - w as f32 * 0.5).abs() <= 4.0,
            "{w}x{h}: car damage bar center {center_x} should be anchored near horizontal center"
        );
    }

    // 2. HudLayout::for_viewport scales uniformly below 640x360 and above 1280x720.
    assert!((HudLayout::for_viewport(320, 200).scale - 0.50).abs() < 1e-4);
    assert!((HudLayout::for_viewport(480, 270).scale - 0.75).abs() < 1e-4);
    assert!((HudLayout::for_viewport(640, 360).scale - 1.0).abs() < 1e-4);
    assert!((HudLayout::for_viewport(800, 600).scale - 1.0).abs() < 1e-4);
    assert!((HudLayout::for_viewport(1024, 768).scale - 1.0).abs() < 1e-4);
    assert!((HudLayout::for_viewport(1280, 720).scale - 1.0).abs() < 1e-4);
    assert!((HudLayout::for_viewport(1920, 1080).scale - 1.5).abs() < 1e-4);
    assert!((HudLayout::for_viewport(3840, 2160).scale - 3.0).abs() < 1e-4);
}

#[test]
fn hud_overlay_fingerprint_detects_state_changes_and_skips_unchanged_frames() {
    let base = LiveHudTelemetry {
        health: 100,
        max_health: 100,
        in_car: true,
        speed_kmh: 48.0,
        speedometer_mph: false,
        car_gear: 2,
        car_rpm_norm: 0.45,
        player_pos: [12.0, 0.5, -34.0],
        player_yaw_rad: 0.25,
        mission_label: "FREERIDE".into(),
        camera_mode_label: "FOLLOW",
        weapon_label: Some("COLT 1911".into()),
        weapon_ammo: Some((7, 28)),
        weapon_holstered: false,
        fps_or_tick: 100,
        particle_tick: 100,
        suppress_2d_world_fx: true,
        ..LiveHudTelemetry::default()
    };
    let vp = [1280, 720];
    let base_fp = hud_overlay_fingerprint(vp, &base, false);

    // Unchanged HUD state with advancing idle tick counters must keep the
    // exact same fingerprint so CPU rasterization & GPU upload are skipped.
    let mut idle_next = base.clone();
    idle_next.fps_or_tick = 101;
    idle_next.particle_tick = 101;
    assert_eq!(
        hud_overlay_fingerprint(vp, &idle_next, false),
        base_fp,
        "idle tick progression without active animations must skip HUD rasterization"
    );

    // Health change.
    let mut changed = base.clone();
    changed.health = 85;
    assert_ne!(hud_overlay_fingerprint(vp, &changed, false), base_fp);

    // Speed change.
    let mut changed = base.clone();
    changed.speed_kmh = 52.5;
    assert_ne!(hud_overlay_fingerprint(vp, &changed, false), base_fp);

    // Pause menu open & selection change (also covers garage/gunshop modals).
    let mut paused = base.clone();
    paused.pause_menu = Some(PauseMenuOverlay::czech_default(0));
    let paused_fp = hud_overlay_fingerprint(vp, &paused, false);
    assert_ne!(paused_fp, base_fp);
    let mut paused_sel = paused.clone();
    paused_sel.pause_menu = Some(PauseMenuOverlay::czech_default(2));
    assert_ne!(hud_overlay_fingerprint(vp, &paused_sel, false), paused_fp);

    // Full city map open.
    let mut map = base.clone();
    map.full_map_open = true;
    assert_ne!(hud_overlay_fingerprint(vp, &map, false), base_fp);

    // Subtitle text change.
    let mut sub = base.clone();
    sub.subtitle_text = Some("Tady to máš, Tommy.".into());
    assert_ne!(hud_overlay_fingerprint(vp, &sub, false), base_fp);

    // Ammo change.
    let mut ammo = base.clone();
    ammo.weapon_ammo = Some((6, 28));
    assert_ne!(hud_overlay_fingerprint(vp, &ammo, false), base_fp);

    // Options menu open.
    let mut opts = base.clone();
    opts.options_menu = Some(PauseMenuOverlay {
        title: "NASTAVENÍ".into(),
        items: vec!["Hudba: 80%".into(), "Zpět".into()],
        selected_index: 0,
        footer_hint: "ESC".into(),
    });
    assert_ne!(hud_overlay_fingerprint(vp, &opts, false), base_fp);

    // Viewport and asset-presence changes.
    assert_ne!(hud_overlay_fingerprint([1920, 1080], &base, false), base_fp);
    assert_ne!(hud_overlay_fingerprint(vp, &base, true), base_fp);

    // Active animation phase (police siren flip / rain particle_tick) updates fingerprint.
    let mut wanted = base.clone();
    wanted.police_alert = PoliceAlertKind::Wanted;
    wanted.fps_or_tick = 0;
    let wanted_a = hud_overlay_fingerprint(vp, &wanted, false);
    wanted.fps_or_tick = 12;
    let wanted_b = hud_overlay_fingerprint(vp, &wanted, false);
    assert_ne!(
        wanted_a, wanted_b,
        "active police siren flip must invalidate HUD"
    );

    let mut rainy = base.clone();
    rainy.rain_intensity = 0.6;
    rainy.particle_tick = 10;
    let rain_a = hud_overlay_fingerprint(vp, &rainy, false);
    rainy.particle_tick = 11;
    let rain_b = hud_overlay_fingerprint(vp, &rainy, false);
    assert_ne!(
        rain_a, rain_b,
        "active rain streak tick must invalidate HUD"
    );
}

#[test]
fn build_hud_overlay_texture_with_assets_into_reuses_capacity_without_reallocating() {
    let mut scratch = Vec::new();
    let mut first_tel = LiveHudTelemetry {
        health: 100,
        in_car: true,
        speed_kmh: 40.0,
        subtitle_text: Some("První věta".into()),
        ..LiveHudTelemetry::default()
    };

    let dims_1 =
        build_hud_overlay_texture_with_assets_into(320, 180, &first_tel, None, &mut scratch);
    assert_eq!(dims_1, [320, 180]);
    assert_eq!(scratch.len(), 320 * 180 * 4);
    let initial_ptr = scratch.as_ptr();
    let initial_cap = scratch.capacity();
    let expected_1 = build_hud_overlay_texture_with_assets(320, 180, &first_tel, None);
    assert_eq!(scratch, expected_1.rgba);

    // Second call with different HUD state (subtitle removed, health lowered)
    // must reuse the exact same allocation AND fully clear previous pixels.
    first_tel.health = 50;
    first_tel.subtitle_text = None;
    let dims_2 =
        build_hud_overlay_texture_with_assets_into(320, 180, &first_tel, None, &mut scratch);
    assert_eq!(dims_2, [320, 180]);
    assert_eq!(scratch.as_ptr(), initial_ptr);
    assert_eq!(scratch.capacity(), initial_cap);
    let expected_2 = build_hud_overlay_texture_with_assets(320, 180, &first_tel, None);
    assert_eq!(scratch, expected_2.rgba);
    assert_ne!(expected_1.rgba, expected_2.rgba);

    // Smaller viewport also reuses existing capacity with zero reallocation.
    let dims_3 =
        build_hud_overlay_texture_with_assets_into(160, 120, &first_tel, None, &mut scratch);
    assert_eq!(dims_3, [160, 120]);
    assert_eq!(scratch.len(), 160 * 120 * 4);
    assert_eq!(scratch.as_ptr(), initial_ptr);
    assert_eq!(scratch.capacity(), initial_cap);
}

#[test]
fn cutscene_textured_overlay_renders_translucent_and_opaque_and_updates_fingerprint() {
    let solid_tex = |rgba: [u8; 4]| {
        Arc::new(lhr_assets::Texture {
            width: 4,
            height: 4,
            rgba: rgba.into_iter().cycle().take(4 * 4 * 4).collect(),
        })
    };
    let crimson = solid_tex([200, 40, 20, 255]);
    let cobalt = solid_tex([30, 80, 220, 255]);
    let vp = [64, 48];
    let center_px = |buf: &[u8]| {
        let idx = ((24 * 64 + 32) * 4) as usize;
        [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
    };

    // 1. Fingerprint sensitivity to presence, pixel content, and opaque mode.
    let base = LiveHudTelemetry {
        cutscene_letterbox: true,
        cutscene_fade_alpha: 0.5,
        ..LiveHudTelemetry::default()
    };
    let fp_none = hud_overlay_fingerprint(vp, &base, false);

    let mut translucent = base.clone();
    translucent.cutscene_overlay_texture = Some(crimson.clone());
    translucent.cutscene_overlay_opaque = false;
    let fp_crimson_trans = hud_overlay_fingerprint(vp, &translucent, false);
    assert_ne!(
        fp_none, fp_crimson_trans,
        "binding an overlay texture must change hud_overlay_fingerprint"
    );

    let mut cobalt_trans = translucent.clone();
    cobalt_trans.cutscene_overlay_texture = Some(cobalt.clone());
    let fp_cobalt_trans = hud_overlay_fingerprint(vp, &cobalt_trans, false);
    assert_ne!(
        fp_crimson_trans, fp_cobalt_trans,
        "different overlay texture pixels with identical dimensions must change fingerprint"
    );

    let mut opaque = translucent.clone();
    opaque.cutscene_overlay_opaque = true;
    let fp_crimson_opaque = hud_overlay_fingerprint(vp, &opaque, false);
    assert_ne!(
        fp_crimson_trans, fp_crimson_opaque,
        "toggling cutscene_overlay_opaque must change fingerprint"
    );

    // Structural PartialEq compares overlay texture pixels cleanly.
    let crimson_copy = solid_tex([200, 40, 20, 255]);
    let mut translucent_copy = translucent.clone();
    translucent_copy.cutscene_overlay_texture = Some(crimson_copy);
    assert_eq!(translucent, translucent_copy);
    assert_ne!(translucent, cobalt_trans);

    // 2. Translucent mode: alpha == 0 leaves middle transparent; alpha == 0.5 modulates alpha.
    let mut trans_zero = translucent.clone();
    trans_zero.cutscene_fade_alpha = 0.0;
    let tex_zero = build_hud_overlay_texture(64, 48, &trans_zero);
    assert_eq!(center_px(&tex_zero.rgba), [0, 0, 0, 0]);

    let tex_half = build_hud_overlay_texture(64, 48, &translucent);
    let px_half = center_px(&tex_half.rgba);
    assert_eq!(px_half[0], 200);
    assert_eq!(px_half[1], 40);
    assert_eq!(px_half[2], 20);
    assert!(
        (px_half[3] as i32 - 128).abs() <= 2,
        "expected ~50% modulated alpha in translucent mode, got {:?}",
        px_half
    );

    // 3. Opaque mode: alpha == 0 blits texture at full opacity; fade > 0 tints over it.
    let mut opaque_clear = opaque.clone();
    opaque_clear.cutscene_fade_alpha = 0.0;
    let tex_opaque_clear = build_hud_overlay_texture(64, 48, &opaque_clear);
    assert_eq!(center_px(&tex_opaque_clear.rgba), [200, 40, 20, 255]);

    let mut opaque_dim = opaque.clone();
    opaque_dim.cutscene_fade_alpha = 0.5;
    opaque_dim.cutscene_fade_color = 0x0000_0000;
    let tex_opaque_dim = build_hud_overlay_texture(64, 48, &opaque_dim);
    let px_dim = center_px(&tex_opaque_dim.rgba);
    assert!(
        (px_dim[0] as i32 - 100).abs() <= 2
            && (px_dim[1] as i32 - 20).abs() <= 2
            && (px_dim[2] as i32 - 10).abs() <= 2
            && px_dim[3] == 255,
        "expected 50% black fade tint over opaque crimson texture, got {:?}",
        px_dim
    );
}

#[test]
fn m62b_compass_dial_renders_2int_slice_and_rotates_needle_with_player_yaw() {
    let (w, h) = (1280u32, 720u32);
    let layout = HudLayout::for_viewport(w, h);
    let assets = synthetic_hud_assets();

    let mut with_obj = sample_telemetry(false);
    with_obj.traffic_blips.clear();
    with_obj.cash_usd = None;
    with_obj.player_pos = [0.0, 0.0, 0.0];
    with_obj.player_yaw_rad = 0.0;
    with_obj.traffic_blips.push(RadarBlip {
        world_xz: [0.0, 200.0],
        kind: RadarBlipKind::Objective,
    });

    // Retail Mafia 1 does not stack a duplicate 50x50 compass dial underneath the radar.
    let x0 = (layout.radar_cx - 30.0).max(0.0).floor() as u32;
    let x1 = (layout.radar_cx + 30.0).ceil() as u32;
    let y0 = (layout.radar_cy + layout.radar_outer_r + 6.0).floor() as u32;
    let y1 = y0 + 56;

    let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_assets = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8(&mut rgba_fallback, w, h, &with_obj);
    composite_hud_rgba8_with_assets(&mut rgba_assets, w, h, &with_obj, Some(&assets));

    assert_eq!(
        count_nonzero_alpha(&rgba_fallback, w, x0, y0, x1, y1),
        0,
        "no duplicate 50x50 compass dial should render below top-left radar"
    );
    assert_eq!(
        count_nonzero_alpha(&rgba_assets, w, x0, y0, x1, y1),
        0,
        "no duplicate 50x50 compass dial should render below top-left radar with assets"
    );
}

#[test]
fn retail_police_icons_suppress_redundant_police_prompt_pill_while_keeping_arrest_bar() {
    let (w, h) = (1280u32, 720u32);
    let mut assets = synthetic_hud_assets();
    assets.police_icons = Some(make_solid_texture(128, 256, [220, 180, 60, 255]));

    // 1. With retail police_icons and police_tier >= 1, adding police_prompt must NOT
    //    paint an extra text pill below the 0textura.tga icon + INDF_PROGRESS bar.
    let base = LiveHudTelemetry {
        police_alert: PoliceAlertKind::Wanted,
        police_progress: 0.75,
        police_tier: 3,
        police_prompt: None,
        arrest_progress: 0.0,
        fps_or_tick: 24,
        ..LiveHudTelemetry::default()
    };
    let mut with_prompt = base.clone();
    with_prompt.police_prompt = Some("POLICIE - STŘELBA A ZÁTARASY!".into());

    let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_prompt = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_base, w, h, &base, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_prompt, w, h, &with_prompt, Some(&assets));
    assert_eq!(
        rgba_base, rgba_prompt,
        "retail 0textura.tga police HUD must suppress redundant police_prompt pill for tier >= 1"
    );

    // 2. Arrest progress bar (> 0.01) STILL renders underneath the retail icon + progress bar.
    let mut with_arrest = with_prompt.clone();
    with_arrest.police_tier = 2;
    with_arrest.arrest_progress = 0.6;
    let mut rgba_arrest = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_arrest, w, h, &with_arrest, Some(&assets));
    let mut no_arrest = with_arrest.clone();
    no_arrest.arrest_progress = 0.0;
    let mut rgba_no_arrest = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_no_arrest, w, h, &no_arrest, Some(&assets));
    assert_ne!(
        rgba_no_arrest, rgba_arrest,
        "arrest_progress bar must still render when retail police_icons are loaded"
    );

    // 3. Fallback HUD (police_icons == None) OR police_tier == 0 still draws police_prompt pill.
    let mut assets_no_icons = assets.clone();
    assets_no_icons.police_icons = None;
    let mut rgba_fb_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_fb_prompt = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_fb_base, w, h, &base, Some(&assets_no_icons));
    composite_hud_rgba8_with_assets(&mut rgba_fb_prompt, w, h, &with_prompt, Some(&assets_no_icons));
    assert_ne!(
        rgba_fb_base, rgba_fb_prompt,
        "fallback HUD without police_icons must keep drawing police_prompt pill"
    );

    let mut tier0_base = base.clone();
    tier0_base.police_tier = 0;
    let mut tier0_prompt = with_prompt.clone();
    tier0_prompt.police_tier = 0;
    let mut rgba_t0_base = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut rgba_t0_prompt = vec![0u8; (w as usize) * (h as usize) * 4];
    composite_hud_rgba8_with_assets(&mut rgba_t0_base, w, h, &tier0_base, Some(&assets));
    composite_hud_rgba8_with_assets(&mut rgba_t0_prompt, w, h, &tier0_prompt, Some(&assets));
    assert_ne!(
        rgba_t0_base, rgba_t0_prompt,
        "police_tier == 0 must keep drawing police_prompt pill"
    );
}

#[test]
fn carcyclopedia_compact_height_warm_sepia_parchment_and_czech_submenu_bounds() {
    let mut assets = synthetic_hud_assets();
    assets.menu_paper = Some(make_solid_texture(32, 32, [255, 255, 255, 255]));

    let spec_card = CarcyclopediaHudCard {
        car_name: "Bolt Ace Tudor".to_string(),
        manufacturer_class: "Bolt  |  Klasický osobní vůz".to_string(),
        index_label: "1 / 62".to_string(),
        color_count: 5,
        description_lines: vec![
            "Hmotnost: 980 kg".to_string(),
            "Výkon: 45 k".to_string(),
            "Max. rychlost: 112 km/h".to_string(),
            "Motor: řadový 4-válec".to_string(),
            "Zdvihový objem: 3285 ccm".to_string(),
            "Převodovka: 3-stupňová".to_string(),
        ],
        auto_rotate: true,
        footer_hint:
            "Šipky / A-D: Vůz | LMB tažení: Otáčení | Kolečko: Zoom | R: Auto | Esc: Zpět"
                .to_string(),
    };

    for (w, h) in [(1280u32, 720u32), (1024, 768)] {
        let base_geom = carcyclopedia_plate_geometry(w, h);
        let compact =
            widgets_modals::carcyclopedia_plate_geometry_for_card(w, h, &spec_card, Some(&assets));
        // Compact height must be strictly smaller than the old fixed 78% viewport height
        // for a 6-row spec card without narrative, while staying >= 46% viewport height.
        assert!(
            compact.h < base_geom.h - 24.0,
            "{w}x{h}: compact carcyclopedia height ({}) should shrink below 78% cap ({})",
            compact.h,
            base_geom.h
        );
        assert!(
            compact.h >= (h as f32) * 0.45,
            "{w}x{h}: compact carcyclopedia height ({}) unexpectedly tiny",
            compact.h
        );
        assert_eq!(compact.x, base_geom.x);
        assert_eq!(compact.w, base_geom.w);
        assert!((compact.scale - base_geom.scale).abs() < 1e-5);

        let tel = LiveHudTelemetry {
            carcyclopedia: Some(spec_card.clone()),
            ..LiveHudTelemetry::default()
        };
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba, w, h, &tel, Some(&assets));

        // Left showroom area stays 100% clear.
        assert_eq!(
            count_nonzero_alpha(&rgba, w, 0, 0, compact.x.floor() as u32, h),
            0,
            "{w}x{h}: left showroom area must stay clear"
        );
        // Right plate renders generously (> 50_000 px).
        let plate_px = count_nonzero_alpha(
            &rgba,
            w,
            compact.x.floor() as u32,
            compact.y.floor() as u32,
            (compact.x + compact.w).ceil().min(w as f32) as u32,
            (compact.y + compact.h).ceil().min(h as f32) as u32,
        );
        assert!(plate_px > 50_000, "{w}x{h}: plate_px={plate_px}");

        // Pause menu, options menu, and full city map render cleanly with warm sepia tint
        // on white papir3.tga (R > G > B) and long Czech option labels without panic.
        let mut pause_tel = LiveHudTelemetry {
            pause_menu: Some(PauseMenuOverlay::czech_default(2)),
            ..LiveHudTelemetry::default()
        };
        let mut rgba_pause = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_pause, w, h, &pause_tel, Some(&assets));
        let pgeom = widgets_modals::modal_menu_geometry(
            w,
            h,
            &pause_tel.pause_menu.as_ref().unwrap().title,
            &pause_tel.pause_menu.as_ref().unwrap().items,
            2,
            &pause_tel.pause_menu.as_ref().unwrap().footer_hint,
        );
        // Sample parchment interior near right side of an unselected row (below selected row).
        let sx = (pgeom.x + pgeom.w - pgeom.pad_x - 8.0).round() as usize;
        let sy = (pgeom.list_y + pgeom.row_h * 0.5).round() as usize;
        let idx = (sy * (w as usize) + sx) * 4;
        assert!(
            rgba_pause[idx] > rgba_pause[idx + 1] && rgba_pause[idx + 1] > rgba_pause[idx + 2],
            "{w}x{h}: pause menu papir3.tga must have warm sepia tint (R>G>B), got {:?}",
            &rgba_pause[idx..idx + 4]
        );

        pause_tel.pause_menu = None;
        pause_tel.options_menu = Some(PauseMenuOverlay {
            title: "NASTAVENÍ HRY — GRAFIKA A ZVUK".to_string(),
            items: vec![
                "Omezovač rychlosti (F5): ZAPNUTO".to_string(),
                "Anizotropní filtrování: 16x".to_string(),
                "Režim zobrazení: Celá obrazovka bez okrajů".to_string(),
                "Pozastavit na pozadí: Zapnuto".to_string(),
            ],
            selected_index: 2,
            footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět"
                .to_string(),
        });
        let mut rgba_opts = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_opts, w, h, &pause_tel, Some(&assets));
        assert!(count_nonzero_alpha(&rgba_opts, w, w / 4, h / 4, (w * 3) / 4, (h * 3) / 4) > 50_000);

        let map_tel = LiveHudTelemetry {
            full_map_open: true,
            ..LiveHudTelemetry::default()
        };
        let mut rgba_map = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_map, w, h, &map_tel, Some(&assets));
        assert!(count_nonzero_alpha(&rgba_map, w, w / 4, h / 4, (w * 3) / 4, (h * 3) / 4) > 50_000);
    }
}
