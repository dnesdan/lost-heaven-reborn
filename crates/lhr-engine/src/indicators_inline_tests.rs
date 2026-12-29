use super::*;

const fn staged_clock() -> TimerClock {
    TimerClock {
        hour: 13,
        minute: 30,
        second: 45,
    }
}

fn approx(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1e-3
}

#[test]
fn flag_inline_semantics_match_header() {
    let mut state = IndicatorsState::constructed(staged_clock());
    assert_eq!(state.show_flags(), 0);
    state.set_flags(INDF_PLAYER | INDF_TIMER);
    assert!(state.is_shown(INDF_PLAYER));
    assert!(!state.is_shown(INDF_CROSSHAIR));
    state.add_flags(INDF_CROSSHAIR);
    assert!(state.is_shown(INDF_CROSSHAIR));
    state.remove_flags(INDF_TIMER);
    assert!(!state.is_shown(INDF_TIMER));
    // Push/pop nest exactly like the vector at 0x40a8.
    assert_eq!(state.push_flags(), INDF_PLAYER | INDF_CROSSHAIR);
    state.set_flags(INDF_MENU);
    assert_eq!(state.pop_flags(), INDF_PLAYER | INDF_CROSSHAIR);
    assert_eq!(state.show_flags_stack_depth(), 0);
    // Empty pop keeps the flags (native size check).
    assert_eq!(state.pop_flags(), INDF_PLAYER | INDF_CROSSHAIR);
    // Load/save slot clear is a direct zero store.
    state.add_flags(INDF_FADE);
    state.clear_flags_slot();
    assert_eq!(state.show_flags(), 0);
}

#[test]
fn reset_values_matches_native_order_and_defaults() {
    let state = IndicatorsState::constructed(staged_clock());
    assert_eq!(state.show_flags(), 0);
    assert_eq!(state.show_flags_stack_depth(), 0);
    assert_eq!(state.timer_hms(), (13, 30, 45));
    assert!(state.timer_hands_invalid());
    assert_eq!(state.timer_interval_ms(), 130_000);
    assert_eq!(state.timer_get_interval(), 130);
    let (minute, second) = state.timer_interval_fractions();
    assert!(approx(minute, 32.0 / 60.0));
    assert!(approx(second, 55.0 / 60.0));
    assert_eq!(state.gear_column(), 0.0);
    assert!(!state.gearing_mode());
    assert_eq!(state.tachometer_values(), (0.0, 0.0, 0.0));
    // Native fuel 0 with revs 0 ends low with phase 0.
    assert!(state.fuel_low());
    assert_eq!(state.fuel_light_phase(), 0.0);
    assert_eq!(state.lives(), 100);
    assert_eq!(state.lives_text(), "100");
    assert_eq!(state.ammo(), (16, 30));
    assert_eq!(state.ammo_text(), "16/30");
    assert_eq!(state.accuracy(), 1.0);
    for wingman in 0..MAX_WINGMEN {
        assert_eq!(state.wingman_name(wingman), Some(0));
        assert_eq!(state.wingman_lives(wingman), Some(100));
    }
    assert!(!state.compass_destination_present());
    assert_eq!(state.thief_indicator(), 0.5);
    assert_eq!((state.console_first(), state.console_count()), (0, 0));
    assert_eq!(state.radar_player_car(), None);
    assert_eq!(state.radar_car_count(), 0);
    assert_eq!(state.radar_item_count(), 0);
    assert_eq!(state.radar_scale(), 0.9);
    assert_eq!(state.symbol(), (0, -1));
    assert!(!state.map_enabled());
    assert!(!state.parhelia_center());
    assert_eq!(state.bonus_count(), BONUS_NONE);
    assert_eq!(state.bonus_text(), None);
    let (fade, color, name, requested, opaque) = state.overlay();
    assert_eq!((fade, color, requested, opaque), (0.0, 0, false, false));
    assert_eq!(name, None);
    // Top bits of the flag word stay clear.
    assert_eq!(state.show_flags() & 0xffff_0000, 0);
}

#[test]
fn game_init_plan_selects_native_asset_names() {
    assert_eq!(
        IndicatorsState::game_init_texture_plan(false, false),
        GameInitTexturePlan {
            dial_asset: "2int.tga",
            icons_asset: "2intauto.tga",
        }
    );
    assert_eq!(
        IndicatorsState::game_init_texture_plan(false, true).dial_asset,
        "2intmph.tga"
    );
    assert_eq!(
        IndicatorsState::game_init_texture_plan(true, false),
        GameInitTexturePlan {
            dial_asset: "2intnoc.tga",
            icons_asset: "2intauton.tga",
        }
    );
    assert_eq!(
        IndicatorsState::game_init_texture_plan(true, true).dial_asset,
        "2intnocmph.tga"
    );
    let mut state = IndicatorsState::constructed(staged_clock());
    let plan = IndicatorsState::game_init_texture_plan(true, true);
    state.apply_game_init_texture_plan(plan);
    assert_eq!(state.dial_asset(), Some("2intnocmph.tga"));
    assert_eq!(state.icons_asset(), Some("2intauton.tga"));
}

#[test]
fn game_init_reads_the_live_night_flag_and_profile_speedometer() {
    use crate::game_housekeeping::GameInlineState;
    use crate::game_loadsave_lifecycle::{LoadSaveProgress, ProfileSettings};
    let mut game = GameInlineState::default();
    let mut load_save = LoadSaveProgress::default();
    let mut state = IndicatorsState::constructed(staged_clock());
    // The constructor-zero options were never set by the profile
    // intake: nothing is stored.
    assert!(state.game_init(&game, &load_save).is_err());
    assert_eq!((state.dial_asset(), state.icons_asset()), (None, None));
    for (night, mph, dial, icons) in [
        (false, false, "2int.tga", "2intauto.tga"),
        (false, true, "2intmph.tga", "2intauto.tga"),
        (true, false, "2intnoc.tga", "2intauton.tga"),
        (true, true, "2intnocmph.tga", "2intauton.tga"),
    ] {
        game.set_night_mission(night);
        load_save.settings = Some(ProfileSettings {
            speedometer_mph: mph,
        });
        state.game_init(&game, &load_save).unwrap();
        assert_eq!(
            (state.dial_asset(), state.icons_asset()),
            (Some(dial), Some(icons))
        );
    }
    // A later GameInit replaces the textures from the live reads.
    game.set_night_mission(false);
    state.game_init(&game, &load_save).unwrap();
    assert_eq!(state.dial_asset(), Some("2intmph.tga"));
    // Unset options stop before the store: the previous dial stays.
    load_save.settings = None;
    game.set_night_mission(true);
    assert!(state.game_init(&game, &load_save).is_err());
    assert_eq!(state.dial_asset(), Some("2intmph.tga"));
    assert_eq!(state.icons_asset(), Some("2intauto.tga"));
}

#[test]
fn game_done_clears_map_edges_bonus_and_interval() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.map_texture_present = true;
    state.stage_radar_edge(RadarEdgeSide::Left, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    state.stage_bonus_text("staged");
    state.game_done();
    assert!(!state.map_texture_present());
    assert!(state.radar_edges().0.is_empty() && state.radar_edges().1.is_empty());
    assert_eq!(state.bonus_count(), BONUS_NONE);
    assert_eq!(state.bonus_text(), None);
    assert_eq!(state.timer_get_interval(), 0);
    // The hiding case stores 0xff, not the passed flag
    // (g_indicators.cpp:1387-1394: RACE_START_DONE/NONE arm assigns
    // race_start_flag = 0xff).
    assert_eq!(state.race_start().1, 0xff);
    assert!(!state.is_shown(INDF_RACE_START));
    // Dial textures survive GameDone on the PC path.
    state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));
    state.game_done();
    assert_eq!(state.dial_asset(), Some("2int.tga"));
}

#[test]
fn player_hud_matches_game_cpp_clamp_body() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_TIMER | INDF_RADAR);
    state.apply_player_hud(Some(0.755));
    // SetFlags(4): exact store, not a union.
    assert_eq!(state.show_flags(), INDF_PLAYER);
    // (int)(0.755 * 100) truncates to 75.
    assert_eq!(state.lives(), 75);
    assert_eq!(state.lives_text(), "75");
    assert_eq!(state.accuracy(), 1.0);
    // Above-max clamps to 100 like the native property clamp.
    state.apply_player_hud(Some(1.2));
    assert_eq!(state.lives(), 100);
    // No player stages exactly 100.
    state.apply_player_hud(None);
    assert_eq!(state.lives(), 100);
    assert_eq!(state.show_flags(), INDF_PLAYER);
}

#[test]
fn tachometer_values_convert_and_flag_fuel() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);
    // 10 m/s shows 36 km/h up to host f32 rounding of the 3.6 factor.
    state.tachometr_set_values(10.0, 0.5, 0.5, 1234.0);
    let (speed, revs, fuel) = state.tachometer_values();
    assert!(approx(speed, 36.0));
    assert_eq!((revs, fuel), (0.5, 0.5));
    assert!(!state.fuel_low());
    state.tachometr_set_gear(3, true);
    assert_eq!(state.gear_column(), 33.0);
    assert!(state.gearing_mode());
    // Below 2% fuel with stopped revs zeroes the light phase.
    state.tachometr_set_values(0.0, 0.005, 0.015, 0.0);
    assert!(state.fuel_low());
    assert_eq!(state.fuel_light_phase(), 0.0);
}

#[test]
fn map_enable_stores_flag() {
    // GAME 0x5f9d10 C_indicators::MapEnable: plain flag store.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.map_enable(true);
    assert!(state.map_enabled());
    state.map_enable(false);
    assert!(!state.map_enabled());
}

#[test]
fn wingman_guards_reject_out_of_range() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.player_set_wingman_name(2, 0xf);
    state.player_set_wingman_lives(3, 42);
    assert_eq!(state.wingman_name(2), Some(0x7));
    assert_eq!(state.wingman_lives(3), Some(42));
    state.player_set_wingman_name(4, 1);
    state.player_set_wingman_lives(9, 1);
    assert_eq!(state.wingman_name(4), None);
    assert_eq!(state.wingman_lives(9), None);
    assert_eq!(state.wingman_name(0), Some(0));
}

#[test]
fn lives_ammo_text_uses_signed_format() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.player_set_lives(7);
    state.player_set_ammo(3, 12);
    assert_eq!(state.lives_text(), "7");
    assert_eq!(state.ammo_text(), "3/12");
}

#[test]
fn race_start_flag_rotates_history() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.race_set_start_flag(0);
    assert!(state.is_shown(INDF_RACE_START));
    assert_eq!(state.race_start(), (0xff, 0, 1.0, 1.0));
    state.race_set_start_flag(2);
    assert_eq!(state.race_start(), (0, 2, 1.0, 1.0));
    state.race_set_start_flag(RACE_START_NONE);
    assert!(!state.is_shown(INDF_RACE_START));
    assert_eq!(state.race_start().1, 0xff);
    state.race_set_start_flag(RACE_START_DONE);
    assert!(!state.is_shown(INDF_RACE_START));
}

#[test]
fn sniper_swap_matches_camera_arms() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_CROSSHAIR | INDF_PLAYER);
    state.apply_camera_begin_sniper();
    assert!(!state.is_shown(INDF_CROSSHAIR));
    assert!(state.is_shown(INDF_SNIPER));
    assert!(state.is_shown(INDF_PLAYER));
    state.apply_camera_end_sniper();
    assert!(state.is_shown(INDF_CROSSHAIR));
    assert!(!state.is_shown(INDF_SNIPER));
}

#[test]
fn recorder_close_clears_hud_subset() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_CUTSCENE | INDF_PLAYER);
    state.set_overlay_fade(0.5, 0x112233);
    state.set_overlay_texture(Some(b"shot.tga"), true, false);
    state.set_parhelia_center(true);
    state.apply_recorder_close();
    let (fade, color, name, requested, opaque) = state.overlay();
    assert_eq!((fade, color, requested, opaque), (0.0, 0, false, false));
    assert_eq!(name, None);
    assert!(!state.parhelia_center());
    assert!(!state.is_shown(INDF_CUTSCENE));
    assert!(state.is_shown(INDF_PLAYER));
}

#[test]
fn overlay_texture_identity_matches_pointer_semantics() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_overlay_texture(Some(b"shot.tga"), true, false);
    assert!(state.overlay().3);
    // Same pointer without reload keeps the texture (native early-out).
    state.set_overlay_texture(Some(b"shot.tga"), false, false);
    assert!(state.overlay().3);
    assert!(state.overlay().4);
    // Reload forces the release path.
    state.set_overlay_texture(Some(b"shot.tga"), false, true);
    assert!(state.overlay().3);
    assert!(!state.overlay().4);
    // NULL clears and forces opaque off.
    state.set_overlay_texture(None, true, false);
    assert_eq!(state.overlay(), (0.0, 0, None, false, false));
}

#[test]
fn symbol_alpha_follows_native_conversion() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_symbol(2, 0.5);
    // (uint)(0.5 * 255) truncates to 127.
    assert_eq!(state.symbol(), (2, 0x7fffffffu32 as i32));
    state.set_symbol(1, 2.0);
    assert_eq!(state.symbol().1, 0xffffffffu32 as i32);
    state.set_symbol(3, 0.0);
    assert_eq!(state.symbol(), (3, 0x00ffffff));
    state.set_progress(0.25);
    assert_eq!(state.progress(), 0.25);
}

#[test]
fn fade_dark_reads_flag_word() {
    let mut state = IndicatorsState::constructed(staged_clock());
    assert!(!state.fade_in_out_is_dark());
    state.add_flags(INDF_FADE);
    assert!(state.fade_in_out_is_dark());
}

#[test]
fn radar_remove_matches_first_row_only() {
    let mut state = IndicatorsState::constructed(staged_clock());
    let car = crate::script_scheduler::ActorReferenceId::from_existing(7);
    let other = crate::script_scheduler::ActorReferenceId::from_existing(9);
    state.radar_cars.push(RadarCar { car, color: 1 });
    state.radar_cars.push(RadarCar { car, color: 2 });
    assert!(state.radar_remove_car(car));
    assert_eq!(state.radar_car_count(), 1);
    assert!(!state.radar_remove_car(other));
    // RadarClear keeps staged road edges (native only clears cars/items).
    state.stage_radar_edge(RadarEdgeSide::Right, vec![[0.0; 3], [1.0; 3]]);
    state.radar_clear();
    assert_eq!(state.radar_car_count(), 0);
    assert_eq!(state.radar_edges().1.len(), 2);
    // Below two nodes stages nothing, like the native count check.
    state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0; 3]]);
    assert!(state.radar_edges().0.is_empty());
}

#[test]
fn resolution_changed_layout_matches_native_branches() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);
    assert_eq!(state.parhelia_layout(), ParheliaLayout::None);
    let (size, scale, hud, _) = state.layout();
    for (got, want) in [size, scale, hud]
        .iter()
        .zip([[800.0, 600.0], [1.0, 1.0], [800.0, 600.0]].iter())
    {
        assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
    }
    let (tacho, revs, timer, center) = state.dial_positions();
    for (got, want) in [tacho, revs, timer, center].iter().zip(
        [
            [611.0, 411.0],
            [552.0, 516.0],
            [694.0, 20.0],
            [400.0, 300.0],
        ]
        .iter(),
    ) {
        assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
    }
    // Dual: wider than 2:1, HUD on the halved screen.
    state.resolution_changed(1700, 600);
    assert_eq!(state.parhelia_layout(), ParheliaLayout::Dual);
    let (_, scale, hud, _) = state.layout();
    assert!(approx(scale[0], 1700.0 / 1600.0) && approx(scale[1], 1.0));
    assert!(approx(hud[0], 850.0));
    // Triple: wider than 3:1, integer-division middle-screen edges.
    state.resolution_changed(2500, 600);
    assert_eq!(state.parhelia_layout(), ParheliaLayout::Triple);
    assert_eq!(state.screen_edges(), [[833.0, 0.0], [1666.0, 600.0]]);
    let (_, scale, hud, _) = state.layout();
    assert!(approx(scale[0], 2500.0 / 2400.0));
    assert!(approx(hud[0], 2500.0 / 3.0));
}

#[test]
fn needle_corners_match_f64_reference_and_clamp() {
    // 60 km/h on the 240 scale: t = 0.25, angle = 283.5 degrees.
    let got = compute_needle_corners(&TACHOMETER_DEF_SPEED, 60.0, [0.0, 0.0], [1.0, 1.0]);
    let angle = (283.5f64).to_radians();
    let (s, c) = angle.sin_cos();
    let expect = |along: f64, across: f64| {
        [
            (90.5 + c * across + s * along) as f32,
            (91.5 + s * across - c * along) as f32,
        ]
    };
    for (got, want) in [
        (got.tip_right, expect(80.0, 0.9)),
        (got.tail_right, expect(-10.0, 1.8)),
        (got.tip_left, expect(80.0, -0.9)),
        (got.tail_left, expect(-10.0, -1.8)),
    ] {
        assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
    }
    // Out-of-scale values clamp to the scale ends.
    let hi = compute_needle_corners(&TACHOMETER_DEF_SPEED, 999.0, [0.0, 0.0], [1.0, 1.0]);
    let full = compute_needle_corners(&TACHOMETER_DEF_SPEED, 240.0, [0.0, 0.0], [1.0, 1.0]);
    assert_eq!(hi, full);
    let lo = compute_needle_corners(&TACHOMETER_DEF_SPEED, -5.0, [0.0, 0.0], [1.0, 1.0]);
    let zero = compute_needle_corners(&TACHOMETER_DEF_SPEED, 0.0, [0.0, 0.0], [1.0, 1.0]);
    assert_eq!(lo, zero);
    // Vertex order and texture coordinates match the native writes.
    let verts = fill_needle_vertices(&got, 0xff74130d);
    assert_eq!((verts[4], verts[5]), (verts[2], verts[1]));
    assert_eq!(
        (verts[0].u, verts[0].v, verts[1].u, verts[2].v, verts[3].u),
        (0.0, 0.0, 1.0, 1.0, 1.0)
    );
    assert!(verts
        .iter()
        .all(|v| v.z == 0.0 && v.rhw == 1.0 && v.color == 0xff74130d));
}

#[test]
fn rect_and_diamond_vertices_match_native_writes() {
    let mut rect = [TlVertex::colored_point(0.0, 0.0, 0, 0.0, 0.0); 6];
    set_rect_vertices([10.0, 20.0], [30.0, 40.0], 0.1, 0.2, 0.3, 0.4, 7, &mut rect);
    assert_eq!((rect[0].x, rect[0].y), (10.0, 20.0));
    assert_eq!((rect[1].x, rect[3].x, rect[3].y), (40.0, 40.0, 60.0));
    assert_eq!((rect[4], rect[5]), (rect[2], rect[1]));
    let mut diamond = [TlVertex::colored_point(0.0, 0.0, 0, 0.0, 0.0); 6];
    set_diamond_vertices(
        [10.0, 20.0],
        [3.0, 4.0],
        0.1,
        0.2,
        0.3,
        0.4,
        9,
        &mut diamond,
    );
    assert_eq!((diamond[0].x, diamond[0].y), (7.0, 20.0));
    assert_eq!((diamond[1].x, diamond[1].y), (10.0, 16.0));
    assert_eq!((diamond[2].x, diamond[2].y), (10.0, 24.0));
    assert_eq!((diamond[3].x, diamond[3].y), (13.0, 20.0));
    assert_eq!((diamond[4], diamond[5]), (diamond[2], diamond[1]));
}

#[test]
fn language_stages_get_language_convention() {
    let mut state = IndicatorsState::constructed(staged_clock());
    assert_eq!(state.get_language(), 0);
    state.set_language_from_table(*b"en\0\0");
    assert_eq!(state.get_language(), 0x6e65);
}

#[test]
fn loadsave_adapter_drives_hud_calls_and_refuses_others() {
    use crate::game_controls::ControlBinding;
    use crate::game_loadsave_controls::ProfileBindings;
    use crate::game_loadsave_lifecycle::{FreerideProfile, LoadSaveEffects, ProfileState};
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER);
    let empty = ControlBinding {
        half: 0,
        device: 0,
        code: 0,
        joystick_index: 0,
    };
    let mut profile = ProfileState {
        init_flag: false,
        freeride_profile: FreerideProfile {
            freeride_enabled: 0,
            race_cars: 0,
            freeride_cars: 0,
        },
        unknown_9c: 0,
        camera_setting: 0,
        bindings: ProfileBindings::from_rows(
            [empty; crate::game_loadsave_controls::PROFILE_CONTROL_COUNT],
        ),
        profiles: Vec::new(),
    };
    let mut adapter = IndicatorsLoadSave::new(&mut state).with_display(800, 600);
    assert_eq!(
        adapter.create_indicators(),
        Err(IndicatorsEffectError::Unavailable(
            "canonical indicator texture/font owner"
        ))
    );
    adapter.resolution_changed().unwrap();
    assert_eq!(adapter.state.show_flags(), INDF_PLAYER);
    adapter.clear_indicator_slot_40a4().unwrap();
    assert_eq!(adapter.state.show_flags(), 0);
    let mut settings = None;
    assert!(adapter.all_default(&mut profile, &mut settings).is_err());
    assert_eq!(settings, None);
    assert!(adapter.null_timer().is_err());
    assert!(adapter.profile_save(&profile).is_err());
    assert_eq!(
        adapter.destroy_indicators(),
        Err(IndicatorsEffectError::Unavailable(
            "canonical indicator texture/font owner"
        ))
    );
    // Without staged dimensions the resolution step refuses.
    let mut bare = IndicatorsLoadSave::new(adapter.state);
    assert!(bare.resolution_changed().is_err());
}

#[test]
fn init_adapter_runs_hud_steps_in_native_order() {
    let mut state = IndicatorsState::constructed(staged_clock());
    let mut ops = IndicatorsInit {
        state: &mut state,
        night_mission: true,
        speedometer_mph: false,
        player_energy_fraction: Some(0.5),
    };
    ops.execute(InitStep::IndicatorsGameInit).unwrap();
    assert_eq!(ops.state.dial_asset(), Some("2intnoc.tga"));
    ops.execute(InitStep::PlayerHud).unwrap();
    assert_eq!(ops.state.show_flags(), INDF_PLAYER);
    assert_eq!(ops.state.lives(), 50);
    let error = ops.execute(InitStep::PoliceBeginShift).unwrap_err();
    assert_eq!(error.step, InitStep::PoliceBeginShift);
}

#[test]
fn timer_interval_zero_wraps_from_current_clock() {
    let mut state = IndicatorsState::constructed(staged_clock());
    // GameDone calls TimerSetInterval(0): fractions derive from 13:30:45.
    state.game_done();
    let (minute, second) = state.timer_interval_fractions();
    assert!(approx(minute, 30.0 / 60.0));
    assert!(approx(second, 45.0 / 60.0));
    // Past a whole turn the minute hand wraps once.
    state.timer_set_time(0, 59, 0);
    state.timer_set_interval(120);
    let (minute, _) = state.timer_interval_fractions();
    assert!(approx(minute, 1.0 / 60.0));
}

#[test]
fn compass_map_and_parhelia_stage_presence_only() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_compass_destination(true);
    state.map_enable(true);
    state.set_parhelia_center(true);
    assert!(state.compass_destination_present());
    assert!(state.map_enabled());
    assert!(state.parhelia_center());
    state.set_compass_destination(false);
    assert!(!state.compass_destination_present());
}
#[test]
fn pin_set_flags_is_plain_store_at_40a4() {
    // GAME 0x47a070: MOV [ECX+0x40a4],EAX — exact store, not a union.
    // REA ev subagent-batch-1.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER);
    state.set_flags(INDF_TIMER);
    assert_eq!(state.show_flags(), INDF_TIMER);
    assert!(!state.is_shown(INDF_PLAYER));
}
#[test]
fn pin_add_flags_unions_bits() {
    // GAME 0x47a080: OR over [ECX+0x40a4].
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER);
    state.add_flags(INDF_TIMER | INDF_CROSSHAIR);
    assert_eq!(
        state.show_flags(),
        INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR
    );
    state.add_flags(0);
    assert_eq!(
        state.show_flags(),
        INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR
    );
}
#[test]
fn pin_remove_flags_clears_only_masked_bits() {
    // GAME 0x47a0a0: NOT then AND over [ECX+0x40a4].
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR);
    state.remove_flags(INDF_TIMER);
    assert_eq!(state.show_flags(), INDF_PLAYER | INDF_CROSSHAIR);
    state.remove_flags(0);
    assert_eq!(state.show_flags(), INDF_PLAYER | INDF_CROSSHAIR);
    state.remove_flags(0xffff_ffff);
    assert_eq!(state.show_flags(), 0);
}
#[test]
fn pin_is_shown_tests_nonzero_intersection() {
    // GAME 0x47a0c0: TEST + SETNZ — any shared bit suffices.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER);
    assert!(state.is_shown(INDF_PLAYER | INDF_TIMER));
    assert!(!state.is_shown(INDF_TIMER | INDF_CROSSHAIR));
    assert!(!state.is_shown(0));
}
#[test]
fn pin_push_flags_stacks_and_returns_current() {
    // GAME 0x47a0e0: vector push at [ECX+0x40a8], returns show_flags.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER | INDF_TIMER);
    assert_eq!(state.push_flags(), INDF_PLAYER | INDF_TIMER);
    state.set_flags(INDF_MENU);
    assert_eq!(state.push_flags(), INDF_MENU);
    assert_eq!(state.show_flags_stack_depth(), 2);
}
#[test]
fn pin_pop_flags_restores_or_keeps_on_empty() {
    // GAME 0x47a2a0: guarded pop; empty stack returns show_flags unchanged.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_flags(INDF_PLAYER);
    state.push_flags();
    state.set_flags(INDF_MENU);
    assert_eq!(state.pop_flags(), INDF_PLAYER);
    assert_eq!(state.show_flags_stack_depth(), 0);
    state.set_flags(INDF_TIMER);
    assert_eq!(state.pop_flags(), INDF_TIMER);
}
#[test]
fn pin_set_symbol_alpha_truncates_and_clamps() {
    // GAME 0x47a300: FMUL 255.0, __ftol, CMP 0xff clamp, SHL 24, OR 0xffffff.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_symbol(2, 0.5);
    assert_eq!(state.symbol(), (2, 0x7fffffff));
    state.set_symbol(1, 1.0);
    assert_eq!(state.symbol(), (1, 0xffffffffu32 as i32));
    state.set_symbol(3, 2.0);
    assert_eq!(state.symbol().1, 0xffffffffu32 as i32);
    state.set_symbol(4, 0.0);
    assert_eq!(state.symbol(), (4, 0x00ffffff));
}
#[test]
fn pin_set_progress_stores_value_verbatim() {
    // GAME 0x47a340: MOV [ECX+0x46e8],EAX — no scaling or clamp.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.set_progress(0.25);
    assert_eq!(state.progress(), 0.25);
    state.set_progress(1.5);
    assert_eq!(state.progress(), 1.5);
}

#[test]
fn rva_1f75f0_timer_get_time_writes_stored_hms() {
    // GAME VA 0x5f75f0 (RVA 0x1f75f0): three plain member stores, in
    // hour/minute/second order.
    let state = IndicatorsState::constructed(staged_clock());
    let (mut hour, mut minute, mut second) = (0, 0, 0);
    state.timer_get_time(&mut hour, &mut minute, &mut second);
    assert_eq!((hour, minute, second), (13, 30, 45));
    assert_eq!((hour, minute, second), state.timer_hms());
}

fn make_text_db(entries: &[(u32, &str)]) -> crate::text_database::TextDatabase {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    let mut offset = 8 + entries.len() * 8;
    for &(id, text) in entries {
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += text.len() + 1;
    }
    for &(_, text) in entries {
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
    }
    let mut db = crate::text_database::TextDatabase::new();
    assert!(db.load_from_bytes(&bytes));
    db
}

fn make_uniform_font_metrics(char_width: f32, tracking: f32) -> lhr_assets::FontMetrics {
    let glyphs = (0..256)
        .map(|i| lhr_assets::FontGlyph {
            u_left: 0.0,
            v_top: 0.0,
            u_right: 0.1,
            width: if i == b' ' as usize { 0.0 } else { char_width },
        })
        .collect();
    lhr_assets::FontMetrics {
        raw_header: [0; 28],
        height_scale: 1.0,
        width_scale: 1.0,
        uv_height: 0.1,
        tracking,
        baseline: 0.0,
        glyphs,
    }
}

fn identity_translation() -> [u16; 256] {
    let mut table = [0u16; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = i as u16;
    }
    table
}

#[test]
fn rva_1f9480_intro_subtitles_add_queues_present_ids_with_atoi_times() {
    // GAME VA 0x5f9480 (RVA 0x1f9480): queues waiting entries for present
    // ids in [first..=last], parsing leading decimal delay via atoi.
    let db = make_text_db(&[
        (10, "1500,3000,50,80,C~Opening"),
        (12, "  4200,2000,10,20,L~Next"),
        (13, "nonnumeric~ZeroDelay"),
    ]);
    let mut state = IndicatorsState::constructed(staged_clock());
    state.intro_subtitles_add(10, 14, &db);
    assert_eq!(
        state.intro_subtitles_waiting(),
        &[
            IntroSubtitleWaiting { id: 10, time: 1500 },
            IntroSubtitleWaiting { id: 12, time: 4200 },
            IntroSubtitleWaiting { id: 13, time: 0 },
        ]
    );
    // Empty range (first > last) leaves queue unchanged.
    state.intro_subtitles_add(20, 15, &db);
    assert_eq!(state.intro_subtitles_waiting().len(), 3);
    // IntroSubtitlesClear empties both waiting and active vectors.
    state.clear_intro_subtitle_slots();
    assert!(state.intro_subtitles_waiting().is_empty());
}

#[test]
fn rva_1f9690_intro_subtitles_add_simple_centers_text_for_four_seconds() {
    // GAME VA 0x5f9690 (RVA 0x1f9690): 25px centered at (400, 300),
    // alpha_out = 0.0, alpha_in = 4.0; missing id is a no-op.
    let db = make_text_db(&[(7, "ABCD")]);
    let metrics = make_uniform_font_metrics(0.5, 0.0);
    let trans = identity_translation();
    let font0 = crate::menu_text_drawing::MenuFont {
        index: 0,
        metrics: &metrics,
        translation: &trans,
    };
    let mut state = IndicatorsState::constructed(staged_clock());
    state.intro_subtitles_add_simple(999, &db, Some(font0));
    assert!(state.intro_subtitles().is_empty());
    state.intro_subtitles_add_simple(7, &db, Some(font0));
    // 4 chars * (25.0 * 0.5) = 50.0 width -> x = 400.0 - 25.0 = 375.0, y = 300.0 - 12.5 = 287.5.
    assert_eq!(state.intro_subtitles().len(), 1);
    let sub = &state.intro_subtitles()[0];
    assert!(approx(sub.x, 375.0));
    assert!(approx(sub.y, 287.5));
    assert_eq!(sub.size, 25.0);
    assert_eq!(sub.text, "ABCD");
    assert_eq!((sub.alpha_in, sub.alpha_out), (4.0, 0.0));
}

#[test]
fn rva_1f99b0_1f9a00_1f9ce0_mission_help_add_set_time_and_clear() {
    // GAME VA 0x5f9a00 (MissionHelpAdd), 0x5f9ce0 (MissionHelpSetTime),
    // 0x5f99b0 (MissionHelpClear).
    let db = make_text_db(&[(3, "Alpha beta~Gamma delta epsilon")]);
    let metrics = make_uniform_font_metrics(1.0, 0.0);
    let trans = identity_translation();
    let font0 = crate::menu_text_drawing::MenuFont {
        index: 0,
        metrics: &metrics,
        translation: &trans,
    };
    let mut state = IndicatorsState::constructed(staged_clock());
    // Small width forces word-wrap after '~' and spaces:
    // screen_sy = 600 -> scale = 1.0 -> size = 22.0; hud_size.x = 300 -> max_width = 270.0 (~12 chars).
    state.resolution_changed(300, 600);
    let returned_time = state.mission_help_add(3, &db, Some(font0));
    // strlen("Alpha beta~Gamma delta epsilon") = 30 -> 30 * 40 + 2500 = 3700 ms.
    assert_eq!(returned_time, 3700);
    assert!(state.is_shown(INDF_MISSION_HELP));
    assert_eq!(
        state.mission_help(),
        &[
            MissionHelpLine {
                text: "Alpha beta".to_string(),
                hidden: 0,
                alpha: 3700,
            },
            MissionHelpLine {
                text: "Gamma delta".to_string(),
                hidden: 0,
                alpha: 3700,
            },
            MissionHelpLine {
                text: "epsilon".to_string(),
                hidden: 0,
                alpha: 3700,
            },
        ]
    );
    // MissionHelpSetTime updates every line's alpha.
    state.mission_help_set_time(5000);
    assert!(state.mission_help().iter().all(|l| l.alpha == 5000));
    // MissionHelpClear empties the list.
    state.mission_help_clear();
    assert!(state.mission_help().is_empty());
}

#[test]
fn rva_1f9de0_console_add_text_by_id_forwards_present_text_only() {
    // GAME VA 0x5f9de0 (RVA 0x1f9de0): GetTextOrNULL -> ConsoleAddText.
    let db = make_text_db(&[(5, "Game saved")]);
    let mut state = IndicatorsState::constructed(staged_clock());
    state.console_add_text_by_id(99, 0x1234_5678, &db);
    assert_eq!(state.console_count(), 0);
    state.console_add_text_by_id(5, 0xff11_2233, &db);
    assert_eq!(state.console_count(), 1);
    assert_eq!(state.console_first(), 0);
    assert_eq!(
        state.console_lines()[0],
        ConsoleLine {
            text: "Game saved".to_string(),
            color: 0x0011_2233,
            time: 5.0,
        }
    );
}

#[test]
fn rva_1fa300_widescreen_set_on_immediate_and_timed_transitions() {
    // GAME VA 0x5fa300 (RVA 0x1fa300): immediate on paints 12 black verts,
    // immediate off clears INDF_WIDESCREEN, timed starts transition.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);
    state.set_widescreen_ratio(0.5);
    assert!(state
        .widescreen_verts()
        .iter()
        .all(|v| v.color == 0xaf00_00ff));

    // Immediate ON: opaque black across all 12 vertices + INDF_WIDESCREEN.
    state.widescreen_set_on(true, 0);
    assert!(state.is_shown(INDF_WIDESCREEN));
    assert_eq!(state.widescreen_state(), (true, 0, 0, 0xff00_0000));
    assert!(state
        .widescreen_verts()
        .iter()
        .all(|v| v.color == 0xff00_0000));

    // Immediate OFF: clears INDF_WIDESCREEN.
    state.widescreen_set_on(false, 0);
    assert!(!state.is_shown(INDF_WIDESCREEN));
    assert_eq!(state.widescreen_state(), (false, 0, 0, 0));

    // Timed ON: sets INDF_WIDESCREEN and ticks alpha up to 0xff.
    state.widescreen_set_on(true, 1000);
    assert!(state.is_shown(INDF_WIDESCREEN));
    assert_eq!(state.widescreen_state(), (true, 1000, 1000, 0));
    state.tick_widescreen(500);
    assert_eq!(state.widescreen_state(), (true, 500, 1000, 0x7f00_0000));
    assert!(state
        .widescreen_verts()
        .iter()
        .all(|v| v.color == 0x7f00_0000));
    state.tick_widescreen(500);
    assert_eq!(state.widescreen_state(), (true, 0, 1000, 0xff00_0000));
    assert!(state.is_shown(INDF_WIDESCREEN));

    // Timed OFF: fades down and clears INDF_WIDESCREEN on completion.
    state.widescreen_set_on(false, 400);
    state.tick_widescreen(100);
    assert_eq!(state.widescreen_state().3 >> 24, 191);
    state.tick_widescreen(300);
    assert!(!state.is_shown(INDF_WIDESCREEN));
}

#[test]
fn rva_1fa370_fade_to_dark_runs_over_its_time_and_stays_opaque() {
    let mut state = IndicatorsState::constructed(staged_clock());
    assert!(state.fade_in_out_get_state());
    state.fade_in_out(true, 1000, 0x0012_3456);
    assert!(state.fade_in_out_is_dark());
    assert!(!state.fade_in_out_get_state());
    // A quarter elapsed: 750 ms left of 1000, alpha (1 - 0.75) * 255.
    state.tick_fade(250);
    assert_eq!(state.fade_color(), 0x3f12_3456);
    state.tick_fade(750);
    assert_eq!(state.fade_color(), 0xff12_3456);
    assert!(state.fade_in_out_is_dark());
    assert!(state.fade_in_out_get_state());
}

#[test]
fn rva_1fa3e0_fade_back_ends_by_removing_the_flag() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.fade_in_out(false, 400, 0);
    state.tick_fade(100);
    // 300 of 400 left: alpha 0.75 * 255.
    assert_eq!(state.fade_color() >> 24, 191);
    assert!(!state.fade_in_out_get_state());
    state.tick_fade(400);
    assert!(!state.fade_in_out_is_dark());
    assert!(state.fade_in_out_get_state());
    // Without time: dark is opaque at once, back clears at once.
    state.fade_in_out(true, 0, 0x10);
    assert_eq!(state.fade_color(), 0xff00_0010);
    assert!(state.fade_in_out_is_dark());
    state.fade_in_out(false, 0, 0);
    assert!(!state.fade_in_out_is_dark());
}

#[test]
fn rva_1f9d50_console_add_text_rings_wraps_and_truncates() {
    // GAME VA 0x5f9d50 (RVA 0x1f9d50): NULL ignored, ring buffer of 5,
    // color masked to 0xffffff, capped at 0x40 bytes, lifetime 5.0s.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.console_add_text(None, 0xffaa_bbcc);
    assert_eq!(state.console_count(), 0);
    for i in 0..CONSOLE_LINES {
        let msg = format!("line-{i}");
        state.console_add_text(Some(msg.as_bytes()), 0xaa00_0000 | (i as u32));
    }
    assert_eq!((state.console_first(), state.console_count()), (0, 5));
    assert_eq!(state.console_lines()[0].text, "line-0");
    assert_eq!(state.console_lines()[0].color, 0x0000_0000);
    assert_eq!(state.console_lines()[4].color, 0x0000_0004);
    assert_eq!(state.console_lines()[4].time, 5.0);

    // 6th line overwrites slot 0 and advances console_first to 1.
    let long = [b'X'; 80];
    state.console_add_text(Some(&long), 0xffff_1234);
    assert_eq!((state.console_first(), state.console_count()), (1, 5));
    assert_eq!(state.console_lines()[0].text.len(), CONSOLE_LINE_MAX_LEN);
    assert_eq!(state.console_lines()[0].color, 0x00ff_1234);
}

#[test]
fn rva_1fa510_radar_add_car_appends_or_recolours() {
    // GAME VA 0x5fa510 (RVA 0x1fa510), G_IndicatorsClass::RadarAddCar.
    use crate::script_scheduler::ActorReferenceId;
    let mut state = IndicatorsState::constructed(staged_clock());
    let a = ActorReferenceId::from_existing(7);
    let b = ActorReferenceId::from_existing(8);
    state.radar_add_car(None, 0x123456);
    assert_eq!(state.radar_car_count(), 0);
    state.radar_add_car(Some(a), 0x123456);
    state.radar_add_car(Some(b), 0xffff_ffff);
    assert_eq!(
        state.radar_cars(),
        &[
            RadarCar {
                car: a,
                color: 0xff12_3456
            },
            RadarCar {
                car: b,
                color: 0xffff_ffff
            }
        ]
    );
    // A car already listed keeps its row and takes the new colour.
    state.radar_add_car(Some(a), 0x00c0_c0c0);
    assert_eq!(state.radar_car_count(), 2);
    assert_eq!(state.radar_cars()[0].car, a);
    assert_eq!(state.radar_cars()[0].color, 0xffc0_c0c0);
    assert_eq!(state.radar_cars()[1].car, b);
}

#[test]
fn rva_1fa500_radar_set_player_car_stores_the_car_as_is() {
    // GAME VA 0x5fa500 (RVA 0x1fa500): a plain store, NULL included;
    // the radar rows are not touched.
    let mut state = IndicatorsState::constructed(staged_clock());
    let car = crate::script_scheduler::ActorReferenceId::from_existing(7);
    state.radar_add_car(Some(car), 0x12_3456);
    state.radar_set_player_car(Some(car));
    assert_eq!(state.radar_player_car(), Some(car));
    assert_eq!(state.radar_car_count(), 1);
    state.radar_set_player_car(None);
    assert_eq!(state.radar_player_car(), None);
    assert_eq!(state.radar_car_count(), 1);
}

#[test]
fn rva_1fa030_thief_indicator_set_value_stores_value() {
    // GAME VA 0x5fa030 (RVA 0x1fa030): stores thief_indicator (+0x4458).
    let mut state = IndicatorsState::constructed(staged_clock());
    assert_eq!(state.thief_indicator(), 0.5);
    state.thief_indicator_set_value(0.9);
    assert_eq!(state.thief_indicator(), 0.9);
    state.thief_indicator_set_value(0.0);
    assert_eq!(state.thief_indicator(), 0.0);
}

#[test]
fn rva_1f9e10_add_blood_splash_gates_level_builds_quad_and_caps_at_ten() {
    // GAME VA 0x5f9e10 (RVA 0x1f9e10): requires blood_level >= 0.9,
    // caps at MAX_CREW_QUADS (10), writes 6-vertex rotated quad + 5.0s time.
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);
    // Below 0.9 blood level does nothing.
    assert!(!state.add_blood_splash(100.0, 200.0, 40.0, 0.89, 0));
    assert_eq!(state.crew_quads(), 0);
    assert!(!state.is_shown(INDF_CREW));

    // angle = 0 -> sin = 0, cos = 1 -> ax = 40, ay = 0, bx = 0, by = 40
    // center (100, 200) -> top-left (80, 180), bottom-right (120, 220).
    assert!(state.add_blood_splash(100.0, 200.0, 40.0, 0.9, 0));
    assert_eq!(state.crew_quads(), 1);
    assert!(state.is_shown(INDF_CREW));
    assert_eq!(state.crew_times()[0], 5.0);
    let q = &state.crew_verts()[0..6];
    assert!(approx(q[0].x, 80.0) && approx(q[0].y, 180.0));
    assert!(approx(q[1].x, 120.0) && approx(q[1].y, 180.0));
    assert!(approx(q[2].x, 80.0) && approx(q[2].y, 220.0));
    assert!(approx(q[3].x, 120.0) && approx(q[3].y, 220.0));
    assert_eq!((q[4], q[5]), (q[2], q[1]));
    assert!(q.iter().all(|v| v.color == 0xffff_ffff));

    // Fill remaining 9 slots; 11th splash is rejected.
    for i in 1..MAX_CREW_QUADS {
        assert!(state.add_blood_splash(10.0, 20.0, 10.0, 1.0, (i * 1000) as u16));
    }
    assert_eq!(state.crew_quads(), MAX_CREW_QUADS as u32);
    assert!(!state.add_blood_splash(10.0, 20.0, 10.0, 1.0, 0));
    assert_eq!(state.crew_quads(), MAX_CREW_QUADS as u32);
}

#[test]
fn rva_1fa780_and_1fa990_radar_add_and_remove_object() {
    // GAME VA 0x5fa780 (RadarAddObject) and 0x5fa990 (RadarRemoveObject).
    use crate::game_collision::DynamicCollisionKey;
    use crate::script_scheduler::ActorReferenceId;
    let mut state = IndicatorsState::constructed(staged_clock());
    let actor = ActorReferenceId::from_existing(42);
    let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
    let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
    let k2 = DynamicCollisionKey::Actor { actor, slot: 2 };
    // NULL object is a no-op.
    state.radar_add_object(None, 0x00ff_ff00);
    assert_eq!(state.radar_item_count(), 0);
    // Appends with opaque alpha (color | 0xff00_0000).
    state.radar_add_object(Some(k0), 0x00ff_ff00);
    state.radar_add_object(Some(k1), 0x0011_2233);
    state.radar_add_object(Some(k2), 0xffff_ff00);
    assert_eq!(
        state.radar_items(),
        &[
            RadarItem {
                object: k0,
                color: 0xffff_ff00,
            },
            RadarItem {
                object: k1,
                color: 0xff11_2233,
            },
            RadarItem {
                object: k2,
                color: 0xffff_ff00,
            },
        ]
    );
    // Existing object recolours in place without duplicating.
    state.radar_add_object(Some(k1), 0x00ab_cdef);
    assert_eq!(state.radar_item_count(), 3);
    assert_eq!(state.radar_items()[1].color, 0xffab_cdef);
    // Remove preserves order of remaining entries.
    assert!(state.radar_remove_object(k1));
    assert!(!state.radar_remove_object(k1));
    assert_eq!(
        state.radar_items(),
        &[
            RadarItem {
                object: k0,
                color: 0xffff_ff00,
            },
            RadarItem {
                object: k2,
                color: 0xffff_ff00,
            },
        ]
    );
    // RadarClear empties radar_items too.
    state.radar_clear();
    assert_eq!(state.radar_item_count(), 0);
}

fn make_gmf_bytes(char_width: f32, tracking: f32) -> Vec<u8> {
    let mut out = vec![0u8; 28 + 256 * 16];
    out[0..4].copy_from_slice(b"GFnt");
    out[8..12].copy_from_slice(&1.0f32.to_le_bytes()); // height_scale
    out[12..16].copy_from_slice(&1.0f32.to_le_bytes()); // width_scale
    out[16..20].copy_from_slice(&0.1f32.to_le_bytes()); // uv_height
    out[20..24].copy_from_slice(&tracking.to_le_bytes()); // tracking
    out[24..28].copy_from_slice(&0.0f32.to_le_bytes()); // baseline
    for i in 0..256usize {
        let base = 28 + i * 16;
        out[base..base + 4].copy_from_slice(&0.0f32.to_le_bytes());
        out[base + 4..base + 8].copy_from_slice(&0.0f32.to_le_bytes());
        out[base + 8..base + 12].copy_from_slice(&0.1f32.to_le_bytes());
        let w = if i == b' ' as usize {
            0.0f32
        } else {
            char_width
        };
        out[base + 12..base + 16].copy_from_slice(&w.to_le_bytes());
    }
    out
}

fn make_lang_def_bytes(code: [u8; 2], suffix: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 56 + 256 * 2];
    out[0..4].copy_from_slice(b"Lang");
    out[4] = code[0];
    out[5] = code[1];
    out[8..15].copy_from_slice(b"English");
    let slen = suffix.len().min(8);
    out[40..40 + slen].copy_from_slice(&suffix[..slen]);
    out[48..52].copy_from_slice(&256u32.to_le_bytes());
    for i in 0..256usize {
        let base = 56 + i * 2;
        out[base..base + 2].copy_from_slice(&(i as u16).to_le_bytes());
    }
    out
}

struct MapGmfSource {
    files: Vec<(Vec<u8>, Vec<u8>)>,
    requested: Vec<String>,
}

impl MenuFontMetricsSource for MapGmfSource {
    fn read_font_metrics(&mut self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        self.requested
            .push(String::from_utf8_lossy(path).into_owned());
        for (k, v) in &self.files {
            if k.as_slice() == path {
                return Ok(Some(v.clone()));
            }
        }
        Ok(None)
    }
}

#[test]
fn rva_1f6a80_destruct_clears_all_member_vectors() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.push_flags();
    state.radar_add_car(
        Some(crate::script_scheduler::ActorReferenceId::from_existing(1)),
        0x112233,
    );
    state.radar_add_object(
        Some(crate::game_collision::DynamicCollisionKey::Actor {
            actor: crate::script_scheduler::ActorReferenceId::from_existing(2),
            slot: 0,
        }),
        0x445566,
    );
    let db = make_text_db(&[(1, "100,2000,50,50,C~Line")]);
    state.intro_subtitles_add(1, 1, &db);
    state.intro_subtitles_add_simple(1, &db, None);
    state.mission_help_add(1, &db, None);
    state.subtitles_add(1, 3000, false, &db, None);
    state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0; 3], [1.0; 3]]);
    let freed = state.destruct();
    // 1 flag + 1 radar_car + 1 radar_item + 1 waiting + 1 intro + 2 mission_help (~split) + 2 subtitles (~split) = 9.
    assert_eq!(freed, 9);
    assert_eq!(state.show_flags_stack_depth(), 0);
    assert_eq!(state.radar_car_count(), 0);
    assert_eq!(state.radar_item_count(), 0);
    assert!(state.subtitles().is_empty());
    assert!(state.mission_help().is_empty());
    assert!(state.intro_subtitles().is_empty());
    assert!(state.intro_subtitles_waiting().is_empty());
    assert!(state.radar_edges().0.is_empty());
}

#[test]
fn rva_1f6f30_1f7000_1f70e0_1f7250_language_fonts_create_and_destroy() {
    let mut state = IndicatorsState::constructed(staged_clock());
    let en = make_lang_def_bytes(*b"en", b"_lat");
    let cz = make_lang_def_bytes(*b"cz", b"_cz");
    let mut requested_langs = Vec::new();
    let lang_res = state
        .language_select(0, |path| {
            requested_langs.push(String::from_utf8_lossy(path).into_owned());
            if path == b"tables\\lang_en.def" {
                Ok(Some(en.clone()))
            } else if path == b"tables\\lang_cz.def" {
                Ok(Some(cz.clone()))
            } else {
                Ok(None)
            }
        })
        .unwrap();
    assert_eq!(
        requested_langs,
        vec!["tables\\lang_en.def", "tables\\lang_cz.def"]
    );
    assert!(lang_res.primary_loaded && lang_res.credits_loaded);
    assert_eq!(state.get_language(), u32::from_le_bytes(*b"en\0\0"));

    // Non-zero language code swaps bytes 12..14 (hi then lo).
    let de_res = state
        .language_select(((b'd' as u32) << 8) | (b'e' as u32), |path| {
            assert!(path == b"tables\\lang_de.def" || path == b"tables\\lang_cz.def");
            Ok(None)
        })
        .unwrap();
    assert_eq!(de_res.primary_path, "tables\\lang_de.def");
    assert!(!de_res.primary_loaded);
    // Reject path-traversal bytes in language code.
    assert!(state
        .language_select(((b'/' as u32) << 8) | (b'a' as u32), |_| Ok(None))
        .is_err());

    // Create loads 10 textures + 4 primary fonts + ResetValues.
    let gmf = make_gmf_bytes(0.5, 0.0);
    let mut src = MapGmfSource {
        files: (0..4)
            .map(|i| (format!("tables\\font{i}_lat.gmf").into_bytes(), gmf.clone()))
            .collect(),
        requested: Vec::new(),
    };
    let created = state.create(staged_clock(), &mut src).unwrap();
    assert_eq!(created.textures.len(), 10);
    assert_eq!(created.textures[0].name, "logoplay.bmp");
    assert_eq!(created.textures[1].alpha_name, Some("2sight+.bmp"));
    assert_eq!(created.textures[9].name, "2intbenal.tga");
    assert_eq!(created.fonts.len(), 4);
    assert_eq!(created.fonts[0].texture_name, "font0_lat.tga");
    assert!(created.fonts.iter().all(|f| f.metrics_loaded));
    assert_eq!(state.font_texture_name(0), Some("font0_lat.tga"));

    // LoadFont with credits=true uses Czech suffix and reports replaced_previous.
    let mut cz_src = MapGmfSource {
        files: vec![(b"tables\\font2_cz.gmf".to_vec(), gmf.clone())],
        requested: Vec::new(),
    };
    let credits_load = state.load_font(true, 2, &mut cz_src).unwrap();
    assert!(credits_load.replaced_previous);
    assert_eq!(credits_load.texture_name, "font2_cz.tga");
    assert_eq!(credits_load.gmf_path, "tables\\font2_cz.gmf");
    assert!(credits_load.metrics_loaded);
    // Out-of-range font index fails safely.
    assert!(state.load_font(false, 4, &mut cz_src).is_err());

    // Stage GameInit dial/icons and map texture, then verify Destroy order.
    state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));
    state.map_enable(true);
    state.tick(16, None);
    let released = state.destroy();
    assert_eq!(
        released,
        vec![
            "font0_lat.tga",
            "font1_lat.tga",
            "font2_cz.tga",
            "font3_lat.tga",
            "1int.tga",
            "2int.tga",
            "1numbers.tga",
            "0textura.tga",
            "radarclp.bmp",
            "2intauto.tga",
            "2intbenal.tga",
            "0mapar.bmp",
            "logoplay.bmp",
            "2sight.bmp",
            "racestart.bmp",
            "racewrong.bmp",
            "2blood.bmp",
        ]
    );
    assert!(state.destroy().is_empty());
}

#[test]
fn rva_1f7990_1f7ad0_1f7bc0_1f7f90_player_panel_quad_helpers() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);
    let mut verts = [zero_vertex(); 64];
    let mut count = 0u32;

    // _PridejWingPodklad for row 1, portrait 2 -> y = 568 - 26 = 542, row = 46.
    assert!(state.pridej_wing_podklad(&mut verts, &mut count, 1, 2));
    assert_eq!(count, 2);
    assert!(approx(verts[0].x, 7.0) && approx(verts[0].y, 542.0));
    assert!(approx(verts[3].x, 58.0) && approx(verts[3].y, 565.0));
    assert!(approx(verts[0].v, (46.0 + 73.0) / 256.0));
    assert!(approx(verts[2].v, (46.0 + 96.0) / 256.0));

    // _PridejAmmoPodklad -> x = 62, y = 568, size 65x23.
    assert!(state.pridej_ammo_podklad(&mut verts, &mut count));
    assert_eq!(count, 4);
    assert!(approx(verts[4].x, 62.0) && approx(verts[4].y, 568.0));
    assert!(approx(verts[7].x, 127.0) && approx(verts[7].y, 591.0));

    // _PridejWingLives for 101 -> 3 digits: '1' (narrow 0.5), '0' (0.9), '1'.
    count = 0;
    assert!(state.pridej_wing_lives(&mut verts, &mut count, 0, 101));
    assert_eq!(count, 6);
    assert!(approx(verts[0].x, 42.0) && approx(verts[0].u, 11.0 / 128.0));
    assert!(approx(verts[4].x, 42.0 - 5.5) && approx(verts[4].u, 0.0));
    assert!(approx(verts[8].x, 42.0 - 5.5 - 9.9) && approx(verts[8].u, 11.0 / 128.0));

    // Single-digit lives writes 1 quad.
    count = 0;
    assert!(state.pridej_wing_lives(&mut verts, &mut count, 2, 7));
    assert_eq!(count, 2);
    assert!(approx(verts[0].y, 572.0 - 52.0));

    // _PridejAmmo for 12/105 -> 3 spare digits + slash + 2 ammo digits = 6 quads (12 tris).
    count = 0;
    assert!(state.pridej_ammo(&mut verts, &mut count, 12, 105));
    assert_eq!(count, 12);
    // 4th quad (index 12) is the slash: u0 = 220/256, u1 = 242/256.
    assert!(approx(verts[12].u, 220.0 / 256.0));
    assert!(approx(verts[13].u, 242.0 / 256.0));

    // Buffer too small returns false cleanly without panic.
    let mut tiny = [zero_vertex(); 2];
    let mut c = 0;
    assert!(!state.pridej_wing_podklad(&mut tiny, &mut c, 0, 0));
    assert!(!state.pridej_ammo_podklad(&mut tiny, &mut c));
    assert!(!state.pridej_wing_lives(&mut tiny, &mut c, 0, 100));
    assert!(!state.pridej_ammo(&mut tiny, &mut c, 10, 20));
}

#[test]
fn rva_1f89e0_1f8d30_1f9040_subtitles_cutscene_and_intro_intern() {
    let db = make_text_db(&[
        (1, "X"),
        (2, "Hello world~Second line"),
        (3, "Cutscene line one~Cutscene line two"),
        (4, "500,3000,50,25,C~^Title~Body"),
        (5, "0,1000,80,10,R~Right"),
    ]);
    let metrics = make_uniform_font_metrics(1.0, 0.0);
    let trans = identity_translation();
    let font0 = MenuFont {
        index: 0,
        metrics: &metrics,
        translation: &trans,
    };
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(800, 600);

    // SubtitlesAdd: missing or <2 bytes ignored.
    state.subtitles_add(99, 0, false, &db, Some(font0));
    state.subtitles_add(1, 0, false, &db, Some(font0));
    assert!(state.subtitles().is_empty());
    assert!(!state.is_shown(INDF_SUBTITLES));

    // SubtitlesAdd: time == 0 -> len*40 + 2000; time < 2000 clamped to 2000.
    state.subtitles_add(2, 0, false, &db, Some(font0));
    assert!(state.is_shown(INDF_SUBTITLES));
    assert_eq!(state.subtitles().len(), 2);
    assert_eq!(state.subtitles()[0].text, "Hello world");
    assert_eq!(state.subtitles()[1].text, "Second line");
    assert_eq!(state.subtitles()[0].alpha, 23 * 40 + 2000);

    state.subtitles_add(2, 500, true, &db, Some(font0));
    assert_eq!(state.subtitles().len(), 2);
    assert_eq!(state.subtitles()[0].alpha, 2000);

    // SubtitlesAddCutscene: duration 0 -> SUBTITLE_FOREVER; text_id 0 clears.
    state.subtitles_add_cutscene(
        &CutsceneSubtitle {
            time: 0,
            duration: 0,
            text_id: 3,
        },
        &db,
        Some(font0),
    );
    assert_eq!(state.subtitles().len(), 4);
    assert_eq!(state.subtitles()[2].text, "Cutscene line one");
    assert_eq!(state.subtitles()[2].alpha, SUBTITLE_FOREVER);
    state.subtitles_add_cutscene(
        &CutsceneSubtitle {
            time: 0,
            duration: 1000,
            text_id: 0,
        },
        &db,
        Some(font0),
    );
    assert!(state.subtitles().is_empty());

    // IntroSubtitlesAddIntern: parses duration, px%, py%, align, '^' 40px vs 27px.
    state.intro_subtitles_add_intern(4, 200.0, &db, Some(font0));
    assert_eq!(state.intro_subtitles().len(), 2);
    let l0 = &state.intro_subtitles()[0];
    let l1 = &state.intro_subtitles()[1];
    assert_eq!(l0.text, "Title");
    assert_eq!(l0.size, 40.0);
    // x = 50% of 800 = 400, centered with 5 chars * 40 = 200 -> 300.0
    assert!(approx(l0.x, 300.0));
    assert!(approx(l0.y, 150.0));
    assert!(approx(l0.alpha_out, 0.2));
    assert!(approx(l0.alpha_in, 2.8));
    assert_eq!(l1.text, "Body");
    assert_eq!(l1.size, 27.0);
    assert!(approx(l1.y, 190.0));

    // Right-aligned intro subtitle & overdue > duration clamp (`duration = time + 0.01`).
    state.intro_subtitles_add_intern(5, 2000.0, &db, Some(font0));
    let l2 = &state.intro_subtitles()[2];
    // x = 80% of 800 = 640, width = 5 * 27 = 135 -> 505.0
    assert!(approx(l2.x, 505.0));
    assert!(l2.alpha_in > 0.0);
}

#[test]
fn rva_1f9d40_1fa040_console_clear_and_refulling_indicator() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.console_add_text(Some(b"hello"), 0x112233);
    state.console_add_text(Some(b"world"), 0x445566);
    assert_eq!(state.console_count(), 2);
    state.console_clear();
    assert_eq!(state.console_count(), 0);
    // Native ConsoleClear leaves ring contents untouched.
    assert_eq!(state.console_lines()[0].text, "hello");

    state.refulling_indicator_set_value(0.75);
    assert_eq!(state.refulling_indicator(), 0.75);
    state.refulling_indicator_set_value(0.0);
    assert_eq!(state.refulling_indicator(), 0.0);
}

#[test]
fn rva_1faea0_through_1fafc0_race_text_and_flash_setters() {
    let db = make_text_db(&[
        (TEXT_RACE_TIME, "Time %d:%02d"),
        (TEXT_RACE_BEST_TIME, "Best %02d:%02d"),
        (TEXT_RACE_POSITION, "Pos %d/%d"),
        (TEXT_RACE_LAPS, "Lap %d/%d"),
        (TEXT_RACE_LAP_TIME, "LapTime %d:%02d"),
    ]);
    let mut state = IndicatorsState::constructed(staged_clock());
    state.race_set_time(125_999, &db); // 125s = 2:05
    assert_eq!(state.race_time(), "Time 2:05");
    state.race_set_lap_time(63_000, &db); // 63s = 1:03
    assert_eq!(state.race_lap_time(), "LapTime 1:03");
    state.race_set_best_time(59_500, &db); // 59s = 00:59
    assert_eq!(state.race_best_time(), "Best 00:59");
    state.race_set_position(2, 16, &db);
    assert_eq!(state.race_position(), "Pos 2/16");
    state.race_set_laps(3, 5, &db);
    assert_eq!(state.race_laps(), "Lap 3/5");

    let long_msg = [b'A'; 200];
    state.race_flash_text(&long_msg, 1.5);
    assert!(state.is_shown(INDF_RACE_FLASH));
    assert_eq!(state.race_flash_alpha(), 1.5);
    assert_eq!(state.race_flash_text_value().len(), RACE_FLASH_TEXT_MAX_LEN);
}

#[test]
fn rva_2036d0_203780_204700_204770_20e5c0_text_and_cursor() {
    let mut state = IndicatorsState::constructed(staged_clock());
    state.resolution_changed(1600, 1200); // scale (2.0, 2.0)
    let en = make_lang_def_bytes(*b"en", b"_lat");
    let cz = make_lang_def_bytes(*b"cz", b"_cz");
    state
        .language_select(0, |p| {
            if p == b"tables\\lang_en.def" {
                Ok(Some(en.clone()))
            } else {
                Ok(Some(cz.clone()))
            }
        })
        .unwrap();
    let gmf = make_gmf_bytes(0.5, 0.0);
    let mut src = MapGmfSource {
        files: (0..4)
            .map(|i| (format!("tables\\font{i}_lat.gmf").into_bytes(), gmf.clone()))
            .collect(),
        requested: Vec::new(),
    };
    state.create(staged_clock(), &mut src).unwrap();
    state.resolution_changed(1600, 1200);

    // TextSize: 4 chars * (20 * 0.5) = 40.0; stop at 2 -> 20.0; None -> 0.0.
    assert!(approx(state.text_size(Some(b"ABCD"), 20.0, 0, None), 40.0));
    assert!(approx(
        state.text_size(Some(b"ABCD"), 20.0, 0, Some(2)),
        20.0
    ));
    assert_eq!(state.text_size(None, 20.0, 0, None), 0.0);
    assert_eq!(state.text_size(Some(b"ABCD"), 20.0, 99, None), 0.0);

    // HledejZlom: breaks at space, '~', stop, or None for NULL.
    assert_eq!(state.hledej_zlom(None, 100.0, 20.0, 0, None), None);
    assert_eq!(
        state.hledej_zlom(Some(b"AA~BB"), 100.0, 20.0, 0, None),
        Some(2)
    );
    assert_eq!(
        state.hledej_zlom(Some(b"AAA BBB CCC"), 55.0, 20.0, 0, None),
        Some(3)
    );
    assert_eq!(
        state.hledej_zlom(Some(b"ABCDEF"), 100.0, 20.0, 0, Some(4)),
        Some(4)
    );

    // OutTextMultiLine: splits at '~' and advances y by sy.
    let ml = state.out_text_multi_line(Some(b"AB~CD"), 10.0, 20.0, 100.0, 15.0, 0xffff_ffff, 0, 0);
    assert!(ml.result.is_ok());
    let bind_ops = ml
        .operations
        .iter()
        .filter(|op| {
            matches!(
                op,
                crate::menu_text_drawing::MenuTextDrawOp::BindFont { .. }
            )
        })
        .count();
    assert_eq!(bind_ops, 2);

    // OutTextScaled: scales x/y/sx/sy by screen_scale (2.0, 2.0) + levyOkraj.x (0.0).
    let scaled =
        state.out_text_scaled(Some(b"AB"), 10.0, 20.0, 50.0, 12.0, 0xffff_ffff, 0, 0, None);
    let end_x = scaled.result.unwrap();
    // start_x = 10*2 = 20; char_width = (12*2)*0.5 = 12; 2 chars -> end_x = 44.0.
    assert!(approx(end_x, 44.0));

    // DrawCursor: 15x15 quad from 1int.tga with exact native UVs.
    let cursor = state.draw_cursor(100.0, 200.0);
    assert_eq!(cursor.texture.as_deref(), Some("1int.tga"));
    assert_eq!((cursor.verts[0].x, cursor.verts[0].y), (100.0, 200.0));
    assert_eq!((cursor.verts[3].x, cursor.verts[3].y), (115.0, 215.0));
    assert!(approx(cursor.verts[0].u, 20.0 / 256.0));
    assert!(approx(cursor.verts[0].v, 233.0 / 256.0));
    assert!(approx(cursor.verts[3].u, 88.0 / 256.0));
    assert!(approx(cursor.verts[3].v, 250.0 / 256.0));
}

#[test]
fn rva_2027b0_tick_advances_all_hud_subsystems() {
    let db = make_text_db(&[
        (1, "Hello subtitle"),
        (2, "Help message"),
        (10, "500,2000,50,50,C~Intro"),
    ]);
    let mut state = IndicatorsState::constructed(TimerClock {
        hour: 1,
        minute: 59,
        second: 58,
    });
    state.resolution_changed(800, 600);
    state.map_enable(true);
    state.tachometr_set_values(0.0, 0.5, 0.01, 0.0); // fuel_low = true
    state.tachometr_set_gear(2, false); // gear_column = 22.0
    state.timer_set_interval(2); // 2000ms
    state.console_add_text(Some(b"msg"), 0xffffff);
    state.subtitles_add(1, 2000, false, &db, None);
    state.mission_help_add(2, &db, None);
    state.add_blood_splash(100.0, 100.0, 20.0, 1.0, 0);
    state.race_set_start_flag(0);
    state.race_flash_text(b"GO!", 0.4);
    state.intro_subtitles_add(10, 10, &db);
    state.add_flags(INDF_TACHOMETR | INDF_TIMER | INDF_ACTION);

    // First tick: 600ms -> map texture requested, fuel phase wraps > 0.5,
    // action alpha ramps to 255, gear slides by 12.0, intro subtitle activates,
    // race flash expires (0.4 - 0.6 < 0).
    let o1 = state.tick(600, Some(&db));
    assert!(o1.map_texture_requested);
    assert!(!o1.timer_timed_out);
    assert_eq!(o1.intro_subtitles_activated, 1);
    assert_eq!(state.play_time(), 600);
    assert!(approx(state.fuel_light_phase(), 0.1));
    assert!(approx(state.display_column(), 12.0));
    assert_eq!(state.panel_icon_alpha(), 0xff);
    assert!(!state.is_shown(INDF_RACE_FLASH));
    assert_eq!(state.intro_subtitles().len(), 1);
    assert!(state.timer_interval_num_verts() >= 3);

    // Second tick: 2000ms -> timer times out and carries 1:59:58 + 2s -> 2:00:00,
    // gear reaches 22.0, INDF_ACTION removed so icon fades, blood splash fades.
    state.remove_flags(INDF_ACTION);
    let o2 = state.tick(2000, Some(&db));
    assert!(!o2.map_texture_requested);
    assert!(o2.timer_timed_out);
    assert_eq!(state.timer_hms(), (2, 0, 0));
    assert_eq!(state.timer_interval_ms(), 0);
    assert!(approx(state.display_column(), 22.0));
    assert_eq!(state.panel_icon_alpha(), 0);
    assert!(state.subtitles().is_empty());

    // Third tick: 3000ms -> console line and blood splash expire, INDF_CREW cleared.
    state.tick(3000, Some(&db));
    assert_eq!(state.console_count(), 0);
    assert_eq!(state.crew_quads(), 0);
    assert!(!state.is_shown(INDF_CREW));
}

#[test]
fn rva_1fb060_draw_all_emits_ordered_ops_and_clears_empty_mission_help() {
    let mut state = IndicatorsState::constructed(staged_clock());
    let gmf = make_gmf_bytes(0.5, 0.0);
    let mut src = MapGmfSource {
        files: (0..4)
            .map(|i| (format!("tables\\font{i}.gmf").into_bytes(), gmf.clone()))
            .collect(),
        requested: Vec::new(),
    };
    state.create(staged_clock(), &mut src).unwrap();
    state.resolution_changed(800, 600);
    state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));

    let db = make_text_db(&[
        (1, "Active subtitle"),
        (TEXT_RACE_TIME, "%d:%02d"),
        (TEXT_RACE_BEST_TIME, "%d:%02d"),
        (TEXT_RACE_POSITION, "%d/%d"),
        (TEXT_RACE_LAPS, "%d/%d"),
        (TEXT_RACE_LAP_TIME, "%d:%02d"),
    ]);
    let car_id = crate::script_scheduler::ActorReferenceId::from_existing(1);
    let item_key = crate::game_collision::DynamicCollisionKey::Actor {
        actor: car_id,
        slot: 0,
    };
    state.radar_set_player_car(Some(car_id));
    state.radar_add_car(Some(car_id), 0x00ff00);
    state.radar_add_object(Some(item_key), 0x0000ff);
    state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
    state.stage_radar_edge(
        RadarEdgeSide::Right,
        vec![[0.0, 0.0, 5.0], [10.0, 0.0, 5.0]],
    );
    state.set_overlay_texture(Some(b"ov.tga"), true, false);
    state.set_overlay_fade(0.5, 0x112233);
    state.widescreen_set_on(true, 0);
    state.add_blood_splash(400.0, 300.0, 30.0, 1.0, 0);
    state.set_symbol(2, 1.0);
    state.set_progress(0.5);
    state.set_car_damage(0.4);
    state.bonus_set_count(500);
    state.stage_bonus_text("$500");
    state.console_add_text(Some(b"Console msg"), 0x00ff00);
    state.refulling_indicator_set_value(0.6);
    state.set_compass_destination(true);
    state.map_enable(true);
    state.race_set_start_flag(1);
    state.race_set_time(65_000, &db);
    state.race_set_lap_time(30_000, &db);
    state.race_set_best_time(29_000, &db);
    state.race_set_position(1, 8, &db);
    state.race_set_laps(2, 5, &db);
    state.race_flash_text(b"FINAL LAP", 1.0);
    state.fade_in_out(true, 0, 0x000000);
    state.subtitles_add(1, 3000, false, &db, None);
    state.add_flags(
        INDF_SNIPER
            | INDF_SYMBOL
            | INDF_PROGRESS
            | INDF_CROSSHAIR
            | INDF_TIMER
            | INDF_TACHOMETR
            | INDF_SPEED_LIMITER
            | INDF_CAR_DAMAGE
            | INDF_PLAYER
            | INDF_AMMO
            | INDF_WINGMAN1
            | INDF_THIEF
            | INDF_REFULLING
            | INDF_MISSION_HELP
            | INDF_RADAR
            | INDF_COMPASS
            | INDF_MAP
            | INDF_RACE
            | INDF_RACE_WRONG,
    );

    let ctx = DrawAllContext {
        camera_hides_crosshair: false,
        cursor_mode: CURSOR_BOTH,
        subtitles_enabled: true,
        camera_pos: [0.0, 0.0, 0.0],
        camera_dir: [0.0, 0.0, 1.0],
        player_car_pos: Some([0.0, 0.0, 0.0]),
        player_car_dir: Some([0.0, 0.0, 1.0]),
        compass_dest_pos: Some([100.0, 0.0, 50.0]),
        radar_car_boxes: vec![RadarCarDrawBox {
            car: car_id,
            frame_is_on: true,
            local_matrix: identity_mat4(),
            pivot: [1.0, 0.5, 2.0],
            size: [2.0, 1.5, 4.0],
        }],
        radar_item_boxes: vec![RadarItemDrawBox {
            object: item_key,
            matrix: identity_mat4(),
            bbox_min: [-1.0, -1.0, -1.0],
            bbox_max: [1.0, 1.0, 1.0],
        }],
        viewport: HudViewport::default(),
    };
    let list = state.draw_all(&ctx);
    assert_eq!(list.ops.first(), Some(&HudDrawOp::SetAlphaBlend));
    assert_eq!(list.ops.last(), Some(&HudDrawOp::SetUseZBuffer(true)));
    // Empty mission_help clears INDF_MISSION_HELP during DrawAll.
    assert!(!state.is_shown(INDF_MISSION_HELP));
    // Contains radar viewport switch, indexed player panel draws, race texts, subtitle text.
    assert!(list
        .ops
        .iter()
        .any(|op| matches!(op, HudDrawOp::DrawIndexedPrimitive { .. })));
    assert!(list.ops.iter().any(|op| matches!(
        op,
        HudDrawOp::DrawText { text, .. } if text == "Active subtitle"
    )));
    assert!(list.ops.iter().any(|op| matches!(
        op,
        HudDrawOp::DrawText { text, multi_line: true, .. } if text == "FINAL LAP"
    )));
    assert!(list.ops.iter().any(|op| matches!(
        op,
        HudDrawOp::SetViewport(vp) if vp.width == 140 && vp.height == 140
    )));

    // Out-of-city map position + clipped far compass destination exercises edge-arrow + text_out_of_city.
    state.set_text_out_of_city("Out of City Limits");
    let far_ctx = DrawAllContext {
        player_car_pos: Some([100_000.0, 0.0, 100_000.0]),
        compass_dest_pos: Some([-100_000.0, 0.0, -100_000.0]),
        ..ctx
    };
    let far_list = state.draw_all(&far_ctx);
    assert!(far_list.ops.iter().any(|op| matches!(
        op,
        HudDrawOp::DrawText { text, color: 0xffff_0000, .. } if text == "Out of City Limits"
    )));
}

#[test]
fn indicators_load_save_stops_at_reset_values_after_loading_assets() {
    use crate::game_loadsave_lifecycle::LoadSaveEffects;
    use crate::itexture::{
        CpuTextureStorage, CpuTextureSurface, TextureImageError, TextureImageSource, TextureKey,
        TextureResources,
    };
    use crate::menu_draw_resources::{
        CpuMenuTextureFactory, MenuDrawResources, MenuFontLanguage, MenuFontMetricsSource,
        MenuTextDatabase, MenuTextureBackend,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Create(Vec<u8>),
        CreateIndicator(Vec<u8>, Option<Vec<u8>>, u32),
        Release(TextureKey),
        Read(Vec<u8>),
    }

    type Events = Rc<RefCell<Vec<Event>>>;

    fn indicator_bmp(pixel: [u8; 3]) -> Vec<u8> {
        let mut bytes = vec![0; 54];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&2u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&2u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        for _ in 0..2 {
            bytes.extend(pixel);
            bytes.extend(pixel);
            bytes.extend([0, 0]);
        }
        bytes
    }

    fn texture_image() -> Vec<u8> {
        let mut bytes = vec![0; 18];
        bytes[2] = 2;
        bytes[12] = 2;
        bytes[14] = 2;
        bytes[16] = 32;
        bytes[17] = 0x20;
        bytes.extend_from_slice(&[3, 2, 1, 17, 6, 5, 4, 34, 9, 8, 7, 51, 12, 11, 10, 68]);
        bytes
    }

    fn font_image(height: f32) -> Vec<u8> {
        let mut bytes = vec![0; 0x101c];
        bytes[..4].copy_from_slice(b"GFnt");
        bytes[8..12].copy_from_slice(&height.to_le_bytes());
        bytes[12..16].copy_from_slice(&1.0f32.to_le_bytes());
        bytes[16..20].copy_from_slice(&0.1f32.to_le_bytes());
        bytes[20..24].copy_from_slice(&0.02f32.to_le_bytes());
        bytes[24..28].copy_from_slice(&0.3f32.to_le_bytes());
        bytes
    }

    fn language_image(suffix: &[u8], glyph: u16) -> Vec<u8> {
        let mut bytes = vec![0; 56 + 256 * 2];
        bytes[..6].copy_from_slice(b"Langxx");
        bytes[8..12].copy_from_slice(b"Test");
        bytes[40..40 + suffix.len()].copy_from_slice(suffix);
        let offset = 56 + usize::from(b'A') * 2;
        bytes[offset..offset + 2].copy_from_slice(&glyph.to_le_bytes());
        bytes
    }

    struct Images;

    impl TextureImageSource for Images {
        fn read_image(&mut self, path: &[u8]) -> Result<Vec<u8>, TextureImageError> {
            if path.ends_with(b".bmp") {
                let pixels = if path.ends_with(b"+.bmp") {
                    [64; 3]
                } else {
                    [3, 2, 1]
                };
                return Ok(indicator_bmp(pixels));
            }
            Ok(texture_image())
        }
    }

    struct LoggedTextures {
        factory: CpuMenuTextureFactory<Images>,
        events: Events,
    }

    impl MenuTextureBackend for LoggedTextures {
        fn create_alpha_texture(&mut self, name: &[u8]) -> Result<Option<TextureKey>, String> {
            self.events.borrow_mut().push(Event::Create(name.to_vec()));
            self.factory.create_alpha_texture(name)
        }

        fn create_indicator_texture(
            &mut self,
            name: &[u8],
            alpha: Option<&[u8]>,
            flags: u32,
        ) -> Result<Option<TextureKey>, String> {
            self.events.borrow_mut().push(Event::CreateIndicator(
                name.to_vec(),
                alpha.map(<[u8]>::to_vec),
                flags,
            ));
            self.factory.create_indicator_texture(name, alpha, flags)
        }

        fn release_texture(&mut self, key: TextureKey) -> Result<(), String> {
            self.events.borrow_mut().push(Event::Release(key));
            self.factory.release_texture(key)
        }

        fn texture_surface(&self, key: TextureKey) -> Result<&CpuTextureSurface, String> {
            self.factory.texture_surface(key)
        }

        fn cpu_texture_context(&self) -> Option<(&TextureResources, &CpuTextureStorage)> {
            self.factory.cpu_texture_context()
        }
    }

    struct Metrics {
        result: Result<Option<Vec<u8>>, String>,
        events: Events,
    }

    impl MenuFontMetricsSource for Metrics {
        fn read_font_metrics(&mut self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
            self.events.borrow_mut().push(Event::Read(path.to_vec()));
            self.result.clone()
        }
    }

    let events = Rc::new(RefCell::new(Vec::new()));
    let mut owner = MenuDrawResources::new(
        MenuTextDatabase::new(),
        LoggedTextures {
            factory: CpuMenuTextureFactory::new(
                TextureResources::new().unwrap(),
                CpuTextureStorage::default(),
                Images,
            )
            .unwrap(),
            events: Rc::clone(&events),
        },
    );
    owner
        .install_language(MenuFontLanguage::Primary, &language_image(b"_en", 11))
        .unwrap();
    owner
        .install_language(MenuFontLanguage::Credits, &language_image(b"_cz", 22))
        .unwrap();
    let mut state = IndicatorsState::constructed(TimerClock {
        hour: 0,
        minute: 0,
        second: 0,
    });
    let mut metrics = Metrics {
        result: Ok(Some(font_image(2.0))),
        events: Rc::clone(&events),
    };
    let mut effects = IndicatorsLoadSave::new(&mut state).with_assets(&mut owner, &mut metrics);
    assert_eq!(
        effects.create_indicators(),
        Err(IndicatorsEffectError::Unavailable(
            "complete Indicators::ResetValues"
        ))
    );
    assert_eq!(events.borrow().len(), 18);
    effects.destroy_indicators().unwrap();
    assert_eq!(events.borrow().len(), 32);
}
