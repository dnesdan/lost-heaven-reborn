//! Register admission and error prefixes for the scene-bound vehicle commands.
use super::*;
use crate::original_program::RuntimeReferenceSlot::{Empty, Reference, Uninitialized};
use ScriptActorPlacement::*;
use ScriptObjectCommand::{ActorPlacement, CalmCar};

#[test]
fn placement_guards_skip_the_frame_bank_and_effect_failure_keeps_the_reached_pc() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nactor_setdir 0,2\nactor_setpos 1,1\nactor_setdir -1,1\n\
          actor_setpos 0,-1\nactorupdateplacement 2\ncar_calm 1\nhuman_getseatidx 1,0\n\
          human_getseatidx 0,1\nactor_setpos 0,0\nactor_setdir 0,0\n\
          actorupdateplacement 0\ncar_calm 0\nactor_setpos 0,0\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (15, 0));
    let actor = ActorReferenceId::from_existing(4);
    let frame = FrameReferenceId::from_existing(8);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Reference(actor), Empty].into_boxed_slice());
    fields.frame_count = 2;
    fields.frames = Some(vec![Reference(frame), Uninitialized].into_boxed_slice());
    fields.float_count = 1;
    fields.floats = None;
    let calm = CalmCar { car: actor };
    memory.fail = Some(RuntimeEffect::SceneObject(calm));
    let failure = p
        .call_owned_process(1, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{failure:?}").contains("required boundary interrupted"));
    let events: Vec<_> = memory
        .events
        .iter()
        .filter_map(|&(effect, pc, ..)| {
            if let RuntimeEffect::SceneObject(command) = effect {
                Some((pc, command))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        events,
        [
            (
                9,
                ActorPlacement {
                    actor,
                    operation: SetPos(frame)
                }
            ),
            (
                10,
                ActorPlacement {
                    actor,
                    operation: SetDir(frame)
                }
            ),
            (
                11,
                ActorPlacement {
                    actor,
                    operation: UpdateFromFrame
                }
            ),
            (12, calm),
        ]
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 12);
    p.discard_runtime_host().unwrap();
}

#[test]
fn placement_unavailable_registers_are_errors_only_after_their_guards() {
    for (source, actor, diagnostic) in [
        ("actor_setdir 0,0", true, "register is uninitialized"),
        ("actor_setpos 0,0", true, "register is uninitialized"),
        ("actor_setplacement 0,0", true, "register is uninitialized"),
        ("actorupdateplacement 0", false, "register is uninitialized"),
        ("car_calm 0", false, "actor register uninitialized"),
        (
            "human_getseatidx 0,-1",
            false,
            "actor register uninitialized",
        ),
        ("human_getseatidx 0,0", true, "seat owner unavailable"),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0), "{source}");
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        let slot = if actor {
            Reference(ActorReferenceId::from_existing(2))
        } else {
            Uninitialized
        };
        fields.actors = Some(vec![slot].into_boxed_slice());
        fields.frame_count = 1;
        fields.frames = Some(vec![Uninitialized].into_boxed_slice());
        fields.float_count = 1;
        fields.floats = Some(vec![79.0].into_boxed_slice());
        let failure = p
            .call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
            .unwrap_err();
        assert!(
            format!("{failure:?}").contains(diagnostic),
            "{source}: {failure:?}"
        );
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(fields.program_counter(), 0);
        assert_eq!(fields.floats.as_deref().unwrap(), &[79.0]);
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn placement_commands_reject_partial_or_extra_operands() {
    for source in [
        "actor_setdir 0",
        "actor_setpos 0,1,2",
        "actor_setplacement 0",
        "actorupdateplacement 1,0",
        "car_calm 1,20",
        "human_getseatidx 0",
        "human_getseatidx 0,1,2",
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{source}");
        p.discard_runtime_host().unwrap();
    }
}
