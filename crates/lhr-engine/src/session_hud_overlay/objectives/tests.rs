use super::*;
use crate::session_hud_overlay::tests::synthetic_hud_assets;
use std::f32::consts::FRAC_PI_2;

struct Lookup;

impl HudTextLookup for Lookup {
    fn lookup_hud_text(&self, id: u32) -> Option<String> {
        let raw = match id {
            1 => "Navštiv kancelář.",
            2 => "Najdi klíč.",
            3 => "Vyhledej správce a zeptej se ho na hosty.~~Počkej na odpověď.",
            4 => "  $  ",
            _ => return None,
        };
        Some(clean_hud_localized_text(raw))
    }
}

fn mission() -> LiveHudTelemetry {
    LiveHudTelemetry {
        objective_text: resolve_staged_objective(&[3, 0, 4, 1, 2], Some(&Lookup)),
        objective_distance_m: Some(548.1),
        ..Default::default()
    }
}

#[test]
fn localized_objectives_keep_vm_order_and_internal_line_breaks() {
    assert_eq!(
        entries(&mission()),
        [
            "Vyhledej správce a zeptej se ho na hosty.\nPočkej na odpověď.",
            "Navštiv kancelář.",
            "Najdi klíč.",
        ]
    );
    assert_eq!(resolve_staged_objective(&[0, 4], Some(&Lookup)), None);
    assert_eq!(resolve_staged_objective(&[1, 2], None), None);
}

#[test]
fn compact_rows_and_complete_map_list_fit_without_overlap() {
    let assets = synthetic_hud_assets();
    let mut hud = mission();
    hud.police_alert = PoliceAlertKind::Wanted;
    hud.police_prompt = Some("POLICIE - ZASTAVTE".into());
    hud.arrest_progress = 0.5;
    hud.mission_banner =
        Some("Dlouhé oznámení uprostřed obrazovky o právě dokončené části mise".into());
    hud.status_toast = Some("Dlouhá zpráva o průběhu mise ".repeat(4));
    for (w, h) in [
        (800, 600),
        (1024, 768),
        (1280, 720),
        (1920, 1080),
        (2560, 1440),
        (3440, 1440),
        (3840, 2160),
    ] {
        let layout = HudLayout::for_viewport(w, h);
        let banner = mission_banner_geometry(w, h, &layout, &hud).unwrap();
        let (vw, vh) = (w as f32, h as f32);
        let sc = race::scale(vw, vh);
        for font in [None, hud_font(Some(&assets))] {
            let card = card_geometry(w, h, &layout, &hud, font).unwrap();
            let body = Lettering::new(font, 16.0 * sc);
            assert!(card.x > layout.radar_cx + layout.radar_outer_r);
            assert!(card.x + card.w < vw && card.y + card.h < vh * 0.55);
            assert!(card.x > banner.x + banner.w || card.y > banner.y + banner.h);
            assert!(
                card.x > vw * 0.5 + 120.0
                    || card.y > top_center_status_bottom(w, h, &layout, &hud).unwrap()
            );
            assert_eq!(card.map_keys, "M / TAB");
            assert!(card.label.contains("548 m"));
            assert_eq!(card.lines.len(), 3);
            for (line, start) in card
                .lines
                .iter()
                .zip(["1. Vyhledej", "2. Navštiv", "3. Najdi"])
            {
                assert!(line.starts_with(start), "{w}x{h} {line}");
                assert!(body.width(line) <= card.w - 2.0 * card.pad_x);
            }
            assert!(card.lines[0].ends_with("..."));

            let map_w = vw * 0.82 - 30.0;
            let map_h = vh * 0.82 - 123.0;
            let list = MapList::layout(&hud, font, map_w, map_h, sc).unwrap();
            assert!(list.column_w + 12.0 * sc < map_w * 0.5);
            assert!(list.lines.len() <= list.page_size);
            let mut shown: Vec<String> = Vec::new();
            for (number, line) in &list.lines {
                if *number != 0 {
                    shown.push(String::new());
                    assert_eq!(*number, shown.len());
                }
                assert!(
                    list.body.width(line) + list.gutter + 2.0 * list.body.height <= list.column_w
                );
                let entry = shown.last_mut().unwrap();
                if !entry.is_empty() {
                    entry.push(' ');
                }
                entry.push_str(line);
            }
            assert_eq!(
                shown,
                entries(&hud)
                    .iter()
                    .map(|s| s.replace('\n', " "))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn compact_summary_keeps_the_count_clock_and_map_hint_for_more_than_three_tasks() {
    let mut hud = mission();
    let text = hud.objective_text.as_mut().unwrap();
    text.insert_str(0, "00:09  ");
    text.push_str("\n\nVrať se domů.");
    for (w, h) in [(320, 200), (480, 854), (1024, 768), (3440, 1440)] {
        let layout = HudLayout::for_viewport(w, h);
        let card = card_geometry(w, h, &layout, &hud, None).unwrap();
        assert_eq!(card.lines.len(), 3);
        assert!(card.lines[0].starts_with("1. 00:09"));
        assert!(card.label.contains("(4)") && card.map_keys.starts_with('M'));
        let list = MapList::layout(&hud, None, w as f32 * 0.75, h as f32 * 0.60, card.sc).unwrap();
        assert!(list
            .lines
            .iter()
            .any(|(i, line)| *i == 4 && line.starts_with("Vrať")));
    }
}

#[test]
fn full_map_replaces_the_card_and_draws_every_row_next_to_city_markers() {
    let (w, h) = (1024, 768);
    let mut hud = mission();
    hud.full_map_open = true;
    hud.traffic_blips.push(RadarBlip {
        kind: RadarBlipKind::Objective,
        world_xz: [2150.0, 1000.0],
    });
    assert!(card_geometry(w, h, &HudLayout::for_viewport(w, h), &hud, None).is_none());
    let frame = build_hud_overlay_texture(w, h, &hud);
    let pixels = frame.rgba.as_chunks::<4>().0;
    let inner_w = w as f32 * 0.82 - 30.0;
    let list = MapList::layout(&hud, None, inner_w, h as f32 * 0.82 - 123.0, 1.0).unwrap();
    let left = (w as f32 * 0.91 - 15.0 - list.column_w).round() as usize;
    let top = h as f32 * 0.09 + 54.0 + 15.0;
    for i in 0..list.lines.len() {
        let y = (top + 2.65 * list.body.height + i as f32 * list.step).round() as usize;
        assert!(
            (y..y + 18).any(|row| {
                pixels[row * 1024 + left + 54..row * 1024 + left + 300].contains(&COL_IVORY_BRIGHT)
            }),
            "missing map row {i}"
        );
    }
    let (rows, remainder) = pixels.as_chunks::<1024>();
    assert!(remainder.is_empty());
    assert_eq!(rows.len(), h as usize);
    assert!(rows
        .iter()
        .any(|row| row[..left].contains(&COL_RADAR_OBJECTIVE_GOLD)));
    assert!(rows
        .iter()
        .all(|row| !row[left..].contains(&COL_RADAR_OBJECTIVE_GOLD)));
}

#[test]
fn overflow_pages_keep_every_character_and_cycle_back_to_the_start() {
    let mut hud = mission();
    let token = "Přílišžluťoučký".repeat(18);
    hud.objective_text = Some(format!("00:09  {token}\n\nPoslední úkol"));
    let list = MapList::layout(&hud, None, 340.0, 150.0, 0.9).unwrap();
    let pages = list.lines.len().div_ceil(list.page_size);
    assert!(pages > 1);
    let mut shown = String::new();
    for i in 0..pages {
        let page = list.page(i as u64 * 500);
        assert_eq!(page, i);
        for (_, line) in list.lines.chunks(list.page_size).nth(page).unwrap() {
            shown.push_str(line);
        }
    }
    assert_eq!(shown.replace(' ', ""), format!("00:09{token}Posledníúkol"));
    assert_eq!(list.page(pages as u64 * 500), 0);
    assert!(MapList::layout(&hud, None, 40.0, 36.0, 0.1).is_none());
}

#[test]
fn only_distant_objectives_get_a_rotating_radar_edge_chevron() {
    let mut hud = LiveHudTelemetry {
        player_pos: [20.0, 0.0, -40.0],
        ..Default::default()
    };
    let layout = HudLayout::for_viewport(640, 360);
    let base = build_hud_overlay_vertices(&hud, [640, 360]);
    for kind in [
        RadarBlipKind::TrafficCar,
        RadarBlipKind::RailwayTram,
        RadarBlipKind::MissionCar,
        RadarBlipKind::Pursuer,
    ] {
        hud.traffic_blips.push(RadarBlip {
            kind,
            world_xz: [20.0, 460.0],
        });
    }
    hud.traffic_blips.push(RadarBlip {
        kind: RadarBlipKind::Objective,
        world_xz: [f32::NAN, 1.0],
    });
    assert_eq!(
        build_hud_overlay_vertices(&hud, [640, 360]).len(),
        base.len()
    );
    hud.traffic_blips.push(RadarBlip {
        kind: RadarBlipKind::Objective,
        world_xz: [20.0, 460.0],
    });
    for (yaw, direction) in [
        (0.0, Vec2::NEG_Y),
        (FRAC_PI_2, Vec2::NEG_X),
        (-FRAC_PI_2, Vec2::X),
    ] {
        hud.player_yaw_rad = yaw;
        let mut tips = Vec::new();
        draw_compass(&layout, &hud, |tip, _, _, _| {
            tips.push(Vec2::from_array(tip))
        });
        assert_eq!(tips.len(), 4);
        let center = Vec2::new(layout.radar_cx, layout.radar_cy);
        assert!((tips[0] - center - direction * (layout.radar_inner_r - 2.5)).length() < 0.01);
        let quads = build_hud_overlay_vertices(&hud, [640, 360]);
        assert_eq!(quads.len(), base.len() + 4);
        let frame = build_hud_overlay_texture(640, 360, &hud);
        let pixels = frame.rgba.as_chunks::<4>().0;
        let i = tips[0].y.round() as usize * 640 + tips[0].x.round() as usize;
        assert_eq!(pixels[i], COL_RADAR_OBJECTIVE_GOLD);
    }
    hud.traffic_blips.last_mut().unwrap().world_xz = [20.0, 80.0];
    assert_eq!(
        build_hud_overlay_vertices(&hud, [640, 360]).len(),
        base.len() + 2
    );
}
