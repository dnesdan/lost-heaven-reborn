use super::*;
use crate::native_precision::Pc24PrecisionState;
use crate::session_hud_overlay::tests::synthetic_hud_assets;

const VIEWPORTS: &[(u32, u32)] = &[
    (320, 200),
    (480, 854),
    (640, 360),
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3440, 1440),
    (3840, 2160),
];

fn racing() -> LiveHudTelemetry {
    LiveHudTelemetry {
        championship_hud: Some(ChampionshipHudOverlay {
            progress: Some(ChampionshipProgress {
                round: 2,
                lap: 3,
                laps: 5,
                position: 2,
                lap_ms: 72_349,
            }),
            best_lap_label: "01:11.90".into(),
            ..Default::default()
        }),
        player_pos: [-120.0, 0.0, -60.0],
        race_route: Some(vec![
            [-120.0, -60.0],
            [120.0, -60.0],
            [120.0, 60.0],
            [-120.0, 60.0],
        ]),
        traffic_blips: vec![
            RadarBlip {
                world_xz: [-120.0, 60.0],
                kind: RadarBlipKind::Pursuer,
            },
            RadarBlip {
                world_xz: [120.0, -60.0],
                kind: RadarBlipKind::Objective,
            },
        ],
        objective_distance_m: Some(240.0),
        mission_banner: Some("POSLEDNÍ KOLO!".into()),
        ..Default::default()
    }
}

fn rendered(tel: &LiveHudTelemetry, assets: Option<&MafiaHudAssets>) -> Vec<u8> {
    let mut rgba = vec![0; 1024 * 768 * 4];
    composite_hud_rgba8_with_assets(&mut rgba, 1024, 768, tel, assets);
    rgba
}

#[test]
fn session_uses_live_championship_order_and_timer_instead_of_story_panels() {
    let root = std::env::temp_dir().join(format!("lhr-race-hud-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session.enable_racing_championship().unwrap();
    session.championship_confirm_or_advance().unwrap();
    let champ = &mut session.gameplay_tick_state_mut().championship;
    champ.live_position = 3;
    champ.current_lap_ms = 76_999;
    champ.best_lap_ms = Some(68_888);
    let hud = telemetry_from_session_with_text(
        &session,
        None,
        true,
        0.0,
        1,
        0.0,
        [0.0; 3],
        0.0,
        "mise06-autodrom",
        "CHASE",
        1,
    );
    std::fs::remove_dir(&root).unwrap();
    let overlay = hud.championship_hud.as_ref().unwrap();
    let progress = overlay.progress.unwrap();
    assert_eq!((progress.position, progress.lap_ms), (3, 76_999));
    assert_eq!(overlay.best_lap_label, "01:08.88");
    assert!(hud.chapter_banner.is_none() && hud.objective_text.is_none());
    assert!(hud.weapon_label.is_none() && hud.weapon_ammo.is_none());
    assert_eq!(
        hud.traffic_blips
            .iter()
            .filter(|b| b.kind == RadarBlipKind::Objective)
            .count(),
        1
    );
    assert_eq!(
        hud.traffic_blips
            .iter()
            .filter(|b| b.kind == RadarBlipKind::Pursuer)
            .count(),
        3
    );
    assert_eq!(
        hud.mission_banner.as_deref(),
        session.gameplay_tick_state().championship.active_banner()
    );
    assert!(hud.race_route.is_none() && hud.vehicle_fire_warning_ms.is_none());
}

#[test]
fn readout_and_two_timed_messages_stay_clear_of_radar_and_dial() {
    let assets = synthetic_hud_assets();
    let mut tel = racing();
    tel.mission_banner = Some("ZÁVOD 2/3: Autodrom — Obrácený okruh — START!".into());
    tel.status_toast = Some("Nový nejrychlejší čas kola".into());
    for &(w, h) in VIEWPORTS {
        let layout = HudLayout::for_telemetry(w, h, &tel);
        let band = Band::strip(w as f32, &layout);
        let sc = layout.scale;
        assert!(band.x > layout.radar_cx + layout.radar_outer_r + 4.0 * sc);
        assert!(band.x + band.w < w as f32);
        assert!(strip_bottom(&layout) + 82.0 * sc < layout.speedo_cy - layout.speedo_outer_r);
        let rows = (170.0 * sc).ceil() as i32;
        let mut pixels = vec![0; rows as usize * w as usize * 4];
        let mut canvas = Canvas {
            rgba: &mut pixels,
            width: w as i32,
            height: rows,
        };
        draw_strip(
            &mut canvas,
            &layout,
            &tel,
            tel.championship_hud.as_ref().unwrap(),
            Some(&assets),
        );
        for (i, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
            let ink = row
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter(|(_, p)| p[3] != 0);
            for (x, _) in ink {
                assert!(
                    x as f32 >= band.x.floor() && (x as f32) < (band.x + band.w + 2.0 * sc).ceil(),
                    "readout overflow at {w}x{h}, ({x},{i})"
                );
            }
        }
        for logical_y in [38.0, 101.0, 144.0] {
            let y = (logical_y * sc) as usize;
            let x = (band.x + band.w * 0.5) as usize;
            assert_ne!(
                pixels[(y * w as usize + x) * 4 + 3],
                0,
                "missing row {logical_y} at {w}x{h}"
            );
        }
    }
    assert_eq!(scale(3840.0, 2160.0), 3.0 * scale(1280.0, 720.0));
}

#[test]
fn map_projects_closed_course_gate_and_rival_and_never_samples_city() {
    let mut tel = racing();
    let mut assets = synthetic_hud_assets();
    let with_city = rendered(&tel, Some(&assets));
    assets.city_map = None;
    assert_eq!(with_city, rendered(&tel, Some(&assets)));
    let map = Circuit::fit(tel.race_route.as_ref().unwrap(), Vec2::splat(92.0), 61.0).unwrap();
    for (world, expected) in [
        ([-120.0, 0.0], COL_IVORY), // Closing segment from final point to first.
        ([120.0, -60.0], COL_RADAR_OBJECTIVE_GOLD),
        ([-120.0, 60.0], COL_RADAR_PURSUER_CRIMSON),
    ] {
        let p = map.project(world);
        let i = (p.y as usize * 1024 + p.x as usize) * 4;
        assert_eq!(&with_city[i..i + 4], &expected);
    }
    assert_eq!(gate_direction(&tel), Some(Vec2::X));
    tel.player_yaw_rad = std::f32::consts::FRAC_PI_2;
    assert!(gate_direction(&tel).unwrap().abs_diff_eq(Vec2::NEG_Y, 1e-6));
    assert_ne!(with_city, rendered(&tel, Some(&assets)));
    tel.traffic_blips[1].world_xz = [-120.0, -60.0];
    assert!(gate_direction(&tel).is_none());
    assert!(Circuit::fit(&[[0.0; 2]; 3], Vec2::ZERO, 1.0).is_none());
    assert!(Circuit::fit(&[[f32::NAN; 2]; 3], Vec2::ZERO, 1.0).is_none());
}

#[test]
fn all_three_rivals_and_the_gate_remain_visible_on_a_tight_starting_grid() {
    let mut tel = racing();
    let start = [-120.0, -60.0];
    tel.traffic_blips = vec![
        RadarBlip {
            world_xz: start,
            kind: RadarBlipKind::Pursuer
        };
        3
    ];
    tel.traffic_blips.push(RadarBlip {
        world_xz: start,
        kind: RadarBlipKind::Objective,
    });
    let rgba = rendered(&tel, None);
    let count = |color: [u8; 4]| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == color)
            .count()
    };
    // At nominal scale a solid 3.1 px rival dot contributes 19–24 fully
    // covered pixels. Two visible dots cannot pass this threshold.
    assert!(count(COL_RADAR_PURSUER_CRIMSON) >= 50);
    assert!(count(COL_RADAR_OBJECTIVE_GOLD) >= 30);
    let map = Circuit::fit(tel.race_route.as_ref().unwrap(), Vec2::splat(92.0), 61.0).unwrap();
    let player = map.project(start);
    let mut placed = Vec::new();
    for blip in &tel.traffic_blips {
        let p = map.marker_position(player, Some(player), &placed, 1.0);
        assert!(p.distance(player) >= 14.0 && p.distance(map.center) <= 64.0);
        assert!(placed.iter().all(|(_, prior)| p.distance(*prior) >= 11.0));
        placed.push((blip.kind, p));
    }
}

#[test]
fn image_backed_day_and_night_dials_exclude_adjacent_cells_and_sweep_through_noon() {
    let mut atlas = lhr_assets::Texture {
        width: 256,
        height: 256,
        rgba: [25, 238, 37, 0].repeat(256 * 256),
    };
    for y in 2..162 {
        for x in 95..255 {
            let i = (y * 256 + x) * 4;
            atlas.rgba[i..i + 4].copy_from_slice(&[172, 128, 104, 0]);
        }
    }
    let assets = MafiaHudAssets {
        tachometer_day: Some(atlas.clone()),
        tachometer_night: Some(atlas),
        ..Default::default()
    };
    let layout = HudLayout::for_viewport(640, 480);
    for (night, expected) in [(false, [116, 19, 13, 255]), (true, [220, 42, 32, 255])] {
        let tel = LiveHudTelemetry {
            in_car: true,
            speed_kmh: 120.0,
            is_night_mission: night,
            ..Default::default()
        };
        let mut pixels = vec![0; 640 * 480 * 4];
        let mut canvas = Canvas {
            rgba: &mut pixels,
            width: 640,
            height: 480,
        };
        draw_speedometer_dial(&mut canvas, &layout, &tel, Some(&assets));
        assert!(!pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[1] > 220 && p[0] < 60));
        let i = ((layout.speedo_cy as usize - 40) * 640 + layout.speedo_cx as usize) * 4;
        assert_eq!(&pixels[i..i + 4], &expected);
    }
}

#[test]
fn championship_suppresses_stale_story_panels_but_keeps_distinct_timed_messages() {
    let mut tel = racing();
    let base = rendered(&tel, None);
    tel.chapter_banner = Some("KAPITOLA 6".into());
    tel.objective_text = Some("Šampionát 2/3".into());
    tel.weapon_label = Some("COLT 1911".into());
    tel.status_toast = Some("poslední kolo!".into());
    assert_eq!(base, rendered(&tel, None));
    tel.status_toast = Some("Změna pořadí".into());
    assert_ne!(base, rendered(&tel, None));
    tel.vehicle_fire_warning_ms = Some(1_001);
    let burning = rendered(&tel, None);
    tel.mission_banner = None;
    tel.status_toast = None;
    assert_eq!(burning, rendered(&tel, None));
    tel.vehicle_fire_warning_ms = Some(1_000);
    assert_ne!(burning, rendered(&tel, None));
    tel.vehicle_fire_warning_ms = None;
    assert_ne!(base, rendered(&tel, None));
}

#[test]
fn fire_warning_rounds_up_and_avoids_police_story_and_objective() {
    for (ms, seconds) in [
        (1, 1),
        (1000, 1),
        (1001, 2),
        (5000, 5),
        (u32::MAX, 4_294_968),
    ] {
        assert!(fire_label(ms).ends_with(&format!("{seconds} s")));
    }
    let mut tel = LiveHudTelemetry {
        objective_text: Some("Jeď na místo určení a doprav tam cestující.".into()),
        police_prompt: Some("POLICIE — ZASTAVTE".into()),
        police_alert: PoliceAlertKind::Wanted,
        mission_banner: Some("ÚTĚK PŘED POLICIÍ".into()),
        ..Default::default()
    };
    let before = rendered(&tel, None);
    tel.vehicle_fire_warning_ms = Some(2500);
    assert_ne!(before, rendered(&tel, None));
    let assets = synthetic_hud_assets();
    for &(w, h) in VIEWPORTS {
        let layout = HudLayout::for_telemetry(w, h, &tel);
        let mission = mission_banner_geometry(w, h, &layout, &tel).unwrap();
        for font in [None, hud_font(Some(&assets))] {
            let warning = warning_band(w, h, &layout, &tel, font);
            let objective = objectives::card_geometry(w, h, &layout, &tel, font).unwrap();
            assert!(warning.y >= mission.y + mission.h);
            assert!(
                warning.x >= layout.radar_cx + layout.radar_outer_r
                    || warning.y >= layout.radar_cy + layout.radar_outer_r
            );
            assert!(warning.x + warning.w <= objective.x || warning.y >= objective.y + objective.h);
            assert!(warning.y + 34.0 * warning.sc <= h as f32);
        }
    }
}
