use super::*;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::inventory_system::{
    ITEMF_BIG, ITEMF_CLOSE_RANGE, ITEMF_MAGAZINE, ITEMF_MELEE, ITEMF_NO_MERGE, ITEMF_WEAPON,
};
use crate::mission_load_session::game_tick::tests::{
    four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session, spawn_dummy_actor,
    TestFixture,
};
use crate::mission_load_session::game_tick::DroppedWeaponPickup;
use crate::mission_load_session::MissionOwnedCounts;
use crate::session_hud_overlay::{
    telemetry_from_session, telemetry_from_session_with_text, HudTextLookup, LiveHudTelemetry,
};

// Synthetic records exercise the normal table decoder. Several handguns
// share a shortcut and the same model, but never their rounds.
impl GameDefinitionTables {
    pub(in crate::mission_load_session) fn for_player_inventory_test() -> Self {
        let mut rows = [[0u8; ITEM_DEFINITION_STRIDE]; 23];
        for (id, name, flags, kind, capacity) in [
            (4, "Bat", ITEMF_MELEE | ITEMF_BIG, WeaponKind::Bat, 0),
            (
                5,
                "Bottle",
                ITEMF_WEAPON | ITEMF_NO_MERGE,
                WeaponKind::Thrown,
                0,
            ),
            (6, "Revolver", ITEMF_WEAPON, WeaponKind::Pistol, 6),
            (8, "Sidearm", ITEMF_WEAPON, WeaponKind::Pistol, 5),
            (
                9,
                "Pistol",
                ITEMF_WEAPON | ITEMF_MAGAZINE,
                WeaponKind::Pistol,
                7,
            ),
            (
                10,
                "Automatic",
                ITEMF_WEAPON | ITEMF_BIG,
                WeaponKind::Smg,
                30,
            ),
            (
                11,
                "Pump",
                ITEMF_WEAPON | ITEMF_BIG | ITEMF_CLOSE_RANGE,
                WeaponKind::Smg,
                6,
            ),
            (13, "Rifle", ITEMF_WEAPON | ITEMF_BIG, WeaponKind::Rifle, 5),
            (
                15,
                "Grenade",
                ITEMF_WEAPON | ITEMF_NO_MERGE,
                WeaponKind::Thrown,
                0,
            ),
        ] {
            let row = &mut rows[id];
            row[..name.len()].copy_from_slice(name.as_bytes());
            row[0x24..0x2c].copy_from_slice(b"test.i3d");
            let mut word = |at: usize, n: u32| row[at..at + 4].copy_from_slice(&n.to_le_bytes());
            word(0x20, flags);
            word(0x50, 3);
            word(0x5c, kind as u32);
            word(0x74, 40.0f32.to_bits());
            word(0x78, 10.0f32.to_bits());
            if capacity > 0 {
                word(0x60, capacity);
                word(0x64, 48);
                for (step, (action, time)) in
                    [(0, 0), (2, 70), (1, 125), (3, 0)].into_iter().enumerate()
                {
                    word(0x8c + 8 * step, action);
                    word(0x90 + 8 * step, time);
                }
            }
        }
        Self::with_item_table_for_test(rows.concat(), rows.len())
    }
}

pub(in crate::mission_load_session::game_tick) fn with_player(
    test: impl FnOnce(&mut MissionLoadSession),
) {
    with_unbound_player(|session| {
        let player = session.game_inline.get_player().unwrap();
        session.gameplay_tick.bind_player_inventory(player);
        test(session);
    });
}

fn with_unbound_player(test: impl FnOnce(&mut MissionLoadSession)) {
    let fixture = TestFixture::new("player-inventory");
    fixture.write(
        "Models/test.4ds",
        &four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0; 3],
            b"muzzle",
            &[[0.0; 3], [0.2, 0.0, 0.0], [0.0, 0.3, 0.0]],
            &[[0, 1, 2]],
            None,
        )]),
    );
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.definition_tables = GameDefinitionTables::for_player_inventory_test();
    session.definition_tables.weapon_catalog().unwrap();
    let (player, _) = spawn_dummy_actor(
        &mut session,
        scene,
        human::ACTOR_PLAYER,
        [0.0; 3],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));
    let human = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(player)
        .unwrap();
    human.set_alive(true);
    human.inventory_mut().set_can_have_big_weapon_true();
    test(&mut session);
    session.release_gameplay_tick_host().unwrap();
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn actor(session: &MissionLoadSession) -> &human::HumanState {
    let player = session.game_inline.get_player().unwrap();
    session
        .loader
        .as_ref()
        .unwrap()
        .content
        .actors
        .world
        .human(player)
        .unwrap()
}

fn inventory(session: &mut MissionLoadSession) -> &mut InventorySystem {
    let player = session.game_inline.get_player().unwrap();
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(player)
        .unwrap()
        .inventory_mut()
        .system_mut()
}

fn hud(session: &MissionLoadSession) -> LiveHudTelemetry {
    telemetry_from_session(
        session, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "test", "test", 0,
    )
}

fn tick(session: &mut MissionLoadSession, ms: u32, input: GameplayInputState) {
    session.tick_gameplay(ms, &input).unwrap();
}

fn select(key: u8) -> GameplayInputState {
    GameplayInputState {
        select_weapon_slot: Some(key),
        ..Default::default()
    }
}

fn assert_drawn(session: &MissionLoadSession, key: u8, id: u16) {
    let gt = &session.gameplay_tick;
    let index = usize::from(key - 1);
    assert_eq!(actor(session).inventory().right_hand().id, id);
    assert_eq!(session.player_hand_weapon().unwrap().item_id, id);
    assert_eq!(session.player_quick_weapon().unwrap().item_id, id);
    assert_eq!(gt.weapons.active_slot, index);
    assert_eq!(gt.weapons.drawn_item(), Some(id));
    assert_eq!(gt.weapon_visual.attached_item, Some(id));
    assert_eq!(gt.weapon_visual.attached_slot, Some(index));
    assert!(gt.weapon_visual.weapon_model_frame.is_some());
    assert!(!hud(session).weapon_holstered);
}

#[test]
fn all_script_chapters_bind_an_empty_hand_before_the_first_input() {
    use crate::campaign_missions::{script_owns_chapter, CAMPAIGN_CHAPTERS};

    let mut tested = 0;
    for scene in CAMPAIGN_CHAPTERS
        .iter()
        .map(|chapter| chapter.scene_id)
        .filter(|scene| script_owns_chapter(scene))
    {
        with_unbound_player(|s| {
            let player = s.game_inline.get_player().unwrap();
            s.enable_mise01_mission(scene, [0.0; 3], 0.0);
            s.finish_incoming_transition().unwrap();
            if s.gameplay_tick.autodrom_race.active {
                s.gameplay_tick.script_race.configure(5, 12, 0, 44).unwrap();
            }
            s.defer_race_to_script().unwrap();
            assert_eq!(
                s.gameplay_tick.weapon_visual.inventory_owner,
                Some(player),
                "{scene}"
            );
            assert_eq!(s.gameplay_tick.weapons.slots, [EMPTY; 6], "{scene}");
            for key in 1..=6 {
                tick(
                    s,
                    16,
                    GameplayInputState {
                        fire_weapon: true,
                        ..select(key)
                    },
                );
                let gt = &s.gameplay_tick;
                assert_eq!(gt.combat.shots_fired, 0, "{scene} key {key}");
                assert!(gt.grenade_explosions.projectiles.is_empty(), "{scene}");
                assert!(gt.weapons.holstered, "{scene}");
                assert_eq!(gt.weapons.slots, [EMPTY; 6], "{scene}");
                assert_eq!(gt.weapon_visual.attached_item, None, "{scene}");
                assert_eq!(actor(s).inventory().right_hand().id, 0, "{scene}");
            }
            assert_eq!(hud(s).weapon_label, None, "{scene}");
            assert_eq!(hud(s).weapon_ammo, None, "{scene}");
        });
        tested += 1;
    }
    assert_eq!(tested, 65);
}

#[test]
fn direct_race_and_championship_do_not_claim_the_story_inventory() {
    for championship in [false, true] {
        with_unbound_player(|s| {
            s.enable_mise01_mission("mise06-autodrom", [0.0; 3], 0.0);
            s.finish_incoming_transition().unwrap();
            if championship {
                s.enable_racing_championship().unwrap();
            }
            tick(s, 16, Default::default());
            assert!(s.uses_host_weapons());
            assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, None);
            assert_eq!(s.gameplay_tick.weapons, LiveWeaponInventory::default());
        });
    }
}

#[test]
fn game_init_without_an_explicit_controller_uses_the_selected_actors_weapon() {
    with_unbound_player(|s| {
        *inventory(s).pocket_mut(0).unwrap() = GameItem::new(6, 3, 0);
        s.mark_game_initialized_for_init().unwrap();
        assert!(s.gameplay_tick.active_mission_name.is_empty());
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..select(1)
            },
        );
        assert_drawn(s, 1, 6);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(6, 2, 0));
        assert_eq!(s.indicators().unwrap().ammo(), (2, 0));
    });
}

#[test]
fn a_late_player_selection_does_not_expose_host_drops_or_default_weapons() {
    with_unbound_player(|s| {
        let player = s.game_inline.get_player().unwrap();
        s.game_inline.set_player(None);
        s.enable_mise01_mission("mise08-hotel", [0.0; 3], 0.0);
        s.gameplay_tick.dropped_weapons.push(DroppedWeaponPickup {
            pos: [0.0; 3],
            weapon_slot: 0,
            weapon_item_id: None,
            ammo: 8,
            model_frame: None,
            phase: 0.0,
        });
        let input = GameplayInputState {
            fire_weapon: true,
            enter_exit_car_pressed: true,
            ..select(1)
        };
        tick(s, 16, input.clone());
        assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
        assert!(!s.gameplay_tick.combat.is_melee_swinging());
        assert_eq!(s.gameplay_tick.weapons.slots, [EMPTY; 6]);
        assert_eq!(hud(s).weapon_label, None);
        assert_eq!(hud(s).weapon_ammo, None);
        assert_eq!(s.gameplay_tick.dropped_weapons.len(), 1);
        s.game_inline.set_player(Some(player));
        tick(s, 16, input);
        assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, Some(player));
        assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
        assert_eq!(s.gameplay_tick.dropped_weapons.len(), 1);
        assert_eq!(s.gameplay_tick.dropped_weapons[0].ammo, 8);
    });
}

#[test]
fn key_one_fires_exactly_the_six_owned_revolver_rounds() {
    struct Names;
    impl HudTextLookup for Names {
        fn lookup_hud_text(&self, id: u32) -> Option<String> {
            (id == crate::player_actor::WEAPON_TEXT_BASE + 6).then(|| "Localized revolver".into())
        }
    }

    with_player(|s| {
        *inventory(s).pocket_mut(0).unwrap() = GameItem::new(6, 6, 0);
        tick(s, 16, select(2));
        assert_eq!(
            s.gameplay_tick.weapons.inventory_items,
            [Some(6), None, None, None, None, None]
        );
        assert!(s.gameplay_tick.weapons.holstered);
        assert_eq!(actor(s).inventory().right_hand().id, 0);
        let fire = GameplayInputState {
            fire_weapon: true,
            ..Default::default()
        };
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..select(1)
            },
        );
        assert_drawn(s, 1, 6);
        let localized = telemetry_from_session_with_text(
            s,
            Some(&Names),
            false,
            0.0,
            0,
            0.0,
            [0.0; 3],
            0.0,
            "test",
            "test",
            0,
        );
        assert_eq!(
            localized.weapon_label.as_deref(),
            Some("Localized revolver")
        );
        assert_eq!(s.gameplay_tick.weapon_visual.slide_kick_ms, 0);
        assert_eq!(actor(s).weapon_kind(), human::WEAPON_KIND_PISTOL);
        assert_eq!(actor(s).right_hand_fire_anim(), 3);
        assert_eq!(s.gameplay_tick.weapons.active().mag_size, 6);
        assert_eq!(s.gameplay_tick.combat.fire_cooldown_ms, 70);
        tick(s, 69, fire.clone());
        assert_eq!(s.gameplay_tick.combat.shots_fired, 1);
        for remaining in (0u16..=5).rev() {
            if remaining < 5 {
                tick(s, 70, fire.clone());
            }
            assert_eq!(
                actor(s).inventory().right_hand(),
                &GameItem::new(6, i32::from(remaining), 0)
            );
            assert_eq!(s.indicators().unwrap().ammo(), (u32::from(remaining), 0));
            let view = hud(s);
            assert_eq!(view.weapon_ammo, Some((remaining, 0)));
            assert_eq!(view.weapon_label.as_deref(), Some("Revolver"));
        }
        tick(s, 80, fire);
        assert_eq!(s.gameplay_tick.combat.shots_fired, 6);
        assert!(!s.gameplay_tick.weapons.can_reload_now());
        assert!(!s.gameplay_tick.weapons.can_fire_now());
        assert_drawn(s, 1, 6);
    });
}

#[test]
fn numeric_selection_moves_real_items_and_holstering_remembers_the_variant() {
    with_player(|s| {
        let inv = inventory(s);
        *inv.right_hand_mut() = GameItem::new(6, 3, 1);
        *inv.pocket_mut(0).unwrap() = GameItem::new(9, 7, 14);
        *inv.big_weapon_mut() = GameItem::new(4, 0, 0);
        let toggle = GameplayInputState {
            toggle_holster: true,
            ..Default::default()
        };
        tick(s, 16, Default::default());
        assert_drawn(s, 1, 6);
        tick(s, 16, toggle.clone());
        assert!(hud(s).weapon_holstered);
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, None);
        assert_eq!(s.indicators().unwrap().ammo(), (0, 0));
        assert_eq!(s.player_quick_weapon().unwrap().item_id, 6);
        tick(s, 16, toggle);
        assert_drawn(s, 1, 6);
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..select(4)
            },
        );
        assert_drawn(s, 4, 4);
        assert_eq!(hud(s).weapon_ammo, None);
        assert_eq!(actor(s).weapon_kind(), human::WEAPON_KIND_BAT);
        assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
        assert!(s.gameplay_tick.combat.is_melee_swinging());
        tick(s, 16, select(1));
        assert_drawn(s, 1, 6);
        assert_eq!(actor(s).inventory().get_ammo(), (3, 1));
        assert!(inventory(s).pockets().contains(&GameItem::new(9, 7, 14)));
        assert_eq!(inventory(s).big_weapon().id, 4);
    });
}

#[test]
fn repeated_number_fires_the_next_pistol_after_emptying_the_revolver_and_q_recalls_it() {
    with_player(|s| {
        *inventory(s).pocket_mut(0).unwrap() = GameItem::new(6, 1, 0);
        *inventory(s).pocket_mut(1).unwrap() = GameItem::new(9, 7, 14);
        let fire = GameplayInputState {
            fire_weapon: true,
            ..select(1)
        };
        tick(s, 16, fire.clone());
        assert_drawn(s, 1, 6);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(6, 0, 0));
        assert!(!s.gameplay_tick.weapons.can_reload_now());
        assert_eq!(hud(s).weapon_ammo, Some((0, 0)));
        tick(s, 16, fire);
        assert_drawn(s, 1, 9);
        assert_eq!(s.gameplay_tick.combat.shots_fired, 2);
        assert_eq!(s.gameplay_tick.weapons.active().mag_size, 7);
        assert_eq!(hud(s).weapon_label.as_deref(), Some("Pistol"));
        assert_eq!(hud(s).weapon_ammo, Some((6, 14)));
        assert_eq!(s.indicators().unwrap().ammo(), (6, 14));
        assert!(inventory(s).pockets().contains(&GameItem::new(6, 0, 0)));
        let toggle = GameplayInputState {
            toggle_holster: true,
            ..Default::default()
        };
        tick(s, 16, toggle.clone());
        assert_eq!(actor(s).inventory().right_hand().id, 0);
        assert_eq!(s.player_quick_weapon().unwrap().item_id, 9);
        tick(s, 16, toggle.clone());
        assert_drawn(s, 1, 9);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(9, 6, 14));
        tick(s, 16, select(1));
        assert_drawn(s, 1, 6);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(6, 0, 0));
        assert!(inventory(s).pockets().contains(&GameItem::new(9, 6, 14)));
        tick(
            s,
            16,
            GameplayInputState {
                toggle_holster: true,
                ..select(1)
            },
        );
        assert_eq!(actor(s).inventory().right_hand().id, 0);
        assert_eq!(s.player_quick_weapon().unwrap().item_id, 9);
        tick(s, 16, toggle);
        assert_drawn(s, 1, 9);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(9, 6, 14));
    });
}

#[test]
fn cycling_a_full_coat_visits_all_variants_and_forgets_removed_items() {
    with_player(|s| {
        *inventory(s).right_hand_mut() = GameItem::new(6, 3, 1);
        for (i, id) in [9, 5, 8, 15, 5].into_iter().enumerate() {
            *inventory(s).pocket_mut(i).unwrap() = GameItem::new(id, 0, 0);
        }
        tick(s, 16, Default::default());
        assert_drawn(s, 1, 6);
        s.gameplay_tick.combat.fire_cooldown_ms = 300;
        tick(
            s,
            16,
            GameplayInputState {
                toggle_holster: true,
                ..select(1)
            },
        );
        assert_drawn(s, 1, 8);
        assert_eq!(s.gameplay_tick.combat.fire_cooldown_ms, 0);
        for id in [9, 6, 8] {
            tick(s, 16, select(1));
            assert_drawn(s, 1, id);
        }
        assert!(inventory(s).remove(&GameItem::new(9, 0, 0), None));
        tick(s, 16, select(1));
        assert_drawn(s, 1, 6);
        assert_eq!(actor(s).inventory().right_hand(), &GameItem::new(6, 3, 1));
        assert_eq!(
            s.gameplay_tick.weapons.slots[combat::SLOT_MOLOTOV].loaded,
            2
        );
        assert_eq!(
            s.gameplay_tick.weapons.slots[combat::SLOT_GRENADE].loaded,
            1
        );
    });
}

#[test]
fn reload_uses_the_held_capacity_timing_and_magazine_policy() {
    for (id, after) in [(6, (6, 1)), (9, (5, 0))] {
        with_player(|s| {
            let hand = inventory(s).right_hand_mut();
            *hand = GameItem::new(id, 2, 5);
            hand.set_clip_out(1);
            let fire = GameplayInputState {
                fire_weapon: true,
                ..Default::default()
            };
            tick(s, 16, fire.clone());
            assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
            tick(
                s,
                16,
                GameplayInputState {
                    reload_weapon: true,
                    ..Default::default()
                },
            );
            assert_eq!(s.gameplay_tick.combat.reload_remaining_ms, 125);
            assert!(actor(s).reloading());
            assert!(!actor(s).loading_shells());
            tick(s, 80, Default::default());
            tick(s, 44, Default::default());
            assert_eq!(actor(s).inventory().get_ammo(), (2, 5));
            assert_eq!(s.gameplay_tick.combat.reload_remaining_ms, 1);
            tick(s, 1, fire);
            assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
            assert!(!actor(s).reloading());
            assert_eq!(actor(s).inventory().right_hand().clip_out, 0);
            assert_eq!(
                actor(s).inventory().get_ammo(),
                (u32::from(after.0), i32::from(after.1))
            );
            assert_eq!(
                s.indicators().unwrap().ammo(),
                (u32::from(after.0), u32::from(after.1))
            );
            assert_eq!(hud(s).weapon_ammo, Some(after));
            assert_drawn(s, 1, id);
        });
    }
}

#[test]
fn last_round_reaches_reload_with_the_trigger_up_but_a_fresh_draw_does_not() {
    with_player(|s| {
        *inventory(s).right_hand_mut() = GameItem::new(6, 1, 4);
        *inventory(s).big_weapon_mut() = GameItem::new(10, 0, 20);
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..Default::default()
            },
        );
        assert_eq!(actor(s).inventory().get_ammo(), (0, 4));
        tick(s, 69, Default::default());
        assert!(!actor(s).reloading());
        tick(s, 1, Default::default());
        assert_eq!(s.gameplay_tick.combat.reload_remaining_ms, 125);
        tick(s, 80, Default::default());
        tick(s, 45, Default::default());
        assert_eq!(actor(s).inventory().get_ammo(), (4, 0));
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..Default::default()
            },
        );
        tick(s, 70, select(2));
        assert_drawn(s, 2, 10);
        assert!(!actor(s).reloading());
        assert_eq!(actor(s).inventory().get_ammo(), (0, 20));
    });
}

#[test]
fn empty_pump_starts_on_fire_then_repeats_one_shell_at_a_time() {
    with_player(|s| {
        *inventory(s).big_weapon_mut() = GameItem::new(11, 0, 3);
        tick(
            s,
            16,
            GameplayInputState {
                fire_weapon: true,
                ..select(3)
            },
        );
        assert_drawn(s, 3, 11);
        assert!(actor(s).loading_shells());
        for loaded in 1..=3 {
            assert_eq!(s.gameplay_tick.combat.reload_remaining_ms, 125);
            tick(s, 80, Default::default());
            tick(s, 45, Default::default());
            assert_eq!(
                actor(s).inventory().right_hand(),
                &GameItem::new(11, loaded, 3 - loaded)
            );
        }
        assert_eq!(hud(s).weapon_ammo, Some((3, 0)));
        assert!(!actor(s).reloading());
        assert!(!actor(s).loading_shells());
        assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
    });
}

#[test]
fn selecting_a_long_gun_cancels_the_previous_hands_reload() {
    for id in [10, 13] {
        with_player(|s| {
            *inventory(s).right_hand_mut() = GameItem::new(6, 2, 5);
            *inventory(s).big_weapon_mut() = GameItem::new(id, 2, 10);
            tick(
                s,
                16,
                GameplayInputState {
                    reload_weapon: true,
                    ..Default::default()
                },
            );
            assert!(actor(s).reloading());
            tick(s, 80, select(2));
            assert_drawn(s, 2, id);
            assert!(!actor(s).reloading());
            assert_ne!(s.gameplay_tick.combat.active_toast(), Some("PŘEBÍJENÍ..."));
            tick(s, 80, Default::default());
            assert_eq!(actor(s).inventory().get_ammo(), (2, 10));
            tick(s, 16, select(1));
            assert_drawn(s, 1, 6);
            assert_eq!(actor(s).inventory().get_ammo(), (2, 5));
        });
    }
}

#[test]
fn a_replaced_player_or_changed_hand_cannot_spend_another_items_round() {
    with_player(|s| {
        *inventory(s).right_hand_mut() = GameItem::new(6, 2, 0);
        tick(s, 16, Default::default());
        let player = s.game_inline.get_player().unwrap();
        s.game_inline.set_player(None);
        assert!(s.player_hand_weapon().is_none());
        assert!(s.player_quick_weapon().is_none());
        assert!(s.spend_player_round().is_err());
        s.game_inline.set_player(Some(player));
        assert_eq!(actor(s).inventory().get_ammo(), (2, 0));
        *inventory(s).right_hand_mut() = GameItem::new(9, 7, 14);
        assert!(s.player_quick_weapon().is_none());
        assert!(s.spend_player_round().is_err());
        assert_eq!(actor(s).inventory().get_ammo(), (7, 14));
        tick(s, 16, Default::default());
        assert_drawn(s, 1, 9);
    });
}

#[path = "throwable_tests.rs"]
mod throwable_tests;

#[test]
fn throwing_consumes_one_physical_item_and_never_adds_a_punch() {
    for (key, id, kind, cooldown) in [
        (5, 5, ThrowableKind::Molotov, combat::MOLOTOV_COOLDOWN_MS),
        (
            6,
            15,
            ThrowableKind::FragGrenade,
            combat::GRENADE_COOLDOWN_MS,
        ),
    ] {
        with_player(|s| {
            let victim = throwable_tests::spawn_victim(s);
            let inv = inventory(s);
            *inv.pocket_mut(0).unwrap() = GameItem::new(id, 0, 0);
            *inv.pocket_mut(1).unwrap() = GameItem::new(id, 0, 0);
            tick(s, 16, select(key));
            assert_drawn(s, key, id);
            assert_eq!(hud(s).weapon_ammo, Some((2, 0)));
            s.gameplay_tick.combat_targets.push(combat::CombatTarget {
                id: 17,
                pos_xz: [0.0, 0.5],
                radius_m: 0.4,
                health: 100,
            });
            tick(
                s,
                16,
                GameplayInputState {
                    fire_weapon: true,
                    ..Default::default()
                },
            );
            let gt = &s.gameplay_tick;
            assert_eq!(gt.grenade_explosions.projectiles.len(), 1);
            assert_eq!(gt.grenade_explosions.projectiles[0].kind, kind);
            assert_eq!(gt.combat.fire_cooldown_ms, cooldown);
            assert_eq!(gt.combat.hits_landed, 0);
            assert_eq!(gt.combat.shots_fired, 0);
            assert_eq!(gt.combat_targets[0].health, 100);
            assert_eq!(actor(s).inventory().right_hand().id, 0);
            assert!(gt.weapons.holstered);
            assert_eq!(gt.weapon_visual.attached_item, None);
            assert_eq!(hud(s).weapon_ammo, Some((1, 0)));
            tick(s, 16, select(key));
            assert_drawn(s, key, id);
            throwable_tests::run_to_damage(s, victim, kind);
        });
    }
}

#[test]
fn owned_empty_inventory_does_not_consume_host_only_drops_or_default_weapons() {
    with_player(|s| {
        s.gameplay_tick.dropped_weapons.push(DroppedWeaponPickup {
            pos: [0.0; 3],
            weapon_slot: 0,
            weapon_item_id: None,
            ammo: 8,
            model_frame: None,
            phase: 0.0,
        });
        for key in 1..=6 {
            tick(s, 16, select(key));
        }
        assert!(!s.collect_nearest_dropped_weapon([0.0; 3], 1.0));
        assert_eq!(s.gameplay_tick.dropped_weapons.len(), 1);
        assert_eq!(s.gameplay_tick.dropped_weapons[0].ammo, 8);
        assert_eq!(s.gameplay_tick.weapons.slots, [EMPTY; 6]);
        assert_eq!(s.player_hand_weapon().unwrap().kind, WeaponKind::Fists);
        assert_eq!(hud(s).weapon_label, None);
        assert_eq!(hud(s).weapon_ammo, None);
    });
}
