//! Installation QA. The only position changes supplied by the test are
//! visits to actual use/range sensors. The VM owns the scenes and inventory.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::{
    actor_world::{ActorWorld, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE},
    door_actor::DoorMotionState,
    human_actor::HUMAN_PROPERTY_ENERGY,
    mission_load_session::MissionScriptTickState,
    original_program::ScriptLookTarget,
    script_scheduler::{ActorReferenceId, FrameReferenceId},
    using_object::UsingObjectId,
};

const RECEPTION: &str = "detector_talktorecepcni";
const DESK: &str = "rediteluv stul";
const DIRECTOR: u32 = 8_960_002;
const ROOM: u32 = 8_960_003;
const BOMB: u32 = 8_960_004;

fn actors(s: &MissionLoadSession) -> &ActorWorld {
    &s.loader().unwrap().content.actors.world
}

fn scripts(s: &MissionLoadSession) -> &MissionScriptTickState {
    &s.gameplay_tick_state().mission_scripts
}

fn energy(s: &MissionLoadSession, actor: ActorReferenceId) -> f32 {
    actors(s)
        .human_property(actor, HUMAN_PROPERTY_ENERGY)
        .unwrap()
        .unwrap()
        .current
}

fn check(s: &MissionLoadSession) -> Result<(), String> {
    let g = s.gameplay_tick_state();
    let vm = &g.mission_scripts;
    if vm.global_init_frontier.is_some()
        || !vm.frontiers.is_empty()
        || vm.mission_end_status.is_some()
        || g.combat.game_over
        || g.campaign_chapter.active
    {
        return Err(format!(
            "tick {} init={:?} errors={:?} end={:?} game_over={} chapter={}",
            vm.tick_count,
            vm.global_init_frontier,
            vm.frontiers,
            vm.mission_end_status,
            g.combat.game_over,
            g.campaign_chapter.active
        ));
    }
    Ok(())
}

fn wait_for(
    s: &mut MissionLoadSession,
    ticks: usize,
    actor: &str,
    mut ready: impl FnMut(&MissionLoadSession) -> bool,
) -> Result<(), String> {
    for tick in 0..=ticks {
        if tick > 0 {
            step(s, false)?;
        }
        check(s)?;
        if ready(s) {
            return Ok(());
        }
    }
    Err(format!(
        "waiting for {actor}, objectives={:?}, lock={:?}, recording={:?}, {}",
        s.game_state().objectives(),
        s.player_controls_locked(),
        s.gameplay_tick_state().cutscene_host.active_rep_name,
        probe_state(s, &[actor, DESK, "energy_reditel", "detector_posily"])
    ))
}

fn recording(s: &mut MissionLoadSession, actor: &str, expected: &str) -> Result<(), String> {
    wait_for(s, 200, actor, |s| {
        s.gameplay_tick_state().cutscene_host.is_playing()
    })?;
    let host = &s.gameplay_tick_state().cutscene_host;
    assert_eq!(host.active_rep_name.as_deref(), Some(expected));
    assert!(s.player_controls_locked()?);
    // step() issues the same recording skip as the host and lets RECWAITFOREND resume.
    wait_for(s, 100, actor, |s| {
        !s.gameplay_tick_state().cutscene_host.is_playing()
            && s.player_controls_locked() == Ok(false)
    })
}

fn owns(s: &MissionLoadSession, item: u32) -> bool {
    let player = s.player_select().unwrap().player.unwrap();
    actors(s)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .is_in(item, false)
}

fn colt(s: &MissionLoadSession) -> (u32, i32) {
    let player = s.player_select().unwrap().player.unwrap();
    let inventory = actors(s).human(player).unwrap().inventory().system();
    let mut reserve = 0;
    let loaded = inventory.get_ammo_by_id(9, Some(&mut reserve));
    (loaded, reserve)
}

fn saved(s: &MissionLoadSession, id: u32, full: bool) -> bool {
    s.game_state()
        .autosave_log()
        .saves
        .iter()
        .any(|save| save.head.mission_name_id == id && save.full == full)
}

fn listed(s: &MissionLoadSession, id: UsingObjectId) -> bool {
    s.using_object()
        .objects()
        .iter()
        .any(|entry| entry.object == id)
}

fn reception(s: &mut MissionLoadSession) -> Result<(), String> {
    let player = s.player_select().unwrap().player.unwrap();
    let clerk = scene_actor(s, "recep")?.0;
    let counter = scene_actor(s, RECEPTION)?.0;
    let first = scripts(s).staged_speech_ids.len();
    let looking =
        |s: &MissionLoadSession, target| scripts(s).entity_look_targets.contains(&(clerk, target));
    visit_sensor(s, RECEPTION, true)?;
    wait_for(s, 100, "recep", |s| {
        looking(s, Some(ScriptLookTarget::Actor(player)))
    })?;
    // The detector can rearm while the first exchange is still in progress.
    let finished = |s: &MissionLoadSession| {
        let world = actors(s);
        let script = world
            .inspect_entity(clerk)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap();
        looking(s, None) && script.fields.gosub_stack.is_empty()
    };
    wait_for(s, 1_600, "recep", finished)?;
    // The following two conversations each take and release player control.
    for _ in 0..2 {
        assert!(listed(s, UsingObjectId::Detector(counter)));
        assert!(!s.player_controls_locked()?);
        step(s, true)?;
        wait_for(s, 100, "recep", |s| s.player_controls_locked() == Ok(true))?;
        wait_for(s, 2_500, "recep", finished)?;
        assert!(!s.player_controls_locked()?);
    }
    let vm = scripts(s);
    let lines: Vec<_> = vm.staged_speech_ids[first..]
        .iter()
        .copied()
        .filter(|(who, _)| *who == Some(player) || *who == Some(clerk))
        .collect();
    assert_eq!(
        lines,
        [
            (Some(player), 8_990_011),
            (Some(clerk), 8_990_021),
            (Some(player), 8_990_031),
            (Some(player), 8_990_171),
            (Some(clerk), 8_990_181),
            (Some(clerk), 8_990_182),
            (Some(player), 8_990_191),
            (Some(clerk), 8_990_201),
            (Some(clerk), 8_990_202),
            (Some(player), 8_990_211),
            (Some(clerk), 8_990_221),
            (Some(clerk), 8_990_222),
            (Some(player), 8_990_231),
        ]
    );
    assert!(vm.is_waiting_for_use(counter));
    Ok(())
}

fn prop(s: &MissionLoadSession, detector: &str, name: &str) -> Result<FrameKey, String> {
    Ok(FrameKey(binding(s, detector, name)?.identity()))
}

fn binding(s: &MissionLoadSession, detector: &str, name: &str) -> Result<FrameReferenceId, String> {
    let owner = scene_actor(s, detector)?.0;
    let frames = actors(s)
        .inspect_detector(owner)
        .and_then(|d| d.program())
        .and_then(|p| p.runtime())
        .and_then(|runtime| runtime.fields.frames.as_deref())
        .ok_or_else(|| format!("{detector} has no frame bindings"))?;
    frames
        .iter()
        .find_map(|slot| {
            let reference = *slot.reference().ok()??;
            let frame = FrameKey(reference.identity());
            let raw = s.arena().frame_name_or_empty(frame).ok()?;
            let label = std::str::from_utf8(raw).ok()?.trim_end_matches('\0');
            label.eq_ignore_ascii_case(name).then_some(reference)
        })
        .ok_or_else(|| format!("{detector} did not bind {name}"))
}

fn enabled(s: &MissionLoadSession, frame: FrameKey) -> bool {
    lhr_engine::frame_transform::frame_is_on_flag(s.arena().state(frame).unwrap().flags)
}

fn collect_key(s: &mut MissionLoadSession) -> Result<(), String> {
    let key = scene_actor(s, "klic")?.0;
    let model = prop(s, "klic", "9klic")?;
    assert!(enabled(s, model));
    let office = scene_actor(s, "dverekancl")?.0;
    let locked = |s: &MissionLoadSession| actors(s).door(office).unwrap().is_locked();
    assert!(locked(s) && !owns(s, 16));
    assert!(listed(s, UsingObjectId::Detector(key)));
    visit_sensor(s, "klic", true)?;
    wait_for(s, 32, "klic", |s| s.player_controls_locked() == Ok(true))?;
    assert!(locked(s) && !owns(s, 16));
    wait_for(s, 500, "klic", |s| s.player_controls_locked() == Ok(false))?;
    assert!(!locked(s) && owns(s, 16));
    assert!(!enabled(s, model));
    assert!(!listed(s, UsingObjectId::Detector(key)));
    Ok(())
}

fn visit_room(s: &mut MissionLoadSession) -> Result<(), String> {
    let room = scene_actor(s, "Box469")?.0;
    let sensor = scene_actor(s, "misa")?.0;
    assert_eq!(s.game_state().objectives(), [DIRECTOR, ROOM, BOMB]);
    assert!(!listed(s, UsingObjectId::Door(room)));
    visit_sensor(s, "misa", true)?;
    recording(s, "misa", "record08b.rep")?;
    assert_eq!(s.game_state().objectives(), [DIRECTOR, BOMB]);
    assert!(!listed(s, UsingObjectId::Detector(sensor)));
    assert!(listed(s, UsingObjectId::Door(room)));
    let door = actors(s).door(room).unwrap();
    assert!(door.is_locked());
    assert_eq!(door.motion_state(), Some(DoorMotionState::Closed));
    Ok(())
}

fn try_desk_early(s: &mut MissionLoadSession) -> Result<(), String> {
    let desk = scene_actor(s, DESK)?.0;
    let bomb = prop(s, DESK, "bomba")?;
    assert!(!enabled(s, bomb));
    let player = s.player_select().unwrap().player;
    let first = scripts(s).staged_speech_ids.len();
    assert!(owns(s, 22));
    visit_sensor(s, DESK, true)?;
    wait_for(s, 32, DESK, |s| !listed(s, UsingObjectId::Detector(desk)))?;
    wait_for(s, 300, DESK, |s| listed(s, UsingObjectId::Detector(desk)))?;
    let vm = scripts(s);
    assert!(vm.staged_speech_ids[first..].contains(&(player, 8_990_091)));
    assert_eq!(s.game_state().objectives(), [DIRECTOR, BOMB]);
    assert!(owns(s, 22) && s.game_state().timer_request().is_none());
    assert!(!enabled(s, bomb));
    Ok(())
}

fn check_pistol(s: &MissionLoadSession, loaded: u32, reserve: i32) {
    let player = s.player_select().unwrap().player.unwrap();
    let hand = actors(s).human(player).unwrap().inventory().right_hand();
    assert_eq!(hand.item_id(), 9);
    assert_eq!(colt(s), (loaded, reserve));
    assert_eq!(player_ammo(s), (loaded, reserve));
    assert_eq!(
        s.indicators().unwrap().ammo(),
        (loaded, reserve.try_into().unwrap())
    );
}

fn raise_alarm(s: &mut MissionLoadSession) -> Result<(), String> {
    let counter = scene_actor(s, RECEPTION)?.0;
    let watcher = scene_actor(s, "detector_zakernak2")?.0;
    assert!(listed(s, UsingObjectId::Detector(counter)));
    assert!(scripts(s).is_waiting_for_use(counter));
    assert_eq!(
        actors(s).state(watcher).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    assert_eq!(s.game_state().player_fire_event().1, 201);
    // Aim above the lobby and spend one real round after taking the key.
    let before = s.gameplay_tick_state().combat.shots_fired;
    for tick in 0..3 {
        s.tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: (tick == 0).then_some(1),
                look_pitch_delta: -0.21,
                ..Default::default()
            },
        )?;
        check(s)?;
    }
    check_pistol(s, 7, 21);
    s.tick_gameplay(
        16,
        &GameplayInputState {
            fire_weapon: true,
            ..Default::default()
        },
    )?;
    assert_eq!(s.gameplay_tick_state().combat.shots_fired, before + 1);
    check_pistol(s, 6, 21);
    // The supervisor turns off the counter. Only civil2's subsequent
    // ENEMY_USE_DETECTOR consumes its outstanding DETECTOR_WAITFORUSE.
    wait_for(s, 48, "civil2", |s| {
        !scripts(s).is_waiting_for_use(counter) && !listed(s, UsingObjectId::Detector(counter))
    })?;
    wait_for(s, 48, "civil2", |s| {
        scripts(s)
            .debug_messages
            .iter()
            .any(|d| d.contains("talktorecepni"))
    })?;
    assert_eq!(
        actors(s).state(watcher).unwrap().act_state(),
        ACTSTATE_ACTIVE
    );
    assert_eq!(s.game_state().player_fire_event().1, 0);
    Ok(())
}

fn health(s: &MissionLoadSession, current: f32, lives: u32) {
    let player = s.player_select().unwrap().player.unwrap();
    let property = actors(s)
        .human_property(player, HUMAN_PROPERTY_ENERGY)
        .unwrap()
        .unwrap();
    assert_eq!((property.current, property.max), (current, 400.0));
    assert_eq!(s.gameplay_tick_state().combat.player_max_health, 100);
    assert_eq!(s.gameplay_tick_state().combat.player_health, lives as i32);
    assert_eq!(s.indicators().unwrap().lives(), lives);
}

// Remaining rounds, raw Energy and displayed lives after each 55-point hit.
const DAMAGE: [(u32, f32, u32); 6] = [
    (6, 345.0, 86),
    (5, 290.0, 72),
    (4, 235.0, 58),
    (3, 180.0, 45),
    (2, 125.0, 31),
    (1, 70.0, 17),
];

fn take_fire(
    s: &mut MissionLoadSession,
    name: &str,
    ammo: (u32, i32),
    current: f32,
    lives: u32,
) -> Result<(), String> {
    let gunman = scene_actor(s, name)?.0;
    let player = s.player_select().unwrap().player.unwrap();
    wait_for(s, 48, name, |s| {
        actors(s).human(gunman).unwrap().inventory().get_ammo() == ammo
    })?;
    let world = actors(s);
    let human = world.human(gunman).unwrap();
    assert!(human.aimed());
    assert_eq!(human.fire_target(), world.state(player).unwrap().frame);
    health(s, current, lives);
    Ok(())
}

fn use_cabinet(
    s: &mut MissionLoadSession,
    door: &str,
    current: f32,
    lives: u32,
) -> Result<(), String> {
    const MEDICINE: &str = "detector_lekarna";
    let cabinet = scene_actor(s, door)?.0;
    let (sensor, mut pos) = scene_actor(s, MEDICINE)?;
    let button = UsingObjectId::Detector(sensor);
    assert_eq!(
        actors(s).door(cabinet).unwrap().motion_state(),
        Some(DoorMotionState::Closed)
    );
    assert!(listed(s, button) && scripts(s).is_waiting_for_use(sensor));
    if door == "9lekarna.Box02" {
        // QA pose on the reception side of the hotel cabinet, facing +X.
        pos[0] -= 0.8;
        pos[1] -= 0.9;
        assert!(s.apply_saved_player_pose(pos, std::f32::consts::FRAC_PI_2));
        step(s, false)?;
        step(s, true)?;
    } else {
        visit_sensor(s, MEDICINE, true)?;
    }
    wait_for(s, 32, MEDICINE, |s| s.player_controls_locked() == Ok(true))?;
    wait_for(s, 450, MEDICINE, |s| {
        s.player_controls_locked() == Ok(false)
    })?;
    assert_eq!(
        actors(s).door(cabinet).unwrap().motion_state(),
        Some(DoorMotionState::Open)
    );
    assert!(!listed(s, button) && !scripts(s).is_waiting_for_use(sensor));
    health(s, current, lives);
    assert!(!s.gameplay_tick_state().combat.low_hp_danger);
    Ok(())
}

fn hotel_guard(s: &mut MissionLoadSession) -> Result<(), String> {
    let player = s.player_select().unwrap().player.unwrap();
    let director = scene_actor(s, "ReditelH")?.0;
    let (guard, mut pos) = scene_actor(s, "Enemy")?;
    assert!(listed(s, UsingObjectId::Entity(guard)));
    assert!(listed(s, UsingObjectId::Entity(director)));
    health(s, 400.0, 100);
    // QA approach to the guard's USE_AB. The director's speech, followed
    // by event 201, must start FIRE even while the chair animation loops.
    pos[2] -= 0.8;
    assert!(s.apply_saved_player_pose(pos, 0.0));
    step(s, false)?;
    wait_for(s, 1_600, "ReditelH", |s| {
        scripts(s)
            .staged_speech_ids
            .contains(&(Some(director), 8_990_071))
    })?;
    // Tommy's opening line can already have started during the alarm.
    let lines: Vec<_> = scripts(s)
        .staged_speech_ids
        .iter()
        .copied()
        .filter(|(who, _)| *who == Some(player) || *who == Some(director))
        .collect();
    assert_eq!(
        lines,
        [
            (Some(player), 8_990_041),
            (Some(director), 8_990_051),
            (Some(director), 8_990_052),
            (Some(director), 8_990_061),
            (Some(director), 8_990_071),
        ]
    );
    wait_for(s, 430, "Enemy", |s| actors(s).human(guard).unwrap().aimed())?;
    assert!(!listed(s, UsingObjectId::Entity(director)));
    for (loaded, raw, hp) in DAMAGE.into_iter().take(4) {
        take_fire(s, "Enemy", (loaded, 34), raw, hp)?;
    }
    // The hotel only restores 30 percentage points. Preserve this
    // non-default health across the subsequent scene change.
    use_cabinet(s, "9lekarna.Box02", 300.0, 75)
}

// HUMAN_ADDWEAPON in the five scripts activated by "load animation" after
// record08e. REnemy's first command block gives him the Colt in one tick.
const CHURCH_GUNMEN: [(&str, u16, (u32, i32)); 5] = [
    ("REnemy", 9, (1, 14)),
    ("REnemy2", 9, (7, 30)),
    ("REnemy3", 9, (7, 30)),
    ("REnemy10K", 6, (6, 30)),
    ("Enemy09K", 6, (6, 36)),
];

const REINFORCEMENTS: [(&str, (u32, i32)); 4] = [
    ("Enemy11K", (8, 20)),
    ("Enemy12K", (8, 32)),
    ("Enemy10K", (6, 30)),
    ("Enemy04K", (6, 30)),
];

// Track a live actor with bounded mouse input. Count a hit only when the
// intended target's own Energy changes, including across automatic reloads.
fn fire_at(s: &mut MissionLoadSession, name: &str, until: f32) -> Result<(), String> {
    let target = scene_actor(s, name)?.0;
    let player = s.player_select().unwrap().player.unwrap();
    assert!(!s.player_controls_locked()?);
    assert_eq!(
        actors(s).state(target).unwrap().act_state(),
        ACTSTATE_ACTIVE
    );
    assert!(energy(s, target) > until);
    // The chase camera reaches its pitch stop below the choir loft. Switch
    // to first person for the organist's upper torso, then cycle back for
    // the nave. Aim low on the last gunman to exercise the second reload.
    let (camera, height) = match name {
        "varhanik" => (2, 1.48),
        "REnemy10K" => (0, 0.92),
        _ => (0, 1.35),
    };
    for _ in 0..500 {
        let w = actors(s);
        let from = w.state(player).unwrap().pos();
        let to = w.state(target).unwrap().pos();
        let g = s.gameplay_tick_state();
        let shots = g.combat.shots_fired;
        let hits = g.combat.hits_landed;
        let before = energy(s, target);
        let input = if g.camera_distance_mode == camera {
            point_at(s, from, to, height)
        } else {
            GameplayInputState {
                camera_cycle_pressed: true,
                ..Default::default()
            }
        };
        s.tick_gameplay(16, &input)?;
        check(s)?;
        let combat = &s.gameplay_tick_state().combat;
        if combat.shots_fired != shots {
            assert_eq!(combat.hits_landed, hits + 1, "missed {name}");
            let remaining = energy(s, target);
            assert!(remaining < before, "no damage to {name}");
            if remaining <= until {
                assert_eq!(remaining, until, "{name}");
                if remaining == 0.0 {
                    assert!(actors(s).human(target).unwrap().runtime.dead);
                    assert_eq!(actors(s).state(target).unwrap().act_state(), ACTSTATE_NONE);
                }
                return Ok(());
            }
        }
    }
    Err(format!(
        "waiting for a hit on {name}, ammo={:?}, energy={}",
        colt(s),
        energy(s, target)
    ))
}

fn check_church_doors(s: &mut MissionLoadSession, first: ActorReferenceId) -> Result<(), String> {
    // The reinforcement script disables player use on both leaves. The
    // first running NPC must make them move before crossing the doorway.
    let leaves = [scene_actor(s, "Object44")?.0, scene_actor(s, "Object07")?.0];
    let closed = leaves.map(|id| {
        let w = actors(s);
        let door = w.door(id).unwrap();
        assert_eq!(door.motion_state(), Some(DoorMotionState::Closed));
        assert_eq!(door.angle, 0.0);
        assert!(door.coll.in_cell() && !door.is_locked());
        assert!(!listed(s, UsingObjectId::Door(id)));
        let frame = FrameKey(w.state(id).unwrap().frame.unwrap().identity());
        let matrix = s.arena().state(frame).unwrap().world.elements;
        (id, frame, matrix, door.coll.sphere_pos)
    });
    let plane = closed[0].3[2];
    wait_for(s, 450, "Enemy11K", |s| {
        let w = actors(s);
        assert!(
            w.state(first).unwrap().pos()[2] < plane,
            "NPC crossed before both doors moved"
        );
        closed.iter().all(|&(id, frame, matrix, center)| {
            let door = w.door(id).unwrap();
            matches!(
                door.motion_state(),
                Some(DoorMotionState::Opening | DoorMotionState::Open)
            ) && door.angle != 0.0
                && door.coll.sphere_pos != center
                && s.arena().state(frame).unwrap().world.elements != matrix
        })
    })?;
    wait_for(s, 200, "Enemy11K", |s| {
        let w = actors(s);
        w.state(first).unwrap().pos()[2] > plane
            && leaves.iter().all(|&id| {
                let door = w.door(id).unwrap();
                door.motion_state() == Some(DoorMotionState::Open)
                    && door.coll.in_cell()
                    && door.angle.abs() == door.max_angle.abs()
                    && !listed(s, UsingObjectId::Door(id))
            })
    })
}

fn finish_church(s: &mut MissionLoadSession) -> Result<(), String> {
    // All four reinforcements start behind the double doors. Let them
    // approach the two live ambush sensors before returning fire.
    let nave_z = scene_actor(s, "enemy_switchstate02")?.1[2];
    for (name, _) in REINFORCEMENTS {
        let actor = scene_actor(s, name)?.0;
        wait_for(s, 1_200, name, |s| {
            actors(s).state(actor).unwrap().pos()[2] > nave_z - 1.0
        })?;
    }
    for name in ["Enemy10K", "Enemy11K", "Enemy04K"] {
        fire_at(s, name, 0.0)?;
    }
    visit_sensor(s, "enemy_switchstate01", false)?;
    step(s, false)?;
    fire_at(s, "Enemy12K", 0.0)?;
    let combat = &s.gameplay_tick_state().combat;
    assert_eq!((combat.shots_fired, combat.hits_landed), (23, 23));
    check_pistol(s, 4, 0);
    health(s, 345.0, 86);
    assert!(s.pending_mission_change().is_none());

    // The city receives health via mission number and inventory via INVENTORY_PUSH.
    let tommy = prop(s, "detector_posily", "Tommy")?;
    let exit = prop(s, "detector_posily", "dvere otv")?;
    assert!(enabled(s, tommy) && enabled(s, exit));
    wait_for(s, 400, "detector_posily", |s| {
        s.gameplay_tick_state().cutscene_host.is_playing()
    })?;
    assert!(!enabled(s, tommy) && !enabled(s, exit));
    recording(s, "detector_posily", "record08f.rep")?;
    assert!(enabled(s, tommy));
    wait_for(s, 100, "detector_posily", |s| {
        s.pending_mission_change().is_some()
    })?;
    let change = s.pending_mission_change().unwrap();
    assert_eq!(change.target(), "mise08-mesto");
    assert_eq!(change.entry(), None);
    assert_eq!(change.mission_number(), 86);
    assert_eq!(s.next_campaign_transition_target(), Some(change.target()));
    assert_eq!(s.manual_campaign_transition_target(), None);
    check_pistol(s, 4, 0);
    health(s, 345.0, 86);
    Ok(())
}

fn return_to_city(church: MissionLoadSession) -> Result<(), String> {
    let had_bomb = owns(&church, 22);
    let mut city = follow(church, "mise08-mesto")?;
    check(&city)?;
    assert_eq!(city.mission_numbers().1, 86);
    assert!(!saved(&city, 5170, false));
    let player = city.player_select().unwrap().player.unwrap().identity();
    let police = city.police_init();
    assert!(police.active() && police.has_record_for_human(player));
    assert!(police.has_force_arrest_flag_for_human(player) && police.human_record_alerted(player));
    // With no entry, the destination's original player is selected. Its
    // autosave script restores Energy before it pops the inventory.
    health(&city, 400.0, 100);
    assert!(!owns(&city, 9) && !owns(&city, 16) && !owns(&city, 22));
    wait_for(&mut city, 120, "autosave", |s| saved(s, 5170, false))?;
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4629-4660.
    // 86 * 0.01f rounds down before multiplication by 400. The HUD
    // truncates the resulting 85.99999 percent to 85.
    let restored = f32::from_bits(0x43ab_ffff);
    health(&city, restored, 85);
    assert!(!owns(&city, 9) && !owns(&city, 16) && !owns(&city, 22));
    wait_for(&mut city, 120, "autosave", |s| {
        s.game_state().objectives() == [3_960_002]
    })?;
    assert!(owns(&city, 9) && owns(&city, 16));
    assert_eq!(owns(&city, 22), had_bomb);
    check_pistol(&city, 4, 0);
    health(&city, restored, 85);
    assert!(!city.garage_result_flags().show_results);
    visit_sensor(&mut city, "end", true)?;
    wait_for(&mut city, 200, "end", |s| {
        s.pending_mission_change().is_some()
    })?;
    assert!(city.garage_result_flags().show_results);
    assert_eq!(city.pending_mission_change().unwrap().entry(), None);
    let next = follow(city, "intermezzo03")?;
    check(&next)?;
    close(next)
}

fn return_fire(s: &mut MissionLoadSession) -> Result<(), String> {
    visit_sensor(s, "enemy_switchstate01", false)?;
    step(s, false)?;
    fire_at(s, "REnemy3", 0.0)?;
    // Reacquire the organist from the nave after the two men on the floor.
    for pass in 0..2 {
        wait_for(s, 48, "Tommy", |s| {
            s.gameplay_tick_state().combat.fire_cooldown_ms == 0
        })?;
        visit_sensor(s, "enemy_switchstate01", false)?;
        step(s, false)?;
        if pass == 0 {
            fire_at(s, "varhanik", 45.0)?;
            fire_at(s, "REnemy2", 0.0)?;
            fire_at(s, "Enemy09K", 0.0)?;
        } else {
            fire_at(s, "varhanik", 0.0)?;
        }
    }
    visit_sensor(s, "enemy_switchstate02", false)?;
    step(s, false)?;
    fire_at(s, "REnemy10K", 0.0)?;
    // The VM checks five deaths before it reveals and arms the second wave.
    for (name, ammo) in REINFORCEMENTS {
        let actor = scene_actor(s, name)?.0;
        wait_for(s, 850, name, |s| {
            let w = actors(s);
            w.state(actor).unwrap().act_state() == ACTSTATE_ACTIVE
                && w.human(actor).unwrap().inventory().get_ammo() == ammo
        })?;
        assert!(enabled(s, prop(s, "detector_posily", name)?));
        assert!(energy(s, actor) > 0.0);
        if name == "Enemy11K" {
            check_church_doors(s, actor)?;
        }
    }
    let combat = &s.gameplay_tick_state().combat;
    assert_eq!((combat.shots_fired, combat.hits_landed), (14, 14));
    check_pistol(s, 6, 7);
    health(s, 345.0, 86);
    Ok(())
}

fn check_church_standby(s: &MissionLoadSession) -> Result<(), String> {
    // GameInitEnd deactivates the gunmen. The first Tick must already see
    // the updated lists (mafia-re 2a0d9f5 game/mission/game.cpp:962-965,
    // Game.exe REA ev_30921810c9, RVAs 0x1a36dd-0x1a36fe).
    let world = actors(s);
    let lists = s.actor_lists();
    for (name, weapon, _) in CHURCH_GUNMEN {
        let actor = scene_actor(s, name)?.0;
        assert_eq!(
            world.state(actor).unwrap().act_state(),
            ACTSTATE_INACTIVE,
            "{name}"
        );
        assert!(
            lists.inactive_actors().contains(&actor) && !lists.active_actors().contains(&actor),
            "{name} has incorrect list membership at tick {}",
            scripts(s).tick_count
        );
        let inventory = world.human(actor).unwrap().inventory();
        assert_eq!(inventory.get_ammo(), (0, 0), "{name} before record08e");
        assert!(
            !inventory.system().is_in(u32::from(weapon), false),
            "{name}"
        );
    }
    Ok(())
}

fn church_ambush(s: &mut MissionLoadSession) -> Result<(), String> {
    let player = s.player_select().unwrap().player.unwrap();
    let priest = scene_actor(s, "RKnez")?.0;
    let entrance = scene_actor(s, "dvere otv01")?.0;
    let exit = scene_actor(s, "dvere otv")?.0;
    let gunman = scene_actor(s, "REnemy3")?.0;
    let speaker = scene_actor(s, "Enemy09K")?.0;

    let world = actors(s);
    let start = world.state(priest).unwrap().pos();
    assert_eq!(
        world.door(entrance).unwrap().motion_state(),
        Some(DoorMotionState::Closed)
    );
    assert!(!world.door(exit).unwrap().is_locked());
    check_church_standby(s)?;
    visit_sensor(s, "load animation", false)?;
    recording(s, "load animation", "record08e.rep")?;
    wait_for(s, 600, "REnemy3", |s| {
        let world = actors(s);
        world.human(gunman).unwrap().aimed()
            && scripts(s)
                .staged_speech_ids
                .contains(&(Some(speaker), 8_990_111))
    })?;
    let world = actors(s);
    assert_eq!(
        world.door(entrance).unwrap().motion_state(),
        Some(DoorMotionState::Open)
    );
    assert!(world.door(exit).unwrap().is_locked());
    assert_ne!(world.state(priest).unwrap().pos(), start);
    let lists = s.actor_lists();
    for (name, weapon, ammo) in CHURCH_GUNMEN {
        let actor = scene_actor(s, name)?.0;
        assert_eq!(
            world.state(actor).unwrap().act_state(),
            ACTSTATE_ACTIVE,
            "{name}"
        );
        assert!(
            lists.active_actors().contains(&actor) && !lists.inactive_actors().contains(&actor),
            "{name} has incorrect list membership after record08e"
        );
        assert!(energy(s, actor) > 0.0, "{name} spawned without energy");
        let inventory = world.human(actor).unwrap().inventory();
        assert_eq!(inventory.right_hand().item_id(), weapon, "{name}");
        assert_eq!(inventory.get_ammo(), ammo, "{name} after record08e");
    }
    for (name, _) in REINFORCEMENTS {
        let actor = scene_actor(s, name)?.0;
        assert_eq!(world.state(actor).unwrap().act_state(), ACTSTATE_INACTIVE);
    }
    let tommy = world.state(player).unwrap().frame.unwrap();
    assert_eq!(world.human(gunman).unwrap().fire_target(), Some(tommy));
    health(s, 400.0, 100);
    check_pistol(s, 6, 21);
    fire_at(s, "REnemy", 0.0)?;
    // Enter the nave and expose Tommy to the shooter above the pulpit.
    visit_sensor(s, "enemy_switchstate01", false)?;
    // Damage is 55 raw points per round. Rounding each hit to a percentage
    // would make the HUD drift and prevent the correct low-health warning.
    for (loaded, raw, hp) in DAMAGE {
        take_fire(s, "REnemy3", (loaded, 30), raw, hp)?;
    }
    assert!(s.gameplay_tick_state().combat.low_hp_danger);
    use_cabinet(s, "dvere_lekarna", 400.0, 100)?;
    return_fire(s)?;
    assert!(s.pending_mission_change().is_none());
    Ok(())
}

fn enter_hotel() -> Result<MissionLoadSession, String> {
    let mut city = boot("mise08-mesto", None)?;
    health(&city, 400.0, 100);
    // GameInitEnd starts the police manager on both visits. Only the return
    // with a positive mission number takes the FORCEARREST branch.
    let player = city.player_select().unwrap().player.unwrap().identity();
    assert!(city.police_init().active());
    assert!(!city.police_init().has_force_arrest_flag_for_human(player));
    assert!(!city.police_init().human_record_alerted(player));
    recording(&mut city, "animace_start", "record08a.rep")?;
    wait_for(&mut city, 150, "animace_start", |s| {
        s.game_state().objectives() == [8_960_001]
    })?;
    assert!(saved(&city, 5150, false));
    assert!(owns(&city, 9) && owns(&city, 22));
    assert_eq!(colt(&city), (7, 21));
    approach(&mut city, "mise08-hotel", true)?;
    check(&city)?;
    health(&city, 400.0, 100);
    assert_eq!(
        city.pending_mission_change().unwrap().entry(),
        Some("load z mise08-mesto")
    );
    let mut hotel = follow(city, "mise08-hotel")?;
    health(&hotel, 400.0, 100);
    let clerk = scene_actor(&hotel, "recep")?.0;
    wait_for(&mut hotel, 250, "recep", |s| {
        scripts(s).entity_anims.iter().any(|(actor, name, _)| {
            *actor == clerk && name.eq_ignore_ascii_case("RecepcniStativ.i3D")
        })
    })?;
    assert_eq!(hotel.game_state().objectives(), [DIRECTOR, ROOM, BOMB]);
    assert!(saved(&hotel, 5155, false));
    assert!(owns(&hotel, 9) && owns(&hotel, 22));
    assert_eq!(colt(&hotel), (7, 21));
    health(&hotel, 400.0, 100);
    Ok(hotel)
}

fn enter_church(
    mut hotel: MissionLoadSession,
    current: f32,
    lives: u32,
) -> Result<MissionLoadSession, String> {
    // The installed rooftop sensor also accepts a player who still carries
    // the bomb. The transfer must preserve the outcome of the chosen route.
    let had_bomb = owns(&hotel, 22);
    visit_sensor(&mut hotel, "load mise08-kostel", false)?;
    recording(&mut hotel, "load mise08-kostel", "record08d.rep")?;
    await_request(&mut hotel, 60)?;
    check(&hotel)?;
    assert_eq!(
        hotel.pending_mission_change().unwrap().entry(),
        Some("load z mise08-hotel")
    );
    health(&hotel, current, lives);
    check_pistol(&hotel, 6, 21);
    let mut next = follow(hotel, "mise08-kostel")?;
    check_church_standby(&next)?;
    assert!(owns(&next, 9) && owns(&next, 16));
    assert_eq!(owns(&next, 22), had_bomb);
    check_pistol(&next, 6, 21);
    health(&next, current, lives);
    wait_for(&mut next, 200, "autosave", |s| saved(s, 5165, false))?;
    assert_eq!(owns(&next, 22), had_bomb);
    health(&next, current, lives);
    check_pistol(&next, 6, 21);
    Ok(next)
}

// The director has his own live USE_AB. Use its position for the QA
// approach and let normal weapon input and the VM handle the encounter.
fn confront_director(s: &mut MissionLoadSession) -> Result<(), String> {
    let (director, mut position) = scene_actor(s, "ReditelH")?;
    assert!(listed(s, UsingObjectId::Entity(director)));
    assert_eq!(s.game_state().objectives(), [DIRECTOR, BOMB]);
    assert_eq!(energy(s, director), 70.0);
    position[1] = scene_actor(s, "Enemy")?.1[1];
    // At 0.9 m the muzzle line clips the chair's semi-permeable back.
    // Stand 1.2 m away so that the test does not depend on that random roll.
    position[2] -= 1.2;
    assert!(s.apply_saved_player_pose(position, 0.0));
    step(s, false)?;
    assert!(!s.player_controls_locked()?);
    let g = s.gameplay_tick_state();
    let shots = g.combat.shots_fired;
    let hits = g.combat.hits_landed;
    s.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(1),
            ..Default::default()
        },
    )?;
    check(s)?;
    check_pistol(s, 7, 21);
    // One nonlethal hit crosses the script's 25 percent threshold.
    s.tick_gameplay(
        16,
        &GameplayInputState {
            fire_weapon: true,
            ..Default::default()
        },
    )?;
    check(s)?;
    let combat = &s.gameplay_tick_state().combat;
    assert_eq!(combat.shots_fired, shots + 1);
    assert_eq!(combat.hits_landed, hits + 1);
    assert_eq!(energy(s, director), 15.0);
    check_pistol(s, 6, 21);
    wait_for(s, 950, "energy_reditel", |s| {
        s.game_state().objectives() == [BOMB]
    })?;
    assert_eq!(energy(s, director), 0.0);
    assert_eq!(
        actors(s).state(director).unwrap().act_state(),
        ACTSTATE_NONE
    );
    assert!(scripts(s)
        .staged_speech_ids
        .contains(&(Some(director), 8_990_081)));
    // The energy detector removes the objective before it delivers event
    // 201. Let the desk finish that event and resume its use interaction.
    let desk = scene_actor(s, DESK)?.0;
    wait_for(s, 32, DESK, |s| {
        actors(s).state(desk).unwrap().act_state() == ACTSTATE_ACTIVE
    })?;
    wait_for(s, 32, DESK, |s| {
        actors(s).state(desk).unwrap().act_state() == ACTSTATE_INACTIVE
            && scripts(s).is_waiting_for_use(desk)
            && listed(s, UsingObjectId::Detector(desk))
    })
}

fn plant_bomb(s: &mut MissionLoadSession) -> Result<(), String> {
    use lhr_engine::indicators::INDF_TIMER;
    let window = scene_actor(s, "okno")?.0;
    let fail = scene_actor(s, "bad end")?.0;
    let book = prop(s, DESK, "xkniha")?;
    let cash = prop(s, DESK, "penize")?;
    let bomb = prop(s, DESK, "bomba")?;
    assert!(enabled(s, book) && enabled(s, cash));
    assert!(!enabled(s, bomb) && owns(s, 22));
    assert_eq!(
        actors(s).state(window).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    assert_eq!(actors(s).state(fail).unwrap().act_state(), ACTSTATE_ACTIVE);
    visit_sensor(s, DESK, true)?;
    wait_for(s, 64, DESK, |s| s.player_controls_locked() == Ok(true))?;
    wait_for(s, 1_400, DESK, |s| {
        actors(s).state(window).unwrap().act_state() == ACTSTATE_ACTIVE
    })?;
    assert!(!s.player_controls_locked()?);
    assert!(!enabled(s, book) && !enabled(s, cash));
    assert!(enabled(s, bomb) && !owns(s, 22));
    assert_eq!(actors(s).state(fail).unwrap().act_state(), ACTSTATE_NONE);
    assert!(s.game_state().objectives().is_empty());
    let timer = s
        .game_state()
        .timer_request()
        .ok_or("missing bomb countdown")?;
    assert_eq!(
        (timer.hour, timer.minute, timer.second, timer.interval),
        (0, 0, 40, 20)
    );
    assert_eq!(s.game_state().timeout_event().1, 222);
    assert!(s.indicators().unwrap().is_shown(INDF_TIMER));
    let before = s.indicators().unwrap().timer_interval_ms();
    assert!((19_000..=20_000).contains(&before));
    step(s, false)?;
    assert!(s.indicators().unwrap().timer_interval_ms() < before);
    Ok(())
}

fn escape_office(s: &mut MissionLoadSession) -> Result<(), String> {
    use lhr_engine::indicators::INDF_TIMER;
    let pane = prop(s, "okno", "vypln_okna")?;
    let police = scene_actor(s, "detector_pol_schody")?.0;
    let patrol = scene_actor(s, "pol01")?.0;
    assert!(enabled(s, pane));
    assert_eq!(
        actors(s).state(police).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    visit_sensor(s, "okno", false)?;
    recording(s, "okno", "record08c.rep")?;
    assert!(s.game_state().timer_request().is_none());
    assert!(!s.indicators().unwrap().is_shown(INDF_TIMER));
    wait_for(s, 240, "okno", |s| {
        actors(s).state(police).unwrap().act_state() == ACTSTATE_ACTIVE
    })?;
    assert!(saved(s, 5160, true));
    assert!(!enabled(s, pane));
    assert_eq!(
        actors(s).state(patrol).unwrap().act_state(),
        ACTSTATE_INACTIVE
    );
    // The rooftop police scripts start after this checkpoint.
    assert!(s.pending_mission_change().is_none());
    assert!(s
        .gameplay_tick_state()
        .grenade_explosions
        .explosions
        .is_empty());
    health(s, 400.0, 100);
    Ok(())
}

// Read the mixer's snapshot for the same live SoundId on each observation.
// A frame number alone would allow an unrelated replacement to pass.
fn sound_volume(s: &MissionLoadSession, id: &lhr_engine::runtime_audio::SoundId) -> f32 {
    let audio = s.audio();
    let handle = audio
        .sound_handles()
        .unwrap()
        .into_iter()
        .find(|&handle| audio.sound_id_from_handle(handle).ok().as_ref() == Some(id))
        .expect("lost scene sound");
    audio.sound(handle).unwrap().volume
}

fn rooftop_police(s: &mut MissionLoadSession) -> Result<(), String> {
    use lhr_engine::runtime_audio::PlaybackQuery;
    const SECOND: &str = "prijezd druhych polisu";
    let patrol = scene_actor(s, "pol01")?.0;
    visit_sensor(s, "detector_pol_schody", false)?;
    wait_for(s, 160, "pol01", |s| {
        let w = actors(s);
        w.state(patrol).unwrap().act_state() == ACTSTATE_ACTIVE
            && w.human(patrol).unwrap().inventory().get_ammo() == (6, 30)
    })?;
    let source = binding(s, SECOND, "prijezd policie2")?;
    let frame = FrameKey(source.identity());
    let key = s.arena().sound_key(frame).unwrap();
    let sound = s.arena().sound(key).unwrap().audio_id().clone();
    assert_eq!(sound_volume(s, &sound), 1.0);
    let first = scripts(s).sound_fades.len();
    visit_sensor(s, SECOND, false)?;
    wait_for(s, 80, SECOND, |s| sound_volume(s, &sound) < 1.0)?;
    // Each fixed step is 16 ms. Check the first and middle samples as
    // well as the actual elapsed time, independently of the completion log.
    let first_sample = scripts(s).tick_count;
    assert_eq!(sound_volume(s, &sound), 0.99952);
    assert!(enabled(s, frame));
    assert!(s
        .audio()
        .sound_is_playing(&sound, PlaybackQuery::Logical)
        .unwrap());
    wait_for(s, 311, SECOND, |s| {
        scripts(s).tick_count == first_sample + 311
    })?;
    assert_eq!(sound_volume(s, &sound), 0.85024); // 4,992 ms
    assert_eq!(scripts(s).sound_fades.len(), first);
    wait_for(s, 313, SECOND, |s| scripts(s).sound_fades.len() > first)?;
    assert_eq!((scripts(s).tick_count - first_sample + 1) * 16, 10_000);
    let fades = &scripts(s).sound_fades[first..];
    assert_eq!(fades.len(), 1);
    let fade = fades[0];
    assert_eq!(fade.frame, Some(source));
    assert_eq!(fade.duration_ms, 10_000);
    assert_eq!(
        (fade.from_vol_bits, fade.to_vol_bits),
        (1.0_f32.to_bits(), 0.7_f32.to_bits())
    );
    assert_eq!(sound_volume(s, &sound), 0.7);
    assert_eq!(s.arena().sound(key).unwrap().audio_id(), &sound);
    Ok(())
}

fn arm_hotel(hotel: &mut MissionLoadSession) -> Result<(), String> {
    visit_room(hotel)?;
    collect_key(hotel)?;
    confront_director(hotel)?;
    plant_bomb(hotel)
}

fn finish_via_church(hotel: MissionLoadSession) -> Result<(), String> {
    let had_bomb = owns(&hotel, 22);
    let mut church = enter_church(hotel, 400.0, 100)?;
    church_ambush(&mut church)?;
    finish_church(&mut church)?;
    assert_eq!(owns(&church, 22), had_bomb);
    check(&church)?;
    return_to_city(church)
}

fn check_hotel_hud(
    s: &MissionLoadSession,
    texts: &lhr_assets::TextDb,
    expected: &[u32],
) -> Result<(), String> {
    let state = s.gameplay_tick_state();
    let hud = telemetry_from_session_with_text(
        s,
        Some(texts),
        false,
        0.0,
        0,
        0.0,
        s.game_state().player_pos(),
        state.player_yaw,
        "mise08-hotel",
        "FOLLOW",
        state.tick_count,
    );
    let entries = expected
        .iter()
        .map(|&id| {
            texts
                .lookup_hud_text(id)
                .ok_or_else(|| format!("missing objective {id}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(hud.objective_text, Some(entries.join("\n\n")));
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter eight missions"]
fn installed_campaign_vm_checks_hotel_reception_key_and_room() -> Result<(), String> {
    let install = lhr_assets::Installation::open(installation()).map_err(|why| why.to_string())?;
    let texts = load_localized_text_db(&install).ok_or("no installed text table")?;
    let mut hotel = enter_hotel()?;
    check_hotel_hud(&hotel, &texts, &[DIRECTOR, ROOM, BOMB])?;
    reception(&mut hotel)?;
    collect_key(&mut hotel)?;
    visit_room(&mut hotel)?;
    check_hotel_hud(&hotel, &texts, &[DIRECTOR, BOMB])?;
    try_desk_early(&mut hotel)?;
    check_hotel_hud(&hotel, &texts, &[DIRECTOR, BOMB])?;
    check(&hotel)?;
    close(hotel)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter eight missions"]
fn installed_campaign_vm_carries_hotel_guard_damage_and_partial_healing() -> Result<(), String> {
    let mut hotel = enter_hotel()?;
    collect_key(&mut hotel)?;
    raise_alarm(&mut hotel)?;
    hotel_guard(&mut hotel)?;
    assert!(owns(&hotel, 22));
    let next = enter_church(hotel, 300.0, 75)?;
    check(&next)?;
    close(next)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter eight missions"]
fn installed_campaign_vm_checks_church_ambush_after_hotel_transfer() -> Result<(), String> {
    let mut hotel = enter_hotel()?;
    collect_key(&mut hotel)?;
    raise_alarm(&mut hotel)?;
    assert!(owns(&hotel, 22));
    finish_via_church(hotel)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter eight missions"]
fn installed_campaign_vm_follows_the_hotel_bomb_route_to_intermezzo() -> Result<(), String> {
    let mut hotel = enter_hotel()?;
    reception(&mut hotel)?;
    arm_hotel(&mut hotel)?;
    escape_office(&mut hotel)?;
    rooftop_police(&mut hotel)?;
    assert!(!owns(&hotel, 22));
    // The desk script holstered the pistol before planting the bomb.
    hotel.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(1),
            ..Default::default()
        },
    )?;
    check(&hotel)?;
    check_pistol(&hotel, 6, 21);
    finish_via_church(hotel)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter eight missions"]
fn installed_campaign_vm_detonates_the_hotel_bomb_if_tommy_stays() -> Result<(), String> {
    use lhr_engine::indicators::INDF_TIMER;
    let mut hotel = enter_hotel()?;
    arm_hotel(&mut hotel)?;
    let (_, desk) = scene_actor(&hotel, DESK)?;
    assert!(hotel
        .gameplay_tick_state()
        .grenade_explosions
        .explosions
        .is_empty());
    wait_for(&mut hotel, 1_300, DESK, |s| {
        !s.indicators().unwrap().is_shown(INDF_TIMER)
    })?;
    assert_eq!(hotel.indicators().unwrap().timer_interval_ms(), 0);
    assert!(hotel.game_state().timer_request().is_none());
    health(&hotel, 400.0, 100);
    // EVENT 222 executes TIMEROFF then EXPLOSION at the desk. A script
    // interruption or an unrelated game over must not count as a detonation.
    step(&mut hotel, false)?;
    let state = hotel.gameplay_tick_state();
    let vm = &state.mission_scripts;
    assert!(vm.frontiers.is_empty() && vm.global_init_frontier.is_none());
    assert!(vm.mission_end_status.is_none() && !state.campaign_chapter.active);
    assert!(state.combat.game_over && hotel.campaign_failed());
    assert!(hotel.pending_mission_change().is_none());
    assert!(!saved(&hotel, 5160, true));
    let blasts = &state.grenade_explosions.explosions;
    assert_eq!(blasts.len(), 1);
    assert_eq!((blasts[0].radius_m, blasts[0].power), (25.0, 3000.0));
    assert_eq!(blasts[0].pos, desk);
    health(&hotel, 0.0, 0);
    close(hotel)
}
