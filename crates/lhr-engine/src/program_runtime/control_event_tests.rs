//! Control and event boundaries exercised through compiled synthetic sources.
use super::*;
use crate::ai_entity_core::{
    ESCRIPTF_HIDDEN, ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_RUNNING, ESCRIPTF_NEXT,
};

const OWNER: ActorReferenceId = ActorReferenceId::scoped(7, 11);

fn entity(source: &[u8], memory: &mut Memory) -> CProgram {
    let mut p = program(source, memory);
    p.set_entity_vtable();
    p.set_owner(Some(OWNER)).unwrap();
    assert_eq!(p.init_fresh_runtime(memory).unwrap().errors, 0);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 1;
    fields.actors = Some(Box::new([RuntimeReferenceSlot::Reference(OWNER)]));
    p
}

fn visit(p: &mut CProgram, memory: &mut Memory) -> Result<(), RuntimeError> {
    p.call_owned_process(7, &mut DispatchBudget::new(1).unwrap(), memory)
}

#[test]
fn idle_loop_recognizes_each_pc_but_not_indirect_or_different_jumps() {
    for (go, fake) in [("iDLe", true), ("other", false), ("flt[0]", false)] {
        let mut memory = Memory::default();
        let source = format!("wait 1\nlabel idle\nwait 50\ngoto {go}\nlabel other");
        let mut p = entity(source.as_bytes(), &mut memory);
        for pc in 0..=5 {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.scheduler.program_counter = pc;
            fields.command_budget_bits = 0.75f32.to_bits();
            let actual = p
                .event_program()
                .unwrap()
                .unwrap()
                .is_fake_script()
                .unwrap();
            assert_eq!(
                actual,
                pc == 5 || ((1..=3).contains(&pc) && fake),
                "{go} @ {pc}"
            );
            let priority = p.runtime().unwrap().fields.ai_priority();
            assert_eq!(priority, if pc == 5 { 0.0 } else { 0.75 });
        }
    }
}

#[test]
fn self_setevent_uses_the_last_handler_and_busy_jump_then_ends_only_event_flags() {
    let mut memory = Memory::default();
    let mut p = entity(
        b"setevent 0,60003,busy\nevent 60003\nend\nevent enemy_to_script\n\
          setevent 0,60003,busy\nend\nlabel busy\nreturn",
        &mut memory,
    );
    memory
        .entity_world
        .states
        .entry(OWNER)
        .or_default()
        .process_flags = ESCRIPTF_HIDDEN | ESCRIPTF_JOB_RUNNING;
    p.runtime.as_mut().unwrap().fields.command_time = 17;
    memory.clock.set(23);
    visit(&mut p, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!((fields.last_pc, fields.program_counter()), (3, 4));
    assert_eq!(fields.gosub_stack, [0xc000]);
    assert_eq!(
        (
            fields.event_time,
            fields.event_command_time,
            fields.command_time
        ),
        (23, 24, 0)
    );
    assert_eq!(
        memory.entity_world.states[&OWNER].process_flags,
        ESCRIPTF_HIDDEN | ESCRIPTF_JOB_RUNNING | ESCRIPTF_JOB_DONE
    );
    assert_eq!(
        memory.entity_world.act_states[&OWNER],
        crate::actor_world::ACTSTATE_ACTIVE
    );
    assert!(memory.entity_world.set_event_calls.is_empty());
    memory.clock.set(43);
    visit(&mut p, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 6);
    assert_eq!(p.runtime().unwrap().fields.gosub_stack, [0xc000]);
    visit(&mut p, &mut memory).unwrap();
    visit(&mut p, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!((fields.program_counter(), fields.command_time), (0, 44));
    assert!(fields.gosub_stack.is_empty());
    assert_eq!(
        memory.entity_world.states[&OWNER].process_flags,
        ESCRIPTF_HIDDEN
    );
}

#[test]
fn nested_return_uses_its_own_time_bit_and_leaves_the_outer_callback_active() {
    let mut memory = Memory::default();
    let mut p = entity(b"event_use_cb 1\nreturn\nreturn", &mut memory);
    memory
        .entity_world
        .states
        .entry(OWNER)
        .or_default()
        .process_flags = ESCRIPTF_JOB_DONE;
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.gosub_stack = vec![0x8003, 2];
    fields.event_time = u32::MAX - 4;
    fields.event_command_time = 11;
    memory.clock.set(3);
    visit(&mut p, &mut memory).unwrap();
    visit(&mut p, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!((fields.program_counter(), fields.command_time), (2, 19));
    assert_eq!(fields.gosub_stack, [0x8003]);
    assert_eq!(
        memory.entity_world.states[&OWNER].process_flags,
        ESCRIPTF_JOB_DONE
    );
    visit(&mut p, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!((fields.program_counter(), fields.command_time), (3, 0));
    assert!(fields.gosub_stack.is_empty());
    assert_eq!(memory.entity_world.states[&OWNER].process_flags, 0);
}

#[test]
fn event_begin_precedes_the_fallible_clock_and_never_replays_the_prefix() {
    let mut memory = Memory::default();
    let mut p = entity(b"wait 30\nevent 60003\nreturn", &mut memory);
    p.runtime.as_mut().unwrap().fields.command_time = 19;
    memory.clock = Default::default();
    let mut state = EntityProcessState {
        process_flags: ESCRIPTF_HIDDEN,
        ..Default::default()
    };
    let mut active = p.event_program().unwrap().unwrap();
    assert_eq!(
        active.set_entity_event(99, &mut state).unwrap(),
        SetEventOutcome::NoEvent
    );
    assert_eq!(state.process_flags, ESCRIPTF_HIDDEN);
    assert!(active
        .set_entity_event(60003, &mut state)
        .unwrap_err()
        .contains("game clock"));
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.gosub_stack, [0xc000]);
    assert_eq!(runtime.fields.program_counter(), 1);
    assert_eq!(
        (
            runtime.fields.event_command_time,
            runtime.fields.command_time
        ),
        (19, 19)
    );
    assert_eq!(state.process_flags, ESCRIPTF_HIDDEN | ESCRIPTF_JOB_DONE);
    assert!(p.event_program().is_err());
}

#[test]
fn next_skips_one_command_in_the_same_dispatch_and_resets_its_timer() {
    let mut memory = Memory::default();
    let mut p = entity(b"enemy_forcescript 0\nwait 30", &mut memory);
    p.runtime.as_mut().unwrap().fields.command_time = 50;
    memory
        .entity_world
        .states
        .entry(OWNER)
        .or_default()
        .process_flags = ESCRIPTF_NEXT | ESCRIPTF_HIDDEN;
    visit(&mut p, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!((fields.program_counter(), fields.command_time), (1, 7));
    assert_eq!(
        memory.entity_world.states[&OWNER].process_flags,
        ESCRIPTF_HIDDEN
    );
    memory
        .entity_world
        .states
        .get_mut(&OWNER)
        .unwrap()
        .process_flags |= ESCRIPTF_NEXT;
    let error = visit(&mut p, &mut memory).unwrap_err();
    assert!(format!("{error:?}").contains("NEXT beyond"));
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        memory.entity_world.states[&OWNER].process_flags,
        ESCRIPTF_HIDDEN
    );
}

#[test]
fn missing_slot_skips_but_uninitialized_or_unbound_owners_stop_at_the_instruction() {
    for command in ["enemy_forcescript", "car_remove_driver"] {
        for (slot, error) in [
            (RuntimeReferenceSlot::Empty, None),
            (RuntimeReferenceSlot::Uninitialized, Some("uninitialized")),
            (
                RuntimeReferenceSlot::Reference(OWNER),
                Some("world unavailable"),
            ),
        ] {
            let mut memory = Memory::default();
            let mut p = entity(
                format!("{command} -1\n{command} 1\n{command} 0").as_bytes(),
                &mut memory,
            );
            p.runtime.as_mut().unwrap().fields.actors.as_mut().unwrap()[0] = slot;
            visit(&mut p, &mut memory).unwrap();
            visit(&mut p, &mut memory).unwrap();
            let result = visit(&mut p, &mut memory);
            if let Some(expected) = error {
                assert!(format!("{:?}", result.unwrap_err()).contains(expected));
                assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
                assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
            } else {
                result.unwrap();
                assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
            }
        }
    }
}
