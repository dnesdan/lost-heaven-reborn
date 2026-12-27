//! The entrance and ambush use player input inside the gallery. The separate
//! finale test also sets up later sensor visits and combat positions.
#![forbid(unsafe_code)]

#[path = "gallery/finale.rs"]
mod finale;

use super::*;
use lhr_engine::actor_world::{ActorWorld, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE};
use lhr_engine::ai_entity_core::{ENTITY_STATE_FIGHT, ENTITY_SUB_FIGHT_GUARD_STAND};
use lhr_engine::human_actor::HumanInventory;
use lhr_engine::script_scheduler::ActorReferenceId;

const FIRST_ROOM: &str = "aktivace prvni mistnosti";
const SECOND_ROOM: &str = "aktivace druhe casti";
const STAIRS: &str = "aktivace sebehnuti chlapku";
const GRENADE: &str = "aktivace granatu";

fn world(s: &MissionLoadSession) -> &ActorWorld {
    &s.loader().unwrap().content.actors.world
}

fn inventory(s: &MissionLoadSession, actor: ActorReferenceId) -> &HumanInventory {
    world(s).human(actor).unwrap().inventory()
}

fn actor_state(s: &MissionLoadSession, name: &str) -> Result<u32, String> {
    let (actor, _) = scene_actor(s, name)?;
    Ok(world(s).state(actor).unwrap().act_state())
}

fn advance(s: &mut MissionLoadSession, ms: u32, input: &GameplayInputState) -> Result<(), String> {
    s.tick_gameplay(ms, input)?;
    let state = s.gameplay_tick_state();
    let vm = &state.mission_scripts;
    if vm.global_init_frontier.is_some()
        || !vm.frontiers.is_empty()
        || vm.mission_end_status.is_some()
        || s.campaign_failed()
        || s.campaign_finished()
        || s.next_campaign_transition_target().is_some()
    {
        return Err(format!(
            "gallery tick {} at {:?}, init={:?}, end={:?}, health={}, next={:?}, errors={:?}",
            vm.tick_count,
            s.game_state().player_pos(),
            vm.global_init_frontier,
            vm.mission_end_status,
            state.combat.player_health,
            s.next_campaign_transition_target(),
            vm.frontiers
        ));
    }
    Ok(())
}

fn run_to(s: &mut MissionLoadSession, [x, z]: [f32; 2]) -> Result<(), String> {
    for _ in 0..250 {
        let [px, _, pz] = s.game_state().player_pos();
        if (x - px).hypot(z - pz) < 0.35 {
            return Ok(());
        }
        let state = s.gameplay_tick_state();
        let delta = (x - px).atan2(z - pz) - state.player_yaw - state.camera_yaw_offset;
        let turn = delta.sin().atan2(delta.cos());
        let input = GameplayInputState {
            look_yaw_delta: turn.clamp(-0.2, 0.2),
            forward: if turn.abs() < 0.22 { 1.0 } else { 0.0 },
            sprint_or_handbrake: true,
            ..Default::default()
        };
        advance(s, 40, &input)?;
    }
    Err(format!(
        "could not reach [{x}, {z}] from {:?}",
        s.game_state().player_pos()
    ))
}

fn play_intro(s: &mut MissionLoadSession) -> Result<(), String> {
    let player = s.player_select().unwrap().player.unwrap();
    let (sam, _) = scene_actor(s, "Sam")?;
    assert!(!s.gameplay_tick_state().campaign_chapter.active);
    assert_eq!(s.game_state().objectives(), &[20_960_003]);
    assert!(inventory(s, player).system().is_in(6, false));
    assert_eq!(inventory(s, player).right_hand().item_id(), 0);
    assert!(!inventory(s, sam).system().is_in(10, false));
    let sam_order = |s: &MissionLoadSession| {
        let ai = world(s).inspect_entity(sam).unwrap().game_init_state();
        (ai.locked_state, ai.locked_substate)
    };
    let stand_guard = (ENTITY_STATE_FIGHT, ENTITY_SUB_FIGHT_GUARD_STAND as i32);
    assert_ne!(sam_order(s), stand_guard);

    // Play the entire recording. The intro script owns the controls and
    // equips the pistol brought over from Paulie's apartment.
    let idle = GameplayInputState::default();
    let mut saw_recording = false;
    for _ in 0..5000 {
        advance(s, 64, &idle)?;
        let host = &s.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record20b"));
            assert!(s.player_controls_locked()?);
            saw_recording = true;
        } else if saw_recording && !s.player_controls_locked()? && sam_order(s) == stand_guard {
            break;
        }
    }
    assert!(saw_recording && !s.gameplay_tick_state().cutscene_host.is_playing());
    assert!(!s.player_controls_locked()?);
    let saves = &s.game_state().autosave_log().saves;
    assert_eq!(saves.len(), 1);
    assert_eq!(
        (saves[0].head.mission_name_id, saves[0].full),
        (5560, false)
    );
    assert_eq!(inventory(s, player).right_hand().item_id(), 6);
    assert_eq!(player_ammo(s), (6, 0));
    assert!(inventory(s, sam).system().is_in(10, false));
    assert_eq!(sam_order(s), stand_guard);
    assert_eq!(actor_state(s, FIRST_ROOM)?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, "detekce healtu chlapku")?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, "load animation 20.6")?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, "aktivace sama")?, ACTSTATE_INACTIVE);
    assert_eq!(actor_state(s, "SalMan01K2")?, ACTSTATE_INACTIVE);
    assert_eq!(actor_state(s, "SalMan02K2")?, ACTSTATE_INACTIVE);
    assert_eq!(actor_state(s, STAIRS)?, ACTSTATE_INACTIVE);
    Ok(())
}

fn open_exhibition_doors(s: &mut MissionLoadSession) -> Result<(), String> {
    use lhr_engine::door_actor::DoorMotionState::{Closed, Open, Opening};

    let (master, _) = scene_actor(s, "Mesh151")?;
    let (other, _) = scene_actor(s, "Mesh152")?;
    let door = world(s).door(master).unwrap();
    assert_eq!(door.linked.door()?, Some(other));
    assert!(door.using_listed && !door.is_locked());
    let motion = |s: &MissionLoadSession| {
        [master, other].map(|id| world(s).door(id).unwrap().motion_state())
    };
    // These frames are parent-relative. Approach the registered world-space
    // midpoint from the landing, facing down the corridor along negative X.
    let [x, _, z] = door.using_object.pos;
    run_to(s, [x + 0.65, z])?;
    let run_forward = |s: &mut MissionLoadSession| -> Result<f32, String> {
        let input = GameplayInputState {
            forward: 1.0,
            sprint_or_handbrake: true,
            ..Default::default()
        };
        for _ in 0..8 {
            advance(s, 40, &input)?;
        }
        Ok(s.game_state().player_pos()[0])
    };

    // The same forward input must only cross the threshold after using E.
    assert_eq!(motion(s), [Some(Closed); 2]);
    let before_use = run_forward(s)?;
    assert!(
        before_use > x,
        "crossed closed doors at X={before_use}, threshold={x}"
    );
    let use_key = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    advance(s, 16, &use_key)?;
    assert_eq!(motion(s), [Some(Opening); 2]);
    for _ in 0..90 {
        advance(s, 16, &GameplayInputState::default())?;
        if motion(s) == [Some(Open); 2] {
            break;
        }
    }
    assert_eq!(motion(s), [Some(Open); 2]);
    let after_use = run_forward(s)?;
    assert!(
        after_use < x,
        "blocked at X={after_use} after opening doors at X={x}"
    );
    Ok(())
}

fn gallery_ambush(s: &mut MissionLoadSession) -> Result<(), String> {
    play_intro(s)?;
    // Ascend the left staircase, follow the exhibition rooms around the
    // dividing wall and return along the parallel corridor.
    run_to(s, [15.0, 20.75])?;
    run_to(s, [3.53, 20.76])?;
    assert_eq!(actor_state(s, FIRST_ROOM)?, ACTSTATE_NONE);
    assert_eq!(actor_state(s, "SalMan01K2")?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, SECOND_ROOM)?, ACTSTATE_ACTIVE);
    open_exhibition_doors(s)?;
    for corner in [
        [-27.71, 20.76],
        [-27.71, 12.4],
        [-6.0, 12.4],
        // Keep clear of SalMan03K2 before turning into the open doorway.
        [0.45, 12.4],
        [0.9, 13.68],
        [5.85, 13.61],
    ] {
        run_to(s, corner)?;
    }
    assert_eq!(actor_state(s, SECOND_ROOM)?, ACTSTATE_NONE);
    assert_eq!(actor_state(s, "SalMan02K2")?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, STAIRS)?, ACTSTATE_ACTIVE);
    assert_eq!(actor_state(s, GRENADE)?, ACTSTATE_INACTIVE);
    let guards = [scene_actor(s, "Enemy04K")?, scene_actor(s, "Enemy")?];
    for (actor, _) in guards {
        assert_eq!(
            world(s).state(actor).unwrap().act_state(),
            ACTSTATE_INACTIVE
        );
    }
    run_to(s, [5.83, 7.27])?;
    for _ in 0..90 {
        advance(s, 16, &GameplayInputState::default())?;
        if guards
            .iter()
            .all(|&(actor, start)| world(s).state(actor).unwrap().pos()[2] > start[2] + 1.0)
        {
            break;
        }
    }
    assert_eq!(actor_state(s, STAIRS)?, ACTSTATE_NONE);
    assert_eq!(actor_state(s, GRENADE)?, ACTSTATE_ACTIVE);
    let moves = &s.gameplay_tick_state().mission_scripts.entity_moves;
    for ((actor, start), node) in guards.into_iter().zip([13, 14]) {
        let guard = world(s).state(actor).unwrap();
        assert_eq!(guard.act_state(), ACTSTATE_ACTIVE);
        assert!(
            moves.contains(&(actor, node, true)),
            "missing run to {node}: {moves:?}"
        );
        assert!(
            guard.pos()[2] > start[2] + 1.0,
            "stationary guard at {:?}",
            guard.pos()
        );
    }
    assert_eq!(actor_state(s, "aktivace sama")?, ACTSTATE_INACTIVE);
    assert_eq!(s.game_state().objectives(), &[20_960_003]);
    Ok(())
}

fn arrive() -> Result<MissionLoadSession, String> {
    let mut scene = boot("mise20-pauli", None)?;
    for (target, use_key) in [("mise20-mesto", false), ("mise20-galery", true)] {
        for _ in 0..64 {
            step(&mut scene, false)?;
        }
        approach(&mut scene, target, use_key)?;
        scene = follow(scene, target)?;
    }
    Ok(scene)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and the original chapter 20 scenes"]
fn installed_campaign_vm_arms_the_gallery_ambush_on_foot() -> Result<(), String> {
    let mut scene = arrive()?;
    let result = gallery_ambush(&mut scene);
    close(scene)?;
    result
}

fn aim(s: &MissionLoadSession, target: ActorReferenceId, height: f32) -> GameplayInputState {
    let player = s.player_select().unwrap().player.unwrap();
    let from = world(s).state(player).unwrap().pos();
    let to = world(s).state(target).unwrap().pos();
    point_at(s, from, to, height)
}

fn fight_at_the_entrance(s: &mut MissionLoadSession) -> Result<(), String> {
    use lhr_engine::human_actor::HUMAN_PROPERTY_ENERGY;

    for _ in 0..64 {
        advance(s, 16, &GameplayInputState::default())?;
    }
    assert_eq!(
        s.gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .as_deref(),
        Some("record20b")
    );
    s.skip_active_cutscene();
    for _ in 0..28 {
        advance(s, 16, &GameplayInputState::default())?;
    }
    assert!(!s.player_controls_locked()?);
    let player = s.player_select().unwrap().player.unwrap();
    assert_eq!(inventory(s, player).right_hand().item_id(), 6);
    assert_eq!(player_ammo(s), (6, 0));
    let start = world(s).state(player).unwrap().pos();
    let mut hits = 0;
    // Both models belong to the live actor. Their roots are absent from
    // the scene's ownership list after C_human::GameInit.
    for name in ["SalMan02K", "SalMan01K"] {
        let target = scene_actor(s, name)?.0;
        let energy = |s: &MissionLoadSession| {
            world(s)
                .human_property(target, HUMAN_PROPERTY_ENERGY)
                .unwrap()
                .unwrap()
                .current
        };
        assert!(world(s).human(target).unwrap().runtime.scene_detached);
        assert_eq!(energy(s), 70.);
        for _ in 0..130 {
            let before = energy(s);
            let input = aim(s, target, 1.67);
            advance(s, 16, &input)?;
            let combat = &s.gameplay_tick_state().combat;
            assert_eq!(player_ammo(s), (6 - combat.shots_fired, 0));
            if energy(s) < before {
                hits += 1;
            }
            assert_eq!(combat.hits_landed, hits);
            if world(s).state(target).unwrap().get_dead() {
                break;
            }
        }
        assert_eq!(energy(s), 0.);
        assert_eq!(actor_state(s, name)?, ACTSTATE_NONE);
    }
    assert!(hits >= 2);
    assert_eq!(s.gameplay_tick_state().combat.enemies_defeated, 2);
    assert_eq!(world(s).state(player).unwrap().pos(), start);
    // Both guards carry the same revolver. Walk up to the two real bodies
    // and transfer their remaining rounds through the ordinary use key.
    let remaining = player_ammo(s).0;
    for (name, reserve) in [("SalMan02K", 16), ("SalMan01K", 30)] {
        let (target, [x, _, z]) = scene_actor(s, name)?;
        assert!(inventory(s, target).system().is_in(6, false));
        run_to(s, [x, z])?;
        for _ in 0..15 {
            advance(s, 16, &GameplayInputState::default())?;
        }
        let take = GameplayInputState {
            enter_exit_car_pressed: true,
            ..Default::default()
        };
        for _ in 0..2 {
            advance(s, 16, &take)?;
            for _ in 0..3 {
                advance(s, 16, &GameplayInputState::default())?;
            }
            assert_eq!(player_ammo(s), (remaining, reserve));
            assert!(!inventory(s, target).system().is_in(6, false));
        }
    }
    let reload = GameplayInputState {
        reload_weapon: true,
        ..Default::default()
    };
    advance(s, 16, &reload)?;
    for _ in 0..129 {
        advance(s, 16, &GameplayInputState::default())?;
    }
    assert!(s.gameplay_tick_state().combat.is_reloading());
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and the original chapter 20 scenes"]
fn installed_campaign_vm_spends_the_revolver_on_live_gallery_guards() -> Result<(), String> {
    let mut scene = arrive()?;
    let result = fight_at_the_entrance(&mut scene).and_then(|()| {
        for _ in 0..240 {
            if !scene.gameplay_tick_state().combat.is_reloading() {
                break;
            }
            advance(&mut scene, 16, &GameplayInputState::default())?;
        }
        // The magazine reload discards the unfired round.
        assert_eq!(player_ammo(&scene), (6, 24));
        Ok(())
    });
    close(scene)?;
    result
}
