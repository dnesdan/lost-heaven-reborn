//! Run the actual inventory throw and a live entity VM through the same
//! gameplay ticks, including the weapon-specific detonation interval.
use super::*;
use crate::actor_world::ActorProgramKind;
use crate::human_actor::{
    HUMANF_EVENT_HIT_FROM_PLAYER, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R,
};

#[path = "throwable_collision_tests.rs"]
mod collision;

pub(super) fn spawn_victim(s: &mut MissionLoadSession) -> ActorReferenceId {
    let source =
        b"commandblock 1\ndim_flt 2\ncommandblock 0\nlabel parked\nwait 10000\ngoto parked\n\
          event hit_from_player\nlet flt[0] = 1\nreturn\n\
          event death\nlet flt[1] = flt[1] + 1\nreturn";
    spawn_victim_with_program(s, source)
}

fn spawn_victim_with_program(s: &mut MissionLoadSession, source: &[u8]) -> ActorReferenceId {
    // A flat floor, a stationary target near the first bounce. The frag
    // grenade lands farther away but the target remains in its blast.
    let scene = s.scene().unwrap().unwrap();
    let (victim, _) = spawn_dummy_actor(
        s,
        scene,
        human::ACTOR_ENTITY,
        [0.25, 0.0, 13.0],
        [0.0, 0.0, -1.0],
    );
    let player = s.game_inline.get_player().unwrap();
    s.actor_lists.rebuild_from_mission_actors(&[player, victim]);
    let (world, memory) = s.loader.as_mut().unwrap().content.script_actor_owners();
    world.state_mut_inner(victim).unwrap().set_alive(true);
    let npc = world.human_mut(victim).unwrap();
    npc.set_alive(true);
    npc.set_wingman(-1, 0);
    npc.runtime.car_action_time = -1;
    npc.set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
    for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
        npc.properties
            .set_component_bits(property, 100f32.to_bits());
        npc.current_properties
            .set_component_bits(property, 100f32.to_bits());
    }
    world
        .with_program_dispatch_lease(victim, ActorProgramKind::Entity, |_, program| {
            program.set_owner(Some(victim)).unwrap();
            program
                .set_source_code(Some(source), memory.unwrap())
                .unwrap();
        })
        .unwrap();
    victim
}

fn advance(s: &mut MissionLoadSession, mut ms: u32) {
    while ms > 0 {
        let step = ms.min(50);
        tick(s, step, Default::default());
        ms -= step;
    }
}

fn check_victim(s: &MissionLoadSession, victim: ActorReferenceId, killed: bool) {
    let scripts = &s.gameplay_tick.mission_scripts;
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    let world = &s.loader.as_ref().unwrap().content.actors.world;
    let npc = world.human(victim).unwrap();
    assert_eq!(npc.runtime.killer, None);
    assert_eq!(world.actor_dead(victim).unwrap(), killed);
    assert_eq!(
        npc.current_properties
            .float_component(HUMAN_PROPERTY_ENERGY),
        if killed { 0.0 } else { 100.0 }
    );
    let entity = world.entity(victim).unwrap();
    let fields = &entity.program().unwrap().runtime().unwrap().fields;
    // Both hit paths pass a null attacker. Only DEATH fires.
    assert_eq!(
        fields.floats.as_deref().unwrap(),
        &[0.0, if killed { 1.0 } else { 0.0 }]
    );
    assert_eq!(actor(s).runtime.hits, 0.0);
}

pub(super) fn run_to_damage(
    s: &mut MissionLoadSession,
    victim: ActorReferenceId,
    kind: ThrowableKind,
) {
    check_victim(s, victim, false);
    match kind {
        ThrowableKind::FragGrenade => {
            let fuse = s.gameplay_tick.grenade_explosions.projectiles[0].fuse_remaining_ms;
            advance(s, fuse - 1);
            assert_eq!(
                s.gameplay_tick.grenade_explosions.projectiles[0].fuse_remaining_ms,
                1
            );
            check_victim(s, victim, false);
            tick(s, 2, Default::default());
        }
        ThrowableKind::Molotov => {
            for _ in 0..40 {
                tick(s, 50, Default::default());
                if s.gameplay_tick.grenade_explosions.projectiles.is_empty() {
                    break;
                }
            }
            let zones = &s.gameplay_tick.grenade_explosions.fire_zones;
            assert_eq!(
                zones.iter().filter(|z| z.human_hit_timer.is_some()).count(),
                1
            );
            let timer = zones
                .iter()
                .find(|z| !z.is_small_fire)
                .unwrap()
                .human_hit_timer
                .unwrap();
            assert!((450..550).contains(&timer.period));
            assert_eq!(timer.time, 0);
            check_victim(s, victim, false);
            advance(s, timer.period);
            check_victim(s, victim, false);
            tick(s, 1, Default::default());
        }
    }
    assert!(s.gameplay_tick.grenade_explosions.projectiles.is_empty());
    assert_eq!(
        s.gameplay_tick.grenade_explosions.explosions.len(),
        usize::from(kind == ThrowableKind::FragGrenade)
    );
    check_victim(s, victim, true);
    advance(s, 600);
    check_victim(s, victim, true);
}

fn detonate_next_tick(s: &mut MissionLoadSession, pos: [f32; 3]) {
    let fx = &mut s.gameplay_tick.grenade_explosions;
    assert!(fx.throw_projectile(ThrowableKind::FragGrenade, pos, [0.0, 0.0, 1.0], 0.0));
    let grenade = fx.projectiles.last_mut().unwrap();
    grenade.at_rest = true;
    grenade.fuse_remaining_ms = 1;
}

#[test]
fn grenade_isolates_a_runaway_death_handler_before_the_next_victim() {
    with_player(|s| {
        let player = s.game_inline.get_player().unwrap();
        let healthy = spawn_victim(s);
        let runaway = spawn_victim_with_program(
            s,
            b"wait 10000\nend\nevent death\ncommandblock 1\nlabel spin\ngoto spin",
        );
        // GameInit reverses this list, NewExplosion traverses it backwards.
        s.actor_lists
            .rebuild_from_mission_actors(&[runaway, healthy, player]);
        tick(s, 16, Default::default());
        assert_eq!(s.actor_lists.active_actors().last(), Some(&runaway));
        detonate_next_tick(s, [0.25, 0.0, 18.0]);
        for _ in 0..2 {
            tick(s, 16, Default::default());
            let failures = &s.gameplay_tick.mission_scripts.frontiers;
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert_eq!(failures[0].actor, runaway);
            assert!(
                failures[0].reason.contains("BudgetExhausted"),
                "{failures:?}"
            );
            let world = &s.loader.as_ref().unwrap().content.actors.world;
            assert!(world.actor_dead(runaway).unwrap());
            assert!(world.actor_dead(healthy).unwrap());
            let program = world.entity(healthy).unwrap().program().unwrap();
            assert_eq!(
                program.runtime().unwrap().fields.floats.as_deref(),
                Some(&[0.0, 1.0][..])
            );
        }
    });
}

#[test]
fn simultaneous_grenade_and_vehicle_explosion_have_distinct_player_hit_owners() {
    use crate::game_mission_core::ACTOR_CAR;
    with_player(|s| {
        let victim = spawn_victim(s);
        let player = s.game_inline.get_player().unwrap();
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        world.state_mut_inner(player).unwrap().set_alive(true);
        let owner = world.human_mut(player).unwrap();
        owner.set_wingman(-1, 0);
        owner
            .properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
        owner
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
        let frame = s.resolve_live_actor_frame(victim).unwrap();
        s.arena.set_frame_position(frame, [0.0, 0.0, 15.0]).unwrap();
        let center = [0.0, 0.0, 7.5];
        let scene = s.scene().unwrap().unwrap();
        let (car, _) = spawn_dummy_actor(s, scene, ACTOR_CAR, center, [0.0, 0.0, 1.0]);
        tick(s, 16, Default::default());
        s.with_human_hit_state(|session, state, report| {
            session.script_car_explosion(state, report, car)
        })
        .unwrap();
        let world = &s.loader.as_ref().unwrap().content.actors.world;
        for actor in [player, victim] {
            let energy = world
                .human_property(actor, HUMAN_PROPERTY_ENERGY)
                .unwrap()
                .unwrap();
            assert_eq!(energy.current, 50.0);
        }
        let wreck = s.gameplay_tick.grenade_explosions.explosions[0];
        assert_eq!((wreck.radius_m, wreck.power), (10.0, 200.0));
        // The player is 15/16 of a grenade radius away, the NPC is outside.
        // Both humans are 3/4 of a vehicle radius away on opposite sides.
        detonate_next_tick(s, [0.0, 0.0, -14.0625]);
        for _ in 0..2 {
            tick(s, 16, Default::default());
            let world = &s.loader.as_ref().unwrap().content.actors.world;
            let energy = |actor| {
                world
                    .human_property(actor, HUMAN_PROPERTY_ENERGY)
                    .unwrap()
                    .unwrap()
                    .current
            };
            assert_eq!(energy(victim), 100.0 - 50.0);
            assert_eq!(energy(player), 100.0 - 50.0 - 25.0);
            assert_eq!(s.gameplay_tick.grenade_explosions.explosions.len(), 2);
            assert_eq!(actor(s).runtime.hits, 0.0);
        }
    });
}
