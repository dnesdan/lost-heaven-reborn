//! Check the finale separately from walking the exhibition. Positions here
//! set up detector visits and firing lanes. All damage, ammunition, script
//! events and scene requests must come from gameplay.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::human_actor::HUMAN_PROPERTY_ENERGY;

fn ticks(
    s: &mut MissionLoadSession,
    count: usize,
    mut input: impl FnMut(&MissionLoadSession, usize) -> GameplayInputState,
    recordings: &mut Vec<String>,
) -> Result<(), String> {
    for tick in 0..count {
        let host = &s.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            recordings.push(host.active_rep_name.clone().unwrap());
            s.skip_active_cutscene();
        }
        let controls = input(s, tick);
        s.tick_gameplay(16, &controls)?;
        let state = s.gameplay_tick_state();
        let vm = &state.mission_scripts;
        if vm.global_init_frontier.is_some()
            || !vm.frontiers.is_empty()
            || state.combat.game_over
            || s.campaign_failed()
        {
            return Err(format!(
                "gallery finale at tick {} with {} health, init={:?}, errors={:?}",
                vm.tick_count, state.combat.player_health, vm.global_init_frontier, vm.frontiers
            ));
        }
        if s.pending_mission_change().is_some() {
            break;
        }
    }
    Ok(())
}

fn idle(_: &MissionLoadSession, _: usize) -> GameplayInputState {
    GameplayInputState::default()
}

fn reload(_: &MissionLoadSession, tick: usize) -> GameplayInputState {
    GameplayInputState {
        reload_weapon: tick == 0,
        ..Default::default()
    }
}

fn fight(s: &mut MissionLoadSession) -> Result<(), String> {
    fight_at_the_entrance(s)?;
    let mut recordings = Vec::new();
    for (name, use_key, duration) in [
        (FIRST_ROOM, false, 20),
        (SECOND_ROOM, false, 60),
        (STAIRS, false, 25),
        (GRENADE, false, 20),
        (STAIRS, false, 270),
        ("load animation 20.6", false, 46),
        ("aktivace mistnosti", true, 920),
        ("aktivace schovanych chlapku", false, 15),
        ("aktivace poslednich chlapku", false, 15),
        ("aktivace sama", false, 100),
        ("aktivace granatu 1", false, 15),
        ("aktivace mistnosti", false, 340),
        ("vypnuti hudby", false, 35),
        ("load animation 20.4", false, 135),
        ("sam ai", false, 523),
    ] {
        visit_sensor(s, name, use_key)?;
        ticks(s, duration, idle, &mut recordings)?;
        assert!(
            s.pending_mission_change().is_none(),
            "early change at {name}"
        );
    }
    assert_eq!(recordings, ["record20c", "record20d"]);
    assert_eq!(player_ammo(s), (6, 24));
    let saves = &s.game_state().autosave_log().saves;
    assert!(saves
        .iter()
        .any(|save| save.full && save.head.mission_name_id == 5561));

    let target = scene_actor(s, "Sam")?.0;
    let energy = |s: &MissionLoadSession| {
        world(s)
            .human_property(target, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current
    };
    let aim_at_target = |s: &MissionLoadSession, tick| {
        let mut input = aim(s, target, 1.67);
        if tick == 0 {
            input.select_weapon_slot = Some(1);
        }
        input
    };
    let near = |s: &mut MissionLoadSession| -> Result<(), String> {
        let [x, y, z] = world(s).state(target).unwrap().pos();
        assert!(s.apply_saved_player_pose([x, y, z - 1.04], 0.0));
        advance(s, 16, &GameplayInputState::default())
    };
    assert_eq!(energy(s), 10_000.);
    let cover = [19.5, 18.45, 35.25];
    for _ in 0..3 {
        near(s)?;
        ticks(s, 70, aim_at_target, &mut recordings)?;
    }
    assert!(s.apply_saved_player_pose(cover, 0.0));
    advance(s, 16, &GameplayInputState::default())?;
    ticks(s, 230, aim_at_target, &mut recordings)?;
    near(s)?;
    ticks(s, 90, aim_at_target, &mut recordings)?;
    ticks(s, 208, reload, &mut recordings)?;
    assert!((9600.0..10_000.0).contains(&energy(s)));

    // Fire from outside the patrol detectors. Crossing one while Sam
    // moves sends a different script event and selects a different path.
    assert!(s.apply_saved_player_pose([12.35, 18.45, 21.8], 0.0));
    advance(s, 16, &GameplayInputState::default())?;
    // Allow time to aim and fire a full cylinder at normal cadence.
    ticks(s, 215, aim_at_target, &mut recordings)?;
    assert!(energy(s) < 9600., "first encounter, energy {}", energy(s));
    assert!(s.apply_saved_player_pose(cover, 0.0));
    advance(s, 16, &GameplayInputState::default())?;
    ticks(s, 160, reload, &mut recordings)?;
    assert_eq!(actor_state(s, "load animation 20.5")?, ACTSTATE_ACTIVE);
    visit_sensor(s, "load animation 20.5", false)?;
    ticks(s, 160, idle, &mut recordings)?;
    assert_eq!(energy(s), 10_000.);
    for duration in [70, 120] {
        near(s)?;
        ticks(s, duration, aim_at_target, &mut recordings)?;
        if s.pending_mission_change().is_some() {
            break;
        }
    }
    if s.pending_mission_change().is_none() {
        ticks(s, 340, idle, &mut recordings)?;
    }
    assert!(energy(s) < 9950.);
    assert_eq!(recordings, ["record20c", "record20d", "record20e"]);
    assert!(s
        .pending_mission_change()
        .is_some_and(|request| request.target().eq_ignore_ascii_case("fmv konec")));
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT, uses detector and combat setup positions"]
fn installed_campaign_vm_runs_both_gallery_encounters_and_requests_the_ending() -> Result<(), String>
{
    let mut scene = arrive()?;
    if let Err(fight_error) = fight(&mut scene) {
        return match close(scene) {
            Ok(()) => Err(fight_error),
            Err(cleanup) => Err(format!("{fight_error}. Disposal also failed ({cleanup})")),
        };
    }
    let unlocked = scene.garage_roster().profile();
    assert_eq!(
        unlocked.freeride_enabled,
        lhr_engine::main_menu::FREERIDE_EXTREME
    );
    let ending = follow(scene, "fmv konec")?;
    assert_eq!(ending.garage_roster().profile(), unlocked);
    super::super::recording::play_ending(ending)
}
