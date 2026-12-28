// Live gameplay integration tests for M59-B:
// - Live `FINDNEARACTOR` and `ENEMY_WATCH` (`RuntimeLookupWorld`) queries
// - All 18 M59-A `RuntimeEffect` variants wired into live gameplay
// - Real `AiGroups` squad lifecycle (`ENEMY_GROUP_NEW`/`ADD`/`ADDCAR`/`CHCIPNI_HAJZLE`/`GROUP_DISBAND`)
// - 10 un-stubbed opcodes (`WEATHER_RESET`/`SETPARAM`, `CAR_UNBREAKABLE`, `CAR_REPAIR`,
//   `ENEMY_ENTER_DOOR`, `ENEMY_MOVE_TO_FRAME`, `ENEMY_ACTION_RUNCLOSERTO`/`STEPAWAY`/`STRAFE`/`JUMP`)
// - `CONSOLE_ADDTEXT` localized HUD toast
// - Zero-leak teardown verified via `TestMission::finish()` (`MissionOwnedCounts::default()`).

use super::*;
use crate::actor_world::{ActorProgramKind, ACTSTATE_NONE};
use crate::car_actor_methods::ACTF_CUTSCENE_RECORDED;
use crate::entity_actor::game_init::ENTITY_STATE_SCRIPT;
use crate::game_collision::VOLF_DISABLED;
use crate::human_actor::{
    HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R, HUMAN_PROPERTY_SPEED,
};
use crate::indicators::{INDF_CAR_DAMAGE, INDF_WINGMAN1};
use crate::mission_load_session::collision_response::wall_at_five;
use crate::original_program::RuntimeReferenceSlot;
use crate::police_bulletin::ACTOR_CAR;

const M59_ENTITY_STATE_HOSTILE: u32 = 2;
const M59_ENTITY_STATE_PANIC: u32 = 4;

fn prepare_live_human(m: &mut TestMission, actor: ActorReferenceId) {
    m.world_mut()
        .state_mut_inner(actor)
        .unwrap()
        .set_alive(true);
    let human = m.world_mut().human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
    for prop in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
        human
            .properties
            .set_component_bits(prop, 100.0f32.to_bits());
        human
            .current_properties
            .set_component_bits(prop, 100.0f32.to_bits());
    }
}

fn spawn_named_actor(
    m: &mut TestMission,
    actor_type: u32,
    name: &[u8],
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
    let (actor, frame) = spawn_dummy_actor(&mut m.session, m.scene, actor_type, pos, dir);
    m.session.arena.set_frame_name(frame, Some(name)).unwrap();
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    m.session.arena.link_frame(frame, Some(primary), 0).unwrap();
    m.session.arena.update_frame(frame).unwrap();
    if matches!(actor_type, ACTOR_ENTITY | ACTOR_PLAYER) {
        prepare_live_human(m, actor);
    } else {
        m.world_mut()
            .state_mut_inner(actor)
            .unwrap()
            .set_alive(true);
    }
    (actor, frame)
}

fn attach_entity_program(m: &mut TestMission, actor: ActorReferenceId, source: &[u8]) {
    let (world, memory) = m
        .session
        .loader
        .as_mut()
        .unwrap()
        .content
        .script_actor_owners();
    world
        .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |_, program| {
            program.set_owner(Some(actor)).unwrap();
            program
                .set_source_code(Some(source), memory.unwrap())
                .unwrap();
        })
        .unwrap();
    world
        .set_actor_act_state(actor, ACTSTATE_ACTIVE, None)
        .unwrap();
    m.session.actor_lists.active_actors.push(actor);
}

fn build_textdb_bytes(entries: &[(u32, &[u8])]) -> Vec<u8> {
    let count = entries.len() as u32;
    let table_end = 8 + entries.len() * 8;
    let mut header = Vec::with_capacity(table_end);
    header.extend_from_slice(&count.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    let mut strings = Vec::new();
    for &(id, text) in entries {
        let offset = (table_end + strings.len()) as u32;
        header.extend_from_slice(&id.to_le_bytes());
        header.extend_from_slice(&offset.to_le_bytes());
        strings.extend_from_slice(text);
        strings.push(0);
    }
    header.extend_from_slice(&strings);
    header
}

fn hud_snapshot(
    session: &MissionLoadSession,
    text_lookup: Option<&dyn HudTextLookup>,
) -> crate::session_hud_overlay::HudTelemetry {
    telemetry_from_session_with_text(
        session,
        text_lookup,
        false,
        0.0,
        0,
        0.0,
        [0.0; 3],
        0.0,
        "test",
        "m59",
        1,
    )
}

#[test]
fn m59b_findnearactor_returns_nearest_matching_and_skips_excluded_and_recorded() {
    let source = b"commandblock 1\n\
        dim_act 3\n\
        getactiveplayer 0\n\
        findnearactor 0, 1, Car\n\
        findnearactor 0, 2, Enemy\n\
        commandblock 0\n\
        wait 10000";
    let mut m = TestMission::open("m59-findnear", source);
    let player = m.player;
    prepare_live_human(&mut m, player);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();

    // Closest car is cutscene-recorded -> must be skipped!
    let (car_recorded, _) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"car_rec",
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
    );
    m.world_mut().state_mut_inner(car_recorded).unwrap().flags |= ACTF_CUTSCENE_RECORDED as u32;

    let (car_near, _) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"car_near",
        [0.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    let (_car_far, _) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"car_far",
        [0.0, 0.0, 12.0],
        [0.0, 0.0, 1.0],
    );
    // Closest enemy runs FINDNEARACTOR itself -> must exclude itself (`exclude = Some(owner)`),
    // returning `enemy_next` instead!
    let (enemy_self, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"enemy_self",
        [0.0, 0.0, 2.0],
        [0.0, 0.0, -1.0],
    );
    let (enemy_next, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"enemy_next",
        [0.0, 0.0, 7.0],
        [0.0, 0.0, -1.0],
    );
    let self_script = b"commandblock 1\n\
        dim_act 2\n\
        getactiveplayer 0\n\
        findnearactor 0, 1, Enemy\n\
        commandblock 0\n\
        wait 10000";
    attach_entity_program(&mut m, enemy_self, self_script);

    m.script_tick();

    // Detector finds car_near (skipping car_recorded) and enemy_self (closest enemy to player).
    let actors = m.fields().actors.as_deref().unwrap();
    assert_eq!(actors[1], RuntimeReferenceSlot::Reference(car_near));
    assert_eq!(actors[2], RuntimeReferenceSlot::Reference(enemy_self));

    // Entity `enemy_self` calling `findnearactor` excludes itself (`owner`) -> returns `enemy_next`!
    let self_actors = m
        .world()
        .entity(enemy_self)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
        .actors
        .as_deref()
        .unwrap();
    assert_eq!(self_actors[1], RuntimeReferenceSlot::Reference(enemy_next));
    m.finish();
}

#[test]
fn m59b_enemy_watch_clear_los_obstructed_fov_and_range() {
    let mut m = TestMission::open("m59-watch", b"wait 10000");
    let player = m.player;
    prepare_live_human(&mut m, player);
    let (watcher, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"watcher",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let watcher_script = b"commandblock 1\n\
        dim_act 2\n\
        dim_flt 1\n\
        findactor 0, \"watcher\"\n\
        getactiveplayer 1\n\
        commandblock 0\n\
        label watch_loop\n\
        commandblock 1\n\
        enemy_watch act[0], act[1], flt[0], 0.5, 20.0\n\
        commandblock 0\n\
        wait 16\n\
        goto watch_loop";
    attach_entity_program(&mut m, watcher, watcher_script);

    let step_watch = |m: &mut TestMission| -> f32 {
        for _ in 0..4 {
            let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
            let report =
                tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 20).unwrap();
            assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
            m.session.gameplay_tick.mission_scripts = scripts;
        }
        m.world()
            .entity(watcher)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap()[0]
    };

    // 1. Clear LOS, in front (+Z at z=10), within 20 m -> true (1.0).
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 10.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();
    assert_eq!(step_watch(&mut m), 1.0);

    // 2. Wall at z=5 blocks line of sight -> false (0.0).
    m.session.collision = wall_at_five();
    assert_eq!(step_watch(&mut m), 0.0);

    // 3. Remove wall, place target behind watcher (z=-4, out of FOV) -> false (0.0).
    m.session.collision = Default::default();
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, -4.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();
    assert_eq!(step_watch(&mut m), 0.0);

    // 4. In front (+Z) but beyond max_dist=20 (z=30) -> false (0.0).
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 30.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();
    assert_eq!(step_watch(&mut m), 0.0);

    m.finish();
}

#[test]
fn m59b_car_unbreakable_tank_hit_count_and_car_repair() {
    let source = b"commandblock 1\n\
        dim_act 1\n\
        findactor 0, \"hero_car\"\n\
        car_unbreakable act[0], 1\n\
        settankhitcount act[0], 2\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        car_unbreakable act[0], 0\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        car_repair act[0]\n\
        commandblock 0\n\
        wait 10000";
    let mut m = TestMission::open("m59-car-prot", source);
    let player = m.player;
    prepare_live_human(&mut m, player);
    let (car, car_frame) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"hero_car",
        [0.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    m.session.gameplay_tick.in_car = Some(car);
    m.session.gameplay_tick.combat.car_health = 100.0;
    m.session.sync_driven_vehicle();

    let step = |m: &mut TestMission, ticks: usize| {
        for _ in 0..ticks {
            let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
            let report =
                tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 20).unwrap();
            assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
            m.session.gameplay_tick.mission_scripts = scripts;
        }
    };

    // Phase 1: car_unbreakable=1 + settankhitcount=2. Shots must do zero damage & no decrement!
    step(&mut m, 1);
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .is_car_unbreakable(car));
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(2, 2))
    );
    m.session.test_shoot_vehicle_frame(car_frame, 35.0).unwrap();
    assert_eq!(m.session.gameplay_tick.combat.car_health, 100.0);
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(2, 2))
    );
    assert!(!m.session.gameplay_tick.vehicle_disabled(car_frame));

    // Phase 2: advance past `wait 16` -> car_unbreakable=0 -> shooting damages car and decrements tank hits 2 -> 1.
    step(&mut m, 2);
    assert!(!m
        .session
        .gameplay_tick
        .mission_scripts
        .is_car_unbreakable(car));
    m.session
        .gameplay_tick
        .punctured_wheels_by_car
        .insert(car_frame.0, [true, false, true, false]);
    m.session.test_shoot_vehicle_frame(car_frame, 35.0).unwrap();
    assert!(m.session.gameplay_tick.combat.car_health < 100.0);
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(1, 2))
    );

    // Phase 3: advance past `wait 16` -> car_repair -> restores health to 100, clears punctured tires, resets tank hits to (2, 2).
    step(&mut m, 2);
    assert_eq!(m.session.gameplay_tick.combat.car_health, 100.0);
    assert!(!m
        .session
        .gameplay_tick
        .punctured_wheels_by_car
        .contains_key(&car_frame.0));
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(2, 2))
    );

    // Phase 4: Two more shots decrement tank hits 2 -> 1 -> 0 -> car explodes into wreck!
    m.session.test_shoot_vehicle_frame(car_frame, 10.0).unwrap();
    assert!(!m.session.gameplay_tick.vehicle_disabled(car_frame));
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(1, 2))
    );
    m.session.test_shoot_vehicle_frame(car_frame, 10.0).unwrap();
    assert!(m.session.gameplay_tick.vehicle_disabled(car_frame));
    assert_eq!(m.session.gameplay_tick.combat.car_health, 0.0);
    assert_eq!(
        m.session
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get(&car.identity()),
        Some(&(0, 2))
    );

    m.finish();
}

#[test]
fn m59b_weather_setparam_reset_and_console_addtext_hud_toast() {
    let fixture = ScriptTestFixture::new("m59-weather-console");
    // Write a real localized textdb_en.def into the fixture so CONSOLE_ADDTEXT resolves it live.
    let db_bytes = build_textdb_bytes(&[(7701, b"Pozor, mise zacala!")]);
    fixture.write("tables/textdb_en.def", &db_bytes);

    let source = b"commandblock 1\n\
        weather_setparam ON, 1\n\
        weather_setparam MAX_CNT, 600\n\
        weather_setparam DIR_X, 2.5\n\
        console_addtext 7701\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        weather_reset\n\
        commandblock 0\n\
        wait 10000";
    let mut m = TestMission::open_in(fixture, source, None);
    let player = m.player;
    prepare_live_human(&mut m, player);

    // Tick 1: weather_setparam enables rain + wind; console_addtext stages toast onto HUD.
    m.tick(false);
    let scripts = &m.session.gameplay_tick.mission_scripts;
    assert!(scripts.script_weather.active);
    assert!(scripts.script_weather.on);
    assert_eq!(scripts.script_weather.count, 600);
    assert!((scripts.script_weather.wind[0] - 2.5).abs() < 1e-4);
    assert!(m.session.gameplay_tick.weather_particles.rain_intensity >= 0.70);
    assert_eq!(
        scripts.pending_console_toasts.back().map(String::as_str),
        Some("Pozor, mise zacala!")
    );

    let hud = hud_snapshot(&m.session, None);
    assert!(hud.rain_intensity >= 0.70);
    assert_eq!(hud.status_toast.as_deref(), Some("Pozor, mise zacala!"));

    // External HudTextLookup fallback also works when an ID wasn't in installation textdb.
    struct CzechLookup;
    impl HudTextLookup for CzechLookup {
        fn lookup_hud_text(&self, id: u32) -> Option<String> {
            (id == 7702).then(|| "Výstraha: hlídka".to_owned())
        }
    }
    m.session.gameplay_tick.mission_scripts.active_console_toast = None;
    m.session
        .gameplay_tick
        .mission_scripts
        .pending_console_toasts
        .clear();
    m.session
        .gameplay_tick
        .mission_scripts
        .active_console_toast_id = Some((7702, 3000));
    let hud_cz = hud_snapshot(&m.session, Some(&CzechLookup));
    assert_eq!(hud_cz.status_toast.as_deref(), Some("Výstraha: hlídka"));

    // Advance past `wait 16`: weather_reset clears live rain intensity back to 0.
    for _ in 0..4 {
        m.tick(false);
    }
    assert!(!m.session.gameplay_tick.mission_scripts.script_weather.on);
    assert_eq!(
        m.session.gameplay_tick.weather_particles.rain_intensity,
        0.0
    );
    let hud_clear = hud_snapshot(&m.session, None);
    assert_eq!(hud_clear.rain_intensity, 0.0);

    m.finish();
}

#[test]
fn m59b_ai_groups_lifecycle_and_chcipni_hajzle() {
    let mut m = TestMission::open("m59-aigroups", b"wait 10000");
    let player = m.player;
    prepare_live_human(&mut m, player);

    let (leader, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"squad_leader",
        [0.0, 0.0, 6.0],
        [0.0, 0.0, -1.0],
    );
    let (wingman, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"squad_mate",
        [2.0, 0.0, 6.0],
        [0.0, 0.0, -1.0],
    );
    let (car, _) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"squad_car",
        [-3.0, 0.0, 6.0],
        [0.0, 0.0, 1.0],
    );

    let leader_script = b"commandblock 1\n\
        dim_act 3\n\
        dim_flt 1\n\
        findactor 0, \"squad_mate\"\n\
        findactor 1, \"squad_car\"\n\
        getactiveplayer 2\n\
        enemy_group_new flt[0]\n\
        enemy_group_add flt[0], act[0]\n\
        enemy_group_addcar flt[0], act[1], 1.5\n\
        enemy_group_chcipni_hajzle flt[0], act[2]\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        group_disband flt[0]\n\
        commandblock 0\n\
        wait 10000";
    attach_entity_program(&mut m, leader, leader_script);

    // Tick 1: create group, add wingman + car, alert everyone against player.
    let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
    let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 20).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    m.session.gameplay_tick.mission_scripts = scripts;

    let gid = m.session.gameplay_tick.mission_scripts.next_ai_group_id;
    assert!(gid > 0);
    let group = m
        .session
        .gameplay_tick
        .mission_scripts
        .ai_groups_state
        .get_group(gid)
        .expect("live AiGroup must exist");
    assert_eq!(group.members.len(), 2);
    assert!(group
        .members
        .iter()
        .any(|mem| mem.entity == leader.identity()));
    assert!(group
        .members
        .iter()
        .any(|mem| mem.entity == wingman.identity()));
    assert_eq!(group.cars, vec![car.identity()]);
    assert_eq!(group.car_factors.len(), 1);
    assert!((group.car_factors[0] - 1.5).abs() < 1e-4);
    assert!(group.attackers.contains(&player.identity()));

    // Both leader and wingman must be alerted into live hostile combat against player.
    for member in [leader, wingman] {
        let ai = m.world().entity(member).unwrap().game_init_state();
        assert_eq!(ai.group_id, gid);
        assert_eq!(ai.ai_state, M59_ENTITY_STATE_HOSTILE);
        assert_eq!(ai.fight_target, Some(player));
        assert!(ai.logs.logs.iter().any(|log| log.character == Some(player)));
    }

    // Advance past `wait 16`: group_disband removes group and clears live group_id on all members.
    for _ in 0..3 {
        let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
        let report = tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 20).unwrap();
        assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
        m.session.gameplay_tick.mission_scripts = scripts;
    }

    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .ai_groups_state
        .get_group(gid)
        .is_none());
    assert!(m.session.gameplay_tick.mission_scripts.ai_groups.is_empty());
    assert_eq!(
        m.world().entity(leader).unwrap().game_init_state().group_id,
        0
    );
    assert_eq!(
        m.world()
            .entity(wingman)
            .unwrap()
            .game_init_state()
            .group_id,
        0
    );

    m.finish();
}

#[test]
fn m59b_entity_setstate_and_block_checkpoint_route_detour() {
    let fixture = ScriptTestFixture::new("m59-state-block");
    // Diamond waypoint web:
    //   node 1 (0,0,0) -> node 2 (0,0,5) -> node 4 (0,0,10)   [short direct path, len 10]
    //   node 1 (0,0,0) -> node 3 (6,0,5) -> node 4 (0,0,10)   [detour via x=6, len ~15.6]
    let web_bytes =
        crate::mission_load_session::mission_script_tick::tests::action_tests::script_web(
            &[
                (1, [0.0, 0.0, 0.0]),
                (2, [0.0, 0.0, 5.0]),
                (3, [6.0, 0.0, 5.0]),
                (4, [0.0, 0.0, 10.0]),
            ],
            &[(0, 1, 2), (1, 3, 2), (0, 2, 2), (2, 3, 2)],
        );
    fixture.write("missions/detector_lab/check.bin", &web_bytes);

    let mut m = TestMission::open_in(fixture, b"wait 10000", None);
    let player = m.player;
    prepare_live_human(&mut m, player);

    let (walker, walker_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"walker",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let script = b"commandblock 1\n\
        entity_setstate SLEEP\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        entity_setstate FREEZE, 2.0\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        entity_setstate RUNAWAY\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        entity_setstate HOSTILE, 5.0\n\
        commandblock 0\n\
        wait 16\n\
        commandblock 1\n\
        entity_setstate SEARCH\n\
        enemy_block_checkpoint 2\n\
        enemy_move 4, run\n\
        commandblock 0\n\
        wait 10000";
    attach_entity_program(&mut m, walker, script);

    let step = |m: &mut TestMission, ticks: usize| {
        for _ in 0..ticks {
            let mut scripts = std::mem::take(&mut m.session.gameplay_tick.mission_scripts);
            let report =
                tick_mission_scripts_in_gameplay(&mut m.session, &mut scripts, 20).unwrap();
            assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
            m.session.gameplay_tick.mission_scripts = scripts;
        }
    };

    // 1. SLEEP -> (ENTITY_STATE_SCRIPT=0, 2)
    step(&mut m, 1);
    let ai = m.world().entity(walker).unwrap().game_init_state();
    assert_eq!((ai.ai_state, ai.ai_substate), (ENTITY_STATE_SCRIPT, 2));

    // 2. FREEZE -> (ENTITY_STATE_PANIC=4, 1)
    step(&mut m, 2);
    let ai = m.world().entity(walker).unwrap().game_init_state();
    assert_eq!((ai.ai_state, ai.ai_substate), (M59_ENTITY_STATE_PANIC, 1));

    // 3. RUNAWAY -> (ENTITY_STATE_PANIC=4, 0) + flee_from = player
    step(&mut m, 2);
    let ai = m.world().entity(walker).unwrap().game_init_state();
    assert_eq!((ai.ai_state, ai.ai_substate), (M59_ENTITY_STATE_PANIC, 0));
    assert_eq!(ai.flee_from, Some(player));

    // 4. HOSTILE -> (ENTITY_STATE_HOSTILE=2, 2) + fight_target = player
    step(&mut m, 2);
    let ai = m.world().entity(walker).unwrap().game_init_state();
    assert_eq!((ai.ai_state, ai.ai_substate), (M59_ENTITY_STATE_HOSTILE, 2));
    assert_eq!(ai.fight_target, Some(player));

    // 5. SEARCH -> (ENTITY_STATE_HOSTILE=2, 0) + node 2 blocked in blocked_web_nodes!
    step(&mut m, 2);
    let ai = m.world().entity(walker).unwrap().game_init_state();
    assert_eq!((ai.ai_state, ai.ai_substate), (M59_ENTITY_STATE_HOSTILE, 0));
    assert!(m
        .session
        .gameplay_tick
        .mission_scripts
        .blocked_web_nodes
        .contains(&2));

    // 6. Now step gameplay so `enemy_move 4, 1` routes around blocked node 2 via node 3 (x > 0)!
    let mut max_x = 0.0f32;
    for _ in 0..80 {
        m.tick(false);
        let pos = m.session.arena.frame_world_position(walker_frame).unwrap();
        if pos[0] > max_x {
            max_x = pos[0];
        }
    }
    assert!(
        max_x > 1.0,
        "blocked node 2 must force detour through node 3 (x=6), observed max_x={max_x}"
    );

    m.finish();
}

#[test]
fn m59b_human_death_fromcar_setspeed_and_remaining_effects() {
    let long_model = "TommySailorSuperDeluxeOutfitLongName.i3d";
    assert!(long_model.len() > 27);

    let source = format!(
        "commandblock 1\n\
         dim_act 4\n\
         dim_frm 4\n\
         dim_flt 2\n\
         getactiveplayer 0\n\
         findactor 1, \"test_car\"\n\
         findactor 2, \"victim_npc\"\n\
         findactor 3, \"runner_npc\"\n\
         findframe 0, \"lit_frame\"\n\
         findframe 1, \"exit_spot\"\n\
         findframe 2, \"prop_box\"\n\
         findframe 3, \"move_goal\"\n\
         setlmlevel 0, 2\n\
         disablecolls 0\n\
         wingman_delindicator 2, 1\n\
         human_changemodel 0, \"{long_model}\"\n\
         car_setspeed 1, 72\n\
         get_pm_numpredators 0, 0\n\
         destroy_physicalobject 2\n\
         human_stoptalk 2\n\
         cardamagevisible 1\n\
         human_death 2\n\
         commandblock 0\n\
         wait 16\n\
         commandblock 1\n\
         human_fromcar 0, 1\n\
         commandblock 0\n\
         wait 10000"
    );

    let fixture = ScriptTestFixture::new("m59-remaining");
    let frames = vec![
        dummy_frame(b"device"),
        dummy_frame_at(b"lit_frame", [0.0, 0.0, 5.0]),
        dummy_frame_at(b"exit_spot", [9.0, 0.0, 2.0]),
        dummy_frame_at(b"prop_box", [4.0, 0.0, 4.0]),
        dummy_frame_at(b"move_goal", [0.0, 0.0, 12.0]),
    ];
    let body = detector_actor_chunk(b"device", b"actions", source.as_bytes());
    fixture.write_mission("detector_lab", &four_ds(&frames), &scene2(&body));
    let (session, scene) = open_test_mission(&fixture, "detector_lab");
    let mut m = TestMission::from_loaded(fixture, session, scene);
    let detector = m.detector;
    m.world_mut()
        .set_actor_act_state(detector, ACTSTATE_ACTIVE, None)
        .unwrap();
    let player = m.player;
    prepare_live_human(&mut m, player);

    let (car, _car_frame) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"test_car",
        [-10.0, 0.0, 2.0],
        [0.0, 0.0, -1.0],
    );
    let (victim, _victim_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"victim_npc",
        [2.0, 0.0, 2.0],
        [0.0, 0.0, 1.0],
    );
    let (runner, runner_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"runner_npc",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );

    // Give runner `ENEMY_MOVE_TO_FRAME` toward `move_goal` (`[0, 0, 12]`).
    let runner_script = b"commandblock 1\n\
        dim_frm 1\n\
        findframe 0, \"move_goal\"\n\
        enemy_move_to_frame frm[0], 0.5, run\n\
        commandblock 0\n\
        wait 10000";
    attach_entity_program(&mut m, runner, runner_script);

    // Attach static wall volume to `lit_frame` so `DISABLECOLLS` marks it disabled.
    let lit_frame_key = m
        .session
        .arena
        .find_frame_fast(m.scene, b"lit_frame")
        .unwrap()
        .unwrap();
    let prop_box_key = m
        .session
        .arena
        .find_frame_fast(m.scene, b"prop_box")
        .unwrap()
        .unwrap();
    m.session.collision = wall_at_five();
    m.session
        .collision
        .level_mut()
        .unwrap()
        .volumes
        .push(crate::game_collision::LevelVolume {
            primitive: lhr_assets::klz::PrimitiveId {
                kind: lhr_assets::klz::PrimitiveKind::Aabb,
                index: 0,
            },
            properties: 0,
            frame: Some(lit_frame_key),
        });

    // Seed pre-conditions for WINGMAN_DELINDICATOR, HUMAN_FROMCAR, GET_PM_NUMPREDATORS,
    // HUMAN_STOPTALK, and CARDAMAGEVISIBLE.
    m.session.indicators = Some(IndicatorsState::constructed(TimerClock {
        hour: 0,
        minute: 0,
        second: 0,
    }));
    m.session
        .indicators
        .as_mut()
        .unwrap()
        .add_flags(INDF_WINGMAN1);
    m.world_mut().human_mut(victim).unwrap().set_wingman(0, 100);
    m.session.gameplay_tick.in_car = Some(car);
    m.world_mut().human_mut(player).unwrap().set_car(Some(car));
    m.session.ai_manager.police.stage(
        vec![],
        vec![AiPoliceAction {
            suspect: Some(player),
            members: vec![victim],
        }],
        None,
    );
    m.session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .push((Some(victim), 5001));

    // Execute all effects!
    m.tick(false);

    let scripts = &m.session.gameplay_tick.mission_scripts;
    // 1. SETLMLEVEL
    assert_eq!(scripts.frame_lm_levels.get(&lit_frame_key.0), Some(&2));
    // 2. DISABLECOLLS
    assert!(scripts.disabled_coll_frames.contains(&lit_frame_key.0));
    assert_ne!(
        m.session.collision.level().unwrap().volumes[0].properties & VOLF_DISABLED,
        0
    );
    // 3. WINGMAN_DELINDICATOR
    assert!(!m
        .session
        .indicators
        .as_ref()
        .unwrap()
        .is_shown(INDF_WINGMAN1));
    assert_eq!(m.world().human(victim).unwrap().wingman(), -1);
    // 4. HUMAN_CHANGEMODEL (full 40-char model name preserved without 27-byte truncation!)
    assert_eq!(
        scripts
            .human_model_overrides
            .get(&player.identity())
            .map(String::as_str),
        Some(long_model)
    );
    // 5. CAR_SETSPEED (72 km/h -> 20.0 m/s)
    assert!((m.world().car(car).unwrap().script_speed_mps() - 20.0).abs() < 1e-3);
    assert!(
        (scripts
            .script_car_speeds
            .get(&car.identity())
            .copied()
            .unwrap()
            - 20.0)
            .abs()
            < 1e-3
    );
    // 6. GET_PM_NUMPREDATORS (>= 1 from staged AiPoliceAction)
    assert!(m.fields().floats.as_deref().unwrap()[0] >= 1.0);
    // 7. DESTROY_PHYSICALOBJECT (frame hidden cleanly)
    assert!(scripts.destroyed_physical_frames.contains(&prop_box_key.0));
    assert!(!m.session.arena.graph.frame_is_on(prop_box_key).unwrap());
    // 8. HUMAN_STOPTALK (clears staged speech for victim)
    assert!(scripts.staged_speech_ids.is_empty());
    // 9. CARDAMAGEVISIBLE (while player is still driving `car`)
    assert!(scripts.car_damage_visible);
    assert!(m
        .session
        .indicators
        .as_ref()
        .unwrap()
        .is_shown(INDF_CAR_DAMAGE));
    // 10. HUMAN_DEATH (victim is dead, energy 0, ACTSTATE_NONE)
    assert!(m.world().actor_dead(victim).unwrap());
    assert_eq!(m.world().state(victim).unwrap().act_state(), ACTSTATE_NONE);
    assert_eq!(
        f32::from_bits(
            m.world()
                .human(victim)
                .unwrap()
                .current_properties
                .component_bits()[HUMAN_PROPERTY_ENERGY]
        ),
        0.0
    );

    // 11. Advance past `wait 16` -> HUMAN_FROMCAR dismounts player to exit_spot [9, 0, 2],
    //     clears in_car & car ref!
    for _ in 0..5 {
        m.tick(false);
    }
    assert_eq!(m.session.gameplay_tick.in_car, None);
    assert_eq!(m.world().human(player).unwrap().car(), None);
    let player_pos = m
        .session
        .arena
        .frame_world_position(m.player_frame)
        .unwrap();
    assert!(
        (player_pos[0] - 9.0).abs() < 0.25 && (player_pos[2] - 2.0).abs() < 0.25,
        "player must dismount to exit_spot [9,0,2], got {player_pos:?}"
    );

    // 12. ENEMY_MOVE_TO_FRAME moves runner toward move_goal [0, 0, 12] on ticks.
    for _ in 0..25 {
        m.tick(false);
    }
    let runner_pos = m.session.arena.frame_world_position(runner_frame).unwrap();
    assert!(
        runner_pos[2] > 1.0,
        "ENEMY_MOVE_TO_FRAME should advance runner toward z=12, got {runner_pos:?}"
    );

    m.finish();
}

#[test]
fn m59b_car_escape_and_tactical_move_orders() {
    let fixture = ScriptTestFixture::new("m59-tactical-escape");
    let frames = vec![
        dummy_frame(b"device"),
        dummy_frame_at(b"escape_dest", [0.0, 0.0, 40.0]),
    ];
    let body = detector_actor_chunk(b"device", b"actions", b"wait 10000");
    fixture.write_mission("detector_lab", &four_ds(&frames), &scene2(&body));
    let (session, scene) = open_test_mission(&fixture, "detector_lab");
    let mut m = TestMission::from_loaded(fixture, session, scene);
    let detector = m.detector;
    m.world_mut()
        .set_actor_act_state(detector, ACTSTATE_ACTIVE, None)
        .unwrap();
    let player = m.player;
    prepare_live_human(&mut m, player);
    m.session
        .arena
        .set_frame_position(m.player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    m.session.arena.update_frame(m.player_frame).unwrap();

    // 1. Car escape: gangster drives `escape_car` toward `escape_dest` ([0, 0, 40]).
    let (flee_driver, _) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"flee_driver",
        [0.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    let (_escape_car, escape_car_frame) = spawn_named_actor(
        &mut m,
        ACTOR_CAR,
        b"escape_car",
        [0.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    attach_entity_program(
        &mut m,
        flee_driver,
        b"commandblock 1\n\
          dim_act 2\n\
          dim_frm 1\n\
          findactor 0, \"escape_car\"\n\
          getactiveplayer 1\n\
          findframe 0, \"escape_dest\"\n\
          enemy_car_escape act[0], act[1], frm[0], 54.0, 200.0, 1.0\n\
          commandblock 0\n\
          wait 10000",
    );

    // 2. Tactical orders: advance (`runcloserto`), retreat (`stepaway`), lateral (`strafe`), hop (`jump`).
    let (closer, closer_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"closer",
        [0.0, 0.0, 10.0],
        [0.0, 0.0, -1.0],
    );
    attach_entity_program(
        &mut m,
        closer,
        b"commandblock 1\n\
          dim_act 1\n\
          getactiveplayer 0\n\
          enemy_action_runcloserto act[0], 1.5, 4.0\n\
          commandblock 0\n\
          wait 10000",
    );

    let (retreater, retreater_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"retreater",
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    );
    attach_entity_program(
        &mut m,
        retreater,
        b"commandblock 1\n\
          dim_act 1\n\
          getactiveplayer 0\n\
          enemy_action_stepaway act[0]\n\
          commandblock 0\n\
          wait 10000",
    );

    let (strafer, strafer_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"strafer",
        [5.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    attach_entity_program(
        &mut m,
        strafer,
        b"commandblock 1\n\
          enemy_action_strafe 0.6, right\n\
          commandblock 0\n\
          wait 10000",
    );

    let (jumper, jumper_frame) = spawn_named_actor(
        &mut m,
        ACTOR_ENTITY,
        b"jumper",
        [-5.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
    );
    attach_entity_program(
        &mut m,
        jumper,
        b"commandblock 1\n\
          enemy_action_jump front\n\
          commandblock 0\n\
          wait 10000",
    );

    let mut max_jump_y = 0.0f32;
    for _ in 0..20 {
        m.tick(false);
        let y = m.session.arena.frame_world_position(jumper_frame).unwrap()[1];
        if y > max_jump_y {
            max_jump_y = y;
        }
    }

    let car_pos = m
        .session
        .arena
        .frame_world_position(escape_car_frame)
        .unwrap();
    assert!(
        car_pos[2] > 6.0,
        "ENEMY_CAR_ESCAPE should drive escape_car toward z=40, got {car_pos:?}"
    );
    let closer_pos = m.session.arena.frame_world_position(closer_frame).unwrap();
    assert!(
        closer_pos[2] < 9.5,
        "ENEMY_ACTION_RUNCLOSERTO should advance closer toward player at z=0, got {closer_pos:?}"
    );
    let retreater_pos = m
        .session
        .arena
        .frame_world_position(retreater_frame)
        .unwrap();
    assert!(
        retreater_pos[2] > 1.3,
        "ENEMY_ACTION_STEPAWAY should move retreater away from player at z=0, got {retreater_pos:?}"
    );
    let strafer_pos = m.session.arena.frame_world_position(strafer_frame).unwrap();
    assert!(
        (strafer_pos[0] - 5.0).abs() > 0.2,
        "ENEMY_ACTION_STRAFE should shift strafer laterally, got {strafer_pos:?}"
    );
    assert!(
        max_jump_y > 0.15,
        "ENEMY_ACTION_JUMP should lift jumper off ground, max_jump_y={max_jump_y}"
    );

    m.finish();
}
