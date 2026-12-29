use super::*;

#[test]
fn ai_loc_init_rva_16e370_stages_actor_and_zeroes() {
    // GAME 0x56e370 (RVA 0x16e370).
    let loc = ai_loc_init(7, [1.0, 2.0, 3.0]);
    assert_eq!(loc.actor, 7);
    assert_eq!(loc.pos, [1.0, 2.0, 3.0]);
    assert_eq!(loc.flags, 0);
    assert_eq!(loc.time, 0);
}

#[test]
fn ai_loc_add_segment_rva_16e6f0_refreshes_or_pushes() {
    // GAME 0x56e6f0 (RVA 0x16e6f0).
    let mut segs = Vec::new();
    ai_loc_add_segment(&mut segs, 3, 11, 1000);
    assert_eq!(
        segs,
        vec![AiSegStat {
            seg_type: 3,
            time: 1000,
            count: 1,
            special: 11
        }]
    );
    ai_loc_add_segment(&mut segs, 9, 11, 2000);
    assert_eq!(segs.len(), 1);
    assert_eq!(segs[0].time, 2000);
    assert_eq!(segs[0].count, 2);
    assert_eq!(segs[0].seg_type, 3);
    ai_loc_add_segment(&mut segs, 4, 12, 2500);
    assert_eq!(segs.len(), 2);
}

#[test]
fn ai_loc_seg_list_update_rva_16e950_expires_after_four_seconds() {
    // GAME 0x56e950 (RVA 0x16e950).
    let mut segs = vec![
        AiSegStat {
            seg_type: 1,
            time: 1000,
            count: 2,
            special: 1,
        },
        AiSegStat {
            seg_type: 2,
            time: 5000,
            count: 1,
            special: 2,
        },
    ];
    ai_loc_seg_list_update(&mut segs, 4999);
    assert_eq!(segs.len(), 2);
    ai_loc_seg_list_update(&mut segs, 5001);
    assert_eq!(
        segs,
        vec![AiSegStat {
            seg_type: 2,
            time: 5000,
            count: 1,
            special: 2
        }]
    );
}

#[test]
fn blob_log_clear_rva_16eeb0_zeroes_and_empties() {
    // GAME 0x56eeb0 (RVA 0x16eeb0).
    let mut log = AiBlobLog::default();
    assert!(blob_log_push(
        &mut log,
        5,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        1000,
        false,
        false,
        ANIM_RUN1
    ));
    assert_ne!(log.last, -1);
    blob_log_clear(&mut log);
    assert_eq!(log.last, -1);
    assert!(log.blobs.iter().all(|slot| *slot == AiBlob::default()));
    assert_eq!(blob_log_get(&log, 0), None);
}

#[test]
fn blob_log_get_rva_16ee60_copies_indexed_slot() {
    // GAME 0x56ee60 (RVA 0x16ee60).
    let mut log = AiBlobLog::default();
    assert_eq!(blob_log_get(&log, 0), None);
    assert!(blob_log_push(
        &mut log,
        1,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        0,
        false,
        false,
        0
    ));
    assert!(blob_log_push(
        &mut log,
        2,
        [10.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        600,
        false,
        false,
        0
    ));
    let fresh = blob_log_get(&log, 0).unwrap();
    assert_eq!(fresh.actor, 2);
    let older = blob_log_get(&log, 1).unwrap();
    assert_eq!(older.actor, 1);
    assert_eq!(blob_log_get(&log, 2), None);
}

#[test]
fn blob_log_push_rva_16ea00_gates_time_and_stages_flags() {
    // GAME 0x56ea00 (RVA 0x16ea00).
    let mut log = AiBlobLog::default();
    assert!(blob_log_push(
        &mut log,
        9,
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        1000,
        true,
        true,
        ANIM_RUN1
    ));
    let slot = blob_log_get(&log, 0).unwrap();
    assert_eq!(slot.pos, [1.0, 3.0, 3.0]);
    assert_eq!(slot.dir, [0.0, 0.0, 1.0]);
    assert_eq!(slot.flags & AIBLOB_CROUCHING, AIBLOB_CROUCHING);
    assert_eq!(slot.flags & AIBLOB_FIRING, AIBLOB_FIRING);
    assert_eq!(slot.flags & AIBLOB_RUNNING, AIBLOB_RUNNING);
    assert!(!blob_log_push(
        &mut log,
        9,
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        1200,
        false,
        false,
        0
    ));
    assert!(blob_log_push(
        &mut log,
        9,
        [4.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        1600,
        false,
        false,
        ANIM_JUMPRX1
    ));
    let second = blob_log_get(&log, 0).unwrap();
    assert_eq!(
        second.flags & (AIBLOB_JUMPING | AIBLOB_RUNNING),
        AIBLOB_JUMPING | AIBLOB_RUNNING
    );
}

#[test]
fn ground_delta_rva_16eed0_probes_vertical_line_and_returns_delta() {
    // GAME 0x56eed0 (RVA 0x16eed0).
    struct Probe {
        hit: Option<CollisionLineHit>,
        last_flags: Option<u32>,
        last_from: Option<[f32; 3]>,
    }
    impl HumanCollisionProbe for Probe {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            dir: [f32; 3],
            dyn_flags: u32,
            flags2: u32,
        ) -> Option<CollisionLineHit> {
            assert_eq!(dir, [0.0, -6.0, 0.0]);
            assert_eq!(flags2, 0);
            self.last_from = Some(from);
            self.last_flags = Some(dyn_flags);
            self.hit
        }
    }
    assert_eq!(GET_DELTA_Y_ENTRY, 0x56eed0);
    let mut p = Probe {
        hit: Some(CollisionLineHit {
            pos: [1.0, 1.25, 3.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        }),
        last_flags: None,
        last_from: None,
    };
    assert_eq!(ground_delta_y([1.0, 2.0, 3.0], &mut p), -0.75);
    assert_eq!(p.last_from, Some([1.0, 3.0, 3.0]));
    assert_eq!(p.last_flags, Some(0));

    p.hit = None;
    assert_eq!(ground_delta_y([1.0, 2.0, 3.0], &mut p), 0.0);
    assert_eq!(ground_delta_y([f32::NAN, 2.0, 3.0], &mut p), 0.0);
}

#[test]
fn ground_delta_nodyn_rva_16ef50_uses_colf_all_and_returns_delta() {
    // GAME 0x56ef50 (RVA 0x16ef50).
    struct Probe {
        hit: Option<CollisionLineHit>,
        last_flags: Option<u32>,
    }
    impl HumanCollisionProbe for Probe {
        fn test_line_v(
            &mut self,
            _from: [f32; 3],
            dir: [f32; 3],
            dyn_flags: u32,
            _flags2: u32,
        ) -> Option<CollisionLineHit> {
            assert_eq!(dir, [0.0, -6.0, 0.0]);
            self.last_flags = Some(dyn_flags);
            self.hit
        }
    }
    assert_eq!(GET_DELTA_NODYN_Y_ENTRY, 0x56ef50);
    let mut p = Probe {
        hit: Some(CollisionLineHit {
            pos: [1.0, 2.5, 3.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        }),
        last_flags: None,
    };
    assert_eq!(ground_delta_nodyn_y([1.0, 2.0, 3.0], &mut p), 0.5);
    assert_eq!(p.last_flags, Some(COLF_ALL));
    p.hit = None;
    assert_eq!(ground_delta_nodyn_y([1.0, 2.0, 3.0], &mut p), 0.0);
}

#[test]
fn read_old_char_struct_rva_16f760_scales_limb_energies() {
    // GAME 0x56f760 (RVA 0x16f760).
    let old = [
        0.7, 0.5, 100.0, 20.0, 20.0, 20.0, 20.0, 0.7, 1.0, 0.6, 0.8, 0.7, 1.0, 1.0, 0.8, 80.0,
    ];
    let mapped = read_old_char_struct(&old);
    assert_eq!(mapped[0], 0.7);
    assert_eq!(mapped[1], 200.0);
    assert_eq!(mapped[15], 0.5);
    let flat = [1.0f32; 16];
    let unscaled = read_old_char_struct(&flat);
    // old[1] == 1.0 satisfies the native (0, 1] guard, so k = 1/0 = +inf
    // and the limb words scale to infinity — exactly like the original.
    assert_eq!(unscaled[1], f32::INFINITY);
}

#[test]
fn read_old_char_struct_ver4_rva_16f8c0_copies_fifteen() {
    // GAME 0x56f8c0 (RVA 0x16f8c0).
    let old = [2.0f32; 15];
    let mapped = read_old_char_struct_ver4(&old);
    assert!(mapped[..15].iter().all(|word| *word == 2.0));
    assert_eq!(mapped[15], 0.5);
}

#[test]
fn human_dtor_rva_16f210_gates_model_stop() {
    // GAME 0x56f210 (RVA 0x16f210).
    assert!(human_dtor_stop_anim(true, true));
    assert!(!human_dtor_stop_anim(true, false));
    assert!(!human_dtor_stop_anim(false, true));
    assert!(!human_dtor_stop_anim(false, false));
}

#[test]
fn process_death_pos_rva_18cec0_advances_and_clamps() {
    // GAME 0x58cec0 (RVA 0x18cec0).
    assert_eq!(process_death_pos(5, -1, 10, [0.0; 3], [1.0; 3]), None);
    assert_eq!(process_death_pos(10, 10, 5, [0.0; 3], [1.0; 3]), None);
    let step = process_death_pos(0, 100, 25, [1.0, 2.0, 3.0], [4.0, 0.0, -2.0]).unwrap();
    assert_eq!(step.new_time, 25);
    assert_eq!(step.pos, [2.0, 2.0, 2.5]);
    let clamped = process_death_pos(90, 100, 50, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]).unwrap();
    assert_eq!(clamped.new_time, 100);
    assert_eq!(clamped.pos, [10.0, 0.0, 0.0]);
}

#[test]
fn push_out_of_walls_rva_18c4f0_pushes_frame_by_deepest_steep_wall_plus_margin() {
    // GAME 0x58c4f0 (RVA 0x18c4f0).
    struct WallProbe;
    impl HumanCollisionProbe for WallProbe {
        fn test_line_v(
            &mut self,
            _from: [f32; 3],
            _dir: [f32; 3],
            _dyn_flags: u32,
            _flags2: u32,
        ) -> Option<CollisionLineHit> {
            None
        }
        fn test_line_h(
            &mut self,
            _from: [f32; 3],
            dir: [f32; 3],
            dyn_flags: u32,
            _flags2: u32,
        ) -> Option<CollisionLineHit> {
            assert_eq!(dyn_flags, COLF_ALL);
            if dir[0] > 0.5 {
                // Vertical wall at x = 0.5 (normal = [-1, 0, 0], angle 90 deg > 45 deg)
                Some(CollisionLineHit {
                    pos: [0.5, 0.1, 0.0],
                    normal: [-1.0, 0.0, 0.0],
                    material: 0,
                })
            } else {
                // Gentle slope (angle 0 deg <= 45 deg) ignored
                Some(CollisionLineHit {
                    pos: [0.0, 0.1, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            }
        }
    }
    assert_eq!(PUSH_OUT_OF_WALLS_ENTRY, 0x58c4f0);
    let mut frame = DeathFrameState::default();
    // Gentle-slope-only point returns false
    assert!(!push_out_of_walls(
        &mut frame,
        &[[0.2, 0.0, 0.0]],
        &mut WallProbe
    ));
    // Point penetrating x = 1.5 past wall at x = 0.5: hit - p = [-1.0, 0.1, 0.0]
    assert!(push_out_of_walls(
        &mut frame,
        &[[0.8, 0.1, 0.0], [1.5, 0.1, 0.0]],
        &mut WallProbe,
    ));
    assert!(frame.updated);
    // Deepest point is [1.5, 0.1, 0.0], depth = 1.0 along -x -> push = -(1.0 + 0.3) = -1.3
    assert!((frame.pos[0] - (-1.3)).abs() < 1e-5);
}

#[test]
// GAME 0x5d6f80 C_ShotSkeleton::Init, 0x637f98 jointName, 0x637fd8 vzoroveKosti.
fn shot_skeleton_init_rva_1d6f80_resolves_16_joints_and_copies_10_bones() {
    assert_eq!(
        SHOT_JOINT_NAMES,
        [
            "r_hand", "r_elbow", "r_arm", "r_foot", "r_shin", "r_thigh", "l_hand", "l_elbow",
            "l_arm", "l_foot", "l_shin", "l_thigh", "base", "back1", "back3", "neck",
        ]
    );
    // Verify exact IEEE-754 float bits from Game.exe 0x637fd8.
    let expected_bits: [(usize, usize, u32, u32, u32, u32); SHOT_BONE_COUNT] = [
        (0, 1, 0xbf00_0000, 0x3f99_999a, 0x3d75_c28f, HIT_PART_HAND_R),
        (6, 7, 0xbf00_0000, 0x3f99_999a, 0x3d75_c28f, HIT_PART_HAND_L),
        (1, 2, 0x0000_0000, 0x3fa6_6666, 0x3da3_d70a, HIT_PART_HAND_R),
        (7, 8, 0x0000_0000, 0x3fa6_6666, 0x3da3_d70a, HIT_PART_HAND_L),
        (3, 4, 0xbe99_999a, 0x3f8c_cccd, 0x3dcc_cccd, HIT_PART_LEG_R),
        (9, 10, 0xbe99_999a, 0x3f8c_cccd, 0x3dcc_cccd, HIT_PART_LEG_L),
        (4, 5, 0x3dcc_cccd, 0x3f99_999a, 0x3df5_c28f, HIT_PART_LEG_R),
        (
            10,
            11,
            0x3dcc_cccd,
            0x3f99_999a,
            0x3df5_c28f,
            HIT_PART_LEG_L,
        ),
        (13, 14, 0xbf00_0000, 0x3f99_999a, 0x3e2e_147b, HIT_PART_BODY),
        (14, 15, 0x3f00_0000, 0x4040_0000, 0x3df5_c28f, HIT_PART_HEAD),
    ];
    for (bone, &(j0, j1, sb, eb, rb, part)) in SHOT_MODEL_BONES.iter().zip(expected_bits.iter()) {
        assert_eq!(bone.joint0, j0);
        assert_eq!(bone.joint1, j1);
        assert_eq!(bone.start.to_bits(), sb);
        assert_eq!(bone.end.to_bits(), eb);
        assert_eq!(bone.radius.to_bits(), rb);
        assert_eq!(bone.part, part);
    }

    let mut skel = ShotSkeleton::default();
    assert_eq!(skel.resolved_joint_count(), 0);
    let mut queried = Vec::new();
    let found = skel.init(|name| {
        let idx = queried.len() as u32;
        queried.push(name.to_string());
        if name == "back3" {
            None
        } else {
            Some(FrameKey(100 + idx))
        }
    });
    assert_eq!(queried.len(), SHOT_JOINT_COUNT);
    assert_eq!(found, 15);
    assert_eq!(skel.resolved_joint_count(), 15);
    assert_eq!(skel.joints[SHOT_JOINT_R_HAND], Some(FrameKey(100)));
    assert_eq!(skel.joints[SHOT_JOINT_BACK3], None);
    assert_eq!(skel.joints[SHOT_JOINT_NECK], Some(FrameKey(115)));
    assert_eq!(skel.bones, SHOT_MODEL_BONES);

    skel.clear();
    assert_eq!(skel.resolved_joint_count(), 0);
}

#[test]
// GAME 0x47b020 Clear, 0x609920 SetCanHaveBigWeapon, 0x607b80/0x607bb0
// GetWeaponInRight/LeftHand, 0x609d20 GetAmmo, SetMessages.
fn human_inventory_game_init_methods_match_native_addresses() {
    let mut inv = HumanInventory::construct(HumanInventorySeed {
        allocator_tag: 0x3a,
    });
    assert!(inv.can_have_big_weapon());
    assert!(!inv.messages());
    assert_eq!(inv.get_ammo(), (0, 0));
    assert_eq!(inv.get_weapon_in_right_hand(35), 0);
    assert_eq!(inv.get_weapon_in_left_hand(), 0);

    let mut colt = HumanInventoryItem::from_weapon_parts(9, 7, 28);
    colt.set_clip_out(1);
    assert_eq!(colt.item_id(), 9);
    assert_eq!(colt.clip_out(), 1);
    inv.set_right_hand(colt);
    inv.set_messages(true);
    assert!(inv.messages());
    assert_eq!(inv.get_ammo(), (7, 28));
    assert_eq!(inv.get_weapon_in_right_hand(35), 9);
    assert_eq!(inv.get_weapon_in_right_hand(5), 0);
    assert_eq!(inv.get_weapon_in_left_hand(), 0);

    inv.system_mut().set_can_have_big_weapon(false, None, &[]);
    assert!(!inv.can_have_big_weapon());
    inv.set_can_have_big_weapon_true();
    assert!(inv.can_have_big_weapon());
    assert_eq!(inv.cycle_state(), 1);

    inv.replace_carried_items(vec![HumanInventoryItem::new(5, 0, 0)]);
    assert_eq!(inv.items().len(), 1);
    inv.reset_for_game_init();
    assert!(inv.items().is_empty());
    assert_eq!(inv.right_hand().item_id(), 0);
    assert_eq!(inv.get_ammo(), (0, 0));
    assert!(!inv.messages());
    assert_eq!(inv.cycle_state(), 1);
    assert_eq!(inv.cycle_mask(), 0x00ff_ffff);
}

#[test]
// GAME 0x57a560 C_human::PoseNullRotate & holds_game_init_state.
fn pose_null_rotate_and_holds_game_init_state_match_native() {
    let seed = HumanSeed {
        allocator_tag: 0x11,
        animation_machine: HumanAnimationMachineSeed { untouched_word: 0 },
        previous_animation_code: 0,
        requested_animation_code: 0,
        human_type_mask: 0,
        current_properties: HumanProperties::from_record([0; 64]),
        target_e: None,
        target_n: None,
        base_frame: None,
        auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
            untouched_word: 0,
            padding: [0; 3],
            untouched_tail: [0; 16],
        }),
    };
    let mut human = HumanState::construct(seed);
    assert!(!human.holds_game_init_state());

    human.set_look_frame(Some(FrameReferenceId::from_existing(7)));
    human.runtime.pose_back1_dir = [1.0, 0.0, 0.0];
    human.runtime.pose_back2_dir = [0.0, 1.0, 0.0];
    human.runtime.pose_neck_dir = [-1.0, 0.0, 0.0];
    human.runtime.pose_flags = HUMAN_POSEF_AIMED | HUMAN_POSEF_FORCE_RECORD;

    human.pose_null_rotate();
    assert_eq!(human.runtime.pose_back1_dir, [0.0, 0.0, 1.0]);
    assert_eq!(human.runtime.pose_back2_dir, [0.0, 0.0, 1.0]);
    assert_eq!(human.runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
    assert_eq!(human.look_frame(), None);
    assert_eq!(human.game_init_fields().pose_moving, Some(true));
    assert_eq!(
        human.runtime.pose_flags,
        HUMAN_POSEF_FORCE_RECORD | HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW
    );

    human.runtime.game_init_entered = true;
    assert!(human.holds_game_init_state());
    human.runtime.game_init_entered = false;
    human.runtime.poses[0] = Some(PoseId(3));
    assert!(human.holds_game_init_state());
    human.runtime.poses[0] = None;
    assert!(!human.holds_game_init_state());
}
