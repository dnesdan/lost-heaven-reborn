use super::*;

struct SectorLog {
    visited: Vec<FrameId>,
}

impl SectorLightBackend<FrameId> for SectorLog {
    fn add_sector_for_projector_lights(&mut self, sector: FrameId) {
        self.visited.push(sector);
    }
}

/// Indexed test graph: per frame its sector flag, its stored child
/// count and its children by `GetChild` index (`None` is NULL). A frame
/// id outside the table is an unreadable frame.
struct SectorGraph {
    frames: Vec<(bool, u32, Vec<Option<FrameId>>)>,
}

impl SectorEnumFrames for SectorGraph {
    type Frame = FrameId;
    type Error = FrameId;

    fn is_sector(&self, frame: FrameId) -> Result<bool, FrameId> {
        Ok(self.frames.get(frame as usize).ok_or(frame)?.0)
    }
    fn num_children(&self, frame: FrameId) -> Result<u32, FrameId> {
        Ok(self.frames.get(frame as usize).ok_or(frame)?.1)
    }
    fn child(&self, frame: FrameId, index: u32) -> Result<Option<FrameId>, FrameId> {
        let children = &self.frames.get(frame as usize).ok_or(frame)?.2;
        Ok(children.get(index as usize).copied().flatten())
    }
}

struct TrackLog {
    loaded: Vec<String>,
}

impl AnimTrackBackend for TrackLog {
    type Handle = bool;

    fn load_track(&mut self, track: &str) -> bool {
        self.loaded.push(track.to_owned());
        true
    }
}

struct SubroutineLog {
    called: Vec<usize>,
}

impl DiffProgramBackend for SubroutineLog {
    fn call_subroutine(&mut self, index: usize) {
        self.called.push(index);
    }
}

fn placement(frame: FrameId) -> FramePlacement {
    FramePlacement { frame }
}

#[test]
fn enum_sectors_registers_sectors_children_reversed() {
    // 0 (not a sector) -> [1 sector, 2 sector -> [3 sector], 4 plain].
    let graph = SectorGraph {
        frames: vec![
            (false, 3, vec![Some(1), Some(2), Some(4)]),
            (true, 0, vec![]),
            (true, 1, vec![Some(3)]),
            (true, 0, vec![]),
            (false, 0, vec![]),
        ],
    };
    let mut backend = SectorLog { visited: vec![] };
    assert_eq!(cb_enum_sectors(&graph, 0, &mut backend), Ok(()));
    // Self first, then GetChild(count-1) down to GetChild(0), depth first.
    assert_eq!(backend.visited, vec![2, 3, 1]);
}

#[test]
fn enum_sectors_stops_at_null_child_or_unreadable_frame_keeping_prefix() {
    // The stored count names a third child GetChild cannot supply.
    let graph = SectorGraph {
        frames: vec![
            (true, 3, vec![Some(1), Some(2)]),
            (true, 0, vec![]),
            (true, 0, vec![]),
        ],
    };
    let mut backend = SectorLog { visited: vec![] };
    assert_eq!(
        cb_enum_sectors(&graph, 0, &mut backend),
        Err(CbEnumSectorsError::NullChild { index: 2 })
    );
    assert_eq!(backend.visited, vec![0]);
    // A child that cannot be read stops after the earlier sibling.
    let graph = SectorGraph {
        frames: vec![(false, 2, vec![Some(9), Some(1)]), (true, 0, vec![])],
    };
    let mut backend = SectorLog { visited: vec![] };
    assert_eq!(
        cb_enum_sectors(&graph, 0, &mut backend),
        Err(CbEnumSectorsError::Frame(9))
    );
    assert_eq!(backend.visited, vec![1]);
}

#[test]
fn preload_anim_replaces_extension_with_tck() {
    let mut backend = TrackLog { loaded: vec![] };
    for (name, expected) in [
        ("walk.ani", "walk.tck"),
        ("walk", "walk.tck"),
        ("a.b.c", "a.tck"),
        ("", ".tck"),
    ] {
        assert!(preload_anim(&mut backend, name));
        assert_eq!(backend.loaded.last().unwrap(), expected);
    }
}

#[test]
fn global_program_run_matches_last_case_insensitive_entry() {
    let programs = vec![
        DiffProgram {
            name: "Idle".to_owned(),
        },
        DiffProgram {
            name: "GameInit".to_owned(),
        },
        DiffProgram {
            name: "gameinit".to_owned(),
        },
    ];
    let mut backend = SubroutineLog { called: vec![] };
    assert!(global_program_run(&programs, "GAMEINIT", &mut backend));
    assert_eq!(backend.called, vec![2]);
}

#[test]
fn global_program_run_reports_missing_program() {
    let mut backend = SubroutineLog { called: vec![] };
    assert!(!global_program_run(&[], "GameInit", &mut backend));
    let programs = vec![DiffProgram {
        name: "Idle".to_owned(),
    }];
    assert!(!global_program_run(&programs, "GameInit", &mut backend));
    assert!(backend.called.is_empty());
}

#[test]
fn free_frame_placement_removes_single_occurrence_and_recurses() {
    let root = HousekeepingFrame {
        id: 7,
        is_sector: false,
        children: vec![HousekeepingFrame::leaf(9, false)],
    };
    let mut list = vec![placement(7), placement(9), placement(7)];
    cb_free_frame_placement(&root, &mut list);
    assert_eq!(list, vec![placement(7)]);
}

#[test]
fn del_frame_removes_all_occurrences_but_skips_leaf_children() {
    let root = HousekeepingFrame {
        id: 7,
        is_sector: false,
        children: vec![
            HousekeepingFrame::leaf(9, false),
            HousekeepingFrame {
                id: 11,
                is_sector: false,
                children: vec![HousekeepingFrame::leaf(13, false)],
            },
        ],
    };
    let mut list = vec![
        placement(7),
        placement(9),
        placement(7),
        placement(11),
        placement(13),
    ];
    cb_del_frame(&root, &mut list);
    // Both occurrences of the root and the non-leaf child go; the leaf
    // child (9) and the grandchild leaf (13) keep their placements,
    // matching the `if (child->m_pChild)` guard at `game.cpp:3221`.
    // Swap-remove order is significant: the trailing survivor moves first.
    assert_eq!(list, vec![placement(13), placement(9)]);
}

#[test]
fn invalidate_frame_null_is_noop_and_some_delegates() {
    let mut list = vec![placement(7)];
    invalidate_frame(None, &mut list);
    assert_eq!(list, vec![placement(7)]);

    let frame = HousekeepingFrame::leaf(7, false);
    invalidate_frame(Some(&frame), &mut list);
    assert!(list.is_empty());
}

#[test]
fn stacks_clear() {
    let mut inventory = vec![
        InventorySnapshot { marker: 1 },
        InventorySnapshot { marker: 2 },
    ];
    inventory_stack_clear(&mut inventory);
    assert!(inventory.is_empty());

    let mut floats = vec![1.0f32, 2.0];
    float_stack_clear(&mut floats);
    assert!(floats.is_empty());

    let mut characters = vec![3u32, 4];
    character_stack_clear(&mut characters);
    assert!(characters.is_empty());
}

#[test]
fn compare_shadows_orders_by_distance() {
    let near = ShadowItem { dist: 1.0 };
    let far = ShadowItem { dist: 2.0 };
    assert_eq!(compare_shadows(&near, &near), 0);
    assert_eq!(compare_shadows(&near, &far), -1);
    assert_eq!(compare_shadows(&far, &near), 1);
}

#[test]
fn rva_1b6b60_find_taxi_points_pushes_every_frame() {
    // C_game::S_hlp::cbFindTaxiPoints GAME RVA 0x1b6b60 (VA 0x5b6b60).
    let frame = HousekeepingFrame::leaf(5, false);
    let mut list = vec![1];
    cb_find_taxi_points(&frame, &mut list);
    assert_eq!(list, vec![1, 5]);
}

#[test]
fn lightness_clear_empties() {
    let mut lightness = vec![LightnessEntry { marker: 1 }, LightnessEntry { marker: 2 }];
    lightness_clear(&mut lightness);
    assert!(lightness.is_empty());
}

struct BonusLog {
    counts: Vec<i32>,
}

impl HudBonusBackend for BonusLog {
    fn bonus_set_count(&mut self, count: i32) {
        self.counts.push(count);
    }
}

#[test]
fn score_set_stores_and_updates_hud_only_when_on() {
    let mut hud = BonusLog { counts: vec![] };
    let mut state = ScoreState {
        score: 0,
        score_on: false,
    };
    score_set(&mut state, 42, &mut hud);
    assert_eq!(state.score, 42);
    assert!(hud.counts.is_empty());

    state.score_on = true;
    score_set(&mut state, 7, &mut hud);
    assert_eq!(state.score, 7);
    assert_eq!(hud.counts, vec![7]);
}

#[test]
fn score_set_on_toggles_hud_counter() {
    let mut hud = BonusLog { counts: vec![] };
    let mut state = ScoreState {
        score: 11,
        score_on: false,
    };
    score_set_on(&mut state, true, &mut hud);
    assert!(state.score_on);
    assert_eq!(hud.counts, vec![11]);
    score_set_on(&mut state, false, &mut hud);
    assert!(!state.score_on);
    assert_eq!(hud.counts, vec![11, 0x7fffffff]);
}

#[test]
fn intern_temp_act_del_swap_removes_single_occurrence() {
    let removed: Vec<ActorId> = vec![];
    let mut temporary = vec![1, 2, 3];
    let mut active = vec![2, 4];
    let mut inactive = vec![5, 2, 6];
    intern_temp_act_del(&removed, &mut temporary, &mut active, &mut inactive, 2);
    // Swap-remove: the trailing element moves into the hole.
    assert_eq!(temporary, vec![1, 3]);
    assert_eq!(active, vec![4]);
    assert_eq!(inactive, vec![5, 6]);
}

#[test]
fn intern_temp_act_del_skips_removed_actor() {
    let removed = vec![9];
    let mut temporary = vec![9];
    let mut active = vec![9];
    let mut inactive = vec![9];
    intern_temp_act_del(&removed, &mut temporary, &mut active, &mut inactive, 9);
    assert_eq!(temporary, vec![9]);
    assert_eq!(active, vec![9]);
    assert_eq!(inactive, vec![9]);
}

#[test]
fn telephone_model_indices_scan_back_and_keep_lowest_match() {
    // Pure model-set fragment of C_game::LoadTelephones (GAME 0x5b6e00).
    assert_eq!(
        telephone_model_indices(&["alarm01.i3d", "PHbox01.i3d"]),
        (Some(0), Some(1))
    );
    // Scanning from the back with plain assignment keeps the lowest
    // matching index; matching is case-insensitive past the last '\'.
    assert_eq!(
        telephone_model_indices(&[
            "models\\PHBOX01.I3D",
            "other.i3d",
            "alarm01.i3d",
            "ALARM01.I3D",
        ]),
        (Some(2), Some(0))
    );
    assert_eq!(
        telephone_model_indices(&["other.i3d"] as &[&str]),
        (None, None)
    );
    assert_eq!(telephone_model_indices(&[] as &[&str]), (None, None));
}

#[test]
fn collect_block_telephones_pushes_null_frame_records_back_to_front() {
    // Pure block fragment of C_game::LoadTelephones (GAME 0x5b6e00).
    let out = collect_block_telephones(Some(3), Some(7), &[vec![1, 3], vec![7, 3, 9]]);
    // Back block first, back model first, alarm arm before box arm.
    assert_eq!(
        out,
        vec![
            TelephoneEntry {
                frame: TELEPHONE_NULL_FRAME,
                phone_box: false,
            },
            TelephoneEntry {
                frame: TELEPHONE_NULL_FRAME,
                phone_box: true,
            },
            TelephoneEntry {
                frame: TELEPHONE_NULL_FRAME,
                phone_box: false,
            },
        ]
    );
    // No indices, no records; unmatched models push nothing.
    assert!(collect_block_telephones(None, None, &[vec![3, 7]]).is_empty());
    assert!(collect_block_telephones(Some(3), Some(7), &[]).is_empty());
    assert_eq!(TELEPHONE_NULL_FRAME, 0);
}

#[test]
fn get_cheats_bit6_reads_bit_six_only() {
    // Inline C_game::GetCheatsBit6 (game.h:834-840, no outline RVA).
    let mut state = GameInlineState::default();
    assert!(!state.get_cheats_bit6());
    state.set_cheats(1 << 6);
    assert!(state.get_cheats_bit6());
    state.set_cheats(u32::MAX & !(1 << 6));
    assert!(!state.get_cheats_bit6());
    state.set_cheats(u32::MAX);
    assert!(state.get_cheats_bit6());
}

#[test]
fn telephones_map_models_case_insensitively() {
    let mut out = vec![];
    assert!(cb_telephones(1, "models\\alarm01.i3d", &mut out));
    assert!(cb_telephones(2, "PHBOX01.I3D", &mut out));
    assert!(!cb_telephones(3, "models\\other.i3d", &mut out));
    assert_eq!(
        out,
        vec![
            TelephoneEntry {
                frame: 1,
                phone_box: false,
            },
            TelephoneEntry {
                frame: 2,
                phone_box: true,
            },
        ]
    );
}

#[test]
fn scream_area_parses_hex_id_or_zero() {
    let mut out = vec![];
    assert!(cb_scream_area(1, "enm_scrm_downtown(2A)", true, &mut out));
    assert!(cb_scream_area(2, "ENM_SCRM_park", true, &mut out));
    assert!(!cb_scream_area(3, "enm_scrm_park(1)", false, &mut out));
    assert!(!cb_scream_area(4, "other(5)", true, &mut out));
    assert!(!cb_scream_area(5, "enm_scrm_", true, &mut out));
    assert_eq!(
        out,
        vec![
            ScreamAreaEntry { frame: 1, id: 0x2a },
            ScreamAreaEntry { frame: 2, id: 0 },
        ]
    );
}

#[test]
fn rva_1ad900_classify_semaphore_phase_matches_model_and_direction() {
    // C_game::S_hlp::cbFindSemaphores GAME RVA 0x1ad900 (VA 0x5ad900).
    assert_eq!(
        classify_semaphore_phase("models\\semafor.i3d", 1.0, 0.0),
        Some(SemaphorePhase::PhaseX)
    );
    assert_eq!(
        classify_semaphore_phase("SEMAFOR.I3D", 0.0, 1.0),
        Some(SemaphorePhase::PhaseZ)
    );
    // Equal components take the z branch (`>` is strict).
    assert_eq!(
        classify_semaphore_phase("semafor.i3d", 1.0, 1.0),
        Some(SemaphorePhase::PhaseZ)
    );
    assert_eq!(
        classify_semaphore_phase("semafor.i3d", -3.0, 2.0),
        Some(SemaphorePhase::PhaseX)
    );
    assert_eq!(
        classify_semaphore_phase("models\\alarm01.i3d", 5.0, 0.0),
        None
    );
    assert_eq!(classify_semaphore_phase("other.i3d", 0.0, 0.0), None);
    // Basename matching is case-insensitive past the last backslash.
    assert_eq!(
        classify_semaphore_phase("x\\SemAfor.I3D", 0.0, -2.0),
        Some(SemaphorePhase::PhaseZ)
    );
}

#[test]
fn rva_1add10_load_semaphores_reset_empties() {
    // C_game::LoadSemaphores GAME RVA 0x1add10 (VA 0x5add10): reset half.
    let mut semaphores = vec![SemaphoreEntry {
        red: Some(1),
        orange: None,
        green: Some(3),
        use_phase_x: true,
    }];
    load_semaphores_reset(&mut semaphores);
    assert!(semaphores.is_empty());
    load_semaphores_reset(&mut semaphores);
    assert!(semaphores.is_empty());
}

struct SemaphoreLog {
    states: Vec<(FrameId, bool)>,
}

impl SemaphoreLightBackend for SemaphoreLog {
    fn set_light(&mut self, frame: FrameId, on: bool) {
        self.states.push((frame, on));
    }
}

#[test]
fn rva_1ade20_tick_semaphores_applies_phase_table_back_to_front() {
    // C_game::TickSemaphores GAME RVA 0x1ade20 (VA 0x5ade20).
    assert_eq!(SEMAPHORE_LIGHTS[0], (true, false, false));
    assert_eq!(SEMAPHORE_LIGHTS[9], (false, true, false));
    let semaphores = vec![
        SemaphoreEntry {
            red: Some(1),
            orange: Some(2),
            green: Some(3),
            use_phase_x: true,
        },
        SemaphoreEntry {
            red: None,
            orange: Some(4),
            green: Some(5),
            use_phase_x: false,
        },
    ];
    // phase_x = 0 is red, phase_z = 5 is green; the back entry runs first.
    let mut backend = SemaphoreLog { states: vec![] };
    tick_semaphores(&semaphores, 0, 5, &mut backend);
    assert_eq!(
        backend.states,
        vec![(4, false), (5, true), (1, true), (2, false), (3, false)]
    );
    // The orange phase lights only the orange lamp.
    let mut backend = SemaphoreLog { states: vec![] };
    tick_semaphores(&semaphores, 9, 9, &mut backend);
    assert_eq!(
        backend.states,
        vec![(4, true), (5, false), (1, false), (2, true), (3, false)]
    );
    // Empty input drives no lamp.
    let mut backend = SemaphoreLog { states: vec![] };
    tick_semaphores(&[], 0, 5, &mut backend);
    assert!(backend.states.is_empty());
}

#[test]
fn rva_1b6e00_load_telephones_reset_empties() {
    // C_game::LoadTelephones GAME RVA 0x1b6e00 (VA 0x5b6e00): reset half.
    let mut telephones = vec![TelephoneEntry {
        frame: 1,
        phone_box: false,
    }];
    load_telephones_reset(&mut telephones);
    assert!(telephones.is_empty());
    load_telephones_reset(&mut telephones);
    assert!(telephones.is_empty());
}

#[test]
fn rnd_mod_rejects_non_positive_bound() {
    assert_eq!(rnd_mod(12345, 0), 0);
    assert_eq!(rnd_mod(12345, -7), 0);
    assert_eq!(rnd_mod(12345, i32::MIN), 0);
}

#[test]
fn rnd_mod_stays_in_range_and_is_deterministic() {
    for random in 0..2000u32 {
        let value = rnd_mod(random, 10);
        assert!((0..10).contains(&value));
    }
    assert_eq!(rnd_mod(7, 10), rnd_mod(7, 10));
    assert_eq!(rnd_mod(7, 10), 7);
    assert_eq!(rnd_mod(32767, 10), 7);
    assert_eq!(rnd_mod(5, 1), 0);
}

#[test]
fn rnd_unit_scales_rand_max_to_one() {
    assert_eq!(rnd_unit(0), 0.0);
    let unit = rnd_unit(0x7fff);
    assert!((unit - 1.0).abs() < 1e-6, "{unit}");
    for random in [1u32, 100, 16383, 32767] {
        let value = rnd_unit(random);
        assert!((0.0..=1.0).contains(&value), "{value}");
    }
}

#[test]
fn rva_7b520_get_player_returns_staged_handle() {
    // C_game::GetPlayer GAME RVA 0x7b520 (VA 0x47b520).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_player(), None);
    let player = crate::script_scheduler::ActorReferenceId::from_existing(9);
    state.set_player(Some(player));
    assert_eq!(state.get_player(), Some(player));
    state.set_player(None);
    assert_eq!(state.get_player(), None);
}

#[test]
fn rva_7b540_set_clear_diff_data_sets_flag() {
    // C_game::SetClearDiffData GAME RVA 0x7b540 (VA 0x47b540).
    let mut state = GameInlineState::default();
    assert!(!state.clear_diff_data());
    state.set_clear_diff_data();
    assert!(state.clear_diff_data());
}

#[test]
fn rva_7b560_get_game_time_returns_staged_time() {
    // C_game::GetGameTime GAME RVA 0x7b560 (VA 0x47b560).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_game_time(), 0);
    state.set_game_time(-42);
    assert_eq!(state.get_game_time(), -42);
    state.set_game_time(i32::MAX);
    assert_eq!(state.get_game_time(), i32::MAX);
}

#[test]
fn rva_7b570_get_init_frames_returns_staged_count() {
    // C_game::GetInitFrames GAME RVA 0x7b570 (VA 0x47b570).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_init_frames(), 0);
    state.set_init_frames(7);
    assert_eq!(state.get_init_frames(), 7);
    state.set_init_frames(u32::MAX);
    assert_eq!(state.get_init_frames(), u32::MAX);
}

#[test]
fn rva_7b5a0_set_timeout_event_stores_pair() {
    // C_game::SetTimeOutEvent GAME RVA 0x7b5a0 (VA 0x47b5a0).
    let mut state = GameInlineState::default();
    assert_eq!(state.timeout_event(), (0, 0));
    state.set_timeout_event(3, -1);
    assert_eq!(state.timeout_event(), (3, -1));
}

#[test]
fn rva_7b5c0_set_player_fire_event_stores_pair() {
    // C_game::SetPlayerFireEvent GAME RVA 0x7b5c0 (VA 0x47b5c0).
    let mut state = GameInlineState::default();
    state.set_player_fire_event(11, 22);
    assert_eq!(state.player_fire_event(), (11, 22));
}

#[test]
fn rva_7b5e0_set_player_horn_event_stores_pair() {
    // C_game::SetPlayerHornEvent GAME RVA 0x7b5e0 (VA 0x47b5e0).
    let mut state = GameInlineState::default();
    state.set_player_horn_event(5, 6);
    assert_eq!(state.player_horn_event(), (5, 6));
}

#[test]
fn rva_7b600_set_player_wfall_event_stores_pair() {
    // C_game::SetPlayerWFallEvent GAME RVA 0x7b600 (VA 0x47b600).
    let mut state = GameInlineState::default();
    state.set_player_wfall_event(u32::MAX, i32::MIN);
    assert_eq!(state.player_wfall_event(), (u32::MAX, i32::MIN));
}

#[test]
fn rva_7b630_set_mission_end_stores_value() {
    // C_game::SetMissionEnd GAME RVA 0x7b630 (VA 0x47b630).
    let mut state = GameInlineState::default();
    assert_eq!(state.mission_end(), 0);
    state.set_mission_end(1);
    assert_eq!(state.mission_end(), 1);
    state.set_mission_end(2);
    assert_eq!(state.mission_end(), 2);
}

#[test]
fn rva_7b640_set_race6_state_maps_bool_to_started_or_none() {
    // C_game::SetRace6State GAME RVA 0x7b640 (VA 0x47b640).
    assert_eq!(RACE6_STATE_NONE, 0);
    assert_eq!(RACE6_STATE_RUNNING, 1);
    assert_eq!(RACE6_STATE_STARTED, 2);
    assert_eq!(RACE6_STATE_END, 10);
    let mut state = GameInlineState::default();
    state.set_race6_state(false);
    assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
    state.set_race6_state(true);
    assert_eq!(state.get_race6_state(), RACE6_STATE_STARTED);
}

#[test]
fn rva_7b660_get_race6_state_returns_stored_state() {
    // C_game::GetRace6State GAME RVA 0x7b660 (VA 0x47b660).
    let state = GameInlineState::default();
    assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
}

#[test]
fn rva_7b6c0_set_mission_passed_stores_garage_gate() {
    // C_game::SetMissionPassed GAME RVA 0x7b6c0 (VA 0x47b6c0).
    let mut state = GameInlineState::default();
    assert!(!state.mission_passed());
    state.set_mission_passed(true);
    assert!(state.mission_passed());
    state.set_mission_passed(false);
    assert!(!state.mission_passed());
}

#[test]
fn rva_1b7500_is_telephone_exist_matches_by_frame() {
    // C_game::IsTelephoneExist GAME RVA 0x1b7500 (VA 0x5b7500).
    let telephones = vec![
        TelephoneEntry {
            frame: 1,
            phone_box: false,
        },
        TelephoneEntry {
            frame: 2,
            phone_box: true,
        },
    ];
    assert!(is_telephone_exist(&telephones, 1));
    assert!(is_telephone_exist(&telephones, 2));
    assert!(!is_telephone_exist(&telephones, 3));
    let empty: Vec<TelephoneEntry> = vec![];
    assert!(!is_telephone_exist(&empty, 1));
}

#[test]
fn rva_81840_script_can_pump_queries_mission_pumpers() {
    // C_pumper::ScriptCanPump GAME RVA 0x81840 (VA 0x481840).
    assert_eq!(SCRIPT_CAN_PUMP_ENTRY, 0x481840);
    let actors = [
        ScriptPumperActor {
            actor_type: ACTOR_TYPE_CAR,
            pumper_id: 7,
            pumper_state: PUMPER_STATE_PANIC,
        },
        ScriptPumperActor {
            actor_type: ACTOR_TYPE_PUMPER,
            pumper_id: 7,
            pumper_state: 0,
        },
        ScriptPumperActor {
            actor_type: ACTOR_TYPE_PUMPER,
            pumper_id: 7,
            pumper_state: PUMPER_STATE_PANIC,
        },
        ScriptPumperActor {
            actor_type: ACTOR_TYPE_PUMPER,
            pumper_id: 9,
            pumper_state: PUMPER_STATE_PANIC,
        },
    ];
    // Skips non-pumper with id 7, returns first matching pumper (non-panic => 1).
    assert_eq!(script_can_pump(&actors, 7), 1);
    // Panicking pumper => 0.
    assert_eq!(script_can_pump(&actors, 9), 0);
    // Absent id => -1.
    assert_eq!(script_can_pump(&actors, 42), -1);
    assert_eq!(script_can_pump(&[], 7), -1);
}

#[test]
fn rva_ba300_sebrali_mi_kaaaru_svine_handles_swapped_takeover_and_failures() {
    // C_traffic_car::SebraliMiKaaaruSvine GAME RVA 0xba300 (VA 0x4ba300).
    assert_eq!(SEBRALI_MI_KAARU_SVINE_ENTRY, 0x4ba300);

    #[derive(Default)]
    struct MockTakeover {
        tank_size: f32,
        rnd: f32,
        actual_level: i32,
        next_copy: Option<ActorId>,
        next_model: Option<FrameId>,
        cache_open_ok: bool,
        car_init_ok: bool,
        log: Vec<String>,
        fuel_set: Vec<(ActorId, f32)>,
    }

    impl TrafficCarTakeoverBackend for MockTakeover {
        fn car_get_tank_size(&self, _car: ActorId) -> f32 {
            self.tank_size
        }
        fn car_set_fuel(&mut self, car: ActorId, fuel: f32) {
            self.fuel_set.push((car, fuel));
            self.log.push(format!("set_fuel:{car}"));
        }
        fn car_get_actual_level(&self, _car: ActorId) -> i32 {
            self.actual_level
        }
        fn car_set_actual_level(&mut self, car: ActorId, level: i32) {
            self.log.push(format!("set_level:{car}:{level}"));
        }
        fn rnd_unit(&mut self) -> f32 {
            self.rnd
        }
        fn alloc_car(&mut self) -> Option<ActorId> {
            self.log.push("alloc_car".into());
            self.next_copy
        }
        fn create_model_frame(&mut self) -> Option<FrameId> {
            self.log.push("create_model".into());
            self.next_model
        }
        fn model_cache_open(&mut self, model: FrameId, file_name: &str) -> bool {
            self.log.push(format!("open:{model}:{file_name}"));
            self.cache_open_ok
        }
        fn model_set_name(&mut self, model: FrameId, name: &str) {
            self.log.push(format!("name:{model}:{name}"));
        }
        fn model_link_to_primary_sector(&mut self, model: FrameId) {
            self.log.push(format!("link:{model}"));
        }
        fn model_set_pos(&mut self, model: FrameId, pos: [f32; 3]) {
            self.log.push(format!("pos:{model}:{:?}", pos));
        }
        fn model_set_rot(&mut self, model: FrameId, rot: [f32; 4]) {
            self.log.push(format!("rot:{model}:{:?}", rot));
        }
        fn car_init(&mut self, copy: ActorId, model: FrameId) -> bool {
            self.log.push(format!("init:{copy}:{model}"));
            self.car_init_ok
        }
        fn car_init_from_source(&mut self, copy: ActorId, source_car: ActorId) {
            self.log.push(format!("init_car:{copy}:{source_car}"));
        }
        fn add_temporary_actor(&mut self, actor: ActorId) {
            self.log.push(format!("add_temp:{actor}"));
        }
        fn car_set_temporary(&mut self, car: ActorId, temporary: bool) {
            self.log.push(format!("set_temp:{car}:{temporary}"));
        }
        fn car_set_velocity(&mut self, car: ActorId, _velocity: [f32; 3]) {
            self.log.push(format!("set_vel:{car}"));
        }
        fn car_set_angular_velocity(&mut self, car: ActorId, _angular_velocity: [f32; 3]) {
            self.log.push(format!("set_angvel:{car}"));
        }
        fn car_set_reset_at_rest(&mut self, car: ActorId, reset: bool) {
            self.log.push(format!("reset_at_rest:{car}:{reset}"));
        }
        fn car_set_engine_on(&mut self, car: ActorId, on: bool, immediate: bool) {
            self.log.push(format!("engine:{car}:{on}:{immediate}"));
        }
        fn car_set_main_lights(&mut self, car: ActorId, on: bool) {
            self.log.push(format!("lights:{car}:{on}"));
        }
        fn frame_set_on(&mut self, frame: FrameId, on: bool) {
            self.log.push(format!("frame_on:{frame}:{on}"));
        }
        fn car_set_enter_protect(&mut self, car: ActorId, protect: bool) {
            self.log.push(format!("enter_protect:{car}:{protect}"));
        }
        fn model_release(&mut self, model: FrameId) {
            self.log.push(format!("release_model:{model}"));
        }
        fn car_release(&mut self, car: ActorId) {
            self.log.push(format!("release_car:{car}"));
        }
    }

    // 1. Swapped car keeps itself, sets randomized fuel, reapplies actual level.
    let mut globals = TrafficCarGlobals {
        cores_count: 5,
        v_elems: vec![
            TrafficCarElementRecord {
                car: 100,
                frame: Some(10),
                swapped: true,
                ..Default::default()
            },
            TrafficCarElementRecord {
                car: 200,
                frame: Some(20),
                model_name: "ford".into(),
                color: 3,
                world_pos: [1.0, 2.0, 3.0],
                world_rot: [0.0, 0.0, 0.0, 1.0],
                velocity: [4.0, 0.0, 0.0],
                angular_velocity: [0.0, 1.0, 0.0],
                engine_on: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut backend = MockTakeover {
        tank_size: 50.0,
        rnd: 0.5,
        actual_level: 3,
        next_copy: Some(900),
        next_model: Some(90),
        cache_open_ok: true,
        car_init_ok: true,
        ..Default::default()
    };
    assert_eq!(
        sebrali_mi_kaaaru_svine(&mut globals, 100, &mut backend),
        Some(100)
    );
    assert_eq!(backend.fuel_set, vec![(100, 50.0 * (0.5 * 0.8) + 0.02)]);
    assert_eq!(backend.log, vec!["set_fuel:100", "set_level:100:3"]);

    // 2. Full takeover path allocates copy, opens "ford03.i3d", names "Corle auto5".
    backend.log.clear();
    backend.fuel_set.clear();
    assert_eq!(
        sebrali_mi_kaaaru_svine(&mut globals, 200, &mut backend),
        Some(900)
    );
    assert_eq!(globals.cores_count, 6);
    assert!(globals.v_elems[1].taken_over);
    assert_eq!(backend.fuel_set, vec![(900, 50.0 * (0.5 * 0.8) + 0.02)]);
    assert!(backend.log.contains(&"open:90:ford03.i3d".to_string()));
    assert!(backend.log.contains(&"name:90:Corle auto5".to_string()));
    assert!(backend.log.contains(&"enter_protect:200:true".to_string()));
    assert!(backend.log.contains(&"frame_on:20:false".to_string()));
    assert!(backend.log.contains(&"lights:200:false".to_string()));
    assert!(backend.log.contains(&"release_model:90".to_string()));

    // 3. Open failure releases both model and copy and returns None.
    backend.log.clear();
    backend.cache_open_ok = false;
    assert_eq!(
        sebrali_mi_kaaaru_svine(&mut globals, 200, &mut backend),
        None
    );
    assert_eq!(
        backend.log,
        vec![
            "alloc_car",
            "create_model",
            "open:90:ford03.i3d",
            "release_model:90",
            "release_car:900",
        ]
    );

    // 4. Car not in v_elems returns Some(car) untouched.
    backend.log.clear();
    assert_eq!(
        sebrali_mi_kaaaru_svine(&mut globals, 777, &mut backend),
        Some(777)
    );
    assert!(backend.log.is_empty());
}

#[test]
fn rva_1b69d0_load_road_blocks_reset_empties() {
    // C_game::LoadRoadBlocks GAME RVA 0x1b69d0 (VA 0x5b69d0): reset half.
    let mut blocks = vec![
        RoadBlockEntry {
            node: 3,
            active: true,
        },
        RoadBlockEntry {
            node: 9,
            active: false,
        },
    ];
    load_road_blocks_reset(&mut blocks);
    assert!(blocks.is_empty());
    load_road_blocks_reset(&mut blocks);
    assert!(blocks.is_empty());
}

#[test]
fn rva_1b6a50_collect_road_block_admits_only_valid_node() {
    // C_game::S_hlp::cbRoadBlock GAME RVA 0x1b6a50 (VA 0x5b6a50).
    let mut out = vec![];
    assert!(collect_road_block(0x1234, &mut out));
    assert!(!collect_road_block(0xffff, &mut out));
    assert_eq!(
        out,
        vec![RoadBlockEntry {
            node: 0x1234,
            active: false
        }]
    );
    assert!(collect_road_block(0, &mut out));
    assert_eq!(out.len(), 2);
}

#[test]
fn rva_1b6b10_load_taxi_points_reset_empties() {
    // C_game::LoadTaxiPoints GAME RVA 0x1b6b10 (VA 0x5b6b10): reset half.
    let mut points = vec![1, 2, 3];
    load_taxi_points_reset(&mut points);
    assert!(points.is_empty());
}

#[test]
fn rva_1b90b0_load_scream_areas_reset_empties() {
    // C_game::LoadScreamAreas GAME RVA 0x1b90b0 (VA 0x5b90b0): reset half.
    let mut areas = vec![ScreamAreaEntry { frame: 1, id: 7 }];
    load_scream_areas_reset(&mut areas);
    assert!(areas.is_empty());
}

#[test]
fn rva_1b7860_collect_signal_mark_indices_scans_backwards() {
    // C_game::CreateSignalMarkIDX GAME RVA 0x1b7860 (VA 0x5b7860).
    assert!(signal_mark_model_matches("DOPRAVNI1b.i3d"));
    assert!(signal_mark_model_matches("dopravni8B.I3D"));
    assert!(!signal_mark_model_matches("dopravni9B.I3D"));
    assert!(!signal_mark_model_matches("alarm01.i3d"));
    let sets = ["other.i3d", "dopravni3B.I3D", "x.i3d", "DOPRAVNI1B.I3D"];
    assert_eq!(collect_signal_mark_indices(&sets), vec![3, 1]);
    let empty: [&str; 0] = [];
    assert!(collect_signal_mark_indices(&empty).is_empty());
}

struct HydrantLog {
    destroyed: Vec<i32>,
    released: Vec<FrameId>,
    refuse_frame: Option<FrameId>,
}

impl HydrantBackend for HydrantLog {
    type Error = FrameId;
    fn destroy_particle(&mut self, particle: i32) -> Result<(), FrameId> {
        self.destroyed.push(particle);
        Ok(())
    }

    fn release_frame(&mut self, frame: FrameId) -> Result<(), FrameId> {
        if self.refuse_frame == Some(frame) {
            return Err(frame);
        }
        self.released.push(frame);
        Ok(())
    }
}

#[test]
fn rva_1b9ef0_del_all_hydrants_runs_back_to_front_then_clears() {
    // C_game::DelAllHydrants GAME RVA 0x1b9ef0 (VA 0x5b9ef0).
    let mut hydrants = vec![
        HydrantEntry {
            particle: 11,
            frame: Some(1),
        },
        HydrantEntry {
            particle: 22,
            frame: None,
        },
        HydrantEntry {
            particle: 33,
            frame: Some(3),
        },
    ];
    let original = hydrants.clone();
    let mut backend = HydrantLog {
        destroyed: vec![],
        released: vec![],
        refuse_frame: None,
    };
    del_all_hydrants(&mut hydrants, &mut backend).unwrap();
    assert!(hydrants.is_empty());
    assert_eq!(backend.destroyed, vec![33, 22, 11]);
    assert_eq!(backend.released, vec![3, 1]);
    // A refused frame release stops the walk: the completed last entry
    // is dropped, the refused one and those below stay listed. Entry 11
    // stays listed with its particle already destroyed: a replay would
    // destroy it again, so callers never replay.
    let mut hydrants = original.clone();
    let mut backend = HydrantLog {
        destroyed: vec![],
        released: vec![],
        refuse_frame: Some(1),
    };
    assert_eq!(del_all_hydrants(&mut hydrants, &mut backend), Err(1));
    assert_eq!(hydrants, original[..1].to_vec());
    assert_eq!(backend.destroyed, vec![33, 22, 11]);
    assert_eq!(backend.released, vec![3]);
}

#[test]
fn rva_1b6d10_is_valid_taxi_passenger_checks_passenger_and_player_cars() {
    // C_game::IsValidTaxiPassenger GAME RVA 0x1b6d10 (VA 0x5b6d10).
    let alive_in_car = Some(TaxiHumanView {
        dead: false,
        car: Some(10),
    });
    let player_on_foot = Some(TaxiHumanView {
        dead: false,
        car: None,
    });
    let player_same_car = Some(TaxiHumanView {
        dead: false,
        car: Some(10),
    });
    let player_other_car = Some(TaxiHumanView {
        dead: false,
        car: Some(20),
    });
    assert!(!is_valid_taxi_passenger(None, player_on_foot));
    assert!(!is_valid_taxi_passenger(alive_in_car, None));
    assert!(!is_valid_taxi_passenger(
        Some(TaxiHumanView {
            dead: true,
            car: Some(10)
        }),
        player_same_car
    ));
    assert!(!is_valid_taxi_passenger(
        Some(TaxiHumanView {
            dead: false,
            car: None
        }),
        player_on_foot
    ));
    assert!(is_valid_taxi_passenger(alive_in_car, player_on_foot));
    assert!(is_valid_taxi_passenger(alive_in_car, player_same_car));
    assert!(!is_valid_taxi_passenger(alive_in_car, player_other_car));
}

#[test]
fn rva_1b7560_add_human_talk_appends_entry() {
    // C_game::AddHumanTalk GAME RVA 0x1b7560 (VA 0x5b7560).
    assert_eq!(ADD_HUMAN_TALK_ENTRY, 0x5b7560);
    let mut talks = Vec::new();
    add_human_talk(&mut talks, 4, 2);
    add_human_talk(&mut talks, 9, 5);
    assert_eq!(
        talks,
        vec![
            EnemyTalk {
                human: 4,
                chanel: 2
            },
            EnemyTalk {
                human: 9,
                chanel: 5
            }
        ]
    );
}

#[test]
fn rva_1b7730_del_human_talk_removes_channel_ignoring_human() {
    // C_game::DelHumanTalk GAME RVA 0x1b7730 (VA 0x5b7730).
    assert_eq!(DEL_HUMAN_TALK_ENTRY, 0x5b7730);
    let mut talks = vec![
        EnemyTalk {
            human: 4,
            chanel: 2,
        },
        EnemyTalk {
            human: 7,
            chanel: 9,
        },
        EnemyTalk {
            human: 8,
            chanel: 2,
        },
    ];
    // Native ignores human and matches channel; idx 0 swaps with idx 2 (ch 2),
    // then loop advances to idx 1 (ch 9, mismatch -> +2 -> exit).
    let removed = del_human_talk(&mut talks, 999, 2);
    assert_eq!(removed, 1);
    assert_eq!(talks.len(), 2);
    assert_eq!(talks[1].chanel, 9);
}

#[test]
fn rva_1b77c0_death_human_talk_stops_dubbing_and_removes() {
    // C_game::DeathHumanTalk GAME RVA 0x1b77c0 (VA 0x5b77c0).
    assert_eq!(DEATH_HUMAN_TALK_ENTRY, 0x5b77c0);
    #[derive(Default)]
    struct StopLog(Vec<i32>);
    impl HumanTalkStopBackend for StopLog {
        fn dabing_stop(&mut self, channel: i32) {
            self.0.push(channel);
        }
    }
    let mut talks = vec![
        EnemyTalk {
            human: 9,
            chanel: 11,
        },
        EnemyTalk {
            human: 9,
            chanel: 22,
        },
        EnemyTalk {
            human: 3,
            chanel: 33,
        },
    ];
    let mut log = StopLog::default();
    let stopped = death_human_talk(&mut talks, 9, &mut log);
    assert_eq!(stopped, 2);
    assert_eq!(log.0, vec![11, 22]);
    assert_eq!(
        talks,
        vec![EnemyTalk {
            human: 3,
            chanel: 33
        }]
    );
}

#[test]
fn rva_7b510_get_camera_returns_staged_handle() {
    // C_game::GetCamera GAME RVA 0x7b510 (VA 0x47b510).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_camera(), None);
    state.stage_camera(Some(0xabcd));
    assert_eq!(state.get_camera(), Some(0xabcd));
    state.stage_camera(None);
    assert_eq!(state.get_camera(), None);
}

#[test]
fn rva_7b530_get_using_object_returns_staged_handle() {
    // C_game::GetUsingObject GAME RVA 0x7b530 (VA 0x47b530).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_using_object(), None);
    state.stage_using_object(Some(41));
    assert_eq!(state.get_using_object(), Some(41));
}

#[test]
fn rva_7b550_get_sledovacka_returns_staged_handle() {
    // C_game::GetSledovacka GAME RVA 0x7b550 (VA 0x47b550).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_sledovacka(), None);
    state.stage_sledovacka(Some(7));
    assert_eq!(state.get_sledovacka(), Some(7));
    state.stage_sledovacka(None);
    assert_eq!(state.get_sledovacka(), None);
}

#[test]
fn rva_7b580_get_sound_arena_returns_staged_handle() {
    // C_game::GetSoundArena GAME RVA 0x7b580 (VA 0x47b580).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_sound_arena(), None);
    state.stage_sound_arena(Some(u32::MAX));
    assert_eq!(state.get_sound_arena(), Some(u32::MAX));
}

#[test]
fn rva_7b620_get_shvestky_returns_staged_handle() {
    // C_game::GetShvestky GAME RVA 0x7b620 (VA 0x47b620).
    let mut state = GameInlineState::default();
    assert_eq!(state.get_shvestky(), None);
    state.stage_shvestky(Some(99));
    assert_eq!(state.get_shvestky(), Some(99));
    state.stage_shvestky(None);
    assert_eq!(state.get_shvestky(), None);
}

#[test]
fn rva_7b680_set_actor_lightness_stores_switch() {
    // C_game::SetActorLightness GAME RVA 0x7b680 (VA 0x47b680).
    let mut state = GameInlineState::default();
    assert!(!state.actor_lightness());
    state.set_actor_lightness(true);
    assert!(state.actor_lightness());
    state.set_actor_lightness(false);
    assert!(!state.actor_lightness());
}

#[test]
fn rva_7b690_set_anim_preload_stores_switch() {
    // C_game::SetAnimPreload GAME RVA 0x7b690 (VA 0x47b690).
    let mut state = GameInlineState::default();
    assert!(!state.anim_preload());
    state.set_anim_preload(true);
    assert!(state.anim_preload());
    state.set_anim_preload(false);
    assert!(!state.anim_preload());
}

#[test]
fn rva_7b6a0_set_weather_buffer_stores_value() {
    // C_game::SetWeatherBuffer GAME RVA 0x7b6a0 (VA 0x47b6a0).
    let mut state = GameInlineState::default();
    assert_eq!(state.weather_buffer(), 0);
    state.set_weather_buffer(-3);
    assert_eq!(state.weather_buffer(), -3);
    state.set_weather_buffer(i32::MAX);
    assert_eq!(state.weather_buffer(), i32::MAX);
}

#[test]
fn rva_7b6b0_get_score_reads_stored_score() {
    // C_game::GetScore GAME RVA 0x7b6b0 (VA 0x47b6b0).
    let state = ScoreState {
        score: -12,
        score_on: false,
    };
    assert_eq!(state.get_score(), -12);
    let state = ScoreState {
        score: 0,
        score_on: true,
    };
    assert_eq!(state.get_score(), 0);
    let state = ScoreState {
        score: i32::MAX,
        score_on: true,
    };
    assert_eq!(state.get_score(), i32::MAX);
}

#[test]
fn rva_1add70_free_semaphores_lights_all_on_then_clears() {
    // C_game::FreeSemaphores GAME RVA 0x1add70 (VA 0x5add70).
    let mut semaphores = vec![
        SemaphoreEntry {
            red: Some(1),
            orange: None,
            green: Some(3),
            use_phase_x: true,
        },
        SemaphoreEntry {
            red: None,
            orange: Some(4),
            green: None,
            use_phase_x: false,
        },
    ];
    let mut backend = SemaphoreLog { states: vec![] };
    free_semaphores(&mut semaphores, &mut backend);
    assert!(semaphores.is_empty());
    // Back entry first, every present lamp switched on.
    assert_eq!(backend.states, vec![(4, true), (1, true), (3, true)]);
    // Empty input drives no lamp and stays empty.
    let mut backend = SemaphoreLog { states: vec![] };
    free_semaphores(&mut semaphores, &mut backend);
    assert!(backend.states.is_empty());
}

#[test]
fn rva_7b590_set_night_mission_stores_switch() {
    // C_game::SetNightMission GAME RVA 0x7b590 (VA 0x47b590).
    let mut state = GameInlineState::default();
    assert!(!state.night_mission());
    state.set_night_mission(true);
    assert!(state.night_mission());
    state.set_night_mission(false);
    assert!(!state.night_mission());
}

#[test]
fn rva_7b670_set_race6_result_stores_handle() {
    // C_game::SetRace6Result GAME RVA 0x7b670 (VA 0x47b670).
    let mut state = GameInlineState::default();
    assert_eq!(state.race6_result(), None);
    state.set_race6_result(Some(7));
    assert_eq!(state.race6_result(), Some(7));
    state.set_race6_result(None);
    assert_eq!(state.race6_result(), None);
}

#[test]
fn rva_147a60_game_drop_stacks_empties_all_three() {
    // ~C_game GAME RVA 0x147a60 (VA 0x547a60).
    let mut inventory = vec![
        InventorySnapshot { marker: 1 },
        InventorySnapshot { marker: 2 },
    ];
    let mut character = vec![3u32, 4u32];
    let mut floats = vec![0.5f32];
    game_drop_stacks(&mut inventory, &mut character, &mut floats);
    assert!(inventory.is_empty());
    assert!(character.is_empty());
    assert!(floats.is_empty());
    // Empty stacks stay empty.
    game_drop_stacks(&mut inventory, &mut character, &mut floats);
    assert!(inventory.is_empty() && character.is_empty() && floats.is_empty());
}

struct RemovedLog {
    none: Vec<ActorId>,
}

impl RemovedActorBackend for RemovedLog {
    fn set_act_state_none(&mut self, actor: ActorId) {
        self.none.push(actor);
    }
}

#[test]
fn rva_1a79a0_remove_temporary_actor_queues_missing() {
    // C_game::RemoveTemporaryActor GAME RVA 0x1a79a0 (VA 0x5a79a0).
    let mut removed = vec![9u32];
    let mut backend = RemovedLog { none: vec![] };
    remove_temporary_actor(&mut removed, 4, &mut backend);
    assert_eq!(removed, vec![9, 4]);
    assert_eq!(backend.none, vec![4]);
}

#[test]
fn rva_1a79a0_remove_temporary_actor_skips_listed() {
    // C_game::RemoveTemporaryActor GAME RVA 0x1a79a0 (VA 0x5a79a0).
    let mut removed = vec![4u32];
    let mut backend = RemovedLog { none: vec![] };
    remove_temporary_actor(&mut removed, 4, &mut backend);
    assert_eq!(removed, vec![4]);
    assert!(backend.none.is_empty());
}

struct TemporaryLog {
    order: Vec<(char, ActorId)>,
}

impl TemporaryActorBackend for TemporaryLog {
    fn invalidate_actor(&mut self, actor: ActorId) {
        self.order.push(('i', actor));
    }
    fn actor_game_done(&mut self, actor: ActorId) {
        self.order.push(('g', actor));
    }
    fn release_actor(&mut self, actor: ActorId) {
        self.order.push(('r', actor));
    }
}

#[test]
fn rva_1a7f60_clear_temporary_actors_releases_unkept_back_first() {
    // C_game::ClearTemporaryActors GAME RVA 0x1a7f60 (VA 0x5a7f60).
    let mut temporary = vec![1u32, 2, 3];
    let mut backend = TemporaryLog { order: vec![] };
    clear_temporary_actors(&mut temporary, [Some(2), None], &mut backend);
    assert!(temporary.is_empty());
    // Back first, kept actor skipped, invalidate/GameDone/release per actor.
    assert_eq!(
        backend.order,
        vec![('i', 3), ('g', 3), ('r', 3), ('i', 1), ('g', 1), ('r', 1)]
    );
}

#[test]
fn rva_1a7f60_clear_temporary_actors_empty_is_noop() {
    // C_game::ClearTemporaryActors GAME RVA 0x1a7f60 (VA 0x5a7f60).
    let mut temporary: Vec<ActorId> = vec![];
    let mut backend = TemporaryLog { order: vec![] };
    clear_temporary_actors(&mut temporary, [Some(1), Some(2)], &mut backend);
    assert!(temporary.is_empty());
    assert!(backend.order.is_empty());
}

fn shadow_template(name: Option<&str>) -> ShadowTemplateEntry {
    ShadowTemplateEntry {
        model: FrameKey(0),
        name: name.map(|name| name.as_bytes().to_vec()),
    }
}

#[test]
fn rva_1ad210_setup_shadow_select_prefers_last_name_match() {
    // C_game::SetupShadow GAME RVA 0x1ad210 (VA 0x5ad210).
    let templates = vec![
        shadow_template(Some("car")),
        shadow_template(Some("CAR")),
        shadow_template(None),
        shadow_template(Some("tree")),
    ];
    // Last match wins, ASCII-case-insensitive.
    assert_eq!(
        setup_shadow_select(&templates, Some(b"car"), 0),
        ShadowDuplicateSource::Template(1)
    );
    assert_eq!(
        setup_shadow_select(&templates, Some(b"TREE"), 0),
        ShadowDuplicateSource::Template(3)
    );
}

#[test]
fn rva_1ad210_setup_shadow_select_falls_back_or_misses() {
    // C_game::SetupShadow GAME RVA 0x1ad210 (VA 0x5ad210).
    let templates = vec![shadow_template(Some("car")), shadow_template(None)];
    // Nameless item falls back to the model index.
    assert_eq!(
        setup_shadow_select(&templates, None, 1),
        ShadowDuplicateSource::ModelIndex(1)
    );
    // Named item with no match duplicates nothing.
    assert_eq!(
        setup_shadow_select(&templates, Some(b"house"), 0),
        ShadowDuplicateSource::NoMatch
    );
    assert_eq!(
        setup_shadow_select(&[], Some(b"car"), 2),
        ShadowDuplicateSource::NoMatch
    );
}

#[derive(Default)]
struct ShadowLog {
    next: u32,
    calls: Vec<(&'static str, FrameKey, Vec<u8>, u32)>,
    missing: Vec<&'static [u8]>,
    fail_open: bool,
    fail_release: Option<FrameKey>,
}

impl ShadowModelOwners for ShadowLog {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        self.next += 1;
        let key = FrameKey(self.next);
        self.calls.push(("create", key, Vec::new(), 0));
        Ok(key)
    }
    fn open_shadow(&mut self, model: FrameKey, name: &[u8], flags: u32) -> Result<u32, String> {
        self.calls.push(("open", model, name.to_vec(), flags));
        if self.fail_open {
            return Err("archive unreadable".into());
        }
        Ok(if self.missing.contains(&name) {
            0x8000_0001
        } else {
            0
        })
    }
    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.calls.push(("unlink", model, Vec::new(), 0));
        Ok(())
    }
    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.calls.push(("close", model, Vec::new(), 0));
        Ok(())
    }
    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.calls.push(("release", model, Vec::new(), 0));
        if self.fail_release == Some(model) {
            return Err("held".into());
        }
        Ok(())
    }
}

#[test]
fn rva_1acfe0_add_shadow_model_creates_opens_and_pushes_the_basename() {
    // C_game::AddShadowModel GAME RVA 0x1acfe0 (VA 0x5acfe0).
    assert_eq!(ADD_SHADOW_MODEL_ENTRY, 0x5acfe0);
    let mut owners = ShadowLog::default();
    let mut shadow_temp = Vec::new();
    let opened =
        add_shadow_model(&mut shadow_temp, b"models\\ShadowManHIGH.i3d", &mut owners).unwrap();
    assert_eq!(opened, 0);
    // CreateFrame, then Open with the full name and flags 0.
    assert_eq!(
        owners.calls,
        vec![
            ("create", FrameKey(1), Vec::new(), 0),
            (
                "open",
                FrameKey(1),
                b"models\\ShadowManHIGH.i3d".to_vec(),
                0
            ),
        ]
    );
    assert_eq!(
        shadow_temp,
        vec![ShadowTemplateEntry {
            model: FrameKey(1),
            name: Some(b"ShadowManHIGH.i3d".to_vec()),
        }]
    );
}

#[test]
fn rva_1acfe0_add_shadow_model_basename_follows_the_last_backslash() {
    let mut owners = ShadowLog::default();
    let mut shadow_temp = Vec::new();
    for name in [&b"car.i3d"[..], b"a\\b\\c.i3d", b"dir\\", b"x/y.i3d"] {
        add_shadow_model(&mut shadow_temp, name, &mut owners).unwrap();
    }
    let names: Vec<_> = shadow_temp
        .iter()
        .map(|entry| entry.name.clone().unwrap())
        .collect();
    // No backslash keeps the whole name; only '\\' separates.
    assert_eq!(
        names,
        vec![
            b"car.i3d".to_vec(),
            b"c.i3d".to_vec(),
            Vec::new(),
            b"x/y.i3d".to_vec()
        ]
    );
}

#[test]
fn rva_1acfe0_add_shadow_model_pushes_a_missing_file_in_call_order() {
    let mut owners = ShadowLog {
        missing: vec![b"models\\alfaS.i3d"],
        ..Default::default()
    };
    let mut shadow_temp = Vec::new();
    let results: Vec<u32> = INIT_SHADOW_MODELS[3..6]
        .iter()
        .map(|(_, name)| add_shadow_model(&mut shadow_temp, name.as_bytes(), &mut owners).unwrap())
        .collect();
    // Open's NOFILE is ignored: the entry is still pushed.
    assert_eq!(results, vec![0, 0x8000_0001, 0]);
    assert_eq!(
        shadow_temp,
        vec![
            ShadowTemplateEntry {
                model: FrameKey(1),
                name: Some(b"ShadowGirl.i3d".to_vec()),
            },
            ShadowTemplateEntry {
                model: FrameKey(2),
                name: Some(b"alfaS.i3d".to_vec()),
            },
            ShadowTemplateEntry {
                model: FrameKey(3),
                name: Some(b"buick_coupS.i3d".to_vec()),
            },
        ]
    );
    // SetupShadow can select from the pushed list.
    assert_eq!(
        setup_shadow_select(&shadow_temp, Some(b"ALFAS.I3D"), 0),
        ShadowDuplicateSource::Template(1)
    );
}

#[test]
fn rva_1acfe0_add_shadow_model_host_stop_hands_back_the_created_frame() {
    let mut owners = ShadowLog {
        fail_open: true,
        ..Default::default()
    };
    let mut shadow_temp = Vec::new();
    let failure = add_shadow_model(&mut shadow_temp, b"models\\x.i3d", &mut owners).unwrap_err();
    assert_eq!(failure.in_flight, Some(FrameKey(1)));
    assert!(shadow_temp.is_empty());
}

#[test]
fn init_shadow_model_table_matches_the_init_calls() {
    assert_eq!(
        INIT_SHADOW_MODELS[0],
        (0x63769c, "models\\ShadowManHIGH.i3d")
    );
    assert_eq!(INIT_SHADOW_MODELS.len(), 43);
    assert_eq!(INIT_SHADOW_MODELS[6], (0x63760c, "models\\car_shadow.i3d"));
    // Two entries name the same file in different case.
    assert_eq!(INIT_SHADOW_MODELS[7], (0x6375f4, "models\\deliveryS.i3d"));
    assert_eq!(INIT_SHADOW_MODELS[24], (0x637484, "models\\Fv8SHDW.i3d"));
    assert_eq!(INIT_SHADOW_MODELS[39], (0x637328, "models\\deliverys.i3d"));
    assert_eq!(INIT_SHADOW_MODELS[42], (0x6372e8, "models\\hotrodp6s.i3d"));
    assert!(INIT_SHADOW_MODELS
        .iter()
        .all(|(_, name)| name.starts_with("models\\") && name.ends_with(".i3d")));
}

#[test]
fn done_intern_releases_shadow_models_from_the_last() {
    let mut owners = ShadowLog::default();
    let mut shadow_temp = Vec::new();
    add_shadow_model(&mut shadow_temp, b"a.i3d", &mut owners).unwrap();
    add_shadow_model(&mut shadow_temp, b"b.i3d", &mut owners).unwrap();
    owners.calls.clear();
    done_intern_release_shadow_models(&mut shadow_temp, &mut owners).unwrap();
    let order: Vec<_> = owners.calls.iter().map(|call| (call.0, call.1)).collect();
    assert_eq!(
        order,
        vec![
            ("unlink", FrameKey(2)),
            ("close", FrameKey(2)),
            ("release", FrameKey(2)),
            ("unlink", FrameKey(1)),
            ("close", FrameKey(1)),
            ("release", FrameKey(1)),
        ]
    );
    assert!(shadow_temp.is_empty());
}

#[test]
fn done_intern_shadow_release_stop_keeps_the_live_entries() {
    let mut owners = ShadowLog::default();
    let mut shadow_temp = Vec::new();
    for name in [&b"a.i3d"[..], b"b.i3d", b"c.i3d"] {
        add_shadow_model(&mut shadow_temp, name, &mut owners).unwrap();
    }
    owners.fail_release = Some(FrameKey(2));
    let error = done_intern_release_shadow_models(&mut shadow_temp, &mut owners).unwrap_err();
    assert!(error.starts_with("shadow_temp Release"), "{error}");
    let kept: Vec<_> = shadow_temp.iter().map(|entry| entry.model).collect();
    assert_eq!(kept, vec![FrameKey(1), FrameKey(2)]);
}

struct EntityLog {
    order: Vec<(char, ActorId, bool)>,
}

impl EntityBlockBackend for EntityLog {
    fn seat_for_cinema(&mut self, actor: ActorId, unknown: bool) {
        self.order.push(('s', actor, unknown));
    }
    fn wake_for_subtitles(&mut self, actor: ActorId) {
        self.order.push(('w', actor, false));
    }
}

fn candidate(actor: ActorId, is_entity: bool) -> BlockCandidate {
    BlockCandidate { actor, is_entity }
}

#[test]
fn rva_1b7ed0_entity_block_seats_entities_active_then_inactive() {
    // C_game::EntityBlock GAME RVA 0x1b7ed0 (VA 0x5b7ed0).
    let active = vec![candidate(1, true), candidate(2, false), candidate(3, true)];
    let inactive = vec![candidate(4, true), candidate(5, false)];
    let mut backend = EntityLog { order: vec![] };
    entity_block(true, true, &active, &inactive, &mut backend);
    // Back of active first, then back of inactive; non-entities skipped.
    assert_eq!(
        backend.order,
        vec![('s', 3, true), ('s', 1, true), ('s', 4, true)]
    );
}

#[test]
fn rva_1b7ed0_entity_block_unblock_wakes_for_subtitles() {
    // C_game::EntityBlock GAME RVA 0x1b7ed0 (VA 0x5b7ed0).
    let active = vec![candidate(1, true)];
    let inactive = vec![candidate(2, true)];
    let mut backend = EntityLog { order: vec![] };
    entity_block(false, true, &active, &inactive, &mut backend);
    assert_eq!(backend.order, vec![('w', 1, false), ('w', 2, false)]);
}

struct SoundLog {
    changed: Vec<(ActorId, i32)>,
}

impl ActorSoundBackend for SoundLog {
    fn sounds_change(&mut self, actor: ActorId, param: i32) {
        self.changed.push((actor, param));
    }
}

#[test]
fn rva_1b83f0_stop_all_sounds_zeroes_back_first() {
    // C_game::StopAllSounds GAME RVA 0x1b83f0 (VA 0x5b83f0).
    let mut backend = SoundLog { changed: vec![] };
    stop_all_sounds(&[5, 6, 7], &mut backend);
    assert_eq!(backend.changed, vec![(7, 0), (6, 0), (5, 0)]);
    // Empty input drives nothing.
    let mut backend = SoundLog { changed: vec![] };
    stop_all_sounds(&[], &mut backend);
    assert!(backend.changed.is_empty());
}

#[test]
fn rva_1ba310_clear_death_human_fade_empties_and_clears_blur() {
    // C_game::ClearDeathHumanFade GAME RVA 0x1ba310 (VA 0x5ba310).
    let mut fades = vec![
        DeathHumanFadeEntry { marker: 1 },
        DeathHumanFadeEntry { marker: 2 },
    ];
    let mut blur = true;
    clear_death_human_fade(&mut fades, &mut blur);
    assert!(fades.is_empty());
    assert!(!blur);
}

struct WeatherLog {
    writes: Vec<(u32, i32)>,
    values: [i32; 2],
}

impl WeatherLog {
    fn new(on: i32, count: i32) -> Self {
        Self {
            writes: vec![],
            values: [on, count],
        }
    }
}

impl WeatherSystemBackend for WeatherLog {
    fn weather_param(&self, param: u32) -> i32 {
        if param == 0 {
            self.values[0]
        } else {
            self.values[1]
        }
    }
    fn set_weather_param(&mut self, param: u32, value: i32) {
        self.writes.push((param, value));
        if param == 0 {
            self.values[0] = value;
        } else {
            self.values[1] = value;
        }
    }
}

#[test]
fn rva_1b9540_osefuj_pocasi_uninitialized_is_noop() {
    // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
    let mut state = WeatherSwitchState::default();
    let mut backend = WeatherLog::new(1, 80);
    osefuj_pocasi(false, 0, 0, 1, &mut state, &mut backend);
    osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
    assert!(backend.writes.is_empty());
    assert!(!state.weather_on);
}

#[test]
fn rva_1b9540_osefuj_pocasi_read_then_write() {
    // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
    let mut state = WeatherSwitchState {
        initialized: true,
        ..WeatherSwitchState::default()
    };
    let mut backend = WeatherLog::new(1, 80);
    // Read on-switch, then apply the write pass (effects 0: full count).
    state.game_effects = 2;
    state.weather_count = 80;
    osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
    assert!(state.weather_on);
    assert_eq!(backend.writes, vec![(0, 1), (1, 80)]);
    // Read count-switch afterwards.
    backend.values = [0, 40];
    osefuj_pocasi(true, 1, 0, 1, &mut state, &mut backend);
    assert_eq!(state.weather_count, 40);
    // Scene switched off: read updates the switch, write pass skipped.
    backend.values = [0, 40];
    let len = backend.writes.len();
    osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
    assert!(!state.weather_on);
    assert_eq!(backend.writes.len(), len);
}

#[test]
fn rva_1b9540_osefuj_pocasi_write_scales_by_effects() {
    // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
    let mut state = WeatherSwitchState {
        initialized: true,
        weather_on: true,
        weather_count: 81,
        game_effects: 0,
    };
    let mut backend = WeatherLog::new(1, 0);
    osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
    // 81 / 20 truncates toward zero.
    assert_eq!(backend.writes, vec![(0, 1), (1, 4)]);
    state.game_effects = 1;
    osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
    assert_eq!(backend.writes.last(), Some(&(1, 10)));
    // Unknown level leaves the scene untouched.
    state.game_effects = 9;
    let len = backend.writes.len();
    osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
    assert_eq!(backend.writes.len(), len);
    // Weather off: no writes at all.
    state.weather_on = false;
    osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
    assert_eq!(backend.writes.len(), len);
}

struct InterCityLog {
    erased: Vec<u32>,
    released: Vec<FrameId>,
}

impl InterCityBackend for InterCityLog {
    fn erase_coll(&mut self, coll: u32) {
        self.erased.push(coll);
    }
    fn release_frame(&mut self, frame: FrameId) {
        self.released.push(frame);
    }
}

#[test]
fn rva_1bbb20_inter_city_game_done_releases_back_first() {
    // C_game::InterCity_GameDoneInGameDone GAME RVA 0x1bbb20 (VA 0x5bbb20).
    let mut boxes = InterCityBoxes {
        colls: Some(vec![Some(10), None, Some(30)]),
        frames: Some(vec![Some(1), Some(2), None]),
        matrices_present: true,
        inv_matrices_present: true,
        num: 3,
    };
    let mut backend = InterCityLog {
        erased: vec![],
        released: vec![],
    };
    inter_city_game_done(&mut boxes, &mut backend);
    // Back first; absent slots skipped.
    assert_eq!(backend.erased, vec![30, 10]);
    assert_eq!(backend.released, vec![2, 1]);
    assert_eq!(boxes.num, 0);
    assert!(boxes.colls.is_none() && boxes.frames.is_none());
    assert!(!boxes.matrices_present && !boxes.inv_matrices_present);
}

#[test]
fn rva_1bbb20_inter_city_game_done_absent_is_noop() {
    // C_game::InterCity_GameDoneInGameDone GAME RVA 0x1bbb20 (VA 0x5bbb20).
    let mut boxes = InterCityBoxes::default();
    let mut backend = InterCityLog {
        erased: vec![],
        released: vec![],
    };
    inter_city_game_done(&mut boxes, &mut backend);
    assert!(backend.erased.is_empty() && backend.released.is_empty());
}

#[test]
fn rva_1bab80_inter_city_box_count_city_gets_four_more() {
    // C_game::InterCity_GameInit GAME RVA 0x1bab80 (VA 0x5bab80), fragment.
    assert_eq!(inter_city_box_count("mise16-mesto"), 13);
    assert_eq!(inter_city_box_count("MISE16-MESTO"), 13);
    assert_eq!(inter_city_box_count("mise01"), 9);
    assert_eq!(inter_city_box_count(""), 9);
}

#[test]
fn rva_1ae480_load_diff_data_parses_chunks_and_rejects_malformed_bytes() {
    // C_game::LoadDiffData GAME RVA 0x1ae480 (VA 0x5ae480).
    assert_eq!(LOAD_DIFF_DATA_ENTRY, 0x5ae480);

    fn make_chunk(chunk_type: u16, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(6 + payload.len());
        out.extend_from_slice(&chunk_type.to_le_bytes());
        out.extend_from_slice(&((6 + payload.len()) as i32).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }
    fn push_len_str(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as i32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    #[derive(Default)]
    struct FakeDiffBackend {
        file_bytes: Option<Vec<u8>>,
        cleared: usize,
        opened_path: Option<String>,
        next_frame: FrameId,
        next_actor: ActorId,
        frame_types: std::collections::BTreeMap<FrameId, i32>,
        named_frames: std::collections::BTreeMap<String, FrameId>,
        frame_actors: std::collections::BTreeMap<FrameId, ActorId>,
        models_opened: Vec<(FrameId, String)>,
        lights_added: Vec<(FrameId, FrameId)>,
        created_actor_types: Vec<i32>,
        human_loads: Vec<(ActorId, bool)>,
        released_frames: Vec<FrameId>,
        sounds_applied: Vec<DiffSoundConfig>,
    }
    impl LoadDiffDataBackend for FakeDiffBackend {
        fn clear_diff_data(&mut self) {
            self.cleared += 1;
        }
        fn open_diff_file(&mut self, path: &str) -> Option<Vec<u8>> {
            self.opened_path = Some(path.to_string());
            self.file_bytes.clone()
        }
        fn find_frame(&self, name: &str, _sector_only: bool) -> Option<FrameId> {
            self.named_frames.get(name).copied()
        }
        fn primary_sector(&self) -> FrameId {
            1
        }
        fn frame_has_actor(&self, frame: FrameId) -> bool {
            self.frame_actors.contains_key(&frame)
        }
        fn create_frame(&mut self, frame_type: i32) -> Option<FrameId> {
            self.next_frame += 1;
            let id = 100 + self.next_frame;
            self.frame_types.insert(id, frame_type);
            Some(id)
        }
        fn frame_type(&self, frame: FrameId) -> i32 {
            self.frame_types.get(&frame).copied().unwrap_or(0)
        }
        fn frame_set_transform(
            &mut self,
            frame: FrameId,
            _pos: [f32; 3],
            _scale: [f32; 3],
            _rot: [f32; 4],
            name: &str,
        ) {
            self.named_frames.insert(name.to_string(), frame);
        }
        fn frame_link_to(&mut self, _frame: FrameId, _parent: FrameId) {}
        fn model_cache_open(&mut self, frame: FrameId, file_name: &str) {
            self.models_opened.push((frame, file_name.to_string()));
        }
        fn apply_sound_config(&mut self, _frame: FrameId, config: &DiffSoundConfig) {
            self.sounds_applied.push(config.clone());
        }
        fn apply_light_config(&mut self, _frame: FrameId, _config: &DiffLightConfig) {}
        fn sector_add_light(&mut self, sector: FrameId, light: FrameId) {
            self.lights_added.push((sector, light));
        }
        fn frame_update(&mut self, _frame: FrameId) {}
        fn scene_add_frame(&mut self, _frame: FrameId) {}
        fn frame_release(&mut self, frame: FrameId) {
            self.released_frames.push(frame);
        }
        fn create_actor(&mut self, actor_type: i32) -> Option<ActorId> {
            self.next_actor += 1;
            self.created_actor_types.push(actor_type);
            Some(200 + self.next_actor)
        }
        fn actor_init(&mut self, _actor: ActorId, _frame: FrameId) -> bool {
            true
        }
        fn set_frame_actor(&mut self, frame: FrameId, actor: ActorId) {
            self.frame_actors.insert(frame, actor);
        }
        fn actor_load_data(&mut self, actor: ActorId, as_human: bool, chunk_bytes: &[u8]) -> usize {
            self.human_loads.push((actor, as_human));
            chunk_bytes.len()
        }
        fn actor_game_init(&mut self, _actor: ActorId) {}
        fn mission_add_actor(&mut self, _actor: ActorId, _flag: bool) {}
        fn actor_set_not_saved(&mut self, _actor: ActorId, _not_saved: bool) {}
        fn actor_release(&mut self, _actor: ActorId) {}
        fn load_program_from_chunk(&mut self, chunk_bytes: &[u8]) -> Option<(DiffProgram, usize)> {
            if chunk_bytes.len() < 4 {
                return None;
            }
            let n = u32::from_le_bytes([
                chunk_bytes[0],
                chunk_bytes[1],
                chunk_bytes[2],
                chunk_bytes[3],
            ]) as usize;
            if 4 + n > chunk_bytes.len() {
                return None;
            }
            let name = String::from_utf8_lossy(&chunk_bytes[4..4 + n]).into_owned();
            Some((DiffProgram { name }, 4 + n))
        }
    }

    // Missing file clears diff data and returns Ok(false).
    let mut backend = FakeDiffBackend::default();
    let mut state = DiffDataState::default();
    assert_eq!(
        load_diff_data("missing.bin", &mut state, &mut backend),
        Ok(false)
    );
    assert_eq!(backend.cleared, 1);
    assert_eq!(backend.opened_path.as_deref(), Some("diff\\missing.bin"));

    // Valid diff stream with model frame + player-remapped frame actor + light + sound + diff actor + program.
    let mut model_payload = Vec::new();
    model_payload.extend_from_slice(&FRAME_TYPE_MODEL.to_le_bytes());
    for f in [1.0f32, 2.0, 3.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        model_payload.extend_from_slice(&f.to_le_bytes());
    }
    push_len_str(&mut model_payload, "crate01");
    push_len_str(&mut model_payload, "Primary");
    push_len_str(&mut model_payload, "bedna.i3d");

    let mut frame_actor_payload = Vec::new();
    frame_actor_payload.extend_from_slice(&(ACTOR_TYPE_PLAYER as i32).to_le_bytes());
    frame_actor_payload.extend_from_slice(&[0xaa, 0xbb]);

    let mut light_payload = Vec::new();
    light_payload.extend_from_slice(&FRAME_TYPE_LIGHT.to_le_bytes());
    for f in [0.0f32; 10] {
        light_payload.extend_from_slice(&f.to_le_bytes());
    }
    push_len_str(&mut light_payload, "lamp01");
    push_len_str(&mut light_payload, "Primary");
    light_payload.extend_from_slice(&1i32.to_le_bytes()); // ltype
    for f in [1.0f32, 0.5, 0.25, 2.0] {
        light_payload.extend_from_slice(&f.to_le_bytes());
    }
    light_payload.push(1); // on
    for f in [1.0f32, 10.0, 0.5, 1.0] {
        light_payload.extend_from_slice(&f.to_le_bytes());
    }
    light_payload.extend_from_slice(&0x3u32.to_le_bytes()); // mode
    light_payload.extend_from_slice(&1i32.to_le_bytes()); // 1 sector
    light_payload.extend_from_slice(&4i32.to_le_bytes());
    light_payload.extend_from_slice(b"sec1\0");

    let mut sound_payload = Vec::new();
    sound_payload.extend_from_slice(&FRAME_TYPE_SOUND.to_le_bytes());
    for f in [0.0f32; 10] {
        sound_payload.extend_from_slice(&f.to_le_bytes());
    }
    push_len_str(&mut sound_payload, "snd01");
    push_len_str(&mut sound_payload, "Primary");
    push_len_str(&mut sound_payload, "amb.wav");
    sound_payload.extend_from_slice(&2i32.to_le_bytes());
    sound_payload.push(1);
    for f in [1.0f32, 2.0, 3.0, 4.0, 0.2, 0.8, 0.9, 0.4] {
        sound_payload.extend_from_slice(&f.to_le_bytes());
    }
    sound_payload.push(1);
    sound_payload.extend_from_slice(&1.0f32.to_le_bytes());

    let mut diff_actor_payload = Vec::new();
    push_len_str(&mut diff_actor_payload, "existing_frm");
    diff_actor_payload.extend_from_slice(&(ACTOR_TYPE_CAR as i32).to_le_bytes());

    let mut prog_payload = Vec::new();
    prog_payload.extend_from_slice(&5u32.to_le_bytes());
    prog_payload.extend_from_slice(b"sub01");

    let mut body = Vec::new();
    body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &model_payload));
    body.extend_from_slice(&make_chunk(CT_DIFF_FRAME_ACTOR, &frame_actor_payload));
    body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &light_payload));
    body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &sound_payload));
    body.extend_from_slice(&make_chunk(CT_DIFF_ACTOR, &diff_actor_payload));
    body.extend_from_slice(&make_chunk(CT_DIFF_PROGRAMS, &prog_payload));
    let full = make_chunk(CT_DIFF, &body);

    let mut backend = FakeDiffBackend {
        file_bytes: Some(full),
        ..FakeDiffBackend::default()
    };
    backend.named_frames.insert("sec1".to_string(), 77);
    backend.named_frames.insert("existing_frm".to_string(), 88);
    let mut state = DiffDataState::default();
    assert_eq!(
        load_diff_data("m01.dif", &mut state, &mut backend),
        Ok(true)
    );
    assert_eq!(state.diff_frames.len(), 3);
    assert_eq!(backend.released_frames.len(), 3);
    assert_eq!(backend.models_opened, vec![(101, "bedna.i3d".to_string())]);
    assert_eq!(backend.lights_added, vec![(77, 102)]);
    assert_eq!(backend.sounds_applied.len(), 1);
    assert_eq!(backend.sounds_applied[0].file_name, "amb.wav");
    assert_eq!(
        backend.created_actor_types,
        vec![ACTOR_TYPE_ENTITY as i32, ACTOR_TYPE_CAR as i32]
    );
    assert_eq!(backend.human_loads, vec![(201, true)]);
    assert_eq!(state.diff_actors, vec![202]);
    assert_eq!(state.active_actors, vec![201, 202]);
    assert_eq!(
        state.diff_programs,
        vec![DiffProgram {
            name: "sub01".to_string()
        }]
    );

    // Untrusted / malformed inputs rejected cleanly without panic or OOM.
    let bad_cases: &[(&[u8], DiffDataError)] = &[
        (&[0x01, 0x02], DiffDataError::Truncated),
        (
            &[0xd2, 0x04, 0x02, 0x00, 0x00, 0x00],
            DiffDataError::InvalidChunkSize,
        ),
        (
            &[0xd2, 0x04, 0xff, 0xff, 0xff, 0x7f],
            DiffDataError::InvalidChunkSize,
        ),
    ];
    for (bytes, expected) in bad_cases {
        let mut b = FakeDiffBackend {
            file_bytes: Some(bytes.to_vec()),
            ..FakeDiffBackend::default()
        };
        let mut st = DiffDataState::default();
        assert_eq!(load_diff_data("bad", &mut st, &mut b), Err(*expected));
    }

    // Hostile negative string length inside CT_DIFF_FRAME rejected.
    let mut bad_str = Vec::new();
    bad_str.extend_from_slice(&FRAME_TYPE_MODEL.to_le_bytes());
    for f in [0.0f32; 10] {
        bad_str.extend_from_slice(&f.to_le_bytes());
    }
    bad_str.extend_from_slice(&(-5i32).to_le_bytes());
    let bad_str_file = make_chunk(CT_DIFF, &make_chunk(CT_DIFF_FRAME, &bad_str));
    let mut b = FakeDiffBackend {
        file_bytes: Some(bad_str_file),
        ..FakeDiffBackend::default()
    };
    assert_eq!(
        load_diff_data("bad_str", &mut DiffDataState::default(), &mut b),
        Err(DiffDataError::InvalidStringLength)
    );

    // Hostile huge sector count inside FRAME_LIGHT rejected (anti-OOM).
    let mut bad_sectors = Vec::new();
    bad_sectors.extend_from_slice(&FRAME_TYPE_LIGHT.to_le_bytes());
    for f in [0.0f32; 10] {
        bad_sectors.extend_from_slice(&f.to_le_bytes());
    }
    push_len_str(&mut bad_sectors, "l_oom");
    push_len_str(&mut bad_sectors, "Primary");
    bad_sectors.extend_from_slice(&1i32.to_le_bytes());
    for f in [0.0f32; 4] {
        bad_sectors.extend_from_slice(&f.to_le_bytes());
    }
    bad_sectors.push(1);
    for f in [0.0f32; 4] {
        bad_sectors.extend_from_slice(&f.to_le_bytes());
    }
    bad_sectors.extend_from_slice(&0u32.to_le_bytes());
    bad_sectors.extend_from_slice(&i32::MAX.to_le_bytes());
    let bad_sec_file = make_chunk(CT_DIFF, &make_chunk(CT_DIFF_FRAME, &bad_sectors));
    let mut b = FakeDiffBackend {
        file_bytes: Some(bad_sec_file),
        ..FakeDiffBackend::default()
    };
    assert_eq!(
        load_diff_data("bad_sec", &mut DiffDataState::default(), &mut b),
        Err(DiffDataError::InvalidSectorCount)
    );
}

#[test]
fn reset_intern_flags_sets_load_and_clears_loaded() {
    // Working-name fragment of the inline-only C_game::ResetIntern
    // (game.h:829-833); no outline GAME entry exists, so no RVA is
    // claimed here.
    let mut flags = InternLoadFlags {
        intern_load: false,
        intern_loaded: true,
    };
    reset_intern_flags(&mut flags);
    assert_eq!(
        flags,
        InternLoadFlags {
            intern_load: true,
            intern_loaded: false,
        }
    );
}

#[test]
fn game_init_score_reset_switches_off_and_zeroes() {
    // Working-name fragment of C_game::Init (game.cpp:269-271); the
    // occupied Init entry keeps its port, so no RVA is claimed here.
    struct Log {
        counts: Vec<i32>,
    }
    impl HudBonusBackend for Log {
        fn bonus_set_count(&mut self, count: i32) {
            self.counts.push(count);
        }
    }
    let mut hud = Log { counts: vec![] };
    let mut state = ScoreState {
        score: 41,
        score_on: true,
    };
    game_init_score_reset(&mut state, &mut hud);
    assert!(!state.score_on);
    assert_eq!(state.score, 0);
    assert_eq!(hud.counts, vec![0x7fffffff]);
}

#[test]
fn game_init_time_clear_zeroes_all_counters() {
    // Working-name fragment of C_game::Init (game.cpp:297-299); no RVA
    // claimed.
    let mut counters = GameTimeCounters {
        game_time: 7,
        game_frames: 9,
        init_frames: 11,
    };
    game_init_time_clear(&mut counters);
    assert_eq!(
        counters,
        GameTimeCounters {
            game_time: 0,
            game_frames: 0,
            init_frames: 0,
        }
    );
}

#[test]
fn game_init_mission_end_clear_resets_end_flags() {
    // Working-name fragment of C_game::Init (game.cpp:294-296); no RVA
    // claimed.
    let mut flags = MissionEndFlags {
        game_done: true,
        mission_end: 2,
        growing_projectors: 5,
    };
    game_init_mission_end_clear(&mut flags);
    assert_eq!(
        flags,
        MissionEndFlags {
            game_done: false,
            mission_end: 0,
            growing_projectors: 0,
        }
    );
}

#[test]
fn blood_manager_game_init_clears_live_list_without_deleting_stains() {
    use std::{cell::Cell, rc::Rc};

    struct StainFixture {
        identity: u32,
        drops: Rc<Cell<usize>>,
    }

    impl Drop for StainFixture {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    let drops = Rc::new(Cell::new(0));
    let stains = [
        Box::new(StainFixture {
            identity: 1,
            drops: drops.clone(),
        }),
        Box::new(StainFixture {
            identity: 2,
            drops: drops.clone(),
        }),
    ];
    let mut manager = BloodManager {
        bloods: Vec::with_capacity(8),
    };
    manager.bloods.extend(
        stains
            .iter()
            .map(|stain| BloodRef::staged(stain.identity, 7)),
    );
    manager.bloods.push(manager.bloods[0]);
    let capacity = manager.bloods.capacity();

    manager.game_init();
    assert!(manager.bloods.is_empty());
    assert_eq!(manager.bloods.capacity(), capacity);
    assert_eq!(drops.get(), 0);
    assert_eq!([stains[0].identity, stains[1].identity], [1, 2]);
    manager.game_init();
    assert!(manager.bloods.is_empty());
    assert_eq!(manager.bloods.capacity(), capacity);
    drop(manager);
    assert_eq!(drops.get(), 0);
    drop(stains);
    assert_eq!(drops.get(), 2);
}

#[test]
fn blood_frame_pool_clears_follow_native_order() {
    use crate::script_scheduler::FrameReferenceId;

    #[derive(Default)]
    struct OrderedPools {
        lists: GameInitLists,
        trace: Vec<(&'static str, [usize; 4])>,
    }

    impl OrderedPools {
        fn record(&mut self, pool: &'static str) {
            self.trace.push((
                pool,
                [
                    self.lists.blood_manager.bloods.len(),
                    self.lists.frame_placements.len(),
                    self.lists.hidden_frames.len(),
                    self.lists.created_frames.len(),
                ],
            ));
        }
    }

    impl BloodAndFramePoolLists for OrderedPools {
        fn blood_manager(&mut self) -> &mut BloodManager {
            self.record("blood");
            &mut self.lists.blood_manager
        }
        fn frame_placements(&mut self) -> &mut Vec<SavedFramePlacement> {
            self.record("placements");
            &mut self.lists.frame_placements
        }
        fn hidden_frames(&mut self) -> &mut Vec<FrameReferenceId> {
            self.record("hidden");
            &mut self.lists.hidden_frames
        }
        fn created_frames(&mut self) -> &mut Vec<FrameReferenceId> {
            self.record("created");
            &mut self.lists.created_frames
        }
    }

    let frame = FrameReferenceId::from_existing(5);
    let mut pools = OrderedPools::default();
    pools
        .lists
        .blood_manager
        .bloods
        .extend([BloodRef::staged(1, 7), BloodRef::staged(2, 7)]);
    pools.lists.frame_placements.push(SavedFramePlacement::new(
        frame,
        [1.0, 2.0, 3.0],
        [4.0, 5.0, 6.0, 7.0],
        [8.0, 9.0, 10.0],
        None,
        false,
    ));
    pools.lists.hidden_frames.extend([frame; 3]);
    pools.lists.created_frames.extend([frame; 2]);

    clear_blood_and_frame_pools(&mut pools);

    assert_eq!(
        pools.trace,
        [
            ("blood", [2, 1, 3, 2]),
            ("placements", [0, 1, 3, 2]),
            ("hidden", [0, 0, 3, 2]),
            ("created", [0, 0, 0, 2]),
        ]
    );
    assert!(pools.lists.blood_manager.bloods.is_empty());
    assert!(pools.lists.frame_placements.is_empty());
    assert!(pools.lists.hidden_frames.is_empty());
    assert!(pools.lists.created_frames.is_empty());
}

#[test]
fn blood_frame_pool_init_preserves_live_frames_and_other_lists() {
    use crate::model_loading::ModelArena;

    let mut arena = ModelArena::default();
    let parent = arena.create_model().unwrap().root();
    let child = arena.create_sound_frame().unwrap();
    let saved_parent = arena.create_model().unwrap().root();
    arena.graph.link_to(child, Some(parent)).unwrap();
    arena.set_frame_on(parent, 1).unwrap();
    arena.set_frame_on(child, 0).unwrap();
    arena
        .graph
        .set_frame_position_xyz(child, 5.5, -2.0, 0.25)
        .unwrap();
    let parent_ref = arena.lookup_reference(parent);
    let child_ref = arena.lookup_reference(child);
    let saved_parent_ref = arena.lookup_reference(saved_parent);
    let keys = [parent, child, saved_parent];
    let states = keys.map(|key| *arena.state(key).unwrap());
    let links = keys.map(|key| arena.links(key).unwrap());
    let references = keys.map(|key| arena.frame(key).unwrap().references);
    let frame_count = arena.live_frame_count();

    let mut lists = GameInitLists {
        diff_frames: vec![child_ref],
        paused_i_shows: vec![11],
        death_actors: vec![12],
        film_music_streams: vec![13],
        box_placement_temp: vec![BoxPlacementTemp::staged(
            parent_ref,
            Some(child_ref),
            [1.0, 2.0, 3.0],
            [4.0, 5.0, 6.0],
        )],
        ..GameInitLists::default()
    };
    let cleared_lists = lists.clone();
    lists.blood_manager.bloods = Vec::with_capacity(8);
    lists
        .blood_manager
        .bloods
        .extend([BloodRef::staged(1, 7), BloodRef::staged(1, 7)]);
    lists.frame_placements = Vec::with_capacity(8);
    lists.frame_placements.push(SavedFramePlacement::new(
        child_ref,
        [75.0, 50.0, 25.0],
        [2.0, 3.0, 4.0, 5.0],
        [6.0, 7.0, 8.0],
        Some(saved_parent_ref),
        true,
    ));
    lists.hidden_frames = Vec::with_capacity(8);
    lists
        .hidden_frames
        .extend([child_ref, parent_ref, child_ref]);
    lists.created_frames = Vec::with_capacity(8);
    lists
        .created_frames
        .extend([parent_ref, child_ref, parent_ref]);
    let capacities = [
        lists.blood_manager.bloods.capacity(),
        lists.frame_placements.capacity(),
        lists.hidden_frames.capacity(),
        lists.created_frames.capacity(),
    ];

    for _ in 0..2 {
        lists.init_blood_and_frame_pools();

        assert_eq!(lists, cleared_lists);
        assert_eq!(
            [
                lists.blood_manager.bloods.capacity(),
                lists.frame_placements.capacity(),
                lists.hidden_frames.capacity(),
                lists.created_frames.capacity(),
            ],
            capacities
        );
        assert_eq!(arena.live_frame_count(), frame_count);
        for (index, key) in keys.into_iter().enumerate() {
            assert_eq!(*arena.state(key).unwrap(), states[index]);
            assert_eq!(arena.links(key).unwrap(), links[index]);
            assert_eq!(arena.frame(key).unwrap().references, references[index]);
        }
    }
}

#[test]
fn blood_frame_placement_values_preserve_scalar_bits() {
    use crate::script_scheduler::FrameReferenceId;

    let frame = FrameReferenceId::from_existing(0);
    let parent = FrameReferenceId::from_existing(u32::MAX);
    let position_bits = [0x80000000, 0x00000001, 0x7fc000a1];
    let rotation_bits = [0x40000000, 0xc0400000, 0x80000000, 0x7fc000b2];
    let scale_bits = [0xffc000c3, 0x7f800000, 0x80000001];
    let placement = SavedFramePlacement::new(
        frame,
        position_bits.map(f32::from_bits),
        rotation_bits.map(f32::from_bits),
        scale_bits.map(f32::from_bits),
        Some(parent),
        true,
    );

    assert_eq!(placement.frame(), frame);
    assert_eq!(placement.parent(), Some(parent));
    assert!(placement.on());
    assert_eq!(placement.pos().map(f32::to_bits), position_bits);
    assert_eq!(placement.rot().map(f32::to_bits), rotation_bits);
    assert_eq!(placement.scale().map(f32::to_bits), scale_bits);

    let disabled = SavedFramePlacement::new(
        frame,
        placement.pos(),
        placement.rot(),
        placement.scale(),
        None,
        false,
    );
    assert_eq!(disabled.parent(), None);
    assert!(!disabled.on());
    assert_eq!(disabled.pos().map(f32::to_bits), position_bits);
    assert_eq!(disabled.rot().map(f32::to_bits), rotation_bits);
    assert_eq!(disabled.scale().map(f32::to_bits), scale_bits);
}

#[test]
fn shadow_name_buffers_outlive_list_clears_with_distinct_ids() {
    let mut buffers = ShadowNameBuffers::default();
    let first = buffers.allocate(vec![b'a'; 32].into_boxed_slice());
    let second = buffers.allocate(vec![b'b'; 40].into_boxed_slice());
    assert_ne!(first, second);
    let mut lists = GameInitLists::default();
    lists.free_shadow_names.extend([first, second]);
    lists.free_shadow_names.clear();
    assert_eq!(buffers.live_count(), 2);
    assert_eq!(buffers.get(first), Some(&[b'a'; 32][..]));
    assert_eq!(buffers.get(second).map(<[u8]>::len), Some(40));
    assert_eq!(ShadowNameBuffers::default().get(first), None);
}

#[test]
fn game_init_heal_cheat_is_enabled() {
    // Working-name fragment of C_game::Init (game.cpp:273); no RVA
    // claimed.
    assert!(game_init_heal_cheat());
}

#[test]
fn game_init_death_fade_time_matches_init_store() {
    // Working-name fragment of C_game::Init (game.cpp:275); no RVA
    // claimed.
    assert_eq!(GAME_INIT_DEATH_FADE_TIME, 7000);
    assert_eq!(game_init_death_fade_time(), 7000);
}

#[test]
fn game_init_cheats_reset_clears_first_key_and_word() {
    // Working-name fragment of C_game::Init (game.cpp:292-293); no RVA
    // claimed. Only keys[0] is guaranteed by strcpy("", ...).
    let mut state = CheatKeysState {
        keys: [b'X'; 32],
        cheats: 0x1234,
    };
    game_init_cheats_reset(&mut state);
    assert_eq!(state.keys[0], 0);
    assert_eq!(state.keys[1], b'X');
    assert_eq!(state.cheats, 0);
}

#[test]
fn reset_race6_and_timeout_events_nulls_programs_keeps_events() {
    // Working-name fragment of C_game::Init (game.cpp:300-305); no RVA
    // claimed.
    let mut state = GameInlineState::default();
    state.set_timeout_event(11, 21);
    state.set_player_fire_event(12, 22);
    state.set_player_horn_event(13, 23);
    state.set_player_wfall_event(14, 24);
    state.set_race6_state(true);
    reset_race6_and_timeout_events(&mut state);
    assert_eq!(state.timeout_event(), (0, 21));
    assert_eq!(state.player_fire_event(), (0, 22));
    assert_eq!(state.player_horn_event(), (0, 23));
    assert_eq!(state.player_wfall_event(), (0, 24));
    assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
}

#[test]
fn game_init_weather_buffer_reset_stages_minus_one() {
    // Working-name fragment of C_game::Init (game.cpp:259); no RVA
    // claimed.
    let mut state = GameInlineState::default();
    state.set_weather_buffer(8);
    game_init_weather_buffer_reset(&mut state);
    assert_eq!(state.weather_buffer(), -1);
}

#[test]
fn clear_death_actors_drains_the_list() {
    // Working-name fragment of C_game::Init (game.cpp:306); no RVA
    // claimed.
    let mut actors = vec![3u32, 7u32];
    clear_death_actors(&mut actors);
    assert!(actors.is_empty());
}

#[test]
fn clear_light_cache_drains_and_parks_time() {
    // Working-name fragment of C_game::Init (game.cpp:307-308); no RVA
    // claimed.
    let mut cache = vec![1u32, 2u32];
    let mut time = 41;
    clear_light_cache(&mut cache, &mut time);
    assert!(cache.is_empty());
    assert_eq!(time, -1);
}

#[test]
fn rva_178c60_is_possible_coll_reports_hit_and_miss() {
    // C_human::IsPossibleColl GAME RVA 0x178c60 (VA 0x578c60).
    assert_eq!(
        is_possible_coll(true, [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], 0.0),
        None
    );
    let overlap = is_possible_coll(false, [0.0; 3], [0.0; 3], [0.0, 1.0, 0.0], [0.0; 3], 0.0)
        .expect("overlap must report");
    assert_eq!(overlap, (0.0, true));
    let (dist, hit) = is_possible_coll(false, [0.0; 3], [0.0; 3], [10.0, 1.0, 0.0], [0.0; 3], 0.0)
        .expect("separated still writes dist");
    assert!(!hit);
    assert_eq!(dist, -1.0);
    let (dist, hit) = is_possible_coll(
        false,
        [1.0, 0.0, 0.0],
        [0.0; 3],
        [5.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        0.0,
    )
    .expect("approach must report");
    assert!(hit);
    assert!(dist > 0.0 && dist < 5.0);
}

#[test]
fn rva_178c60_is_possible_coll_retains_negative_discriminant_and_unbounded_hit() {
    // GAME 0x578c60: the negative discriminant is stored as `dist`
    // rather than the `-1.0` used for zero relative motion.
    let (miss_dist, hit) =
        is_possible_coll(false, [0.; 3], [0.; 3], [4., 1., 0.], [0., 0., 1.], 0.3).unwrap();
    assert!(!hit);
    assert!(miss_dist < -1., "negative discriminant: {miss_dist}");

    // The native method does not clamp its intersection time to a
    // single simulation step. A tangent at t=2 is still a positive hit.
    let (dist, hit) =
        is_possible_coll(false, [0.; 3], [0.; 3], [2., 1., 1.], [-1., 0., 0.], 0.3).unwrap();
    assert!(hit);
    assert_eq!(dist, 2.);
}

#[test]
fn rva_16b180_add_to_cutscene_reports_boundary() {
    // C_human::AddToCutscene GAME RVA 0x16b180 (VA 0x56b180).
    assert_eq!(ADD_TO_CUTSCENE_ENTRY, 0x56b180);
    assert_eq!(
        add_to_cutscene(),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x56b180 })
    );
}

#[test]
fn rva_1b9390_tick_scream_areas_or_masks_camera_and_active_humans() {
    // C_game::TickScreamAreas GAME RVA 0x1b9390 (VA 0x5b9390).
    assert_eq!(TICK_SCREAM_AREAS_ENTRY, 0x5b9390);
    struct FakeScream {
        cam: [f32; 3],
        written: Vec<(ActorId, u16)>,
    }
    impl ScreamAreasTickBackend for FakeScream {
        fn camera_world_pos(&self) -> [f32; 3] {
            self.cam
        }
        fn area_check_point(&self, area_frame: FrameId, pos: [f32; 3]) -> bool {
            match area_frame {
                10 => pos[0] >= 0.0 && pos[1] >= 1.0,
                20 => pos[0] >= 5.0,
                _ => false,
            }
        }
        fn actor_type(&self, actor: ActorId) -> u32 {
            match actor {
                1 => ACTOR_TYPE_PLAYER,
                2 => ACTOR_TYPE_ENTITY,
                _ => ACTOR_TYPE_CAR,
            }
        }
        fn actor_world_pos(&self, actor: ActorId) -> [f32; 3] {
            match actor {
                1 => [6.0, 0.5, 0.0],  // +1.0y => 1.5 -> hits 10 (0x2) and 20 (0x4)
                2 => [-5.0, 0.0, 0.0], // hits neither -> defaults to 1
                _ => [10.0, 10.0, 0.0],
            }
        }
        fn human_set_scream_areas(&mut self, actor: ActorId, ids: u16) {
            self.written.push((actor, ids));
        }
    }
    let areas = [
        ScreamAreaEntry { frame: 10, id: 0x2 },
        ScreamAreaEntry { frame: 20, id: 0x4 },
    ];
    let mut cam_ids = 0u16;
    let mut backend = FakeScream {
        cam: [-1.0, 0.0, 0.0],
        written: Vec::new(),
    };
    tick_scream_areas(&areas, &[1, 2, 3], &mut cam_ids, &mut backend);
    assert_eq!(cam_ids, 1);
    assert_eq!(backend.written, vec![(2, 1), (1, 0x6)]);

    backend.cam = [6.0, 2.0, 0.0];
    backend.written.clear();
    tick_scream_areas(&areas, &[1], &mut cam_ids, &mut backend);
    assert_eq!(cam_ids, 0x6);
}

#[test]
fn rva_1baa40_remove_death_human_fade_releases_and_swap_removes() {
    // C_game::ItemBlurDelItem (legacy RemoveDeathHumanFade) GAME RVA 0x1baa40 (VA 0x5baa40).
    assert_eq!(REMOVE_DEATH_HUMAN_FADE_ENTRY, 0x5baa40);
    #[derive(Default)]
    struct ReleaseLog(Vec<FrameId>);
    impl ItemBlurReleaseBackend for ReleaseLog {
        fn release_frame(&mut self, frame: FrameId) {
            self.0.push(frame);
        }
    }
    let mut blurs = vec![
        ItemBlurEntry {
            actor: 1,
            frame: 10,
            frames: vec![Some(100), None, Some(102)],
            last_pos: [0.0; 3],
            speed: 0.0,
            on: true,
            spread: 1.0,
        },
        ItemBlurEntry {
            actor: 2,
            frame: 20,
            frames: vec![Some(200)],
            last_pos: [0.0; 3],
            speed: 0.0,
            on: false,
            spread: 1.0,
        },
    ];
    let mut log = ReleaseLog::default();
    assert!(!remove_death_human_fade(&mut blurs, -1, true, &mut log));
    assert!(!remove_death_human_fade(&mut blurs, 2, true, &mut log));
    assert!(remove_death_human_fade(&mut blurs, 0, false, &mut log));
    assert_eq!(log.0, vec![102, 100]);
    assert!(blurs[0].frames.is_empty());
    assert_eq!(blurs.len(), 2);

    log.0.clear();
    assert!(remove_death_human_fade(&mut blurs, 0, true, &mut log));
    assert_eq!(blurs.len(), 1);
    assert_eq!(blurs[0].actor, 2);
}

#[test]
fn rva_1b7f70_add_invisible_actor_deduplicates_and_guards_none() {
    // C_game::AddInvisibleActor GAME RVA 0x1b7f70 (VA 0x5b7f70).
    assert_eq!(ADD_INVISIBLE_ACTOR_ENTRY, 0x5b7f70);
    let mut list = Vec::new();
    assert!(!add_invisible_actor(&mut list, None));
    assert!(add_invisible_actor(&mut list, Some(7)));
    assert!(!add_invisible_actor(&mut list, Some(7)));
    assert!(add_invisible_actor(&mut list, Some(9)));
    assert_eq!(
        list,
        vec![
            InvisibleActor { actor: 7, frame: 0 },
            InvisibleActor { actor: 9, frame: 0 }
        ]
    );
}

#[test]
fn rva_1b8150_find_actors_vect_resolves_in_reverse_and_clears() {
    // C_game::FindActorsVect GAME RVA 0x1b8150 (VA 0x5b8150).
    assert_eq!(FIND_ACTORS_VECT_ENTRY, 0x5b8150);
    #[derive(Default)]
    struct Log(Vec<(u32, i32, u32)>);
    impl FindActorsVectBackend for Log {
        fn find_actor_later(&mut self, program: u32, reg: i32, id: u32) {
            self.0.push((program, reg, id));
        }
    }
    let mut pending = vec![
        FindActor {
            program: 10,
            reg: 1,
            id: 100,
        },
        FindActor {
            program: 0,
            reg: 2,
            id: 200,
        },
        FindActor {
            program: 30,
            reg: 3,
            id: 300,
        },
    ];
    let mut log = Log::default();
    assert_eq!(find_actors_vect(&mut pending, &mut log), 2);
    assert!(pending.is_empty());
    assert_eq!(log.0, vec![(30, 3, 300), (10, 1, 100)]);
}

#[test]
fn rva_1b81e0_add_cutscene_particle_pushes_id() {
    // C_game::AddCutsceneParticle GAME RVA 0x1b81e0 (VA 0x5b81e0).
    assert_eq!(ADD_CUTSCENE_PARTICLE_ENTRY, 0x5b81e0);
    let mut particles = Vec::new();
    add_cutscene_particle(&mut particles, 3);
    add_cutscene_particle(&mut particles, 8);
    assert_eq!(particles, vec![3, 8]);
}

#[test]
fn rva_1b8390_destroy_cutscene_particles_destroys_forward_and_clears() {
    // C_game::DestroyCutsceneParticles GAME RVA 0x1b8390 (VA 0x5b8390).
    assert_eq!(DESTROY_CUTSCENE_PARTICLES_ENTRY, 0x5b8390);
    #[derive(Default)]
    struct Log(Vec<i32>);
    impl CutsceneParticlesBackend for Log {
        fn destroy_particle(&mut self, particle: i32) {
            self.0.push(particle);
        }
    }
    let mut particles = vec![3, 8, 12];
    let mut log = Log::default();
    assert_eq!(destroy_cutscene_particles(&mut particles, &mut log), 3);
    assert!(particles.is_empty());
    assert_eq!(log.0, vec![3, 8, 12]);
}

#[test]
fn rva_1b8e70_add_created_frame_to_vector_deduplicates() {
    // C_game::AddCreatedFrameToVector GAME RVA 0x1b8e70 (VA 0x5b8e70).
    assert_eq!(ADD_CREATED_FRAME_TO_VECTOR_ENTRY, 0x5b8e70);
    let mut frames = Vec::new();
    assert!(!add_created_frame_to_vector(&mut frames, None));
    assert!(add_created_frame_to_vector(&mut frames, Some(11)));
    assert!(!add_created_frame_to_vector(&mut frames, Some(11)));
    assert!(add_created_frame_to_vector(&mut frames, Some(22)));
    assert_eq!(frames, vec![11, 22]);
}

#[test]
fn rva_1b9040_del_created_frame_to_vector_swap_removes() {
    // C_game::DelCreatedFrameToVector GAME RVA 0x1b9040 (VA 0x5b9040).
    let mut frames = vec![11, 22, 33];
    assert!(!del_created_frame_to_vector(&mut frames, None));
    assert!(!del_created_frame_to_vector(&mut frames, Some(99)));
    assert!(del_created_frame_to_vector(&mut frames, Some(11)));
    assert_eq!(frames, vec![33, 22]);
}

#[test]
fn rva_1ba010_set_camera_rot_repair_captures_active_camera_rot() {
    // C_game::SetCameraRotRepair GAME RVA 0x1ba010 (VA 0x5ba010).
    assert_eq!(SET_CAMERA_ROT_REPAIR_ENTRY, 0x5ba010);
    let mut state = CameraRotRepairState::default();
    assert!(!set_camera_rot_repair(&mut state, None));
    assert!(!state.camera_rot_repair);
    assert!(set_camera_rot_repair(
        &mut state,
        Some([1.0, 0.0, 0.5, 0.0])
    ));
    assert!(state.camera_rot_repair);
    assert_eq!(state.camera_rot, [1.0, 0.0, 0.5, 0.0]);
}

#[test]
fn rva_1ba080_clear_cartridges_unlinks_present_frames_in_order() {
    // C_game::ClearCartridges GAME RVA 0x1ba080 (VA 0x5ba080).
    assert_eq!(CLEAR_CARTRIDGES_ENTRY, 0x5ba080);
    #[derive(Default)]
    struct Log(Vec<FrameId>);
    impl ClearCartridgesBackend for Log {
        fn unlink_frame(&mut self, frame: FrameId) {
            self.0.push(frame);
        }
    }
    let cartridges = [Some(1), None, Some(3)];
    let shells = [None, Some(10), Some(11)];
    let mut log = Log::default();
    assert_eq!(clear_cartridges(&cartridges, &shells, &mut log), 4);
    assert_eq!(log.0, vec![1, 3, 10, 11]);
}

#[test]
fn rva_1ba110_tick_car_sound_manager_toggles_near_and_far_cars() {
    // C_game::TickCarSoundManager GAME RVA 0x1ba110 (VA 0x5ba110).
    assert_eq!(TICK_CAR_SOUND_MANAGER_ENTRY, 0x5ba110);
    struct FakeCarSound {
        enabled: std::collections::BTreeMap<ActorId, bool>,
        changes: Vec<(ActorId, u32)>,
    }
    impl CarSoundManagerBackend for FakeCarSound {
        fn camera_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 0.0]
        }
        fn actor_type(&self, actor: ActorId) -> u32 {
            if actor == 99 {
                ACTOR_TYPE_ENTITY
            } else {
                ACTOR_TYPE_CAR
            }
        }
        fn actor_act_state(&self, actor: ActorId) -> i32 {
            if actor == 4 {
                ACTOR_STATE_NONE
            } else {
                ACTOR_STATE_ACTIVE
            }
        }
        fn actor_world_pos(&self, actor: ActorId) -> [f32; 3] {
            match actor {
                1 => [30.0, 0.0, 0.0],
                2 => [5.0, 0.0, 0.0],
                3 => [15.0, 0.0, 0.0],
                _ => [1.0, 0.0, 0.0],
            }
        }
        fn car_sounds_enabled(&self, car: ActorId) -> bool {
            self.enabled.get(&car).copied().unwrap_or(false)
        }
        fn car_sounds_change(&mut self, car: ActorId, mode: u32) {
            self.enabled.insert(car, mode != 0);
            self.changes.push((car, mode));
        }
    }
    let actors = [1, 2, 3, 4, 99];
    let mut backend = FakeCarSound {
        enabled: std::collections::BTreeMap::new(),
        changes: Vec::new(),
    };
    // car_sounds < 1 -> no-op.
    tick_car_sound_manager(&actors, 0, true, &mut backend);
    assert!(backend.changes.is_empty());

    // Short period: enables nearest 2 (cars 2 and 3).
    tick_car_sound_manager(&actors, 2, true, &mut backend);
    assert_eq!(backend.changes, vec![(2, SOUNDS_ON), (3, SOUNDS_ON)]);

    // Long period: disables farther car (car 1 if enabled).
    backend.enabled.insert(1, true);
    backend.changes.clear();
    tick_car_sound_manager(&actors, 2, false, &mut backend);
    assert_eq!(backend.changes, vec![(1, 0)]);
}

#[test]
fn rva_1b5450_lightness_add_reports_unsupported() {
    // C_game::LightnessAdd GAME RVA 0x1b5450 (VA 0x5b5450): STUB.
    assert_eq!(LIGHTNESS_ADD_ENTRY, 0x5b5450);
    assert_eq!(
        lightness_add(1, 2, 3, [0.0; 3]),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5b5450 })
    );
    assert_eq!(
        lightness_add(u32::MAX, 0, u16::MAX, [1.0, 2.0, 3.0]),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5b5450 })
    );
}

#[test]
fn rva_1b56f0_lightness_del_reports_unsupported() {
    // C_game::LightnessDel GAME RVA 0x1b56f0 (VA 0x5b56f0): STUB.
    assert_eq!(LIGHTNESS_DEL_ENTRY, 0x5b56f0);
    assert_eq!(
        lightness_del(11),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5b56f0 })
    );
}

#[test]
fn rva_1b7be0_destroy_control_signal_breaks_nearest_sign_and_notifies_police() {
    // C_game::DestroyControlSignal GAME RVA 0x1b7be0 (VA 0x5b7be0).
    assert_eq!(DESTROY_CONTROL_SIGNAL_ENTRY, 0x5b7be0);
    #[derive(Default)]
    struct FakeSignal {
        open: bool,
        police: bool,
        crashes: Vec<ControlSignalCrashRequest>,
        destroyed: Vec<(usize, usize)>,
        police_hits: Vec<Option<ActorId>>,
    }
    impl DestroyControlSignalBackend for FakeSignal {
        fn base_cache_is_open(&self) -> bool {
            self.open
        }
        fn base_cache_find_model(&self, model: u16, instance: u16) -> Option<(FrameId, String)> {
            Some((
                u32::from(model) * 100 + u32::from(instance),
                "models\\dopravni1B.I3D".to_string(),
            ))
        }
        fn create_crash_actors(&mut self, request: ControlSignalCrashRequest) {
            self.crashes.push(request);
        }
        fn base_cache_destroy_frame(&mut self, block_index: usize, model_index: usize) {
            self.destroyed.push((block_index, model_index));
        }
        fn police_is_active(&self) -> bool {
            self.police
        }
        fn police_destroy_signal_mark(&mut self, human: Option<ActorId>) {
            self.police_hits.push(human);
        }
    }
    let blocks = [ControlSignalCacheBlock {
        active: true,
        models: vec![
            ControlSignalCacheModel {
                model: 3,
                instance: 1,
                visible: true,
                pos: [8.0, 0.0, 0.0],
            },
            ControlSignalCacheModel {
                model: 3,
                instance: 2,
                visible: true,
                pos: [2.0, 1.0, 0.0],
            },
        ],
    }];
    let params = ControlSignalHitParams {
        pos: [0.0, 0.0, 0.0],
        from: [0.0; 3],
        dir: [3.0, 0.0, 4.0],
        human: Some(4),
    };
    let mut coll = ControlSignalColl {
        flags: COLLHF_CONTROL_SIGNAL,
    };
    let mut backend = FakeSignal {
        open: true,
        police: true,
        ..FakeSignal::default()
    };
    assert!(destroy_control_signal(
        Some(&mut coll),
        &blocks,
        &[3],
        params,
        &mut backend
    ));
    assert_ne!(coll.flags & COLLHF_DISABLED, 0);
    assert_eq!(backend.destroyed, vec![(0, 1)]);
    assert_eq!(backend.crashes.len(), 1);
    assert_eq!(backend.crashes[0].file_name, "dopravni1B.I3D");
    assert!((backend.crashes[0].speed - 5.0).abs() < 1e-5);
    assert_eq!(backend.police_hits, vec![Some(4)]);
    // Second call rejected because COLLHF_DISABLED is now set.
    assert!(!destroy_control_signal(
        Some(&mut coll),
        &blocks,
        &[3],
        params,
        &mut backend
    ));
}

#[test]
fn rva_1b9690_add_dead_human_for_tick_deduplicates() {
    // C_game::AddDeadHumanForTick GAME RVA 0x1b9690 (VA 0x5b9690).
    assert_eq!(ADD_DEAD_HUMAN_FOR_TICK_ENTRY, 0x5b9690);
    let mut dead = Vec::new();
    assert!(add_dead_human_for_tick(&mut dead, 7));
    assert!(!add_dead_human_for_tick(&mut dead, 7));
    assert!(add_dead_human_for_tick(&mut dead, 8));
    assert_eq!(dead, vec![7, 8]);
}

#[test]
fn rva_1b98c0_tick_dead_human_for_tick_registers_search_body_when_anim_ends() {
    // C_game::TickDeadHumanForTick GAME RVA 0x1b98c0 (VA 0x5b98c0).
    assert_eq!(TICK_DEAD_HUMAN_FOR_TICK_ENTRY, 0x5b98c0);
    #[derive(Default)]
    struct FakeDeadTick {
        anim_on: std::collections::BTreeMap<ActorId, bool>,
        in_car: std::collections::BTreeMap<ActorId, bool>,
        ticked: Vec<(ActorId, u32)>,
        setups: Vec<DeadBodyUsingObject>,
        added_using: Vec<ActorId>,
    }
    impl DeadHumanTickBackend for FakeDeadTick {
        fn model_tick(&mut self, human: ActorId, time: u32) {
            self.ticked.push((human, time));
        }
        fn anim_machine_is_active(&self, _human: ActorId) -> bool {
            true
        }
        fn anim_machine_tick(&mut self, _human: ActorId, _time: u32) {}
        fn human_pos(&self, _human: ActorId) -> [f32; 3] {
            [1.0, 2.0, 3.0]
        }
        fn human_dir(&self, _human: ActorId) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn frame_set_pos(&mut self, _human: ActorId, _pos: [f32; 3]) {}
        fn frame_set_dir(&mut self, _human: ActorId, _dir: [f32; 3], _roll: f32) {}
        fn frame_update(&mut self, _human: ActorId) {}
        fn anim_machine_anim_index(&self, _human: ActorId) -> u32 {
            0
        }
        fn model_anim_is_on(&self, human: ActorId, _anim_index: u32) -> bool {
            self.anim_on.get(&human).copied().unwrap_or(false)
        }
        fn find_back1_world_pos(&self, _human: ActorId) -> Option<[f32; 3]> {
            Some([4.0, 1.0, 2.0])
        }
        fn setup_search_dead_body_using_object(
            &mut self,
            _human: ActorId,
            obj: DeadBodyUsingObject,
        ) {
            self.setups.push(obj);
        }
        fn human_in_car(&self, human: ActorId) -> bool {
            self.in_car.get(&human).copied().unwrap_or(false)
        }
        fn add_using_object(&mut self, human: ActorId) {
            self.added_using.push(human);
        }
    }
    let mut dead = vec![10, 20, 30];
    let mut backend = FakeDeadTick::default();
    backend.anim_on.insert(10, true);
    backend.anim_on.insert(20, false);
    backend.anim_on.insert(30, false);
    backend.in_car.insert(30, true);

    tick_dead_human_for_tick(&mut dead, 100, &mut backend);
    assert_eq!(dead, vec![10]);
    assert_eq!(backend.setups.len(), 2);
    assert_eq!(backend.setups[0].pos, [4.0, 1.5, 2.0]);
    assert_eq!(backend.setups[0].action, USING_ACTION_SEARCH_DEAD_BODY);
    assert_eq!(backend.added_using, vec![20]);
}

#[test]
fn rva_1ba390_item_blur_tick_spreads_copies_and_unlinks_when_slow_or_off() {
    // C_game::ItemBlurTick GAME RVA 0x1ba390 (VA 0x5ba390).
    assert_eq!(ITEM_BLUR_TICK_ENTRY, 0x5ba390);
    #[derive(Default)]
    struct FakeBlur {
        actor_pos: [f32; 3],
        rendered: bool,
        unlinked: Vec<FrameId>,
        placed: Vec<(FrameId, [f32; 3])>,
    }
    impl ItemBlurTickBackend for FakeBlur {
        fn camera_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 0.0]
        }
        fn camera_matrix(&self) -> [[f32; 4]; 4] {
            i3d_identity_matrix()
        }
        fn actor_is_rendered(&self, _actor: ActorId) -> bool {
            self.rendered
        }
        fn actor_frame_is_on(&self, _actor: ActorId) -> bool {
            true
        }
        fn actor_frame_has_parent(&self, _actor: ActorId) -> bool {
            true
        }
        fn actor_world_pos(&self, _actor: ActorId) -> [f32; 3] {
            self.actor_pos
        }
        fn frame_world_pos(&self, _frame: FrameId) -> [f32; 3] {
            self.actor_pos
        }
        fn frame_world_rot_quat(&self, _frame: FrameId) -> [f32; 4] {
            [1.0, 0.0, 0.0, 0.0]
        }
        fn frame_unlink(&mut self, frame: FrameId) {
            self.unlinked.push(frame);
        }
        fn frame_set_pos(&mut self, frame: FrameId, pos: [f32; 3]) {
            self.placed.push((frame, pos));
        }
        fn frame_set_rot(&mut self, _frame: FrameId, _rot: [f32; 4]) {}
        fn frame_update(&mut self, _frame: FrameId) {}
        fn scene_set_frame_sector(&mut self, _frame: FrameId) {}
    }
    let mut blurs = vec![ItemBlurEntry {
        actor: 1,
        frame: 10,
        frames: vec![Some(101), Some(102)],
        last_pos: [0.0, 0.0, 0.0],
        speed: 10.0,
        on: false,
        spread: 1.0,
    }];
    let mut backend = FakeBlur {
        actor_pos: [10.0, 0.0, 0.0],
        rendered: true,
        ..FakeBlur::default()
    };
    // time == 0 -> no-op.
    item_blur_tick(&mut blurs, 0, &mut backend);
    assert!(!blurs[0].on);

    // Moving 10 m in 500 ms -> v = 20, speed = 15, s = min(3.0, 1.0) = 1.0 -> step = 0.5 along +x.
    item_blur_tick(&mut blurs, 500, &mut backend);
    assert!(blurs[0].on);
    assert_eq!(backend.placed.len(), 2);
    assert!((backend.placed[0].1[0] - 9.5).abs() < 1e-4);
    assert!((backend.placed[1].1[0] - 9.0).abs() < 1e-4);

    // When no longer rendered, unlinks in reverse and turns off.
    backend.rendered = false;
    backend.unlinked.clear();
    item_blur_tick(&mut blurs, 500, &mut backend);
    assert!(!blurs[0].on);
    assert_eq!(backend.unlinked, vec![102, 101]);
}

#[test]
fn rva_1bab20_rec_prepare_humans_resets_only_players_and_entities() {
    // C_game::RecPrepareHumans GAME RVA 0x1bab20 (VA 0x5bab20).
    assert_eq!(REC_PREPARE_HUMANS_ENTRY, 0x5bab20);
    #[derive(Default)]
    struct Log(Vec<(&'static str, ActorId)>);
    impl RecPrepareHumansBackend for Log {
        fn actor_type(&self, actor: ActorId) -> u32 {
            match actor {
                1 => ACTOR_TYPE_PLAYER,
                2 => ACTOR_TYPE_CAR,
                _ => ACTOR_TYPE_ENTITY,
            }
        }
        fn reset_weapon_effects(&mut self, human: ActorId) {
            self.0.push(("reset", human));
        }
        fn set_weapon_displaced(&mut self, human: ActorId, displaced: bool) {
            assert!(displaced);
            self.0.push(("displace", human));
        }
        fn repair_weapon_position(&mut self, human: ActorId) {
            self.0.push(("repair", human));
        }
    }
    let mut log = Log::default();
    assert_eq!(rec_prepare_humans(&[1, 2, 3], &mut log), 2);
    assert_eq!(
        log.0,
        vec![
            ("reset", 3),
            ("displace", 3),
            ("repair", 3),
            ("reset", 1),
            ("displace", 1),
            ("repair", 1),
        ]
    );
}

#[test]
fn rva_1bb570_add_inter_city_box_creates_dummy_and_inserts_obb() {
    // AddInterCityBox GAME RVA 0x1bb570 (VA 0x5bb570).
    assert_eq!(ADD_INTER_CITY_BOX_ENTRY, 0x5bb570);
    #[derive(Default)]
    struct FakeBoxBackend {
        next_frame: FrameId,
        next_coll: u32,
        pos: [f32; 3],
        rot: [f32; 4],
        scale: [f32; 3],
        inserted: Vec<InterCityCollRecord>,
    }
    impl AddInterCityBoxBackend for FakeBoxBackend {
        fn create_dummy_frame(&mut self) -> Option<FrameId> {
            self.next_frame += 1;
            Some(500 + self.next_frame)
        }
        fn dummy_set_bbox(&mut self, _frame: FrameId, _min: [f32; 3], _max: [f32; 3]) {}
        fn frame_set_pos(&mut self, _frame: FrameId, pos: [f32; 3]) {
            self.pos = pos;
        }
        fn frame_set_rot(&mut self, _frame: FrameId, rot: [f32; 4]) {
            self.rot = rot;
        }
        fn frame_set_scale(&mut self, _frame: FrameId, scale: [f32; 3]) {
            self.scale = scale;
        }
        fn frame_update(&mut self, _frame: FrameId) {}
        fn frame_world_pos(&self, _frame: FrameId) -> [f32; 3] {
            self.pos
        }
        fn frame_world_rot(&self, _frame: FrameId) -> [f32; 4] {
            self.rot
        }
        fn frame_world_scale(&self, _frame: FrameId) -> [f32; 3] {
            self.scale
        }
        fn dyn_insert(&mut self, coll: InterCityCollRecord) -> u32 {
            self.inserted.push(coll);
            self.next_coll += 1;
            700 + self.next_coll
        }
    }
    let mut boxes = InterCityBoxes::default();
    let mut backend = FakeBoxBackend::default();
    let ok = add_inter_city_box(
        &mut boxes,
        InterCityBoxParams {
            pos: [10.0, 2.0, -5.0],
            axis: [0.0, 1.0, 0.0],
            angle_deg: 90.0,
            scale: [4.0, 6.0, 2.0],
        },
        &mut backend,
    );
    assert!(ok);
    assert_eq!(boxes.num, 1);
    assert_eq!(boxes.frames, Some(vec![Some(501)]));
    assert_eq!(boxes.colls, Some(vec![Some(701)]));
    assert!(boxes.matrices_present && boxes.inv_matrices_present);
    let rec = backend.inserted[0];
    assert_eq!(rec.coll_type, DYNCOLL_OBB);
    assert_eq!(rec.flags, DYNCOLLF_TRIGGER);
    assert_eq!(rec.bsphere_pos, [10.0, 2.0, -5.0]);
    assert_eq!(rec.bbox_min, [-2.0, -3.0, -1.0]);
    assert_eq!(rec.bbox_max, [2.0, 3.0, 1.0]);
    // Verify matrix * inv_matrix transforms world_pos back to origin.
    let back = i3d_transform_point(rec.bsphere_pos, &rec.inv_matrix);
    assert!(back[0].abs() < 1e-4 && back[1].abs() < 1e-4 && back[2].abs() < 1e-4);
}

#[test]
fn rva_0aa7a0_traffic_car_ctor_initializes_defaults_and_static_coeffs() {
    // C_traffic_car::C_traffic_car GAME RVA 0x0aa7a0 (VA 0x4aa7a0).
    assert_eq!(TRAFFIC_CAR_CTOR_ENTRY, 0x4aa7a0);
    let mut globals = TrafficCarGlobals {
        police_coefff: 0.25,
        mafian_coefff: 0.5,
        elems_coefff: 0.75,
        ..Default::default()
    };
    let state = traffic_car_ctor(&mut globals);
    assert_eq!(state.actor_type, ACTOR_TYPE_TRAFFIC_CAR);
    assert_eq!(state.num_elems, 0);
    assert_eq!(state.data_num_elems, 0);
    assert_eq!(state.names, None);
    assert_eq!(state.num_names, 0);
    assert_eq!(state.reach_min, 150.0);
    assert_eq!(state.reach_max, 170.0);
    assert_eq!(state.remove_dist, 180.0);
    assert_eq!(globals.police_coefff, 1.0);
    assert_eq!(globals.mafian_coefff, 1.0);
    assert_eq!(globals.elems_coefff, 1.0);
}

#[test]
fn rva_0aa830_traffic_car_dtor_frees_names_array() {
    // C_traffic_car::~C_traffic_car GAME RVA 0x0aa830 (VA 0x4aa830).
    assert_eq!(TRAFFIC_CAR_DTOR_ENTRY, 0x4aa830);
    let mut globals = TrafficCarGlobals::default();
    let mut state = traffic_car_ctor(&mut globals);
    state.num_names = 2;
    state.names = Some(vec![
        TrafficCarNameEntry {
            name: [0; 0x14],
            weight: 1.0,
            max_colors: 3,
            police: false,
            no_lane_change: false,
            mafia: false,
        },
        TrafficCarNameEntry {
            name: [0; 0x14],
            weight: 0.5,
            max_colors: 1,
            police: true,
            no_lane_change: true,
            mafia: false,
        },
    ]);
    assert_eq!(traffic_car_dtor(&mut state), 2);
    assert_eq!(state.names, None);
    assert_eq!(state.num_names, 2);
    assert_eq!(traffic_car_dtor(&mut state), 0);
}

#[test]
fn rva_0aa860_traffic_car_init_clears_bridges_before_null_check() {
    // C_traffic_car::Init GAME RVA 0x0aa860 (VA 0x4aa860).
    assert_eq!(TRAFFIC_CAR_INIT_ENTRY, 0x4aa860);
    struct MockInit {
        result: bool,
        calls: Vec<FrameId>,
    }
    impl TrafficCarInitBackend for MockInit {
        fn actor_init(&mut self, frame: FrameId) -> bool {
            self.calls.push(frame);
            self.result
        }
    }
    let mut globals = TrafficCarGlobals {
        v_bridges: vec![TrafficCarBridgeEntry {
            bridge: 11,
            node: 22,
        }],
        ..Default::default()
    };
    let mut state = traffic_car_ctor(&mut globals);
    let mut backend = MockInit {
        result: true,
        calls: Vec::new(),
    };
    assert!(!traffic_car_init(
        &mut state,
        &mut globals,
        None,
        &mut backend
    ));
    assert!(globals.v_bridges.is_empty());
    assert!(backend.calls.is_empty());
    assert_eq!(state.frame, None);

    globals.v_bridges.push(TrafficCarBridgeEntry {
        bridge: 33,
        node: 44,
    });
    assert!(traffic_car_init(
        &mut state,
        &mut globals,
        Some(9),
        &mut backend
    ));
    assert!(globals.v_bridges.is_empty());
    assert_eq!(backend.calls, vec![9]);
    assert_eq!(state.frame, Some(9));
}

#[test]
fn rva_0aa8b0_traffic_car_change_state_updates_active_and_inactive_cars() {
    // C_traffic_car::ChangeState GAME RVA 0x0aa8b0 (VA 0x4aa8b0).
    assert_eq!(TRAFFIC_CAR_CHANGE_STATE_ENTRY, 0x4aa8b0);
    struct MockChange {
        night: bool,
        upper: bool,
        log: Vec<String>,
    }
    impl TrafficCarChangeStateBackend for MockChange {
        fn is_night_mission(&self) -> bool {
            self.night
        }
        fn car_set_main_lights(&mut self, car: ActorId, on: bool) {
            self.log.push(format!("lights:{car}:{on}"));
        }
        fn car_update(&mut self, car: ActorId, dt: u32) {
            self.log.push(format!("car_upd:{car}:{dt}"));
        }
        fn frame_set_on(&mut self, frame: FrameId, on: bool) {
            self.log.push(format!("frm_on:{frame}:{on}"));
        }
        fn frame_update(&mut self, frame: FrameId) {
            self.log.push(format!("frm_upd:{frame}"));
        }
        fn car_get_upper_coll_on(&self, _car: ActorId) -> bool {
            self.upper
        }
        fn car_set_dynamic_colls_on(&mut self, car: ActorId, on: bool, upper: bool) {
            self.log.push(format!("colls:{car}:{on}:{upper}"));
        }
    }

    let mut globals = TrafficCarGlobals::default();
    let mut state = traffic_car_ctor(&mut globals);
    state.num_elems = 3;
    state.elems = Some(vec![
        Some(TrafficCarActiveSlot {
            active: true,
            car: 10,
            frame: 100,
        }),
        None,
        Some(TrafficCarActiveSlot {
            active: true,
            car: 20,
            frame: 200,
        }),
    ]);

    // Active state: reverse order (20 then 10), exact 5-call sequence each.
    state.act_state = ACTOR_STATE_ACTIVE;
    let mut active_log = MockChange {
        night: false,
        upper: true,
        log: Vec::new(),
    };
    traffic_car_change_state(&state, &mut active_log);
    assert_eq!(
        active_log.log,
        vec![
            "lights:20:true",
            "car_upd:20:1",
            "frm_on:200:true",
            "frm_upd:200",
            "colls:20:true:true",
            "lights:10:true",
            "car_upd:10:1",
            "frm_on:100:true",
            "frm_upd:100",
            "colls:10:true:true",
        ]
    );

    // Inactive on day mission: does NOT call SetMainLights(false).
    state.act_state = ACTOR_STATE_INACTIVE;
    let mut day_log = MockChange {
        night: false,
        upper: false,
        log: Vec::new(),
    };
    traffic_car_change_state(&state, &mut day_log);
    assert_eq!(
        day_log.log,
        vec![
            "frm_on:200:false",
            "frm_upd:200",
            "colls:20:false:false",
            "frm_on:100:false",
            "frm_upd:100",
            "colls:10:false:false",
        ]
    );

    // Inactive on night mission: turns lights off between frame Update and colls.
    let mut night_log = MockChange {
        night: true,
        upper: true,
        log: Vec::new(),
    };
    traffic_car_change_state(&state, &mut night_log);
    assert_eq!(
        night_log.log,
        vec![
            "frm_on:200:false",
            "frm_upd:200",
            "lights:20:false",
            "colls:20:false:true",
            "frm_on:100:false",
            "frm_upd:100",
            "lights:10:false",
            "colls:10:false:true",
        ]
    );
}

#[test]
fn rva_0b54a0_traffic_car_game_init_reports_unsupported() {
    // C_traffic_car::GameInit GAME RVA 0x0b54a0 (VA 0x4b54a0): STUB.
    assert_eq!(TRAFFIC_CAR_GAME_INIT_ENTRY, 0x4b54a0);
    assert_eq!(
        traffic_car_game_init(),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x4b54a0 })
    );
}

#[test]
fn rva_0b8010_traffic_car_game_done_tears_down_pools_externals_and_mafia() {
    // C_traffic_car::GameDone GAME RVA 0x0b8010 (VA 0x4b8010).
    assert_eq!(TRAFFIC_CAR_GAME_DONE_ENTRY, 0x4b8010);
    struct MockDone {
        free_temp_ok_car: ActorId,
        log: Vec<String>,
    }
    impl TrafficCarGameDoneBackend for MockDone {
        fn deactivate_elem(&mut self, index: usize, game_done: bool) {
            self.log.push(format!("deact:{index}:{game_done}"));
        }
        fn delete_driver(&mut self, driver: u32) {
            self.log.push(format!("del_drv:{driver}"));
        }
        fn frm_act_buff_store_actor(&mut self, car: ActorId, store_flag: bool) {
            self.log.push(format!("store_act:{car}:{store_flag}"));
        }
        fn del_driver_man(&mut self, model: FrameId) {
            self.log.push(format!("del_drv_man:{model}"));
        }
        fn frame_unlink_and_release(&mut self, frame: FrameId) {
            self.log.push(format!("unlink_rel:{frame}"));
        }
        fn shvestky_free_temp_car(&mut self, car: ActorId) -> bool {
            self.log.push(format!("free_temp:{car}"));
            car == self.free_temp_ok_car
        }
        fn add_temporary_actor(&mut self, car: ActorId) {
            self.log.push(format!("add_temp:{car}"));
        }
        fn remove_temporary_actor(&mut self, car: ActorId) {
            self.log.push(format!("rem_temp:{car}"));
        }
        fn sledovacka_remove_car(&mut self, car: ActorId) {
            self.log.push(format!("sled_rem:{car}"));
        }
        fn actor_game_done(&mut self) {
            self.log.push("actor_game_done".into());
        }
    }

    let mut globals = TrafficCarGlobals {
        chlupac_count: 1,
        v_bridges: vec![TrafficCarBridgeEntry { bridge: 1, node: 2 }],
        v_elems_parking: vec![0, 1],
        v_elems: vec![
            TrafficCarElementRecord {
                car: 10,
                frame: Some(100),
                ..Default::default()
            },
            TrafficCarElementRecord {
                car: 99,
                frame: Some(999),
                ..Default::default()
            },
        ],
        v_elems_external: vec![
            TrafficCarElementRecord {
                car: 300,
                driver: Some(31),
                driver_model: Some(32),
                passenger_model: Some(33),
                ..Default::default()
            },
            TrafficCarElementRecord {
                car: 400,
                driver: Some(41),
                ..Default::default()
            },
        ],
        v_mafian: vec![
            TrafficCarMafianEntry {
                car: 500,
                human1: 501,
                human2: None,
            },
            TrafficCarMafianEntry {
                car: 600,
                human1: 601,
                human2: Some(602),
            },
        ],
        ..Default::default()
    };
    let mut state = traffic_car_ctor(&mut globals);
    state.num_elems = 2;
    state.elems = Some(vec![
        Some(TrafficCarActiveSlot {
            active: false,
            car: 10,
            frame: 100,
        }),
        Some(TrafficCarActiveSlot {
            active: true,
            car: 20,
            frame: 200,
        }),
    ]);
    state.num_names = 1;
    state.pool_sizes = Some(vec![1]);
    state.pools = Some(vec![Some(vec![TrafficCarElementRecord {
        car: 10,
        frame: Some(100),
        driver: Some(11),
        driver_model: Some(12),
        passenger_model: Some(13),
        ..Default::default()
    }])]);

    let mut backend = MockDone {
        free_temp_ok_car: 400,
        log: Vec::new(),
    };
    traffic_car_game_done(&mut state, &mut globals, &mut backend);

    assert!(globals.v_bridges.is_empty());
    assert!(globals.v_elems_parking.is_empty());
    assert_eq!(globals.v_elems.len(), 1);
    assert_eq!(globals.v_elems[0].car, 99);
    assert!(globals.v_elems_external.is_empty());
    assert!(globals.v_mafian.is_empty());
    assert_eq!(globals.chlupac_count, 0);
    assert_eq!(state.elems, None);
    assert_eq!(state.pools, None);
    assert_eq!(state.pool_sizes, None);
    assert_eq!(
        backend.log,
        vec![
            "deact:1:true",
            "del_drv:11",
            "store_act:10:true",
            "unlink_rel:12",
            "unlink_rel:13",
            "del_drv:41",
            "free_temp:400",
            "del_drv:31",
            "del_drv_man:32",
            "unlink_rel:32",
            "del_drv_man:33",
            "unlink_rel:33",
            "free_temp:300",
            "add_temp:300",
            "rem_temp:300",
            "sled_rem:600",
            "sled_rem:500",
            "actor_game_done",
        ]
    );
}

#[test]
fn rva_4d510_traffic_generator_duplicate_from_copies_settings_and_models() {
    // C_traffic_generator::DuplicateFrom GAME RVA 0x4d510 (VA 0x44d510).
    assert_eq!(TRAFFIC_GENERATOR_DUPLICATE_FROM_ENTRY, 0x44d510);
    struct MockDup {
        duplicated: Vec<ActorId>,
    }
    impl TrafficGeneratorDuplicateBackend for MockDup {
        fn actor_duplicate_from(&mut self, source_actor: ActorId) {
            self.duplicated.push(source_actor);
        }
    }
    let src = TrafficGeneratorState {
        no_range: false,
        range: 250.0,
        max_dist: 120.0,
        activate_min: 35.0,
        activate_max: 85.0,
        unknown_94: 42.0,
        max_active: 25,
        models: vec![
            traffic_model_name_bytes("civil01.i3d"),
            traffic_model_name_bytes("polic01.i3d"),
        ],
        model_counts: vec![4, 2],
        ..Default::default()
    };
    let mut dst = TrafficGeneratorState {
        max_active: 10,
        models: vec![traffic_model_name_bytes("old.i3d")],
        model_counts: vec![9],
        ..Default::default()
    };
    let mut backend = MockDup {
        duplicated: Vec::new(),
    };
    traffic_generator_duplicate_from(&mut dst, &src, 7, &mut backend);
    assert_eq!(backend.duplicated, vec![7]);
    assert!(!dst.no_range);
    assert_eq!(dst.range, 250.0);
    assert_eq!(dst.max_dist, 120.0);
    assert_eq!(dst.activate_min, 35.0);
    assert_eq!(dst.activate_max, 85.0);
    assert_eq!(dst.unknown_94, 42.0);
    // Native DuplicateFrom does not copy max_active.
    assert_eq!(dst.max_active, 10);
    assert_eq!(dst.models, src.models);
    assert_eq!(dst.model_counts, vec![4, 2]);
}

#[test]
fn rva_4d670_traffic_generator_save_data_writes_exact_v1_layout() {
    // C_traffic_generator::SaveData GAME RVA 0x4d670 (VA 0x44d670).
    assert_eq!(TRAFFIC_GENERATOR_SAVE_DATA_ENTRY, 0x44d670);
    let state = TrafficGeneratorState {
        no_range: false,
        range: 120.0,
        max_dist: 95.0,
        activate_min: 40.0,
        activate_max: 80.0,
        unknown_94: 55.0,
        max_active: 14,
        models: vec![
            traffic_model_name_bytes("civil01.i3d"),
            traffic_model_name_bytes("civil02.i3d"),
        ],
        model_counts: vec![6, 3],
        ..Default::default()
    };
    let mut bytes = Vec::new();
    assert!(traffic_generator_save_data(&state, &mut bytes));
    assert_eq!(bytes.len(), 33 + 2 * (TRAFFIC_MODEL_NAME_SIZE + 4));
    assert_eq!(read_i32_le(&bytes, 0), TRAFFIC_DATA_VERSION);
    assert_eq!(bytes[4], 0);
    assert_eq!(read_f32_le(&bytes, 5), 120.0);
    assert_eq!(read_f32_le(&bytes, 9), 95.0);
    assert_eq!(read_f32_le(&bytes, 13), 40.0);
    assert_eq!(read_f32_le(&bytes, 17), 80.0);
    assert_eq!(read_f32_le(&bytes, 21), 55.0);
    assert_eq!(read_i32_le(&bytes, 25), 14);
    assert_eq!(read_i32_le(&bytes, 29), 2);
    assert_eq!(&bytes[33..50], &traffic_model_name_bytes("civil01.i3d"));
    assert_eq!(&bytes[50..67], &traffic_model_name_bytes("civil02.i3d"));
    assert_eq!(read_i32_le(&bytes, 67), 6);
    assert_eq!(read_i32_le(&bytes, 71), 3);

    // Zero models writes 33-byte header with no count payload.
    let empty_state = TrafficGeneratorState::default();
    let mut empty_bytes = Vec::new();
    assert!(traffic_generator_save_data(&empty_state, &mut empty_bytes));
    assert_eq!(empty_bytes.len(), 33);

    // Mismatched models/counts fails cleanly without writing.
    let mut bad = state;
    bad.model_counts.pop();
    let mut bad_bytes = Vec::new();
    assert!(!traffic_generator_save_data(&bad, &mut bad_bytes));
    assert!(bad_bytes.is_empty());
}

#[test]
fn rva_4de00_traffic_generator_save_game_get_size_checks_bounds_and_overflow() {
    // C_traffic_generator::SaveGameGetSize GAME RVA 0x4de00 (VA 0x44de00).
    assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_GET_SIZE_ENTRY, 0x44de00);
    let mut state = TrafficGeneratorState {
        num_active: 0,
        ..Default::default()
    };
    assert_eq!(traffic_generator_save_game_get_size(&state, 0), Some(10));
    state.num_active = 3;
    assert_eq!(
        traffic_generator_save_game_get_size(&state, 16),
        Some(16 + 10 + 3 * 188)
    );
    // Negative inputs and overflow are rejected cleanly.
    assert_eq!(traffic_generator_save_game_get_size(&state, -1), None);
    state.num_active = -1;
    assert_eq!(traffic_generator_save_game_get_size(&state, 0), None);
    state.num_active = i32::MAX;
    assert_eq!(traffic_generator_save_game_get_size(&state, 0), None);
}

#[test]
fn rva_4de20_and_4e120_traffic_generator_save_game_round_trip_and_guards() {
    // C_traffic_generator::SaveGameSave (0x4de20) & SaveGameLoad (0x4e120).
    assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_SAVE_ENTRY, 0x44de20);
    assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_LOAD_ENTRY, 0x44e120);

    struct MockSaveBackend {
        base_ok: bool,
    }
    impl TrafficGeneratorSaveGameSaveBackend for MockSaveBackend {
        fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
            if !self.base_ok {
                return false;
            }
            out.extend_from_slice(&0x1122_3344u32.to_le_bytes());
            true
        }
        fn car_get_number(&self, car: ActorId) -> i32 {
            (car as i32) + 1000
        }
    }

    struct MockLoadBackend {
        base_ok: bool,
        deactivated: Vec<usize>,
        activated: Vec<usize>,
        alphas: Vec<(usize, FrameId, f32)>,
    }
    impl TrafficGeneratorSaveGameLoadBackend for MockLoadBackend {
        fn elem_deactivate(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
            self.deactivated.push(index);
        }
        fn actor_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool {
            if !self.base_ok || *cursor + 4 > buf.len() {
                return false;
            }
            let magic = read_u32_le(buf, *cursor);
            *cursor += 4;
            magic == 0x1122_3344
        }
        fn frame_set_pos(&mut self, _frame: FrameId, _pos: [f32; 3]) {}
        fn frame_set_dir(&mut self, _frame: FrameId, _dir: [f32; 3], _roll: f32) {}
        fn frame_update(&mut self, _frame: FrameId) {}
        fn elem_activate_free(
            &mut self,
            index: usize,
            _elem: &mut TrafficElementRecord,
            _both_nets: bool,
            _look_ahead: bool,
        ) {
            self.activated.push(index);
        }
        fn get_actor_from_guid(&self, guid: i32) -> Option<(ActorId, u32)> {
            if guid == 1042 {
                Some((42, ACTOR_TYPE_CAR))
            } else if guid == 1099 {
                // Non-car actor GUID must be filtered out to None.
                Some((99, ACTOR_TYPE_PUMPER))
            } else {
                None
            }
        }
        fn elem_set_alpha(&mut self, index: usize, frame: FrameId, alpha: f32) {
            self.alphas.push((index, frame, alpha));
        }
    }

    let elem0 = TrafficElementRecord {
        active: false,
        frame: Some(10),
        ..Default::default()
    };
    let elem1 = TrafficElementRecord {
        dead: true,
        active: true,
        pos: [1.5, 2.5, 3.5],
        dir: [0.0, 0.0, -1.0],
        velocity: [0.5, 0.0, -0.5],
        anim_pos: [1.0, 2.0, 3.0],
        frame: Some(20),
        visible: true,
        dist: 64.0,
        keep_alive: 2,
        node: 17,
        target: [9.0, 2.5, 8.0],
        node_width: 3.25,
        prev_node: 16,
        way: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
        way_dir: [0.0, 1.0, 0.0],
        num_way: 2,
        alpha: 0.4,
        alpha_dir: -1,
        energy: 37.5,
        anim: TRAFFIC_ANIM_RUN1,
        anim_after: TRAFFIC_ANIM_WALK1,
        anim_once: true,
        anim_after_once: false,
        anim_time: 750,
        ground_timer: 120,
        wait_time: 330,
        line_walk: true,
        unknown_198: 0x55aa,
        running: true,
        turning: true,
        fleeing: true,
        panic_time: 19500,
        mega_panic: 2,
        made_human: true,
        car: Some(42),
        ..Default::default()
    };
    let elem2 = TrafficElementRecord {
        active: true,
        frame: Some(30),
        car: Some(99),
        energy: 50.0,
        anim: TRAFFIC_ANIM_WALK1,
        ..Default::default()
    };
    let state = TrafficGeneratorState {
        active: true,
        num_active: 2,
        num_elements: 3,
        spawn_timer: 77,
        elements: vec![elem0.clone(), elem1.clone(), elem2.clone()],
        ..Default::default()
    };

    let expected_size = traffic_generator_save_game_get_size(&state, 4).unwrap() as usize;
    let mut buf = Vec::new();
    let mut save_backend = MockSaveBackend { base_ok: true };
    assert!(traffic_generator_save_game_save(
        &state,
        &mut buf,
        &mut save_backend
    ));
    assert_eq!(buf.len(), expected_size);

    // Load into a fresh generator with one previously active slot.
    let mut loaded = TrafficGeneratorState {
        active: false,
        num_active: 1,
        num_elements: 3,
        spawn_timer: 0,
        elements: vec![
            TrafficElementRecord {
                active: true,
                frame: Some(10),
                ..Default::default()
            },
            TrafficElementRecord {
                active: false,
                frame: Some(20),
                ..Default::default()
            },
            TrafficElementRecord {
                active: false,
                frame: Some(30),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut load_backend = MockLoadBackend {
        base_ok: true,
        deactivated: Vec::new(),
        activated: Vec::new(),
        alphas: Vec::new(),
    };
    let mut cursor = 0usize;
    assert!(traffic_generator_save_game_load(
        &mut loaded,
        &buf,
        &mut cursor,
        &mut load_backend
    ));
    assert_eq!(cursor, buf.len());
    assert_eq!(load_backend.deactivated, vec![0]);
    assert_eq!(load_backend.activated, vec![1, 2]);
    assert_eq!(load_backend.alphas, vec![(1, 20, 1.0), (2, 30, 1.0)]);
    assert!(loaded.active);
    assert_eq!(loaded.num_active, 2);
    assert_eq!(loaded.spawn_timer, 77);
    assert!(!loaded.elements[0].active);
    let r1 = &loaded.elements[1];
    assert!(r1.active);
    assert_eq!(r1.dead, elem1.dead);
    assert_eq!(r1.pos, elem1.pos);
    assert_eq!(r1.dir, elem1.dir);
    assert_eq!(r1.velocity, elem1.velocity);
    assert_eq!(r1.anim_pos, elem1.anim_pos);
    assert_eq!(r1.visible, elem1.visible);
    assert_eq!(r1.dist, elem1.dist);
    assert_eq!(r1.keep_alive, elem1.keep_alive);
    assert_eq!(r1.node, elem1.node);
    assert_eq!(r1.target, elem1.target);
    assert_eq!(r1.node_width, elem1.node_width);
    assert_eq!(r1.prev_node, elem1.prev_node);
    assert_eq!(r1.way, elem1.way);
    assert_eq!(r1.way_dir, elem1.way_dir);
    assert_eq!(r1.num_way, elem1.num_way);
    assert_eq!(r1.alpha, 1.0);
    assert_eq!(r1.alpha_dir, elem1.alpha_dir);
    assert_eq!(r1.energy, elem1.energy);
    assert_eq!(r1.anim, 0);
    assert_eq!(r1.anim_next, TRAFFIC_ANIM_RUN1);
    assert_eq!(r1.anim_after, elem1.anim_after);
    assert_eq!(r1.anim_once, elem1.anim_once);
    assert_eq!(r1.anim_after_once, elem1.anim_after_once);
    assert_eq!(r1.anim_time, elem1.anim_time);
    assert_eq!(r1.ground_timer, elem1.ground_timer);
    assert_eq!(r1.wait_time, elem1.wait_time);
    assert_eq!(r1.line_walk, elem1.line_walk);
    assert_eq!(r1.unknown_198, elem1.unknown_198);
    assert_eq!(r1.running, elem1.running);
    assert_eq!(r1.turning, elem1.turning);
    assert_eq!(r1.fleeing, elem1.fleeing);
    assert_eq!(r1.panic_time, elem1.panic_time);
    assert_eq!(r1.mega_panic, elem1.mega_panic);
    assert_eq!(r1.made_human, elem1.made_human);
    assert_eq!(r1.web_flags, TRAFFIC_WEBF_PEDESTRIAN);
    assert_eq!(r1.car, Some(42));
    // Element 2's non-car GUID 1099 was filtered out to None.
    assert_eq!(loaded.elements[2].car, None);

    // Guard tests: bad version, truncated buffer, overflow count, out-of-bounds index.
    let mut bad_ver = buf.clone();
    bad_ver[4] = 99;
    let mut cur = 0;
    assert!(!traffic_generator_save_game_load(
        &mut loaded,
        &bad_ver,
        &mut cur,
        &mut load_backend
    ));
    assert_eq!(cur, 4);

    let mut cur = 0;
    assert!(!traffic_generator_save_game_load(
        &mut loaded,
        &buf[..buf.len() - 1],
        &mut cur,
        &mut load_backend
    ));

    let mut huge_count = buf.clone();
    huge_count[6..10].copy_from_slice(&i32::MAX.to_le_bytes());
    let mut cur = 0;
    assert!(!traffic_generator_save_game_load(
        &mut loaded,
        &huge_count,
        &mut cur,
        &mut load_backend
    ));

    let mut oob_idx = buf.clone();
    oob_idx[14..16].copy_from_slice(&999u16.to_le_bytes());
    let mut cur = 0;
    assert!(!traffic_generator_save_game_load(
        &mut loaded,
        &oob_idx,
        &mut cur,
        &mut load_backend
    ));

    // Save guard: mismatched num_active leaves output untouched.
    let mut mismatched = state.clone();
    mismatched.num_active = 1;
    let mut scratch = vec![0xaa];
    assert!(!traffic_generator_save_game_save(
        &mismatched,
        &mut scratch,
        &mut save_backend
    ));
    assert_eq!(scratch, vec![0xaa]);
}

#[test]
fn rva_4e7f0_traffic_generator_game_done_destroys_models_and_restores_max_active() {
    // C_traffic_generator::GameDone GAME RVA 0x4e7f0 (VA 0x44e7f0).
    assert_eq!(TRAFFIC_GENERATOR_GAME_DONE_ENTRY, 0x44e7f0);
    struct MockGenDone {
        log: Vec<String>,
    }
    impl TrafficGeneratorGameDoneBackend for MockGenDone {
        fn elem_destroy_model(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
            self.log.push(format!("destroy:{index}"));
        }
        fn actor_game_done(&mut self) {
            self.log.push("actor_game_done".into());
        }
    }
    let mut state = TrafficGeneratorState {
        num_elements: 3,
        num_active: 2,
        max_active: 4,
        max_active_orig: 12,
        elements: vec![
            TrafficElementRecord::default(),
            TrafficElementRecord::default(),
            TrafficElementRecord::default(),
        ],
        ..Default::default()
    };
    let mut backend = MockGenDone { log: Vec::new() };
    traffic_generator_game_done(&mut state, &mut backend);
    assert_eq!(
        backend.log,
        vec!["destroy:0", "destroy:1", "destroy:2", "actor_game_done"]
    );
    assert!(state.elements.is_empty());
    assert_eq!(state.num_elements, 0);
    assert_eq!(state.num_active, 0);
    assert_eq!(state.max_active, 12);
}

#[test]
fn rva_4edb0_traffic_generator_ai_runs_first_frame_and_round_robin_spawns() {
    // C_traffic_generator::AI GAME RVA 0x4edb0 (VA 0x44edb0).
    assert_eq!(TRAFFIC_GENERATOR_AI_ENTRY, 0x44edb0);
    struct MockAi {
        allow: Vec<bool>,
        activated: Vec<(usize, bool)>,
        states: Vec<i32>,
    }
    impl TrafficGeneratorAiBackend for MockAi {
        fn elem_activate(
            &mut self,
            index: usize,
            _elem: &mut TrafficElementRecord,
            forced: bool,
            _activate_min: f32,
            _activate_max: f32,
        ) -> bool {
            self.activated.push((index, forced));
            self.allow.get(index).copied().unwrap_or(true)
        }
        fn set_act_state(&mut self, state: i32) {
            self.states.push(state);
        }
    }

    let mut state = TrafficGeneratorState {
        active: true,
        num_active: 0,
        num_elements: 4,
        max_active: 3,
        police_last: 1,
        next_try: 2,
        elements: vec![
            TrafficElementRecord {
                frame: Some(1),
                model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
                ..Default::default()
            },
            TrafficElementRecord {
                frame: Some(2),
                made_human: true,
                ..Default::default()
            },
            TrafficElementRecord {
                frame: Some(3),
                model_type: [0, 0, TRAFFIC_KIND_POLICE_D],
                ..Default::default()
            },
            TrafficElementRecord {
                frame: Some(4),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut globals = TrafficGeneratorGlobals {
        all_visible: false,
        first_frame: true,
        t_scream: 100,
    };
    let mut backend = MockAi {
        allow: vec![true, true, true, true],
        activated: Vec::new(),
        states: Vec::new(),
    };

    // Hidden: immediate no-op (even t_scream untouched).
    traffic_generator_ai(&mut state, &mut globals, 50, &mut backend);
    assert!(globals.first_frame);
    assert_eq!(globals.t_scream, 100);
    assert!(backend.activated.is_empty());

    // Visible first_frame: activates index 0 (police <= police_last=1) and 3 (civil);
    // skips index 1 (made_human) and index 2 (police > police_last=1).
    globals.all_visible = true;
    traffic_generator_ai(&mut state, &mut globals, 40, &mut backend);
    assert!(!globals.first_frame);
    assert_eq!(backend.activated, vec![(0, true), (3, true)]);
    assert_eq!(state.num_active, 2);
    assert_eq!(globals.t_scream, 60);

    // Steady-state: below 113 ms only accumulates spawn_timer.
    backend.activated.clear();
    state.elements[3].active = false;
    state.num_active = 1;
    traffic_generator_ai(&mut state, &mut globals, 100, &mut backend);
    assert_eq!(state.spawn_timer, 100);
    assert!(backend.activated.is_empty());

    // Reaching >= 113 ms resets spawn_timer and scans round-robin from next_try=2 -> activates 3.
    traffic_generator_ai(&mut state, &mut globals, 13, &mut backend);
    assert_eq!(state.spawn_timer, 0);
    assert_eq!(backend.activated, vec![(3, false)]);
    assert_eq!(state.next_try, 3);
    assert_eq!(state.num_active, 2);

    // Inactive with zero active elements switches actor state to ACTSTATE_INACTIVE.
    state.active = false;
    state.num_active = 0;
    traffic_generator_ai(&mut state, &mut globals, 16, &mut backend);
    assert_eq!(state.act_state, ACTOR_STATE_INACTIVE);
    assert_eq!(backend.states, vec![ACTOR_STATE_INACTIVE]);
}

#[test]
fn rva_4c690_don_ocas_game_init_sets_not_saved_after_base_init() {
    // C_don_ocas::GameInit GAME RVA 0x4c690 (VA 0x44c690).
    assert_eq!(DON_OCAS_GAME_INIT_ENTRY, 0x44c690);
    struct MockInit {
        calls: usize,
    }
    impl DonOcasGameInitBackend for MockInit {
        fn actor_game_init(&mut self) {
            self.calls += 1;
        }
    }
    let mut state = DonOcasState::default();
    assert_eq!(state.actor_type, ACTOR_TYPE_DON_OCAS);
    assert!(!state.not_saved);
    let mut backend = MockInit { calls: 0 };
    don_ocas_game_init(&mut state, &mut backend);
    assert_eq!(backend.calls, 1);
    assert!(state.game_init_called);
    assert!(state.not_saved);
}

#[test]
fn rva_4c6a0_don_ocas_is_possible_coll_sweeps_pedestrian_spheres() {
    // C_don_ocas::IsPossibleColl GAME RVA 0x4c6a0 (VA 0x44c6a0).
    assert_eq!(DON_OCAS_IS_POSSIBLE_COLL_ENTRY, 0x44c6a0);
    // Pedestrian at (10, 0, 0) standing still (default track=-1, dir=(0,0,1) -> d=(0,0,0.1)),
    // mover at (0, 0.7, 0) moving along +x at speed 10.
    let elements = [
        // Skipped: dead
        TrafficElementRecord {
            active: true,
            dead: true,
            frame: Some(1),
            pos: [0.0, 0.0, 0.0],
            ..Default::default()
        },
        // Skipped: hit_wait
        TrafficElementRecord {
            active: true,
            hit_wait: true,
            frame: Some(2),
            pos: [0.0, 0.0, 0.0],
            ..Default::default()
        },
        // Active walker at (10, 0, 0) walking toward mover (-x) at speed 7.
        TrafficElementRecord {
            active: true,
            frame: Some(3),
            pos: [10.0, 0.0, 0.0],
            dir: [-1.0, 0.0, 0.0],
            anim: TRAFFIC_ANIM_WALK1,
            ..Default::default()
        },
    ];
    // Combined radius r = 0.8 + 1.2 = 2.0. Relative velocity b = (-7 - 10, 0, 0) = (-17, 0, 0).
    // Contact when distance along x drops from 10 to 2 => t = 8 / 17.
    let mut dist = -1.0f32;
    let hit =
        don_ocas_is_possible_coll(&elements, [0.0, 0.7, 0.0], [10.0, 0.0, 0.0], 0.8, &mut dist);
    assert!(hit);
    assert!((dist - (8.0 / 17.0)).abs() < 1e-5, "dist={dist}");

    // Already overlapping sphere returns t = 0.0 when dist < 0.0.
    let overlap = [TrafficElementRecord {
        active: true,
        frame: Some(4),
        pos: [0.5, 0.0, 0.0],
        anim: TRAFFIC_ANIM_RUN1,
        dir: [1.0, 0.0, 0.0],
        ..Default::default()
    }];
    let mut overlap_dist = -1.0f32;
    assert!(don_ocas_is_possible_coll(
        &overlap,
        [0.0, 0.7, 0.0],
        [1.0, 0.0, 0.0],
        0.5,
        &mut overlap_dist,
    ));
    assert_eq!(overlap_dist, 0.0);

    // Moving away misses (negative t).
    let mut miss_dist = -1.0f32;
    assert!(!don_ocas_is_possible_coll(
        &elements,
        [0.0, 0.7, 0.0],
        [-30.0, 0.0, 0.0],
        0.8,
        &mut miss_dist,
    ));
    assert_eq!(miss_dist, -1.0);
}

#[test]
fn rva_4ca50_don_ocas_collision_handles_hit_sound_police_and_far_deactivate() {
    // C_don_ocas::Collision GAME RVA 0x4ca50 (VA 0x44ca50).
    assert_eq!(DON_OCAS_COLLISION_ENTRY, 0x44ca50);
    struct MockColl {
        police_active: bool,
        sound_frame: Option<FrameId>,
        kill_on_hit: bool,
        log: Vec<String>,
    }
    impl DonOcasCollisionBackend for MockColl {
        fn end_mavani_na_taxi(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
            self.log.push(format!("end_wave:{index}"));
        }
        fn police_assault_officer(&mut self, offender: Option<ActorId>) {
            self.log.push(format!("assault:{offender:?}"));
        }
        fn elem_hit(
            &mut self,
            index: usize,
            elem: &mut TrafficElementRecord,
            hit_type: i32,
            _hit_dir: [f32; 3],
            part: u32,
            attacker: Option<ActorId>,
            damage: f32,
        ) {
            if self.kill_on_hit {
                elem.energy = 0.0;
            }
            self.log.push(format!(
                "hit:{index}:{hit_type}:{part}:{attacker:?}:{damage:.1}"
            ));
        }
        fn create_sound_frame(&mut self) -> Option<FrameId> {
            self.sound_frame
        }
        fn play_run_over_sound(&mut self, sound: FrameId, pos: [f32; 3], sound_id: u32) {
            self.log.push(format!(
                "sound:{sound}:{sound_id:#x}:{:.1},{:.1},{:.1}",
                pos[0], pos[1], pos[2]
            ));
        }
        fn police_is_active(&self) -> bool {
            self.police_active
        }
        fn police_next_na_sracky_soudruh(&mut self, offender: Option<ActorId>) {
            self.log.push(format!("homicide:{offender:?}"));
        }
        fn elem_deactivate(&mut self, index: usize, elem: &mut TrafficElementRecord) {
            elem.active = false;
            self.log.push(format!("deactivate:{index}"));
        }
    }

    let mut elements = vec![
        TrafficElementRecord {
            active: true,
            frame: Some(50),
            visible: true,
            waving: true,
            pos: [3.0, 1.0, 4.0],
            energy: 50.0,
            model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
            ..Default::default()
        },
        TrafficElementRecord {
            active: true,
            frame: Some(60),
            visible: false,
            frame_world_pos: [100.0, 0.0, 0.0],
            ..Default::default()
        },
    ];

    // Missing frame returns false.
    let mut backend = MockColl {
        police_active: true,
        sound_frame: Some(77),
        kill_on_hit: true,
        log: Vec::new(),
    };
    assert!(!don_ocas_collision(
        &mut elements,
        None,
        [10.0, 0.0, 0.0],
        999,
        [0.0; 3],
        &mut backend,
    ));
    assert!(backend.log.is_empty());

    // Visible police pedestrian hit by a car at speed 10 (sq=100 > 25, damage=42.0).
    let car_collider = DonOcasCollider {
        actor: 5,
        actor_type: ACTOR_TYPE_CAR,
        car_driver_owner: Some(1),
    };
    assert!(don_ocas_collision(
        &mut elements,
        Some(car_collider),
        [10.0, 0.0, 0.0],
        50,
        [0.0; 3],
        &mut backend,
    ));
    assert!(!elements[0].waving);
    assert_eq!(
        backend.log,
        vec![
            "end_wave:0",
            "assault:Some(1)",
            "hit:0:5:5:Some(5):42.0",
            "sound:77:0xb8:3.0,2.0,4.0",
            "homicide:Some(1)",
        ]
    );

    // Invisible pedestrian >= 20m from camera deactivates instead of taking a hit.
    backend.log.clear();
    assert!(don_ocas_collision(
        &mut elements,
        None,
        [10.0, 0.0, 0.0],
        60,
        [0.0; 3],
        &mut backend,
    ));
    assert!(!elements[1].active);
    assert_eq!(backend.log, vec!["end_wave:1", "deactivate:1"]);
}

#[test]
fn score_on_working_name_tracks_hud_switch() {
    // C_game::score_on flag (game.h:522); no outline getter.
    let mut state = ScoreState {
        score: 7,
        score_on: false,
    };
    assert!(!state.is_score_on());
    struct BonusLog {
        counts: Vec<i32>,
    }
    impl HudBonusBackend for BonusLog {
        fn bonus_set_count(&mut self, count: i32) {
            self.counts.push(count);
        }
    }
    let mut hud = BonusLog { counts: Vec::new() };
    score_set_on(&mut state, true, &mut hud);
    assert!(state.is_score_on());
    assert_eq!(hud.counts, vec![7]);
    score_set_on(&mut state, false, &mut hud);
    assert!(!state.is_score_on());
    assert_eq!(hud.counts, vec![7, 0x7fffffff]);
}

#[test]
fn game_failed_working_name_tracks_failure_latch() {
    // C_game::game_failed flag (game.h:404); no outline accessor.
    let mut state = GameInlineState::default();
    assert!(!state.is_game_failed());
    state.set_game_failed(true);
    assert!(state.is_game_failed());
    state.set_game_failed(false);
    assert!(!state.is_game_failed());
}

#[test]
fn inventory_stack_push_and_pop_rva_1b1e10_1b20b0_round_trip_and_clear_on_first_push() {
    assert_eq!(INVENTORY_STACK_PUSH_ENTRY, 0x5b1e10);
    assert_eq!(INVENTORY_STACK_POP_ENTRY, 0x5b20b0);
    #[derive(Default)]
    struct FakeInvBackend {
        invs: std::collections::BTreeMap<ActorId, InventorySnapshot>,
        player: Option<ActorId>,
        in_car: bool,
        car_calls: Vec<(ActorId, bool)>,
    }
    impl InventoryStackBackend<InventorySnapshot> for FakeInvBackend {
        fn clone_inventory(&self, human: ActorId) -> InventorySnapshot {
            self.invs
                .get(&human)
                .cloned()
                .unwrap_or(InventorySnapshot { marker: 0 })
        }
        fn set_inventory(&mut self, human: ActorId, inventory: InventorySnapshot) {
            self.invs.insert(human, inventory);
        }
        fn get_player(&self) -> Option<ActorId> {
            self.player
        }
        fn is_human_in_car_seat(&self, _human: ActorId) -> bool {
            self.in_car
        }
        fn set_inventory_in_car(&mut self, human: ActorId, in_car: bool) {
            self.car_calls.push((human, in_car));
        }
    }
    let mut stacks = InterMissionStacks {
        stacks_clear: true,
        inventory_stack: vec![InventorySnapshot { marker: 999 }],
        float_stack: vec![1.0],
        character_stack: vec![2.0],
    };
    let mut backend = FakeInvBackend {
        player: Some(7),
        in_car: true,
        ..FakeInvBackend::default()
    };
    backend.invs.insert(7, InventorySnapshot { marker: 42 });
    assert!(!inventory_stack_push(&mut stacks, None, &backend));
    assert!(stacks.stacks_clear); // None did not trigger clear
    assert!(inventory_stack_push(&mut stacks, Some(7), &backend));
    assert!(!stacks.stacks_clear);
    assert!(stacks.float_stack.is_empty());
    assert!(stacks.character_stack.is_empty());
    assert_eq!(
        stacks.inventory_stack,
        vec![InventorySnapshot { marker: 42 }]
    );

    backend.invs.insert(7, InventorySnapshot { marker: 0 });
    assert!(inventory_stack_pop(&mut stacks, Some(7), &mut backend));
    assert_eq!(
        backend.invs.get(&7),
        Some(&InventorySnapshot { marker: 42 })
    );
    assert_eq!(backend.car_calls, vec![(7, true)]);
    assert!(!inventory_stack_pop(&mut stacks, Some(7), &mut backend));
}

#[test]
fn float_stack_push_and_pop_rva_1b2350_1b2530_lifo_and_empty_noop() {
    assert_eq!(FLOAT_STACK_PUSH_ENTRY, 0x5b2350);
    assert_eq!(FLOAT_STACK_POP_ENTRY, 0x5b2530);
    let mut stacks: InterMissionStacks = InterMissionStacks {
        stacks_clear: true,
        float_stack: vec![99.0],
        ..InterMissionStacks::default()
    };
    float_stack_push(&mut stacks, 1.5);
    float_stack_push(&mut stacks, 2.5);
    assert!(!stacks.stacks_clear);
    let mut value = -1.0f32;
    assert!(float_stack_pop(&mut stacks, &mut value));
    assert_eq!(value, 2.5);
    assert!(float_stack_pop(&mut stacks, &mut value));
    assert_eq!(value, 1.5);
    assert!(!float_stack_pop(&mut stacks, &mut value));
    assert_eq!(value, 1.5);
}

#[test]
fn character_stack_push_and_pop_rva_1b25c0_1b2740_restores_energies_and_updates_hud() {
    assert_eq!(CHARACTER_STACK_PUSH_ENTRY, 0x5b25c0);
    assert_eq!(CHARACTER_STACK_POP_ENTRY, 0x5b2740);
    struct FakeCharBackend {
        props: [f32; NUM_HUMAN_PROPERTIES],
        max_energy: f32,
        dead: bool,
        forced_deaths: Vec<ActorId>,
        player_lives: Vec<u32>,
        wingman_lives: Vec<(i32, i32)>,
    }
    impl CharacterStackBackend for FakeCharBackend {
        fn get_property(&self, _human: ActorId, property: usize) -> f32 {
            self.props[property]
        }
        fn set_property(&mut self, _human: ActorId, property: usize, value: f32) {
            self.props[property] = value;
        }
        fn get_max_property(&self, _human: ActorId, _property: usize) -> f32 {
            self.max_energy
        }
        fn is_dead(&self, _human: ActorId) -> bool {
            self.dead
        }
        fn intern_force_death(&mut self, human: ActorId) {
            self.dead = true;
            self.forced_deaths.push(human);
        }
        fn get_player(&self) -> Option<ActorId> {
            Some(7)
        }
        fn get_wingman(&self, _human: ActorId) -> i32 {
            1
        }
        fn player_set_lives(&mut self, lives: u32) {
            self.player_lives.push(lives);
        }
        fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32) {
            self.wingman_lives.push((wingman, lives));
        }
    }
    let mut backend = FakeCharBackend {
        props: [
            10.0, 50.0, 20.0, 30.0, 40.0, 60.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 11.0,
        ],
        max_energy: 100.0,
        dead: false,
        forced_deaths: Vec::new(),
        player_lives: Vec::new(),
        wingman_lives: Vec::new(),
    };
    let mut stacks: InterMissionStacks = InterMissionStacks::default();
    assert!(character_stack_push(&mut stacks, Some(7), &backend));
    assert_eq!(stacks.character_stack.len(), 16);

    // Mutate every property; pop must restore ONLY the 5 energy properties.
    backend.props = [999.0; NUM_HUMAN_PROPERTIES];
    assert!(character_stack_pop(&mut stacks, Some(7), &mut backend));
    assert!(stacks.character_stack.is_empty());
    assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY], 50.0);
    assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_HAND_L], 20.0);
    assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_HAND_R], 30.0);
    assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_LEG_L], 40.0);
    assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_LEG_R], 60.0);
    assert_eq!(backend.props[HUMAN_PROPERTY_STRENGTH], 999.0);
    assert_eq!(backend.player_lives, vec![50]);
    assert_eq!(backend.wingman_lives, vec![(1, 50)]);
    assert!(backend.forced_deaths.is_empty());

    // Energy < 0.01 triggers _intern_ForceDeath.
    backend.props[HUMAN_PROPERTY_ENERGY] = 0.005;
    assert!(character_stack_push(&mut stacks, Some(7), &backend));
    assert!(character_stack_pop(&mut stacks, Some(7), &mut backend));
    assert_eq!(backend.forced_deaths, vec![7]);
}

#[test]
fn lightness_tick_rva_1b57e0_measures_and_interpolates_towards_target() {
    assert_eq!(LIGHTNESS_TICK_ENTRY, 0x5b57e0);
    #[derive(Default)]
    struct FakeLight {
        on_events: Vec<(FrameId, bool)>,
        measured_pos: Option<[f32; 3]>,
        measured_sector: Option<FrameId>,
        set_frame: Vec<(FrameId, f32)>,
        set_subtree: Vec<(FrameId, f32)>,
    }
    impl LightnessTickBackend for FakeLight {
        fn camera_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 0.0]
        }
        fn frame_world_pos(&self, frame: FrameId) -> [f32; 3] {
            match frame {
                10 => [5.0, 0.0, 0.0],
                20 => [10.0, 1.0, 0.0],
                _ => [0.0; 3],
            }
        }
        fn actor_frame(&self, _actor: ActorId) -> Option<FrameId> {
            Some(20)
        }
        fn actor_is_rendered(&self, _actor: ActorId) -> bool {
            true
        }
        fn actor_act_state(&self, _actor: ActorId) -> i32 {
            ACTOR_STATE_ACTIVE
        }
        fn frame_is_sector(&self, frame: FrameId) -> bool {
            frame == 99
        }
        fn frame_parent(&self, frame: FrameId) -> Option<FrameId> {
            if frame == 20 {
                Some(99)
            } else {
                None
            }
        }
        fn frame_is_on(&self, _frame: FrameId) -> bool {
            true
        }
        fn frame_set_on(&mut self, frame: FrameId, on: bool) {
            self.on_events.push((frame, on));
        }
        fn scene_get_lightness(
            &mut self,
            pos: [f32; 3],
            sector: Option<FrameId>,
            flags: u32,
            _exclude_frame: FrameId,
        ) -> f32 {
            assert_eq!(flags, I3D_LIGHTNESS_TESTCOL);
            self.measured_pos = Some(pos);
            self.measured_sector = sector;
            0.2
        }
        fn set_frame_lightness(&mut self, frame: FrameId, lightness: f32) {
            self.set_frame.push((frame, lightness));
        }
        fn set_subtree_lightness(&mut self, frame: FrameId, lightness: f32) {
            self.set_subtree.push((frame, lightness));
        }
    }
    let mut entries = vec![
        LightnessTickItem {
            actor: Some(1),
            frame: 10,
            flags: 0,
            pos: [0.0, 2.0, 0.0],
            lightness: 1.0,
            target: 1.0,
            time: 0,
        },
        LightnessTickItem {
            actor: Some(2),
            frame: 11,
            flags: LIGHTNESSF_SUBTREE,
            pos: [0.0; 3],
            lightness: 0.5,
            target: 1.0,
            time: 0,
        },
    ];
    let mut next = 0usize;
    let mut backend = FakeLight::default();
    lightness_tick(&mut entries, &mut next, 300, 100, &mut backend);
    assert_eq!(next, 1);
    assert_eq!(backend.measured_pos, Some([10.0, 3.0, 0.0]));
    assert_eq!(backend.measured_sector, Some(99));
    assert_eq!(backend.on_events, vec![(20, false), (20, true)]);
    // Step = 100 * 0.004 = 0.4: entry 0 moves 1.0 -> 0.6; entry 1 moves 0.5 -> 0.9.
    assert!((entries[0].lightness - 0.6).abs() < 1e-5);
    assert!((entries[1].lightness - 0.9).abs() < 1e-5);
    assert_eq!(backend.set_frame.len(), 1);
    assert_eq!(backend.set_subtree.len(), 1);
}

#[test]
fn add_frame_placement_rva_1b0300_records_once_and_skips_actor_frames() {
    assert_eq!(ADD_FRAME_PLACEMENT_ENTRY, 0x5b0300);
    struct FakePlacement;
    impl FramePlacementBackend for FakePlacement {
        fn frame_has_actor(&self, frame: FrameId) -> bool {
            frame == 50
        }
        fn get_parent(&self, _frame: FrameId) -> Option<FrameId> {
            Some(1)
        }
        fn get_pos(&self, _frame: FrameId) -> [f32; 3] {
            [1.0, 2.0, 3.0]
        }
        fn get_rot(&self, _frame: FrameId) -> [f32; 4] {
            [1.0, 0.0, 0.0, 0.0]
        }
        fn get_scale(&self, _frame: FrameId) -> [f32; 3] {
            [2.0, 2.0, 2.0]
        }
        fn is_on(&self, _frame: FrameId) -> bool {
            true
        }
    }
    let mut list = Vec::new();
    assert!(!add_frame_placement(&mut list, None, &FakePlacement));
    assert!(!add_frame_placement(&mut list, Some(50), &FakePlacement));
    assert!(add_frame_placement(&mut list, Some(9), &FakePlacement));
    assert!(!add_frame_placement(&mut list, Some(9), &FakePlacement));
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].frame, 9);
    assert_eq!(list[0].parent, Some(1));
    assert_eq!(list[0].pos, [1.0, 2.0, 3.0]);
}

#[test]
fn death_actor_add_and_process_rva_1b4560_1b4720_dedupe_and_force_death() {
    assert_eq!(DEATH_ACTOR_ADD_ENTRY, 0x5b4560);
    assert_eq!(DEATH_ACTOR_PROCESS_ENTRY, 0x5b4720);
    #[derive(Default)]
    struct KillLog(Vec<ActorId>);
    impl DeathActorProcessBackend for KillLog {
        fn actor_type(&self, actor: ActorId) -> u32 {
            match actor {
                7 => ACTOR_TYPE_PLAYER,
                8 => ACTOR_TYPE_CAR,
                _ => ACTOR_TYPE_ENTITY,
            }
        }
        fn intern_force_death(&mut self, actor: ActorId) {
            self.0.push(actor);
        }
    }
    let mut death_actors = Vec::new();
    assert!(death_actor_add(&mut death_actors, 7));
    assert!(!death_actor_add(&mut death_actors, 7));
    assert!(death_actor_add(&mut death_actors, 8));
    assert!(death_actor_add(&mut death_actors, 9));
    let mut log = KillLog::default();
    assert_eq!(death_actor_process(&mut death_actors, &mut log), 2);
    assert!(death_actors.is_empty());
    assert_eq!(log.0, vec![9, 7]);
}

#[test]
fn get_actor_from_guid_rva_1b4790_returns_last_match_or_none() {
    let actors = [
        ActorGuidEntry {
            actor: 1,
            number: 0x1234,
        },
        ActorGuidEntry {
            actor: 2,
            number: 0x5678,
        },
        ActorGuidEntry {
            actor: 3,
            number: 0x1234,
        },
    ];
    assert_eq!(get_actor_from_guid(&actors, 0x1234), Some(3));
    assert_eq!(get_actor_from_guid(&actors, 0x5678), Some(2));
    assert_eq!(get_actor_from_guid(&actors, 0x9999), None);
}

#[test]
fn intern_temp_act_add_rva_1a7b70_routes_by_state_and_deduplicates() {
    assert_eq!(INTERN_TEMP_ACT_ADD_ENTRY, 0x5a7b70);
    let (mut temp, mut active, mut inactive) = (Vec::new(), Vec::new(), Vec::new());
    assert!(intern_temp_act_add(
        &mut temp,
        &mut active,
        &mut inactive,
        7,
        ACTOR_STATE_ACTIVE
    ));
    assert!(!intern_temp_act_add(
        &mut temp,
        &mut active,
        &mut inactive,
        7,
        ACTOR_STATE_ACTIVE
    ));
    assert!(intern_temp_act_add(
        &mut temp,
        &mut active,
        &mut inactive,
        8,
        ACTOR_STATE_INACTIVE
    ));
    assert!(intern_temp_act_add(
        &mut temp,
        &mut active,
        &mut inactive,
        9,
        ACTOR_STATE_NONE
    ));
    assert_eq!(temp, vec![7, 8, 9]);
    assert_eq!(active, vec![7]);
    assert_eq!(inactive, vec![8]);
}

#[test]
fn game_ctor_rva_1472f0_matches_initializer_list() {
    // C_game() GAME RVA 0x1472f0 (VA 0x5472f0, game.h:560-569).
    let state = GameCtorState::new();
    assert!(!state.initialized());
    assert_eq!(state.unknown_2eb0(), 0);
    assert_eq!(state.unknown_2eb8(), 0);
    assert_eq!(state.unknown_2ebc(), 0);
    assert_eq!(state.unknown_2ec0(), 0);
    assert!(!state.unknown_2ec4());
    assert_eq!(GameCtorState::default(), state);
}

#[test]
fn rva_1a77c0_add_temporary_actor_inits_and_routes_by_state() {
    // C_game::AddTemporaryActor GAME RVA 0x1a77c0 (VA 0x5a77c0).
    assert_eq!(ADD_TEMPORARY_ACTOR_ENTRY, 0x5a77c0);
    #[derive(Default)]
    struct FakeTemp {
        inited: Vec<ActorId>,
    }
    impl AddTemporaryActorBackend for FakeTemp {
        fn game_init(&mut self, actor: ActorId) {
            self.inited.push(actor);
        }
        fn get_act_state(&self, actor: ActorId) -> i32 {
            if actor == 7 {
                ACTOR_STATE_ACTIVE
            } else {
                ACTOR_STATE_INACTIVE
            }
        }
    }
    let (mut temp, mut active, mut inactive) = (Vec::new(), Vec::new(), Vec::new());
    let mut backend = FakeTemp::default();
    assert!(add_temporary_actor(
        &mut temp,
        &mut active,
        &mut inactive,
        7,
        &mut backend
    ));
    assert!(!add_temporary_actor(
        &mut temp,
        &mut active,
        &mut inactive,
        7,
        &mut backend
    ));
    assert!(add_temporary_actor(
        &mut temp,
        &mut active,
        &mut inactive,
        8,
        &mut backend
    ));
    assert_eq!(backend.inited, vec![7, 8]);
    assert_eq!(active, vec![7]);
    assert_eq!(inactive, vec![8]);
    assert_eq!(temp, vec![7, 8]);
}

#[test]
fn rva_1a7ec0_remove_temporary_actor_private_invalidates_ends_and_releases() {
    // C_game::_RemoveTemporaryActor GAME RVA 0x1a7ec0 (VA 0x5a7ec0).
    assert_eq!(REMOVE_TEMPORARY_ACTOR_PRIVATE_ENTRY, 0x5a7ec0);
    #[derive(Default)]
    struct Log(Vec<(&'static str, ActorId)>);
    impl RemoveTemporaryActorBackend for Log {
        fn invalidate_actor(&mut self, actor: ActorId, keep_regs: bool) {
            assert!(!keep_regs);
            self.0.push(("invalidate", actor));
        }
        fn game_done(&mut self, actor: ActorId) {
            self.0.push(("done", actor));
        }
        fn release(&mut self, actor: ActorId) {
            self.0.push(("release", actor));
        }
    }
    let mut temp = vec![5, 7, 9];
    let mut log = Log::default();
    assert!(!remove_temporary_actor_private(&mut temp, 99, &mut log));
    assert!(remove_temporary_actor_private(&mut temp, 7, &mut log));
    assert_eq!(temp, vec![5, 9]);
    assert_eq!(log.0, vec![("invalidate", 7), ("done", 7), ("release", 7)]);
}

#[test]
fn rva_1a84a0_new_shoot_handles_whiz_shotgun_scatter_and_glass_hit() {
    // C_game::NewShoot GAME RVA 0x1a84a0 (VA 0x5a84a0).
    assert_eq!(NEW_SHOOT_ENTRY, 0x5a84a0);
    #[derive(Default)]
    struct FakeShoot {
        particles: Vec<i32>,
        emits: usize,
        panics: usize,
        whiz_pos: Vec<[f32; 3]>,
    }
    impl NewShootBackend for FakeShoot {
        fn game_sounds_option(&self) -> i32 {
            OPTION_HIGH
        }
        fn particles_option(&self) -> i32 {
            OPTION_HIGH
        }
        fn camera_world_pos(&self) -> [f32; 3] {
            [20.0, 2.0, 0.0]
        }
        fn sound_is_playing(&self, _sound: FrameId, _flag: bool) -> bool {
            false
        }
        fn sound_set_pos(&mut self, _sound: FrameId, pos: [f32; 3]) {
            self.whiz_pos.push(pos);
        }
        fn sound_update(&mut self, _sound: FrameId) {}
        fn sound_link_to_null(&mut self, _sound: FrameId) {}
        fn scene_set_frame_sector(&mut self, _frame: FrameId) {}
        fn rnd_unit(&mut self) -> f32 {
            0.5
        }
        fn test_line_h_static(
            &mut self,
            _pos: [f32; 3],
            _dir: [f32; 3],
            flags: u32,
        ) -> Option<StaticLineHit> {
            assert_eq!(flags, COLF2_SHOT_PASS_HALF | COLF2_SHOT_PASS);
            Some(StaticLineHit {
                coll: 42,
                hit_pos: [10.0, 0.0, 0.0],
                hit_normal: [-1.0, 0.0, 0.0],
                material: MAT_GLASS,
                flags: COLLHF_DYNAMIC,
                frame: Some(77),
            })
        }
        fn material_shot_sound(&self, _material: u8) -> i32 {
            123
        }
        fn create_particle(
            &mut self,
            particle: i32,
            _pos: [f32; 3],
            _dir: [f32; 3],
            _flags: u32,
            _frame: Option<FrameId>,
        ) {
            self.particles.push(particle);
        }
        fn sound_arena_emit(
            &mut self,
            _pos: [f32; 3],
            _radius: f32,
            _volume: f32,
            _kind: i32,
            _actor: Option<ActorId>,
        ) {
            self.emits += 1;
        }
        fn traffic_new_panic(&mut self, _pos: [f32; 3]) {
            self.panics += 1;
        }
    }
    let mut shoots = Vec::new();
    let mut delayed = [
        DelayedSoundSlot {
            sound: Some(501),
            time: -1,
        },
        DelayedSoundSlot::default(),
        DelayedSoundSlot::default(),
    ];
    let mut backend = FakeShoot::default();
    assert!(new_shoot(
        &mut shoots,
        &mut delayed,
        NewShootParams {
            actor: Some(1),
            pos: [0.0, 0.0, 0.0],
            dir: [50.0, 0.0, 0.0],
            power: 12.0,
            particle: 5,
            frame: Some(9),
            count: 4,
        },
        &mut backend,
    ));
    assert_eq!(shoots.len(), 4);
    assert_eq!(shoots[0].power, 3.0);
    assert_eq!(shoots[0].frame, Some(77));
    assert_eq!(shoots[0].sound, 123);
    assert_eq!(delayed[0].time, (20.0f32 * 3.3333f32) as i32);
    assert_eq!(backend.particles, vec![5]);
    assert_eq!(backend.emits, 1);
    assert_eq!(backend.panics, 1);
}

#[test]
fn rva_1aae10_new_explosion_damages_actors_breaks_glass_and_spawns_effects() {
    // C_game::NewExplosion GAME RVA 0x1aae10 (VA 0x5aae10).
    assert_eq!(NEW_EXPLOSION_ENTRY, 0x5aae10);
    #[derive(Default)]
    struct FakeExplosion {
        hits: Vec<ExplosionActorHit>,
        glass_broken: Vec<FrameId>,
        crashes: Vec<FrameId>,
        particles: Vec<i32>,
        smoke_trails: usize,
        played_sounds: Vec<FrameId>,
        lights: usize,
    }
    impl NewExplosionBackend for FakeExplosion {
        type LocalCollision = u32;

        fn actor_type(&mut self, actor: ActorId) -> u32 {
            if actor == 2 {
                ACTOR_TYPE_TRAFFIC_CAR
            } else {
                ACTOR_TYPE_ENTITY
            }
        }
        fn actor_world_pos(&mut self, _actor: ActorId) -> [f32; 3] {
            [5.0, 0.0, 0.0]
        }
        fn actor_children(&mut self, _actor: ActorId) -> Vec<ExplosionChildView> {
            vec![ExplosionChildView {
                frame_type: FRAME_TYPE_VISUAL,
                world_pos: [5.0, 1.0, 0.0],
            }]
        }
        fn test_line_h_static_blocked(&mut self, _pos: [f32; 3], dir: [f32; 3]) -> bool {
            // Direct line blocked, visual child line clear!
            dir[1] == 0.0
        }
        fn actor_hit(&mut self, hit: ExplosionActorHit) {
            self.hits.push(hit);
        }
        fn traffic_explosion(&mut self, _pos: [f32; 3], _range: f32, _power: f32) {}
        fn find_static_colls_in_locality(
            &mut self,
            _pos: [f32; 3],
            _radius: f32,
            mat_min: u8,
            _mat_max: u8,
        ) -> Vec<u32> {
            if mat_min == MAT_GLASS {
                vec![10]
            } else {
                // Creating crash 11 disables its sibling 12. Do not
                // read the latter's transform after that side effect.
                vec![12, 11]
            }
        }
        fn local_collision_frame(&mut self, coll: u32) -> Option<FrameId> {
            Some(match coll {
                10 => 200,
                11 => 300,
                12 => 400,
                _ => unreachable!(),
            })
        }
        fn local_collision_flags(&mut self, coll: u32) -> u32 {
            if coll == 12 && self.crashes.contains(&300) {
                COLLHF_DISABLED
            } else {
                0
            }
        }
        fn local_frame_position(&mut self, frame: FrameId) -> [f32; 3] {
            assert_ne!(frame, 400);
            [1.0, 0.0, 0.0]
        }
        fn disable_static_coll(&mut self, _coll: u32) {}
        fn break_glass(&mut self, frame: FrameId, _dir: [f32; 3], sound_name: &str, _flag: bool) {
            assert_eq!(sound_name, "lustr1.wav");
            self.glass_broken.push(frame);
        }
        fn create_crash_model(
            &mut self,
            frame: FrameId,
            _pos: [f32; 3],
            _dir: [f32; 3],
            _power: f32,
        ) {
            self.crashes.push(frame);
        }
        fn create_particle(&mut self, particle: i32, _pos: [f32; 3], _dir: [f32; 3], _flags: u32) {
            self.particles.push(particle);
        }
        fn game_effects_option(&self) -> i32 {
            OPTION_HIGH
        }
        fn game_sounds_option(&self) -> i32 {
            OPTION_MEDIUM
        }
        fn rnd_mod(&mut self, _n: i32) -> i32 {
            2
        }
        fn new_smoke_trail(&mut self, _pos: [f32; 3], _min_speed: f32, _max_speed: f32) {
            self.smoke_trails += 1;
        }
        fn create_track_effect_grenade(&mut self, _pos: [f32; 3]) {}
        fn traffic_new_panic(&mut self, _pos: [f32; 3]) {}
        fn create_sound_frame(&mut self) -> Option<FrameId> {
            Some(900)
        }
        fn sound_set_pos(&mut self, _sound: FrameId, _pos: [f32; 3]) {}
        fn sound_update(&mut self, _sound: FrameId) {}
        fn sound_table_construct(&mut self, _sound: FrameId, _sound_id: i32) -> bool {
            true
        }
        fn play_3d_sound(&mut self, sound: FrameId) {
            self.played_sounds.push(sound);
        }
        fn release_sound(&mut self, _sound: FrameId) {}
        fn add_shoot_light(&mut self, _pos: [f32; 3], _range: f32, _time: i32, _flags: u16) {
            self.lights += 1;
        }
    }
    let mut backend = FakeExplosion::default();
    new_explosion(
        &[1, 2],
        &[3],
        NewExplosionParams {
            actor: Some(1),
            pos: [0.0; 3],
            range: 10.0,
            power: 100.0,
            damage: true,
            big: true,
            smoke: true,
            sound: 0x12,
        },
        &mut backend,
    );
    // Actor 1 skipped (self), actor 2 hit directly (traffic), actor 3 hit via child LOS with 0.5 falloff.
    assert_eq!(backend.hits.len(), 2);
    assert_eq!(backend.hits[0].target, 2);
    assert_eq!(backend.hits[0].power, 100.0);
    assert_eq!(backend.hits[1].target, 3);
    assert!((backend.hits[1].power - 50.0).abs() < 1e-4);
    assert_eq!(backend.glass_broken, vec![200]);
    assert_eq!(backend.crashes, vec![300]);
    assert_eq!(backend.particles, vec![PARTICLE_EXPLOSION_BIG]);
    assert_eq!(backend.smoke_trails, 10);
    assert_eq!(backend.played_sounds, vec![900]);
    assert_eq!(backend.lights, 1);
}

#[test]
fn rva_1acc00_stop_3d_sound_fades_or_stops_immediately() {
    // C_game::Stop3DSound GAME RVA 0x1acc00 (VA 0x5acc00).
    assert_eq!(STOP_3D_SOUND_ENTRY, 0x5acc00);
    #[derive(Default)]
    struct SoundLog(Vec<(FrameId, bool, bool)>);
    impl Stop3DSoundBackend for SoundLog {
        fn sound_set_on(&mut self, sound: FrameId, on: bool, immediate: bool) {
            self.0.push((sound, on, immediate));
        }
    }
    let mut sounds = [
        SoundPlayEntry {
            sound: 10,
            number: 3,
            volume: 1.0,
            fade: 0.0,
            fading: false,
            time: 0,
        },
        SoundPlayEntry {
            sound: 20,
            number: 4,
            volume: 1.0,
            fade: 0.0,
            fading: false,
            time: 0,
        },
    ];
    let mut fading = 0;
    let mut log = SoundLog::default();
    assert!(stop_3d_sound(
        &mut sounds,
        &mut fading,
        3,
        true,
        1.5,
        &mut log
    ));
    assert!(sounds[0].fading);
    assert_eq!(sounds[0].fade, -1.5);
    assert_eq!(fading, 1);
    assert!(log.0.is_empty());

    assert!(stop_3d_sound(
        &mut sounds,
        &mut fading,
        4,
        false,
        0.0,
        &mut log
    ));
    assert!(!sounds[1].fading);
    assert_eq!(log.0, vec![(20, false, true)]);
    assert!(!stop_3d_sound(
        &mut sounds,
        &mut fading,
        99,
        false,
        0.0,
        &mut log
    ));
}

#[test]
fn rva_1ad2a0_add_frame_for_shadow_reports_unsupported() {
    // C_game::AddFrameForShadow GAME RVA 0x1ad2a0 (VA 0x5ad2a0): STUB.
    assert_eq!(ADD_FRAME_FOR_SHADOW_ENTRY, 0x5ad2a0);
    assert_eq!(
        add_frame_for_shadow(4, 1, 2, Some(8), "semafor.i3d"),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad2a0 })
    );
    assert_eq!(
        add_frame_for_shadow(4, 1, 2, None, "semafor.i3d"),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad2a0 })
    );
}

#[test]
fn rva_1ad7c0_del_frame_for_shadow_reports_unsupported() {
    // C_game::DelFrameForShadow GAME RVA 0x1ad7c0 (VA 0x5ad7c0): STUB.
    assert_eq!(DEL_FRAME_FOR_SHADOW_ENTRY, 0x5ad7c0);
    assert_eq!(
        del_frame_for_shadow(4, 1),
        Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad7c0 })
    );
}

struct ScriptEventLog {
    fired: Vec<(u32, i32)>,
}

impl ScriptEventBackend for ScriptEventLog {
    fn set_event(&mut self, program: u32, event: i32) {
        self.fired.push((program, event));
    }
}

#[test]
fn rva_1b05d0_del_frame_placement_removes_last_only() {
    // C_game::DelFramePlacement GAME RVA 0x1b05d0 (VA 0x5b05d0).
    let mut list = vec![placement(7), placement(9), placement(7)];
    assert!(del_frame_placement(&mut list, 7));
    assert_eq!(list, vec![placement(7), placement(9)]);
    assert!(del_frame_placement(&mut list, 7));
    assert_eq!(list, vec![placement(9)]);
    assert!(!del_frame_placement(&mut list, 42));
    assert_eq!(list, vec![placement(9)]);
    let mut empty: Vec<FramePlacement> = vec![];
    assert!(!del_frame_placement(&mut empty, 7));
}

#[test]
fn rva_1b0660_timer_timeout_fires_where_staged() {
    // C_game::Timer_TimeOut GAME RVA 0x1b0660 (VA 0x5b0660).
    let mut state = GameInlineState::default();
    let mut backend = ScriptEventLog { fired: vec![] };
    assert!(!state.timer_timeout(&mut backend));
    assert!(backend.fired.is_empty());
    state.set_timeout_event(11, 21);
    assert!(state.timer_timeout(&mut backend));
    assert_eq!(backend.fired, vec![(11, 21)]);
}

#[test]
fn rva_1b0680_pfire_fire_fires_where_staged() {
    // C_game::PFire_Fire GAME RVA 0x1b0680 (VA 0x5b0680).
    let mut state = GameInlineState::default();
    let mut backend = ScriptEventLog { fired: vec![] };
    assert!(!state.pfire_fire(&mut backend));
    state.set_player_fire_event(5, 6);
    assert!(state.pfire_fire(&mut backend));
    assert_eq!(backend.fired, vec![(5, 6)]);
}

#[test]
fn rva_1b06a0_phorn_horn_fires_where_staged() {
    // C_game::PHorn_Horn GAME RVA 0x1b06a0 (VA 0x5b06a0).
    let mut state = GameInlineState::default();
    let mut backend = ScriptEventLog { fired: vec![] };
    assert!(!state.phorn_horn(&mut backend));
    state.set_player_horn_event(7, 8);
    assert!(state.phorn_horn(&mut backend));
    assert_eq!(backend.fired, vec![(7, 8)]);
}

#[test]
fn rva_1b06c0_wfall_player_fires_where_staged() {
    // C_game::WFall_Player GAME RVA 0x1b06c0 (VA 0x5b06c0).
    let mut state = GameInlineState::default();
    let mut backend = ScriptEventLog { fired: vec![] };
    assert!(!state.wfall_player(&mut backend));
    state.set_player_wfall_event(9, -3);
    assert!(state.wfall_player(&mut backend));
    assert_eq!(backend.fired, vec![(9, -3)]);
}

#[test]
fn rva_1b06e0_add_npc_kill_event_appends_zero_padded() {
    // C_game::AddNPCKillEvent GAME RVA 0x1b06e0 (VA 0x5b06e0).
    let mut events = Vec::new();
    add_npc_kill_event(&mut events, 3, 4, "fred");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].program, 3);
    assert_eq!(events[0].event, 4);
    assert_eq!(&events[0].name[..5], b"fred\0");
    assert!(events[0].name[5..].iter().all(|&b| b == 0));
    add_npc_kill_event(
        &mut events,
        5,
        6,
        "a\\very\\long\\name\\that\\exceeds\\thirty\\one\\chars",
    );
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].name[31], 0);
}

#[test]
fn rva_1b0750_do_npc_kill_event_matches_basename_back_first() {
    // C_game::Do_NPCKillEvent GAME RVA 0x1b0750 (VA 0x5b0750).
    let mut events = Vec::new();
    add_npc_kill_event(&mut events, 1, 10, "fred");
    add_npc_kill_event(&mut events, 2, 20, "FRED");
    add_npc_kill_event(&mut events, 3, 30, "bob");
    let mut backend = ScriptEventLog { fired: vec![] };
    let fired = do_npc_kill_event(&events, "models\\Fred", &mut backend);
    assert_eq!(fired, 2);
    assert_eq!(backend.fired, vec![(2, 20), (1, 10)]);
    let mut backend = ScriptEventLog { fired: vec![] };
    assert_eq!(do_npc_kill_event(&events, "nobody", &mut backend), 0);
    assert!(backend.fired.is_empty());
    let mut backend = ScriptEventLog { fired: vec![] };
    assert_eq!(do_npc_kill_event(&[], "fred", &mut backend), 0);
}

#[test]
fn rva_1b1b60_get_tangents_vertical_and_tilted() {
    // C_game::GetTangents GAME RVA 0x1b1b60 (VA 0x5b1b60).
    let (u, v) = get_tangents([0.0, 1.0, 0.0]);
    assert_eq!(u, [1.0, 0.0, 0.0]);
    assert_eq!(v, [0.0, 0.0, 1.0]);
    let (u, v) = get_tangents([0.0, -1.0, 0.0]);
    assert_eq!(u, [1.0, 0.0, 0.0]);
    assert_eq!(v, [0.0, 0.0, 1.0]);
    // Tilted normal: u and v are perpendicular to the normal and to each other.
    let normal = [0.0, 0.0, 1.0];
    let (u, v) = get_tangents(normal);
    for vec in [u, v] {
        let dot = vec[0] * normal[0] + vec[1] * normal[1] + vec[2] * normal[2];
        assert!(dot.abs() < 1e-6, "{vec:?} dot {dot}");
    }
    let dot = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    assert!(dot.abs() < 1e-6, "{dot}");
}

#[test]
fn rva_1b1d50_advance_track_projector_wraps_at_100() {
    // C_game::NextTrackProjector GAME RVA 0x1b1d50 (VA 0x5b1d50).
    assert_eq!(TRACK_PROJECTOR_COUNT, 100);
    let mut next = 0;
    advance_track_projector(&mut next);
    assert_eq!(next, 1);
    let mut next = 99;
    advance_track_projector(&mut next);
    assert_eq!(next, 0);
    let mut next = 98;
    advance_track_projector(&mut next);
    assert_eq!(next, 99);
    advance_track_projector(&mut next);
    assert_eq!(next, 0);
}

struct ProjectorLog {
    off: Vec<FrameId>,
}

impl ProjectorFrameBackend for ProjectorLog {
    fn set_frame_off(&mut self, frame: FrameId) {
        self.off.push(frame);
    }
}

#[test]
fn rva_1b1d70_clear_projectors_for_frame_switches_matching_off() {
    // C_game::ClearProjectorsForFrame GAME RVA 0x1b1d70 (VA 0x5b1d70).
    let slots = vec![
        TrackProjectorSlot {
            frame: Some(1),
            hit_frame: Some(9),
        },
        TrackProjectorSlot {
            frame: Some(2),
            hit_frame: Some(7),
        },
        TrackProjectorSlot {
            frame: Some(3),
            hit_frame: Some(9),
        },
        TrackProjectorSlot {
            frame: None,
            hit_frame: Some(9),
        },
    ];
    let mut backend = ProjectorLog { off: vec![] };
    clear_projectors_for_frame(&slots, Some(9), &mut backend);
    assert_eq!(backend.off, vec![3, 1]);
    let mut backend = ProjectorLog { off: vec![] };
    clear_projectors_for_frame(&slots, Some(42), &mut backend);
    assert!(backend.off.is_empty());
    let mut backend = ProjectorLog { off: vec![] };
    clear_projectors_for_frame(&[], Some(9), &mut backend);
    assert!(backend.off.is_empty());
}

#[test]
fn rva_1afdb0_invalidate_coll_clears_matching_entities() {
    // C_game::InvalidateColl GAME RVA 0x1afdb0 (VA 0x5afdb0).
    let mut active = vec![
        MoveCollActor {
            actor: 1,
            is_entity: true,
            move_coll: Some(77),
        },
        MoveCollActor {
            actor: 2,
            is_entity: false,
            move_coll: Some(77),
        },
        MoveCollActor {
            actor: 3,
            is_entity: true,
            move_coll: Some(78),
        },
    ];
    let mut inactive = vec![
        MoveCollActor {
            actor: 4,
            is_entity: true,
            move_coll: Some(77),
        },
        MoveCollActor {
            actor: 5,
            is_entity: true,
            move_coll: None,
        },
    ];
    invalidate_coll(&mut active, &mut inactive, 77);
    assert_eq!(active[0].move_coll, None);
    assert_eq!(active[1].move_coll, Some(77));
    assert_eq!(active[2].move_coll, Some(78));
    assert_eq!(inactive[0].move_coll, None);
    assert_eq!(inactive[1].move_coll, None);
    // Unrelated collision leaves everything untouched.
    invalidate_coll(&mut active, &mut inactive, 999);
    assert_eq!(active[1].move_coll, Some(77));
    assert_eq!(active[2].move_coll, Some(78));
}

#[test]
fn rva_1ae430_clear_frame_from_fire_hole_selects_descendants() {
    // C_game::ClearFrameFromFireHole GAME RVA 0x1ae430 (VA 0x5ae430).
    let holes = vec![Some(10), Some(11), None, Some(12)];
    let parent_of = |frame: FrameId| match frame {
        10 => Some(20),
        20 => Some(30),
        11 => Some(40),
        12 => Some(30),
        _ => None,
    };
    assert_eq!(
        clear_frame_from_fire_hole(&holes, &parent_of, 30),
        vec![10, 12]
    );
    assert!(clear_frame_from_fire_hole(&holes, &parent_of, 99).is_empty());
    assert!(clear_frame_from_fire_hole(&[], &parent_of, 30).is_empty());
}

struct CameraLog {
    players: Vec<ActorId>,
}

impl CameraHumanBackend for CameraLog {
    fn set_player(&mut self, human: ActorId) {
        self.players.push(human);
    }
}

#[test]
fn rva_1a07e0_set_human_stages_player_and_entity_only() {
    // C_game::SetHuman GAME RVA 0x1a07e0 (VA 0x5a07e0).
    let mut camera_human = None;
    let mut backend = CameraLog { players: vec![] };
    assert!(set_human(
        &mut camera_human,
        Some(7),
        FollowableActorKind::Player,
        &mut backend
    ));
    assert_eq!(camera_human, Some(7));
    assert_eq!(backend.players, vec![7]);
    assert!(set_human(
        &mut camera_human,
        Some(9),
        FollowableActorKind::Entity,
        &mut backend
    ));
    assert_eq!(camera_human, Some(9));
    assert!(!set_human(
        &mut camera_human,
        Some(11),
        FollowableActorKind::Other,
        &mut backend
    ));
    assert_eq!(camera_human, Some(9));
    assert!(!set_human(
        &mut camera_human,
        None,
        FollowableActorKind::Player,
        &mut backend
    ));
    assert_eq!(backend.players, vec![7, 9]);
}

struct DriverLog {
    stopped: Vec<(FrameId, u32)>,
    legs: Vec<FrameId>,
}

impl DriverManBackend for DriverLog {
    fn stop_animation(&mut self, model: FrameId, anim: u32) {
        self.stopped.push((model, anim));
    }
    fn show_legs(&mut self, model: FrameId) {
        self.legs.push(model);
    }
}

#[test]
fn rva_1b0a80_del_driver_man_stops_and_removes() {
    // C_game::DelDriverMan GAME RVA 0x1b0a80 (VA 0x5b0a80).
    let mut men = vec![
        DriverManEntry {
            model: 1,
            car: 10,
            anim: 3,
            formula: false,
        },
        DriverManEntry {
            model: 2,
            car: 11,
            anim: 4,
            formula: true,
        },
        DriverManEntry {
            model: 1,
            car: 12,
            anim: 5,
            formula: false,
        },
    ];
    let mut backend = DriverLog {
        stopped: vec![],
        legs: vec![],
    };
    assert!(del_driver_man(&mut men, 1, &mut backend));
    assert_eq!(backend.stopped, vec![(1, 5)]);
    assert_eq!(backend.legs, vec![1]);
    assert_eq!(men.len(), 2);
    assert!(men
        .iter()
        .all(|entry| !(entry.model == 1 && entry.car == 12)));
    let mut backend = DriverLog {
        stopped: vec![],
        legs: vec![],
    };
    assert!(!del_driver_man(&mut men, 99, &mut backend));
    assert!(backend.stopped.is_empty() && backend.legs.is_empty());
    assert_eq!(men.len(), 2);
}

#[derive(Default)]
struct MockShadowFrameOwners {
    next_shadow: u32,
    log: Vec<String>,
    fail_release_on: Option<FrameKey>,
}

impl ShadowFrameOwners for MockShadowFrameOwners {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        self.next_shadow += 1;
        let key = FrameKey(100 + self.next_shadow);
        self.log.push(format!("create({})", key.0));
        Ok(key)
    }
    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.log.push(format!("unlink({})", model.0));
        Ok(())
    }
    fn link_shadow_to_frame(&mut self, model: FrameKey, parent: FrameKey) -> Result<(), String> {
        self.log.push(format!("link({}->{})", model.0, parent.0));
        Ok(())
    }
    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.log.push(format!("close({})", model.0));
        Ok(())
    }
    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.log.push(format!("release({})", model.0));
        if self.fail_release_on == Some(model) {
            return Err("injected release fault".into());
        }
        Ok(())
    }
    fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String> {
        self.log.push(format!("dup({}<-{})", dst.0, src.0));
        Ok(())
    }
    fn update_frame(&mut self, frame: FrameKey) -> Result<(), String> {
        self.log.push(format!("update({})", frame.0));
        Ok(())
    }
    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
        self.log.push(format!("on({},{on})", frame.0));
        Ok(())
    }
}

impl ShadowModelOwners for MockShadowFrameOwners {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        ShadowFrameOwners::create_shadow_frame(self)
    }
    fn open_shadow(&mut self, _model: FrameKey, _name: &[u8], _flags: u32) -> Result<u32, String> {
        Ok(0)
    }
    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        ShadowFrameOwners::unlink_shadow(self, model)
    }
    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        ShadowFrameOwners::close_shadow(self, model)
    }
    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        ShadowFrameOwners::release_shadow(self, model)
    }
}

#[test]
fn live_shadow_add_set_del_and_drain_follow_native_order() {
    let mut lists = GameInitLists {
        shadow_temp: vec![
            ShadowTemplateEntry {
                model: FrameKey(10),
                name: Some(b"ShadowManHIGH.i3d".to_vec()),
            },
            ShadowTemplateEntry {
                model: FrameKey(11),
                name: Some(b"ShadowCar.i3d".to_vec()),
            },
        ],
        ..GameInitLists::default()
    };
    let mut owners = MockShadowFrameOwners::default();

    // Rejects out-of-range / negative type2 and None frame.
    assert_eq!(
        add_frame_for_shadow_live(&mut lists, Some(FrameKey(1)), 0, 2, None, None, &mut owners)
            .unwrap(),
        None
    );
    assert_eq!(
        add_frame_for_shadow_live(
            &mut lists,
            Some(FrameKey(1)),
            0,
            -1,
            None,
            None,
            &mut owners
        )
        .unwrap(),
        None
    );
    assert_eq!(
        add_frame_for_shadow_live(&mut lists, None, 0, 0, None, None, &mut owners).unwrap(),
        None
    );

    // Add human shadow (type1 == 0) with replaced_frame -> SetOn(true).
    let sh_human = add_frame_for_shadow_live(
        &mut lists,
        Some(FrameKey(1)),
        0,
        0,
        Some(FrameKey(50)),
        None,
        &mut owners,
    )
    .unwrap()
    .unwrap();
    assert_eq!(sh_human, FrameKey(101));
    assert_eq!(lists.live_shadow_items.len(), 1);
    assert_eq!(owners.log, vec!["create(101)", "on(50,true)"]);

    // Duplicate frame in same list is rejected; same frame in car list (type1 != 0) is allowed.
    assert_eq!(
        add_frame_for_shadow_live(&mut lists, Some(FrameKey(1)), 0, 0, None, None, &mut owners)
            .unwrap(),
        None
    );
    let sh_car = add_frame_for_shadow_live(
        &mut lists,
        Some(FrameKey(1)),
        1,
        1,
        None,
        Some(b"shadowcar.i3d"),
        &mut owners,
    )
    .unwrap()
    .unwrap();
    assert_eq!(sh_car, FrameKey(102));
    assert_eq!(lists.live_car_shadow_items.len(), 1);

    // SetFrameForShadow when off updates model_index only; when on runs SetupShadow + relink.
    owners.log.clear();
    assert!(set_frame_for_shadow_live(&mut lists, FrameKey(1), 0, 1, &mut owners).unwrap());
    assert_eq!(lists.live_shadow_items[0].model_index, 1);
    assert!(owners.log.is_empty());

    lists.live_shadow_items[0].on = true;
    assert!(set_frame_for_shadow_live(&mut lists, FrameKey(1), 0, 0, &mut owners).unwrap());
    assert_eq!(
        owners.log,
        vec![
            "unlink(101)",
            "close(101)",
            "update(1)",
            "dup(101<-10)",
            "link(101->1)",
            "update(1)",
        ]
    );

    // DelFrameForShadow unlinks, closes, releases, updates frame, turns replaced_frame off.
    owners.log.clear();
    assert!(del_frame_for_shadow_live(&mut lists, FrameKey(1), 0, &mut owners).unwrap());
    assert!(lists.live_shadow_items.is_empty());
    assert_eq!(
        owners.log,
        vec![
            "unlink(101)",
            "close(101)",
            "release(101)",
            "update(1)",
            "on(50,false)",
        ]
    );
    assert!(!del_frame_for_shadow_live(&mut lists, FrameKey(1), 0, &mut owners).unwrap());

    // drain_shadow_items_for_disposal retains remaining items on host fault, then finishes cleanly.
    owners.log.clear();
    owners.fail_release_on = Some(sh_car);
    assert!(drain_shadow_items_for_disposal(&mut lists, &mut owners).is_err());
    assert_eq!(lists.live_car_shadow_items.len(), 1);
    owners.fail_release_on = None;
    owners.log.clear();
    drain_shadow_items_for_disposal(&mut lists, &mut owners).unwrap();
    assert!(lists.live_car_shadow_items.is_empty());
    assert_eq!(
        owners.log,
        vec!["unlink(102)", "close(102)", "release(102)"]
    );
}

#[test]
fn live_lightness_add_and_del_filter_visuals_and_support_subtree_flag() {
    let mut arena = crate::model_loading::ModelArena::default();
    let dummy = arena.create_dummy_frame().unwrap();
    let mesh = arena
        .insert(
            crate::frame_transform::I3dFrameState::mesh(),
            None,
            Vec::new(),
            Vec::new(),
            None,
        )
        .unwrap();
    let lensflare = arena
        .insert(
            crate::frame_transform::I3dFrameState::lensflare(),
            None,
            Vec::new(),
            Vec::new(),
            None,
        )
        .unwrap();
    let mut lists = GameInitLists::default();
    let actor = Some(crate::script_scheduler::ActorReferenceId::from_existing(5));

    // Non-visual dummy rejected without LIGHTNESSF_SUBTREE, accepted with it.
    assert!(!lightness_add_live(
        &mut lists, actor, None, 0, [0.0; 3], &arena
    ));
    assert!(!lightness_add_live(
        &mut lists,
        actor,
        Some(dummy),
        0,
        [0.0, 1.0, 0.0],
        &arena
    ));
    assert!(lightness_add_live(
        &mut lists,
        actor,
        Some(dummy),
        LIGHTNESSF_SUBTREE,
        [0.0, 1.0, 0.0],
        &arena
    ));
    // Duplicate frame rejected even with different flags.
    assert!(!lightness_add_live(
        &mut lists,
        actor,
        Some(dummy),
        LIGHTNESSF_SUBTREE,
        [0.0; 3],
        &arena
    ));
    // Admitted visual types accepted without LIGHTNESSF_SUBTREE.
    assert!(lightness_add_live(
        &mut lists,
        actor,
        Some(mesh),
        0,
        [1.0, 2.0, 3.0],
        &arena
    ));
    assert!(lightness_add_live(
        &mut lists,
        actor,
        Some(lensflare),
        0,
        [0.0; 3],
        &arena
    ));
    assert_eq!(lists.live_lightness.len(), 3);
    assert_eq!(lists.live_lightness[0].lightness, 1.0);
    assert_eq!(lists.live_lightness[0].target, 1.0);
    assert_eq!(lists.live_lightness[0].time, 0);
    assert_eq!(lists.live_lightness[1].pos, [1.0, 2.0, 3.0]);

    // Projector/mirror/billboard visual types are rejected.
    assert!(!lightness_visual_type_admitted(
        crate::driver_strings::VISUAL_PROJECTOR
    ));
    assert!(!lightness_visual_type_admitted(
        crate::driver_strings::VISUAL_MIRROR
    ));
    assert!(!lightness_visual_type_admitted(
        crate::driver_strings::VISUAL_BILLBOARD
    ));
    assert!(lightness_visual_type_admitted(
        crate::driver_strings::VISUAL_LANDPATCH
    ));

    // LightnessDel swap-removes from the back.
    assert!(lightness_del_live(&mut lists, dummy));
    assert_eq!(lists.live_lightness.len(), 2);
    assert_eq!(lists.live_lightness[0].frame, lensflare);
    assert_eq!(lists.live_lightness[1].frame, mesh);
    assert!(!lightness_del_live(&mut lists, dummy));

    // init_lightness_clear empties live_lightness too.
    let mut inline = GameInlineState::default();
    inline.init_lightness_clear(&mut lists);
    assert!(lists.live_lightness.is_empty());
}

#[test]
fn game_inline_state_semaphore_phases_default_zero_and_round_trip() {
    let mut state = GameInlineState::default();
    assert_eq!(state.semaphore_phase_x(), 0);
    assert_eq!(state.semaphore_phase_z(), 0);
    state.set_semaphore_phase_x(3);
    state.set_semaphore_phase_z(8);
    assert_eq!(state.semaphore_phase_x(), 3);
    assert_eq!(state.semaphore_phase_z(), 8);
}

#[test]
fn stream_registry_create_open_destroy_fade_loop_and_clear() {
    let mut game = GameInlineState::default();
    // Sound disabled returns -1 without consuming next_i_show_id.
    assert_eq!(game.create_ishow(0, true, 0.8), -1);
    assert!(game.stream_shows().shows.is_empty());

    let s0 = game.create_ishow(0, false, 0.75);
    let s1 = game.create_ishow(0, false, 0.75);
    assert_eq!((s0, s1), (0, 1));
    assert!(game.ishows.contains(&s0));
    assert!(game.ishows.contains(&s1));
    assert!(game.open_ishow(b"music\\m01.ogg", s0));
    // Opening the same file case-insensitively on another id destroys the earlier show first.
    assert!(game.open_ishow(b"MUSIC\\M01.OGG", s1));
    assert!(!game.ishows.contains(&s0));
    assert_eq!(game.stream_shows().shows.len(), 1);
    assert_eq!(game.stream_shows().shows[0].id, s1);

    // Loop flag, play, fade (with time_ms < 1 guard and dedup), pause, stop.
    game.ishow_loop(s1, true);
    assert!(game.stream_shows().find(s1).unwrap().is_looping());
    assert_eq!(game.stream_play(s1, 0.5), Ok(true));
    let playing = game.stream_shows().find(s1).unwrap();
    assert!(playing.playing && !playing.paused);
    assert_eq!(playing.device_volume(), 0.5);
    assert_eq!(playing.own_volume(), 1.0);
    assert_eq!(game.stream_shows().city_music_off_calls, 1);

    assert!(!game.ishow_fade(s1, 0.2, 1.0, 0, 0.5));
    assert!(game.ishow_fade(s1, 0.2, 1.0, 2000, 0.5));
    assert!(game.ishow_fade(s1, 0.4, 0.8, 1500, 0.5));
    assert_eq!(game.stream_shows().fades.len(), 1);
    assert_eq!(game.stream_shows().fades[0].length, 1500);
    assert_eq!(game.stream_shows().find(s1).unwrap().device_volume(), 0.2);

    assert!(game.stream_pause(s1));
    assert!(game.stream_shows().find(s1).unwrap().paused);
    assert!(game.stream_stop(s1));
    assert!(!game.stream_shows().find(s1).unwrap().paused);
    assert!(!game.stream_shows().find(s1).unwrap().playing);

    // DestroyIShow (GAME 0x5b62c0) swap-removes the matching entry.
    let s2 = game.create_ishow(0, false, 1.0);
    let s3 = game.create_ishow(0, false, 1.0);
    assert!(game.destroy_ishow(s1));
    assert!(!game.ishows.contains(&s1));
    assert_eq!(game.stream_shows().shows[0].id, s3);
    assert_eq!(game.stream_shows().shows[1].id, s2);

    // CityMusicPaused & init_physics_clear.
    game.set_city_music_paused(true);
    assert!(game.city_music_paused());
    let mut lists = GameInitLists::default();
    game.init_physics_clear(&mut lists);
    assert!(game.ishows.is_empty());
    assert!(game.stream_shows().shows.is_empty());
    assert!(game.stream_shows().fades.is_empty());
    assert!(!game.city_music_paused());
}
