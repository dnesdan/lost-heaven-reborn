use super::*;
use crate::game_housekeeping::{rnd_mod, GameRandom};
use crate::human_actor::ANIM_SMRT_STOJ_ZADA_A;
use crate::inventory_system::GameItem;
use crate::mission_options::OPTION_LOW;

fn encounter(tag: &str, program: &[u8]) -> Encounter {
    let mut scene = Encounter::open(tag);
    scene
        .session
        .arena
        .set_frame_name(scene.frame, Some(b"subject"))
        .unwrap();
    scene.install(program);
    scene
}

fn step(scene: &mut Encounter) -> MissionScriptTickReport {
    let mut scripts = std::mem::take(&mut scene.session.gameplay_tick.mission_scripts);
    let report =
        mission_script_tick::tick_mission_scripts_in_gameplay(&mut scene.session, &mut scripts, 50)
            .unwrap();
    scene.session.gameplay_tick.mission_scripts = scripts;
    report
}

#[test]
fn self_hit_after_a_wound_uses_the_live_actor_and_finishes_the_block_once() {
    let mut e = encounter(
        "energy-self",
        b"commandblock 1\ndim_act 2\ndim_flt 2\n\
        findactor 1,\"subject\"\nlet flt[0] = 0\nhuman_setproperty 1,flt[0],Energy\n\
        human_getproperty 1,1,Energy\nlet flt[0] = flt[0] + 1\ncommandblock 0\nwait 5000",
    );
    let (player, target) = (e.player, e.target);
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 70.0)
        .unwrap();
    assert_eq!(e.hit(shot(55.0, ShotHitPart::Body)), Wounded);
    assert_eq!(e.energy(target), 15.0);
    let old_hits = e.world().human(player).unwrap().runtime.hits;
    let human = e.world_mut().human_mut(target).unwrap();
    human.set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
    human.set_fire_held(true);
    human.set_wingman(2, 0);
    e.session
        .indicators
        .as_mut()
        .unwrap()
        .player_set_wingman_lives(2, 15);
    let report = step(&mut e);
    assert_eq!(
        report.total_isolated_actors, 0,
        "{:?}",
        e.session.gameplay_tick.mission_scripts.frontiers
    );
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 9
    );
    assert_eq!(report.entity_programs_ticked, 1);
    assert_eq!(e.energy(target), 0.0);
    assert_eq!(e.fields().program_counter(), 9);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    assert!(e.fields().gosub_stack.is_empty());
    assert!(e.world().actor_dead(target).unwrap());
    assert_eq!(
        e.world().actor_act_state_word(target).unwrap(),
        ACTSTATE_NONE
    );
    let human = e.world().human(target).unwrap();
    assert!(!human.alive());
    assert!(human.runtime.dead);
    assert!(!human.killed_by_shot());
    assert!(!human.fire_held());
    assert_eq!(human.runtime.killer, None);
    assert_eq!(e.world().human(player).unwrap().runtime.hits, old_hits);
    assert_eq!(
        e.session.indicators.as_ref().unwrap().wingman_lives(2),
        Some(0)
    );
    assert_eq!(e.session.game_inline.get_game_time(), 50);
    e.tick();
    assert_eq!(e.fields().program_counter(), 9);
    e.finish();
}

#[test]
fn death_handler_can_park_on_wait_without_replaying_the_issuing_instruction() {
    let mut e = encounter(
        "energy-wait",
        b"commandblock 1\ndim_act 1\ndim_flt 1\n\
        findactor 0,\"subject\"\ncommandblock 0\nhuman_setproperty 0,0,Energy\n\
        let flt[0] = 99\nend\nevent death\nwait 3000\nlet flt[0] = 5\nreturn",
    );
    e.tick();
    assert_eq!(e.fields().program_counter(), 5);
    let report = step(&mut e);
    assert_eq!(
        report.total_isolated_actors, 0,
        "{:?}",
        e.session.gameplay_tick.mission_scripts.frontiers
    );
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 3
    );
    assert!(e.world().actor_dead(e.target).unwrap());
    assert_eq!(e.fields().program_counter(), 9);
    assert_eq!(e.fields().command_time, 1);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[0.0]);
    assert_eq!(e.fields().gosub_stack, [0xc000 | 6]);
    assert_eq!(e.session.gameplay_tick.mission_scripts.tick_count, 2);
    assert_eq!(e.session.game_inline.get_game_time(), 100);
    e.tick();
    assert_eq!(e.fields().command_time, 1);
    e.finish();
}

fn nested_encounter(tag: &str, command: &str, handler: &str) -> (Encounter, ActorReferenceId) {
    let mut e = encounter(
        tag,
        b"commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"issuer\"\ncommandblock 0\n\
          wait 5000\nend\nevent death\ncommandblock 1\nget_remote_float 1,0,1\n\
          human_setproperty 0,0,Energy\nhuman_getproperty 0,0,Energy\n\
          let flt[0] = flt[0] + 1\ncommandblock 0\nreturn",
    );
    let (issuer, frame) = spawn_dummy_actor(
        &mut e.session,
        e.scene,
        ACTOR_ENTITY,
        [4.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    e.session
        .arena
        .set_frame_name(frame, Some(b"issuer"))
        .unwrap();
    e.world_mut()
        .state_mut_inner(issuer)
        .unwrap()
        .set_alive(true);
    let human = e.world_mut().human_mut(issuer).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100f32.to_bits());
    e.session.mission_options.set_game_effects(OPTION_LOW);
    e.session.mission_options.set_game_sounds(OPTION_LOW);
    // Let the victim resolve its issuer before the synchronous hit.
    e.session
        .actor_lists
        .rebuild_from_mission_actors(&[issuer, e.target]);
    let source = format!(
        "commandblock 1\ndim_act 1\ndim_flt 3\nfindactor 0,\"subject\"\nlet flt[1] = 37\n\
         {command}\nlet flt[0] = 99\nend\nevent death\n{handler}"
    );
    let (world, memory) = e
        .session
        .loader
        .as_mut()
        .unwrap()
        .content
        .script_actor_owners();
    world
        .with_program_dispatch_lease(issuer, ActorProgramKind::Entity, |_, program| {
            program.set_owner(Some(issuer)).unwrap();
            program
                .set_source_code(Some(source.as_bytes()), memory.unwrap())
                .unwrap();
        })
        .unwrap();
    (e, issuer)
}

fn issuer_runtime(
    e: &Encounter,
    issuer: ActorReferenceId,
) -> &crate::original_program::ProgramRuntime {
    e.world()
        .entity(issuer)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
}

#[test]
fn nested_death_can_call_back_into_the_suspended_issuer() {
    check_nested_death("energy-reentrant", "human_setproperty 0,0,Energy", 0);
}

#[test]
fn nested_death_can_call_back_into_the_suspended_explosion_issuer() {
    check_nested_death("blast-reentrant", "explosion 2,200", 1);
}

fn check_nested_death(tag: &str, command: &str, explosions: usize) {
    let (mut e, issuer) = nested_encounter(
        tag,
        command,
        "commandblock 1\nget_remote_float 2,0,1\nlet flt[0] = flt[0] + 2\ncommandblock 0\nreturn",
    );
    let report = step(&mut e);
    assert_eq!(
        report.total_isolated_actors, 0,
        "{:?}",
        e.session.gameplay_tick.mission_scripts.frontiers
    );
    // Five commands on the victim and six on the issuer, then seven and
    // five respectively in Death. Neither command can restart its block.
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 23
    );
    assert_eq!(e.session.game_inline.get_game_time(), 50);
    for actor in [e.target, issuer] {
        assert!(e.world().actor_dead(actor).unwrap());
        assert_eq!(e.energy(actor), 0.0);
        assert_eq!(
            e.world().actor_act_state_word(actor).unwrap(),
            ACTSTATE_NONE
        );
        assert_eq!(issuer_runtime(&e, actor).stage, RuntimeStage::Ready);
        assert_eq!(e.world().human(actor).unwrap().runtime.killer, None);
    }
    // Both handlers read the other actor's bank while its lease is parked.
    let fields = &issuer_runtime(&e, issuer).fields;
    assert_eq!(fields.program_counter(), 13);
    assert_eq!(fields.gosub_stack, [0xc000 | 6]);
    assert_eq!(fields.floats.as_deref().unwrap(), &[2.0, 37.0, 37.0]);
    assert_eq!(e.fields().program_counter(), 14);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 37.0]);
    assert_eq!(step(&mut e).entity_programs_ticked, 0);
    assert_eq!(
        e.session.gameplay_tick.grenade_explosions.explosions.len(),
        explosions
    );
    e.finish();
}

#[test]
fn nested_explosion_death_inherits_the_issuers_remaining_budget_on_error() {
    let (mut e, issuer) = nested_encounter(
        "blast-reentrant-budget",
        "explosion 2,200",
        "commandblock 1\nlabel spin\ngoto spin",
    );
    let report = step(&mut e);
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET
            - mission_script_tick::PER_ACTOR_SCRIPT_DISPATCH_BUDGET
            - 12
    );
    let failure = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(failure.actor, issuer);
    assert!(failure.reason.contains("BudgetExhausted"), "{failure:?}");
    let runtime = issuer_runtime(&e, issuer);
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), failure.program_counter);
    assert!(failure.program_counter >= 10);
    assert_eq!(runtime.fields.gosub_stack, [0xc000 | 6]);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 37.0]);
    assert!(e.world().actor_dead(issuer).unwrap());
    assert!(e.world().actor_dead(e.target).unwrap());
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    assert_eq!(
        e.session.gameplay_tick.grenade_explosions.explosions.len(),
        1
    );
    e.finish();
}

#[test]
fn nested_command_failure_stays_on_the_death_handler_inside_explosion() {
    let (mut e, issuer) = nested_encounter(
        "blast-reentrant-command-error",
        "explosion 2,200",
        "commandblock 1\ngetactiveplayer 0\nhuman_setproperty 0,0,Energy\n\
         let flt[0] = 77\ncommandblock 0\nreturn",
    );
    // The player is only a target of the inner command, outside the two
    // actors visited by the blast. The failed store must keep its prefix.
    let player = e.player;
    let frame = e.world_mut().state_mut_inner(player).unwrap().frame.take();
    let report = step(&mut e);
    e.world_mut().state_mut_inner(player).unwrap().frame = frame;
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 22
    );
    let failure = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(failure.actor, issuer);
    assert_eq!((failure.program_counter, failure.opcode), (11, Some(102)));
    assert!(failure.reason.contains("target frame"), "{failure:?}");
    let runtime = issuer_runtime(&e, issuer);
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.gosub_stack, [0xc000 | 6]);
    assert_eq!(runtime.fields.get_float_reg(0), 0.0);
    assert_eq!(e.energy(player), 0.0);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 37.0]);
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    assert_eq!(
        e.session.gameplay_tick.grenade_explosions.explosions.len(),
        1
    );
    e.finish();
}

#[test]
fn explosion_failure_after_a_nested_death_interrupts_the_handlers_live_wait() {
    let (mut e, issuer) = nested_encounter(
        "blast-reentrant-failure",
        "commandblock 0\nexplosion 2,200",
        "wait 3000\nreturn",
    );
    e.tick();
    // The active victim's hit runs both callbacks before NewExplosion
    // reaches a missing frame in the inactive list.
    let player = e.player;
    e.session.actor_lists.inactive_actors.push(player);
    let frame = e.world_mut().state_mut_inner(player).unwrap().frame.take();
    let report = step(&mut e);
    e.world_mut().state_mut_inner(player).unwrap().frame = frame;
    assert_eq!(report.newly_isolated_actors, 1);
    let failure = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(failure.actor, issuer);
    assert!(
        failure.reason.contains("missing or stale frame"),
        "{failure:?}"
    );
    assert_eq!(failure.program_counter, 10);
    let runtime = issuer_runtime(&e, issuer);
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 10);
    assert_eq!(runtime.fields.command_time, 1);
    assert_eq!(runtime.fields.gosub_stack, [0xc000 | 7]);
    assert_eq!(runtime.fields.get_float_reg(0), 0.0);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 37.0]);
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    assert!(e
        .session
        .gameplay_tick
        .grenade_explosions
        .explosions
        .is_empty());
    e.finish();
}

fn enter_hit_handler(tag: &str, body: &str) -> Encounter {
    let source = format!(
        "commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"subject\"\ncommandblock 0\n\
         wait 5000\nend\nevent hit_from_player\n{body}\nreturn\nevent death\nlet flt[1] = 99\nreturn"
    );
    let mut e = encounter(tag, source.as_bytes());
    e.session.mission_options.set_game_effects(OPTION_LOW);
    e.session.mission_options.set_game_sounds(OPTION_LOW);
    e.tick();
    let target = e.target;
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
    assert_eq!(e.hit(shot(55.0, ShotHitPart::Body)), Wounded);
    assert_eq!(e.fields().program_counter(), 7);
    e.tick();
    assert_eq!(e.fields().program_counter(), 8);
    e
}

#[test]
fn busy_death_finishes_one_call_process_after_a_single_step_explosion() {
    let mut e = enter_hit_handler(
        "energy-busy-blast",
        "human_setproperty 0,0,Energy\nexplosion 2,200\nlet flt[0] = flt[0] + 1\nlet flt[0] = 99",
    );
    let report = step(&mut e);
    assert_eq!(report.total_isolated_actors, 0);
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 3
    );
    assert!(e.world().actor_dead(e.target).unwrap());
    assert_eq!(e.fields().program_counter(), 11);
    assert_eq!(e.fields().gosub_stack, [0xc000 | 5]);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    assert_eq!(step(&mut e).entity_programs_ticked, 0);
    assert_eq!(
        e.session.gameplay_tick.grenade_explosions.explosions.len(),
        1
    );
    e.finish();
}

#[test]
fn busy_death_runs_one_more_instruction_after_the_first_closes_the_block() {
    let mut e = enter_hit_handler(
        "energy-busy-block",
        "commandblock 1\nhuman_setproperty 0,0,Energy\ncommandblock 0\n\
         let flt[0] = flt[0] + 1\nlet flt[0] = 99",
    );
    let report = step(&mut e);
    assert_eq!(report.total_isolated_actors, 0);
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET - 4
    );
    assert_eq!(e.fields().program_counter(), 12);
    assert_eq!(e.fields().gosub_stack, [0xc000 | 5]);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    e.finish();
}

#[test]
fn busy_death_services_the_pending_hit_event_without_repeating_the_store() {
    let mut e = enter_hit_handler(
        "energy-busy",
        "commandblock 1\nhuman_setproperty 0,0,Energy\nlet flt[0] = flt[0] + 1\ncommandblock 0",
    );
    e.tick();
    assert_eq!(e.fields().program_counter(), 12);
    assert_eq!(e.fields().gosub_stack, [0xc000 | 5]);
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    assert!(e.world().actor_dead(e.target).unwrap());
    assert_eq!(e.energy(e.target), 0.0);
    e.finish();
}

#[test]
fn energy_threshold_is_strict_and_only_crossing_it_invokes_hit() {
    let mut e = encounter(
        "energy-threshold",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"subject\"\nhuman_setproperty 0,0,Energy\n\
          human_setproperty 0,1,Energy\ncommandblock 0\nhuman_setproperty 0,0,Energy\nwait 3000",
    );
    let target = e.target;
    let human = e.world_mut().human_mut(target).unwrap();
    human
        .properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 1f32.to_bits());
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 0f32.to_bits());
    human.set_fire_held(true);
    e.tick();
    assert_eq!(e.energy(target), 0.01);
    assert!(e.world().human(target).unwrap().fire_held());
    assert!(e.world().actor_alive(target).unwrap());
    e.tick();
    assert_eq!(e.energy(target), 0.0);
    assert!(!e.world().human(target).unwrap().fire_held());
    assert!(e.world().actor_dead(target).unwrap());
    e.finish();
}

#[test]
fn self_death_cannot_replenish_the_issuers_dispatch_budget() {
    let mut e = encounter(
        "energy-budget",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"subject\"\nhuman_setproperty 0,0,Energy\n\
        end\nevent death\ncommandblock 1\nlabel spin\ngoto spin",
    );
    let report = step(&mut e);
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(
        report.budget_remaining,
        mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET
            - mission_script_tick::PER_ACTOR_SCRIPT_DISPATCH_BUDGET
    );
    let frontier = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert!(frontier.reason.contains("BudgetExhausted"), "{frontier:?}");
    assert!(e.world().actor_dead(e.target).unwrap());
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    e.finish();
}

#[test]
fn pop_failure_after_a_callback_keeps_the_consumed_stack_and_interrupts_the_live_pc() {
    let mut e = encounter(
        "energy-pop-interrupted",
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
        character_push 0\ncharacter_pop 0\nend\nevent death\ncommandblock 1\n\
        let flt[0] = flt[0] + 1\ncommandblock 0\nreturn",
    );
    let target = e.target;
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 0.0)
        .unwrap();
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_carrying_box(true);
    let report = step(&mut e);
    assert_eq!(report.newly_isolated_actors, 1);
    let frontier = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert!(frontier.reason.contains("carried box"), "{frontier:?}");
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(frontier.program_counter, 11);
    assert_eq!(e.fields().program_counter(), 11);
    assert_eq!(e.fields().get_float_reg(0), 1.0);
    assert_eq!(e.fields().gosub_stack, [0xc000 | 6]);
    assert!(e
        .session
        .gameplay_tick
        .script_stacks
        .character_stack
        .is_empty());
    assert!(e.world().actor_dead(target).unwrap());
    e.world_mut()
        .human_mut(target)
        .unwrap()
        .set_carrying_box(false);
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    assert_eq!(e.fields().get_float_reg(0), 1.0);
    e.finish();
}

#[test]
fn the_final_wingman_display_reads_a_death_handlers_energy_write() {
    let mut e = encounter(
        "energy-hud-reread",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"subject\"\nhuman_setproperty 0,0,Energy\n\
        end\nevent death\ncommandblock 1\nhuman_setproperty 0,25,Energy\ncommandblock 0\nreturn",
    );
    let target = e.target;
    e.world_mut().human_mut(target).unwrap().set_wingman(1, 0);
    e.tick();
    assert!(e.world().actor_dead(target).unwrap());
    assert_eq!(e.energy(target), 25.0);
    assert_eq!(
        e.session.indicators.as_ref().unwrap().wingman_lives(1),
        Some(25)
    );
    e.finish();
}

#[test]
fn protected_landing_reads_the_same_block_and_does_not_create_a_player_attack() {
    let mut e = encounter(
        "energy-mortality",
        b"commandblock 1\ndim_act 1\ndim_flt 2\n\
        findactor 0,\"subject\"\nhuman_candie 0\nhuman_setproperty 0,0,Energy\n\
        human_getproperty 0,0,Energy\nhuman_candie 1\nhuman_setproperty 0,0,Energy\n\
        human_getproperty 0,1,Energy\ncommandblock 0\nwait 3000",
    );
    e.tick();
    assert_eq!(e.fields().floats.as_deref().unwrap(), &[1.0, 0.0]);
    assert!(e.world().actor_dead(e.target).unwrap());
    assert!(e
        .world()
        .entity(e.target)
        .unwrap()
        .game_init_state()
        .logs
        .logs
        .is_empty());
    assert_eq!(
        e.session.gameplay_tick.mission_scripts.human_can_die,
        [(Some(e.target), true)]
    );
    e.finish();
}

#[test]
fn player_controls_gate_the_hit_after_the_one_point_store() {
    let mut e = encounter(
        "energy-player",
        b"commandblock 1\ndim_act 1\ndim_flt 1\n\
        getactiveplayer 0\nhuman_setproperty 0,0,Energy\nhuman_getproperty 0,0,Energy\n\
        commandblock 0\nhuman_setproperty 0,0,Energy\nwait 1000",
    );
    let player = e.player;
    e.world_mut()
        .player_mut(player)
        .unwrap()
        .set_controls_locked(true);
    e.tick();
    assert_eq!(e.fields().get_float_reg(0), 0.5);
    assert_eq!(e.energy(player), 1.0);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 1);
    assert_eq!(e.session.gameplay_tick.combat.player_health, 1);
    assert!(!e.session.gameplay_tick.combat.game_over);
    e.world_mut()
        .player_mut(player)
        .unwrap()
        .set_controls_locked(false);
    e.tick();
    assert_eq!(e.fields().program_counter(), 8);
    assert_eq!(e.fields().command_time, 0);
    assert_eq!(e.energy(player), 0.0);
    assert!(e.world().actor_dead(player).unwrap());
    assert!(!e.world().actor_dead(e.target).unwrap());
    assert!(e.session.gameplay_tick.combat.game_over);
    assert_eq!(e.session.indicators.as_ref().unwrap().lives(), 0);
    assert_eq!(e.session.camera_runtime.mode(), CAMERA_DEATH);
    e.finish();
}

#[test]
fn car_link_selects_in_car_but_only_an_occupied_seat_charges_the_hit() {
    for (tag, seated) in [("energy-link", false), ("energy-driver", true)] {
        let mut e = encounter(
            tag,
            b"commandblock 1\ndim_act 1\nfindactor 0,\"subject\"\n\
            human_setproperty 0,0,Energy\ncommandblock 0\nwait 3000",
        );
        let target = e.target;
        let (car, _) = scene_actors::add_car(&mut e.session, e.scene, [0.0; 3]);
        let (vehicle, services) = e.world_mut().car_and_services_mut(car).unwrap();
        vehicle.set_test_roadworthy_powertrain();
        assert!(vehicle.script_car_order_usable(services, || false).unwrap());
        if seated {
            vehicle.claim_seat(0, target).unwrap();
            assert!(e
                .world_mut()
                .human_mut(target)
                .unwrap()
                .apply_intern_use_car(car, 0, 3));
        } else {
            e.world_mut().human_mut(target).unwrap().set_car(Some(car));
        }
        e.tick();
        assert_eq!(e.energy(target), if seated { 0.0 } else { 1.0 });
        assert_eq!(e.world().actor_dead(target).unwrap(), seated);
        let (vehicle, services) = e.world_mut().car_and_services_mut(car).unwrap();
        assert_eq!(
            vehicle.script_car_order_usable(services, || false).unwrap(),
            !seated
        );
        if seated {
            vehicle.release_seat(target);
            assert!(e
                .world_mut()
                .human_mut(target)
                .unwrap()
                .apply_intern_from_car(true, true));
        } else {
            e.world_mut().human_mut(target).unwrap().set_car(None);
        }
        scene_actors::remove_car(&mut e.session, car);
        e.finish();
    }
}

#[test]
fn missing_frame_preserves_the_store_and_interrupts_without_reentry() {
    let mut e = encounter(
        "energy-frame",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"subject\"\n\
        commandblock 0\nhuman_setproperty 0,0,Energy\nwait 2000",
    );
    let target = e.target;
    e.tick();
    let saved = e.world_mut().state_mut_inner(target).unwrap().frame.take();
    let report = step(&mut e);
    e.world_mut().state_mut_inner(target).unwrap().frame = saved;
    assert_eq!(report.newly_isolated_actors, 1);
    let frontier = &e.session.gameplay_tick.mission_scripts.frontiers[0];
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(frontier.actor, target);
    assert_eq!(frontier.program_counter, 4);
    assert_eq!(frontier.opcode, Some(102));
    assert!(frontier.reason.contains("target frame"), "{frontier:?}");
    assert_eq!(e.energy(target), 0.0);
    assert!(e.world().actor_alive(target).unwrap());
    assert_eq!(step(&mut e).newly_isolated_actors, 0);
    assert_eq!(e.fields().program_counter(), 4);
    assert!(!e.world().actor_dead(target).unwrap());
    e.finish();
}

#[path = "reaction_tests.rs"]
mod reactions;

fn rigged_subject(e: &mut Encounter) -> crate::model_loading::ModelKey {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
    use crate::mission_load_session::human_player_game_init::tests::attach_human_rig;

    let target = e.target;
    let rig = attach_human_rig(&mut e.session, e.scene, target);
    e.session.arena.set_frame_name(e.frame, None).unwrap();
    e.session
        .arena
        .set_frame_name(rig.root(), Some(b"subject"))
        .unwrap();
    e.session
        .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
        .unwrap();
    e.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
    e.session
        .human_game_init_in_session(e.scene, target, false)
        .unwrap();
    e.session.definition_tables =
        GameDefinitionTables::with_item_table_for_test(vec![0; ITEM_DEFINITION_STRIDE], 1);
    rig
}

#[test]
fn forced_death_replaces_the_script_clip_and_leaves_the_final_pose_stopped() {
    use crate::mission_load_session::game_tick::tests::synthetic_5ds;

    let mut e = encounter(
        "energy-pose",
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
        enemy_playanim \"clip.i3d\",0\ncharacter_push 0\ncommandblock 0\ncharacter_pop 0\nwait 3000",
    );
    let target = e.target;
    let rig = rigged_subject(&mut e);
    let clip = synthetic_5ds(b"base");
    e._fixture.write("Anims/clip.5ds", &clip);
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 0.0)
        .unwrap();
    e.tick();
    assert!(e.session.script_controls_animation(rig.root()));
    assert_eq!(e.fields().get_float_reg(0), 400.0);
    let scripted = e
        .session
        .arena
        .original_model_driver_animation_set(rig, 0)
        .unwrap()
        .unwrap();
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 80.0)
        .unwrap();
    e.session.game_inline.seed_random(13);
    let mut expected = GameRandom::default();
    expected.seed(13);
    let selected = ANIM_SMRT_STOJ_ZADA_A + rnd_mod(expected.source().next_raw().unwrap(), 9);
    let (_, name) = e.session.anim_index.anim_name(selected as u32).unwrap();
    let file = std::str::from_utf8(name)
        .unwrap()
        .strip_suffix(".I3D")
        .unwrap();
    e._fixture.write(&format!("Anims/{file}.5ds"), &clip);
    e.tick();
    assert!(e.world().actor_dead(target).unwrap());
    assert!(!e.session.script_controls_animation(rig.root()));
    let human = e.world().human(target).unwrap();
    assert_eq!(human.anim_id(), selected);
    assert!(human.animation_machine().playback().unwrap().disabled);
    let stopped = e
        .session
        .arena
        .original_model_driver_animation_set(rig, 0)
        .unwrap()
        .unwrap();
    assert_ne!(scripted, stopped);
    assert_eq!(
        e.session
            .arena
            .original_model_animation_time(rig, 0)
            .unwrap(),
        399
    );
    e.tick();
    // CHARACTER_POP sets a final pose before this model's first city tick.
    // Discovery must honor the actor's death latch and leave the pose alone.
    reactions::city_step(&mut e);
    assert!(e.session.gameplay_tick.city_tick.mission_humans[0].defeated);
    assert_eq!(
        e.session
            .arena
            .original_model_driver_animation_set(rig, 0)
            .unwrap(),
        Some(stopped)
    );
    assert_eq!(
        e.session
            .arena
            .original_model_animation_time(rig, 0)
            .unwrap(),
        399
    );
    let mut city = std::mem::take(&mut e.session.gameplay_tick.city_tick);
    city_tick::release_city_tick_state(&mut e.session, &mut city);
    e.session.human_game_done_in_session(target).unwrap();
    e.finish();
}

#[test]
fn character_pop_restores_limbs_and_forces_death_without_a_hit() {
    let mut e = encounter(
        "energy-pop",
        b"commandblock 1\ndim_act 1\ndim_flt 1\n\
        findactor 0,\"subject\"\ncharacter_push 0\nhuman_setproperty 0,100,Energy\n\
        human_setproperty 0,75,EnergyHandL\nhuman_candie 0\ncharacter_pop 0\nlet flt[0] = 99\nend\n\
        event death\ncommandblock 1\nlet flt[0] = 4\ncommandblock 0\nreturn",
    );
    let (target, player) = (e.target, e.player);
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY, 0.0)
        .unwrap();
    e.world_mut()
        .set_human_property(target, HUMAN_PROPERTY_ENERGY_HAND_L, 13.0)
        .unwrap();
    let human = e.world_mut().human_mut(target).unwrap();
    human.runtime.killer = Some(player);
    let inventory = human.inventory_mut();
    inventory.set_right_hand(GameItem::new(9, 3, 10));
    *inventory.pocket_mut(0).unwrap() = GameItem::new(6, 5, 11);
    e.session
        .mission_options
        .set_game_effects(crate::mission_options::OPTION_MEDIUM);
    e.session.game_inline.seed_random(13);
    let mut expected = GameRandom::default();
    expected.seed(13);
    let mut random = expected.source();
    let selected = ANIM_SMRT_STOJ_ZADA_A + rnd_mod(random.next_raw().unwrap(), 9);
    let count = rnd_mod(random.next_raw().unwrap(), 3) + 1;
    for _ in 0..3 * count {
        random.next_raw().unwrap();
    }
    e.tick();
    let human = e.world().human(target).unwrap();
    assert!(human.runtime.dead);
    assert_eq!(human.runtime.killer, Some(player));
    assert_eq!(human.inventory().right_hand().item_id(), 0);
    assert_eq!(human.inventory().pockets()[0], GameItem::new(6, 5, 11));
    assert!(human.inventory().pending_script_drops().is_empty());
    assert_eq!(
        e.session
            .gameplay_tick
            .mission_scripts
            .scripted_death_limits,
        ["CHARACTER_POP AddBlood unavailable"]
    );
    assert_eq!(human.anim_id(), selected);
    assert_eq!(human.next_anim_id(), selected);
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY_HAND_L),
        13.0
    );
    assert_eq!(e.energy(target), 0.0);
    assert_eq!(e.session.game_inline.random_state(), expected.state());
    assert!(e
        .session
        .gameplay_tick
        .script_stacks
        .character_stack
        .is_empty());
    assert_eq!(e.fields().get_float_reg(0), 4.0);
    assert_eq!(e.fields().program_counter(), 15);
    assert_eq!(e.fields().command_time, 0);
    e.finish();
}
