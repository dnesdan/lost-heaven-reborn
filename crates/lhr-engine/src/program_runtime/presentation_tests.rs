//! CProgram compilation and dispatch, including synchronous failure boundaries.
use super::*;
use RuntimeReferenceSlot::{Empty, Reference};
use ScriptPresentationCommand::*;

fn effects(memory: &Memory) -> Vec<(u32, ScriptPresentationCommand)> {
    memory
        .events
        .iter()
        .filter_map(|&(effect, pc, ..)| match effect {
            RuntimeEffect::Presentation(command) => Some((pc, command)),
            _ => None,
        })
        .collect()
}

#[test]
fn sound_stop_compiles_the_atoi_duration_and_rejects_bad_arity() {
    for (suffix, fade) in [
        ("", 0.0),
        (",0.9", 0.0),
        (",1", 1.0),
        (",4.9", 0.25),
        (",-3", -3.0),
    ] {
        let mut memory = Memory::default();
        let mut program = program(format!("playsoundstop 7{suffix}").as_bytes(), &mut memory);
        let progress = program.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0));
        let instruction = &program.runtime().unwrap().instructions.active()[0];
        assert_eq!(instruction.opcode, 22);
        assert_eq!(
            instruction.parameter.as_ref().unwrap().extended_parameter(),
            Some(&ExtendedParameter::PlaySoundStop {
                number_reg: 7,
                fade
            }),
        );
        program.done_fresh_runtime(&mut memory).unwrap();
        program.discard_runtime_host().unwrap();
    }
    for source in ["playsoundstop", "playsoundstop 2,3,4"] {
        let mut memory = Memory::default();
        let mut program = program(source.as_bytes(), &mut memory);
        let progress = program.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1));
        program.discard_runtime_host().unwrap();
    }
}

#[test]
fn live_registers_choose_the_target_and_owner_before_the_shared_next_command() {
    let source = b"commandblock 1\n\
        camera_lock 0\ncamera_lock 1\ncamera_lock -1\ncamera_unlock\n\
        camera_setfov 90\ncamera_setfov flt[0]\ncamera_setfov flt[1]\n\
        playsound \"one.wav\",0,15,.5\nplaysound \"two.wav\",1,20,.75\n\
        playsound \"three.wav\",9,3,1\nplaysoundstop 0,4\nplaysoundstop 1\n\
        playsoundex -1,8\nplaysoundex 1,9\nplaysoundex 0,10\n\
        enemy_changeanim \"Idle\",\"Stand\"\nperson_playanim 0,\"clip\"\n\
        person_playanim 1,\"clip\"\nperson_playanim -1,\"clip\"\ncommandblock 0";
    let mut memory = Memory::default();
    let mut program = program(source, &mut memory);
    let owner = ActorReferenceId::from_existing(31);
    let person = ActorReferenceId::from_existing(32);
    let parent = FrameReferenceId::from_existing(12);
    let other = FrameReferenceId::from_existing(13);
    memory.entity_world.actor_frames.insert(owner, parent);
    program.set_owner(Some(owner)).unwrap();
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (21, 0));
    let fields = &mut program.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Reference(person), Empty].into_boxed_slice());
    fields.frame_count = 2;
    fields.frames = Some(vec![Reference(other), Empty].into_boxed_slice());
    fields.float_count = 1;
    fields.floats = Some(vec![45.75].into_boxed_slice());
    program
        .call_owned_process(7, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let fov = |degrees: f32| SetCameraFov {
        radians_bits: (degrees * (std::f32::consts::PI / 180.0)).to_bits(),
    };
    assert_eq!(
        effects(&memory),
        [
            (1, LockCamera(Some(other))),
            (2, LockCamera(None)),
            (3, LockCamera(None)),
            (4, UnlockCamera),
            (5, fov(90.0)),
            (6, fov(45.75)),
            (
                8,
                PlaySound {
                    parent: Some(other)
                }
            ),
            (
                9,
                PlaySound {
                    parent: Some(parent)
                }
            ),
            (
                10,
                PlaySound {
                    parent: Some(parent)
                }
            ),
            (
                11,
                StopSound {
                    number: 45,
                    fade_bits: 0.25f32.to_bits()
                }
            ),
            (
                15,
                PlaySoundEx {
                    frame: other,
                    table_id: 10
                }
            ),
            (16, EnemyChangeAnim(owner)),
            (17, PersonPlayAnim(person)),
        ]
    );
    let fields = &program.runtime().unwrap().fields;
    assert_eq!(
        (
            fields.program_counter(),
            fields.last_pc,
            fields.command_time
        ),
        (21, 20, 0)
    );
    program.discard_runtime_host().unwrap();
}

#[test]
fn human_changeanim_uses_live_actor_aliases_and_advances_past_null_or_bad_indices() {
    let mut memory = Memory::default();
    let mut program = program(
        b"commandblock 1\nhuman_changeanim -1,\"a\"\nhuman_changeanim 3,\"a\"\n\
          human_changeanim 1,\"a\"\nhuman_changeanim 0,\"a\",\"b\"\n\
          human_changeanim 2,\"a\"\ncommandblock 0",
        &mut memory,
    );
    let person = ActorReferenceId::from_existing(31);
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (7, 0));
    let fields = &mut program.runtime.as_mut().unwrap().fields;
    fields.actor_count = 3;
    fields.actors = Some(vec![Reference(person), Empty, Reference(person)].into_boxed_slice());
    program
        .call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        effects(&memory),
        [(4, HumanChangeAnim(person)), (5, HumanChangeAnim(person))]
    );
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 7);
    program.discard_runtime_host().unwrap();
}

#[test]
fn interrupted_effect_does_not_consume_the_command_or_dispatch_its_successor() {
    let mut memory = Memory::default();
    let mut program = program(
        b"commandblock 1\ncamera_lock 9\ncamera_unlock\ncommandblock 0",
        &mut memory,
    );
    program.init_fresh_runtime(&mut memory).unwrap();
    memory.fail = Some(RuntimeEffect::Presentation(LockCamera(None)));
    let error = program
        .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("required boundary interrupted"));
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 1);
    assert_eq!(effects(&memory), [(1, LockCamera(None))]);
    program.discard_runtime_host().unwrap();
}

#[test]
fn malformed_lower_fov_register_and_missing_program_owners_interrupt_in_place() {
    for source in [
        "camera_setfov flt[-2]",
        "playsound \"tick.wav\",-1,8,1",
        "enemy_changeanim \"Idle\"",
    ] {
        let mut memory = Memory::default();
        let mut program = program(source.as_bytes(), &mut memory);
        let progress = program.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0), "{source}");
        program
            .call_owned_process(6, &mut DispatchBudget::new(4).unwrap(), &mut memory)
            .unwrap_err();
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(runtime.fields.program_counter(), 0);
        assert!(effects(&memory).is_empty());
        program.discard_runtime_host().unwrap();
    }
}

#[test]
fn incomplete_reference_banks_cannot_masquerade_as_empty_registers() {
    for source in [
        "camera_lock 0",
        "playsoundex 0,7",
        "sound_setvolume 0,.5",
        "soundfade 0,1,.5,1",
        "person_playanim 0,\"missing\"",
        "human_changeanim 0,\"missing\"",
    ] {
        let mut memory = Memory::default();
        let mut program = program(source.as_bytes(), &mut memory);
        program.init_fresh_runtime(&mut memory).unwrap();
        let fields = &mut program.runtime.as_mut().unwrap().fields;
        fields.frame_count = 1;
        fields.frames = Some(vec![RuntimeReferenceSlot::Uninitialized].into_boxed_slice());
        fields.actor_count = 1;
        fields.actors = None;
        program
            .call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
            .unwrap_err();
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(runtime.fields.program_counter(), 0);
        assert!(effects(&memory).is_empty());
        program.discard_runtime_host().unwrap();
    }
}

#[test]
fn sound_volume_requires_a_frame_index_and_one_decoded_operand() {
    let mut memory = Memory::default();
    let mut script = program(
        b"sound_setvolume 2,.375\nsound_setvolume -1,FlT[4]\nsound_setvolume 3,flt[-1]",
        &mut memory,
    );
    let progress = script.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (3, 0));
    assert!(!supports_remaining_opcode(326));
    let runtime = script.runtime().unwrap();
    assert!(runtime.working_source.is_none());
    for (instruction, (frame_reg, volume)) in runtime.instructions.active().iter().zip([
        (
            2,
            Some(FlowOperand {
                register: -1,
                value: 0.375,
            }),
        ),
        (
            -1,
            Some(FlowOperand {
                register: 4,
                value: 0.0,
            }),
        ),
        (3, None),
    ]) {
        assert_eq!(instruction.opcode, 326);
        assert_eq!(
            instruction.parameter.as_ref().unwrap().extended_parameter(),
            Some(&ExtendedParameter::SoundSetVolume { frame_reg, volume }),
        );
    }
    script.discard_runtime_host().unwrap();

    for source in [
        "sound_setvolume 0",
        "sound_setvolume 0,.25,.5",
        "sound_setvolume 0,flt[3",
    ] {
        let mut memory = Memory::default();
        let mut script = program(source.as_bytes(), &mut memory);
        let result = script.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((result.accepted, result.errors), (0, 1), "{source}");
        script.discard_runtime_host().unwrap();
    }
}

#[test]
fn sound_fade_rechecks_the_frame_and_only_advances_at_the_unsigned_deadline() {
    let mut memory = Memory::default();
    let mut script = program(
        b"soundfade 0,-2,.25,1.25\nsound_setvolume 0,.5",
        &mut memory,
    );
    script.set_detector_vtable();
    script.init_fresh_runtime(&mut memory).unwrap();
    let first = FrameReferenceId::from_existing(31);
    let second = FrameReferenceId::from_existing(42);
    let fields = &mut script.runtime.as_mut().unwrap().fields;
    fields.frame_count = 1;
    fields.command_time = u32::MAX - 4;
    for (step, target) in [Reference(first), Empty, Reference(second)]
        .into_iter()
        .enumerate()
    {
        script.runtime.as_mut().unwrap().fields.frames = Some(vec![target].into_boxed_slice());
        script
            .call_owned_process(1, &mut DispatchBudget::new(1).unwrap(), &mut memory)
            .unwrap();
        let fields = &script.runtime().unwrap().fields;
        if step < 2 {
            assert_eq!(fields.program_counter(), 0);
            assert_eq!(fields.last_pc, u32::MAX);
            assert_eq!(fields.command_time, u32::MAX - 3 + step as u32);
        } else {
            assert_eq!(
                (
                    fields.program_counter(),
                    fields.last_pc,
                    fields.command_time
                ),
                (1, 0, 0)
            );
        }
    }
    let fade = |frame| {
        (
            0,
            SoundFade(ScriptSoundFade {
                frame,
                duration_ms: -2,
                from_vol_bits: 0.25f32.to_bits(),
                to_vol_bits: 1.25f32.to_bits(),
            }),
        )
    };
    assert_eq!(
        effects(&memory),
        [fade(Some(first)), fade(None), fade(Some(second))]
    );
    script.discard_runtime_host().unwrap();
}
