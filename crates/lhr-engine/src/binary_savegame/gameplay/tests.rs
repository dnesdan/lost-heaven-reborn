use super::*;
use crate::binary_savegame::{
    binary_profile_path, load_binary_slot,
    profile::{self, ProfileProgress},
    tests::unique_test_dir,
    BinaryPlayerState,
};
use crate::game_loadsave_lifecycle::FreerideProfile;
use std::fs;

fn saves(mission: &str, cash: i32) -> (BinarySaveSnapshot, GameSaveProfile) {
    let binary = BinarySaveSnapshot {
        mission_name: mission.into(),
        player: BinaryPlayerState {
            health: 83,
            max_health: 100,
            ..Default::default()
        },
        cash_usd: cash,
        ..Default::default()
    };
    let text = GameSaveProfile {
        version: save_profile::SAVE_PROFILE_VERSION,
        slot: 1,
        mission_name: mission.into(),
        player_pos: binary.player.pos,
        player_yaw: binary.player.yaw,
        player_health: binary.player.health,
        car_health: 100.0,
        cash_usd: cash,
        fares_completed: 0,
        completed_missions: Vec::new(),
        garage_cars: Vec::new(),
        unlocked_weapons_mask: 0,
    };
    (binary, text)
}

#[test]
fn menu_slot_and_mirror_stay_with_their_profile_across_unlock_changes() {
    let dir = unique_test_dir("menu_profiles");
    let (a, text_a) = saves("freeride", 700);
    let (b, text_b) = saves("freeride", 90);
    let slot_a = binary_slot_path(&dir, 1, 0).unwrap();
    let slot_b = binary_slot_path(&dir, 0, 0).unwrap();
    save_slot_one(&dir, 1, "Řidič", &a, &text_a).unwrap();
    assert!(!save_profile::slot_path(&dir, 1).unwrap().exists());
    // A previous release also left an anonymous copy in the shared folder.
    save_profile::save_slot(&dir, 1, &text_a).unwrap();
    assert_eq!(load_slot_one(&dir, 0, "Tommy").unwrap(), None);
    profile::ensure_profile(&dir, 0, "Tommy").unwrap();
    assert_eq!(load_slot_one(&dir, 0, "Tommy").unwrap(), None);
    assert!(load_slot_one(&dir, 1, "Tommy").is_err());
    assert!(save_slot_one(&dir, 1, "Tommy", &b, &text_b).is_err());
    assert_eq!(
        load_slot_one(&dir, 1, "Řidič").unwrap(),
        Some(GameplaySave::Binary(Box::new(a)))
    );
    let unlocks = FreerideProfile {
        freeride_enabled: 2,
        ..FreerideProfile::NEW_PROFILE
    };
    ProfileProgress::open(&dir, 1, "Řidič")
        .unwrap()
        .finish(unlocks)
        .unwrap();
    save_slot_one(&dir, 0, "Tommy", &b, &text_b).unwrap();
    fs::remove_file(&slot_a).unwrap();
    fs::remove_file(&slot_b).unwrap();
    assert_eq!(
        load_slot_one(&dir, 1, "Řidič").unwrap(),
        Some(GameplaySave::Text(text_a))
    );
    assert_eq!(
        load_slot_one(&dir, 0, "Tommy").unwrap(),
        Some(GameplaySave::Text(text_b))
    );
    assert_eq!(
        ProfileProgress::open(&dir, 0, "Tommy").unwrap().unlocks(),
        FreerideProfile::NEW_PROFILE
    );
    assert_eq!(
        ProfileProgress::open(&dir, 1, "Řidič").unwrap().unlocks(),
        unlocks
    );
    fs::copy(
        slot_a.with_added_extension("lhrsave"),
        slot_b.with_added_extension("lhrsave"),
    )
    .unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn anonymous_v1_requires_the_old_single_player_layout_and_a_restorable_mission() {
    let dir = unique_test_dir("menu_v1");
    let (_, mut text) = saves("freeride", 90);
    let path = save_profile::save_slot(&dir, 1, &text).unwrap();
    assert_eq!(
        load_slot_one(&dir, 0, "Tommy").unwrap(),
        Some(GameplaySave::Text(text.clone()))
    );
    assert_eq!(load_slot_one(&dir, 1, "Tommy").unwrap(), None);
    assert_eq!(load_slot_one(&dir, 0, "Other").unwrap(), None);
    assert!(load_slot_one(&dir, u32::MAX, "Tommy").is_err());
    text.slot = 2;
    fs::write(&path, save_profile::serialize_profile(&text)).unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    for mission in ["MiSe02A-TaXi", "MISE06-AUTODROM", "championship"] {
        text.mission_name = mission.into();
        save_profile::save_slot(&dir, 1, &text).unwrap();
        assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    }
    text.mission_name = "freeride".into();
    save_profile::save_slot(&dir, 1, &text).unwrap();
    fs::write(dir.join(ACTIVE_PROFILE_FILE), "0\nTommy\n").unwrap();
    assert_eq!(load_slot_one(&dir, 0, "Tommy").unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn fresh_profile_cannot_claim_orphaned_primary_or_mirror_even_with_the_same_name() {
    let dir = unique_test_dir("menu_orphan");
    let (binary, text) = saves("freeride", 300);
    save_slot_one(&dir, 0, "Tommy", &binary, &text).unwrap();
    let slot = binary_slot_path(&dir, 0, 0).unwrap();
    let mirror = slot.with_added_extension("lhrsave");
    fs::remove_file(binary_profile_path(&dir, 0).unwrap()).unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    assert!(profile::ensure_profile(&dir, 0, "Tommy").is_err());
    assert_eq!(load_binary_slot(&dir, 0, 0).unwrap(), binary);
    fs::remove_file(slot).unwrap();
    assert_eq!(load_slot_one(&dir, 0, "Tommy").unwrap(), None);
    assert!(profile::ensure_profile(&dir, 0, "Tommy").is_err());
    let fresh = ProfileProgress::open(&dir, 0, "Other").unwrap();
    assert!(fresh
        .finish(FreerideProfile {
            race_cars: 3,
            ..FreerideProfile::NEW_PROFILE
        })
        .is_err());
    let old = fs::read(&mirror).unwrap();
    fs::remove_file(&mirror).unwrap();
    profile::ensure_profile(&dir, 0, "Other").unwrap();
    fs::write(mirror, old).unwrap();
    assert!(load_slot_one(&dir, 0, "Other").is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inaccessible_corrupt_or_unrestorable_primary_never_uses_a_working_mirror() {
    let dir = unique_test_dir("menu_errors");
    let (binary, text) = saves("freeride", 55);
    save_slot_one(&dir, 0, "Tommy", &binary, &text).unwrap();
    let slot = binary_slot_path(&dir, 0, 0).unwrap();
    let mirror = slot.with_added_extension("lhrsave");
    let good_mirror = fs::read(&mirror).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&slot)
            .unwrap();
        assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    }
    fs::write(&slot, b"broken").unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    fs::remove_file(&slot).unwrap();
    fs::create_dir(&slot).unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    let (other, backup) = saves("freeride", 44);
    assert!(save_slot_one(&dir, 0, "Tommy", &other, &backup).is_err());
    assert_eq!(fs::read(&mirror).unwrap(), good_mirror);
    fs::remove_dir(&slot).unwrap();
    // Older codecs accepted this chapter without any VM state.
    let (taxi, _) = saves("mise02a-taxi", 999);
    save_binary_slot(&dir, 0, "Tommy", 0, &taxi).unwrap();
    assert_eq!(load_binary_slot(&dir, 0, 0).unwrap(), taxi);
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    fs::remove_file(&slot).unwrap();
    assert_eq!(
        load_slot_one(&dir, 0, "Tommy").unwrap(),
        Some(GameplaySave::Text(text))
    );
    fs::write(binary_profile_path(&dir, 0).unwrap(), b"broken").unwrap();
    assert!(load_slot_one(&dir, 0, "Tommy").is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn m60a_native_vm_chapters_with_vm_or_world_state_pass_restore_validation_and_slot_roundtrip() {
    use crate::binary_savegame::{
        BinaryDoorState, BinaryVmProgramFullState, BinaryVmProgramState, BinaryWorldActorState,
    };

    let dir = unique_test_dir("m60a_vm_restore");

    // 1. Native VM chapters with VMS2, VMS1, or WRL1 state are allowed on all story chapters.
    for mission in [
        "MISE01",
        "mise02a-taxi",
        "MISE04-MOTEL",
        "MISE10-LETISTE",
        "MISE20-GALERY",
    ] {
        let (mut snap_vms2, text) = saves(mission, 350);
        snap_vms2
            .extensions
            .vm_programs_full
            .push(BinaryVmProgramFullState {
                kind: 2,
                owner_name: "main_script".to_string(),
                owner_id: 0,
                pc: 12,
                elapsed: 1000,
                ai_priority: 50,
                ..Default::default()
            });
        assert!(snap_vms2.has_vm_or_world_state());
        snap_vms2.validate_gameplay_restore().unwrap();
        assert_eq!(
            snap_vms2.check_restore_mission(mission).unwrap(),
            RestoreMissionCheck::SameMission
        );
        assert_eq!(
            snap_vms2
                .check_restore_mission(&mission.to_ascii_lowercase())
                .unwrap(),
            RestoreMissionCheck::SameMission
        );
        assert_eq!(
            snap_vms2.check_restore_mission("freeride").unwrap(),
            RestoreMissionCheck::NeedsSceneReload {
                target_mission: mission.to_string(),
            }
        );
        assert_eq!(
            snap_vms2.check_restore_mission("").unwrap(),
            RestoreMissionCheck::NeedsSceneReload {
                target_mission: mission.to_string(),
            }
        );

        save_slot_one(&dir, 0, "Tommy", &snap_vms2, &text).unwrap();
        assert_eq!(
            load_slot_one(&dir, 0, "Tommy").unwrap(),
            Some(GameplaySave::Binary(Box::new(snap_vms2)))
        );

        // VMS1 alone also unlocks native VM chapter restore.
        let (mut snap_vms1, _) = saves(mission, 100);
        snap_vms1.extensions.vm_programs.push(BinaryVmProgramState {
            kind: 2,
            owner_id: 0,
            program_counter: 5,
            ..Default::default()
        });
        snap_vms1.validate_gameplay_restore().unwrap();

        // WRL1 alone also unlocks native VM chapter restore.
        let (mut snap_wrl1, _) = saves(mission, 100);
        snap_wrl1.extensions.world_state = Some(BinaryWorldActorState {
            doors: vec![BinaryDoorState {
                frame_name: "bar_door".to_string(),
                open: true,
                locked: false,
                usable: true,
                angle: 1.2,
            }],
            ..Default::default()
        });
        snap_wrl1.validate_gameplay_restore().unwrap();
    }

    // 2. Non-playable / menu / FMV scenes are ALWAYS rejected even when VM state is present.
    for bad_scene in [
        "",
        "   ",
        "00menu",
        "00MENU",
        "00menu_cz",
        "fmv konec",
        "FMV",
    ] {
        let (mut bad, _) = saves(bad_scene, 0);
        bad.extensions
            .vm_programs_full
            .push(BinaryVmProgramFullState {
                kind: 2,
                owner_name: "menu_script".to_string(),
                ..Default::default()
            });
        assert!(
            bad.validate_gameplay_restore().is_err(),
            "expected '{bad_scene}' to be rejected"
        );
        assert!(bad.check_restore_mission(bad_scene).is_err());
    }

    fs::remove_dir_all(dir).unwrap();
}
