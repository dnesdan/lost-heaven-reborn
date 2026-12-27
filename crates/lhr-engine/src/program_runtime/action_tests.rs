//! Synthetic sources run through CProgram and its ordinary scheduler.
use super::*;
use RuntimeReferenceSlot::{Empty, Reference};
use ScriptEntityAction as Action;

const OWNER: ActorReferenceId = ActorReferenceId::scoped(7, 11);
const TARGET: ActorReferenceId = ActorReferenceId::scoped(19, 13);
const DESTINATION: FrameReferenceId = FrameReferenceId::scoped(19, 17);

fn entity(source: &[u8], memory: &mut Memory) -> CProgram {
    let mut p = program(source, memory);
    p.set_entity_vtable();
    p.set_owner(Some(OWNER)).unwrap();
    let progress = p.init_fresh_runtime(memory).unwrap();
    assert_eq!(progress.errors, 0);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Empty, Reference(TARGET)].into_boxed_slice());
    fields.frame_count = 2;
    fields.frames = Some(vec![Empty, Reference(DESTINATION)].into_boxed_slice());
    p
}

fn actions(memory: &Memory) -> Vec<(u32, Action)> {
    memory
        .events
        .iter()
        .filter_map(|&(effect, pc, ..)| {
            if let RuntimeEffect::EntityAction { actor, action } = effect {
                assert_eq!(actor, OWNER);
                Some((pc, action))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn entity_control_use_detector_guards_the_unsigned_index_before_reading_the_bank() {
    let mut memory = Memory::default();
    let mut p = entity(
        b"enemy_use_detector -1\nentity_use_detector 2\nenemy_use_detector 0,1\n\
          entity_use_detector +1suffix",
        &mut memory,
    );
    let mut bank = p.runtime.as_mut().unwrap().fields.actors.take();
    for pc in 1..=3 {
        if pc == 3 {
            p.runtime.as_mut().unwrap().fields.actors = bank.take();
        }
        p.call_owned_process(17, &mut DispatchBudget::new(1).unwrap(), &mut memory)
            .unwrap();
        let fields = &p.runtime().unwrap().fields;
        assert_eq!((fields.last_pc, fields.program_counter()), (pc - 1, pc));
        assert_eq!(fields.command_time, 17);
    }
    // The last register is populated. A backend without the detector owner
    // must interrupt here, even though the earlier null and guard paths ran.
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(1).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("script control world unavailable"));
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 3);
    p.discard_runtime_host().unwrap();
}

#[test]
fn entity_control_use_detector_does_not_treat_uninitialized_storage_as_null() {
    let mut memory = Memory::default();
    let mut p = entity(b"entity_use_detector 0", &mut memory);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    // A high count bit must not turn a valid index into a signed-range miss.
    fields.actor_count = 0x8000_0000;
    fields.actors.as_mut().unwrap()[0] = RuntimeReferenceSlot::Uninitialized;
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(1).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("uninitialized USE_DETECTOR register"));
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    p.discard_runtime_host().unwrap();
}

#[test]
fn entity_action_aliases_resolve_distinct_live_register_banks_and_hold_nonext() {
    let mut memory = Memory::default();
    let mut p = entity(
        b"commandblock 1\n\
          enemy_action_follow 1,3.75\n\
          entity_action_fire 1\n\
          enemy_action_fire 1,-2.5\n\
          entity_action_fire 1,7.25\n\
          enemy_action_runaway 1,1,return\n\
          entity_action_runaway 1,8.5\n\
          entity_look 1\n\
          enemy_talk 1234\n\
          entity_talk 1,5678,4\n\
          entity_stop\n\
          enemy_actionsclear\n\
          entity_action_follow 1,2.25,cRoUcH,RETURN,NOLINK,NONEXT,target,0,TARGET,1\n\
          commandblock 0",
        &mut memory,
    );
    let mut budget = DispatchBudget::new(32).unwrap();
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 12);
    assert!(!fields.continuation());
    assert_eq!(budget.remaining(), 19);
    let events = actions(&memory);
    assert_eq!(events.len(), 12);
    assert!(matches!(events[0], (1, Action::Follow {
        target: TARGET, distance, crouch: false, return_requested: false,
        link: true, no_next: false, destination: None
    }) if distance.metres() == 3.75));
    for (pc, event) in &events[1..3] {
        assert_eq!(
            *event,
            Action::Fire {
                target: TARGET,
                range: None
            },
            "pc={pc}"
        );
    }
    assert!(matches!(events[3], (4, Action::Fire {
        target: TARGET, range: Some(range)
    }) if range.metres() == 7.25));
    assert!(matches!(events[4], (5, Action::RunAway {
        source: TARGET, distance, return_requested: true
    }) if distance.metres() == 20.0));
    assert!(matches!(events[5], (6, Action::RunAway {
        source: TARGET, distance, return_requested: false
    }) if distance.metres() == 8.5));
    assert_eq!(events[6], (7, Action::Look { target: TARGET }));
    assert_eq!(
        events[7],
        (
            8,
            Action::Talk {
                speaker: OWNER,
                speech_id: 1234,
                kind: 0
            }
        )
    );
    assert_eq!(
        events[8],
        (
            9,
            Action::Talk {
                speaker: TARGET,
                speech_id: 5678,
                kind: 4
            }
        )
    );
    assert_eq!(&events[9..11], &[(10, Action::Stop), (11, Action::Clear)]);
    assert!(matches!(events[11], (12, Action::Follow {
        target: TARGET, distance, crouch: true, return_requested: true, link: false,
        no_next: true, destination: Some(DESTINATION)
    }) if distance.metres() == 2.25));

    let replacement = ActorReferenceId::scoped(TARGET.identity(), 999);
    p.runtime.as_mut().unwrap().fields.actors.as_mut().unwrap()[1] = Reference(replacement);
    p.call_owned_process(17, &mut budget, &mut memory).unwrap();
    assert_eq!(budget.remaining(), 18);
    assert!(
        matches!(actions(&memory).last(), Some((12, Action::Follow { target, .. })) if *target == replacement)
    );
    p.discard_runtime_host().unwrap();
}

#[test]
fn car_orders_distinguish_empty_banks_from_a_mismatched_mover_without_spinning() {
    for (command, current, expected_pc) in [
        ("enemy_car_hunt -1,1", None, 1),
        ("entity_car_hunt 1,2", None, 1),
        ("entity_car_hunt 1,0", None, 1),
        ("enemy_car_moveto 1,-1", None, 1),
        ("entity_car_moveto 1,0", Some(TARGET), 1),
        ("enemy_car_moveto 0,0", Some(TARGET), 3),
        ("entity_car_moveto 1,0", None, 3),
    ] {
        let mut memory = Memory::default();
        memory.entity_world.human_cars.insert(OWNER, current);
        let source = format!("commandblock 1\n{command}\ncommandblock 0");
        let mut p = entity(source.as_bytes(), &mut memory);
        let mut budget = DispatchBudget::new(8).unwrap();
        p.call_owned_process(16, &mut budget, &mut memory).unwrap();
        assert_eq!(
            p.runtime().unwrap().fields.program_counter(),
            expected_pc,
            "{command}"
        );
        assert_eq!(budget.remaining(), if expected_pc == 1 { 6 } else { 5 });
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn actor_effects_require_their_world_only_after_the_register_gate() {
    for command in [
        "setnoanimhit 1,1",
        "human_createab 1",
        "human_eraseab 1",
        "human_reset 1",
        "enemy_stopanim",
        "entity_naserse 1",
        "enemy_car_hunt 1,1",
        "entity_car_moveto 1,1",
    ] {
        let mut memory = Memory::default();
        memory.entity_world.human_cars.insert(OWNER, Some(TARGET));
        let source = format!("commandblock 1\nsetnoanimhit 0,1\nhuman_createab -1\nhuman_eraseab 2\nentity_naserse 0\n{command}\ncommandblock 0");
        let mut p = entity(source.as_bytes(), &mut memory);
        let error = p
            .call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
            .unwrap_err();
        assert!(
            format!("{error:?}").contains("world unavailable"),
            "{command}: {error:?}"
        );
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn entity_usecar_and_wait_park_without_spinning_and_reread_live_owner() {
    let mut memory = Memory::default();
    memory.entity_world.human_cars.insert(OWNER, None);
    memory
        .entity_world
        .states
        .insert(OWNER, EntityProcessState::default());
    memory.entity_world.car_speeds.insert(TARGET, 0.0);
    let mut p = entity(b"commandblock 1\nenemy_move_to_car 1,2,run\nentity_usecar 1,2\nenemy_usecar\nenemy_wait\nentity_stop", &mut memory);
    let mut budget = DispatchBudget::new(12).unwrap();
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(budget.remaining(), 9);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        actions(&memory),
        [
            (
                1,
                Action::ApproachCar {
                    car: TARGET,
                    seat: 2,
                    run: true
                }
            ),
            (
                2,
                Action::EnterCar {
                    car: TARGET,
                    seat: 2
                }
            ),
        ]
    );
    memory.entity_world.human_cars.insert(OWNER, Some(TARGET));
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    assert_eq!(
        actions(&memory).last(),
        Some(&(3, Action::LeaveCar { car: TARGET }))
    );
    memory.entity_world.human_cars.insert(OWNER, None);
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    memory
        .entity_world
        .states
        .get_mut(&OWNER)
        .unwrap()
        .process_flags = 0x10;
    p.call_owned_process(16, &mut budget, &mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
    p.discard_runtime_host().unwrap();
}

#[test]
fn ai_priority_preserves_fractional_input_and_stores_the_bounded_inverse() {
    let mut memory = Memory::default();
    let mut p = program(
        b"setaipriority -25\nsetaipriority 25.75\nsetaipriority 102.5",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.ai_priority(), 0.5);
    for value in [1.0, 74.25 * 0.01, 0.0] {
        p.call_owned_process(1, &mut DispatchBudget::new(1).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.ai_priority(), value);
    }
    p.discard_runtime_host().unwrap();
}

#[test]
fn bad_action_operands_and_owner_failures_stop_exactly_at_the_reached_command() {
    for command in [
        "enemy_action_fire 0",
        "entity_action_follow 1,1,target,0",
        "enemy_action_runaway -1,3",
        "enemy_action_follow 1,nan",
        "enemy_usecar 22,1",
    ] {
        let mut memory = Memory::default();
        let source = format!("commandblock 1\nentity_stop\n{command}\nentity_actionsclear");
        let mut p = entity(source.as_bytes(), &mut memory);
        assert!(
            p.call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
                .is_err(),
            "{command}"
        );
        assert_eq!(
            p.runtime().unwrap().fields.program_counter(),
            2,
            "{command}"
        );
        assert_eq!(actions(&memory), [(1, Action::Stop)]);
        p.discard_runtime_host().unwrap();
    }
    let mut memory = Memory::default();
    let mut p = entity(
        b"commandblock 1\nentity_action_fire 1\nenemy_stop",
        &mut memory,
    );
    let fire = Action::Fire {
        target: TARGET,
        range: None,
    };
    memory.fail = Some(RuntimeEffect::EntityAction {
        actor: OWNER,
        action: fire,
    });
    let err = p
        .call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{err:?}").contains("required boundary interrupted"));
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(actions(&memory), [(1, fire)]);
    p.discard_runtime_host().unwrap();
}
