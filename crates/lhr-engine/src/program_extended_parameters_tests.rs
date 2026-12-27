//! Synthetic source compiled by the live CProgram owner.
use super::*;

fn assert_extended(source: &str, expected: &[(u32, ExtendedParameter)]) {
    let mut memory = Memory::default();
    let mut p = program(source.as_bytes(), &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0, "{source}");
    assert_eq!(progress.accepted as usize, expected.len());
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert!(runtime.working_source.is_none());
    assert_eq!(p.source().unwrap().c_bytes(), Some(source.as_bytes()));
    let instructions = runtime.instructions.active();
    assert_eq!(instructions.len(), expected.len());
    for (instruction, (opcode, value)) in instructions.iter().zip(expected) {
        assert_eq!(instruction.opcode, *opcode);
        assert!(!supports_remaining_opcode(*opcode), "opcode {opcode}");
        let parameter = instruction.parameter.as_ref().unwrap();
        assert_eq!(
            parameter.extended_parameter(),
            Some(value),
            "opcode {opcode}"
        );
    }
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}

#[test]
fn script_explosion_decodes_exactly_two_float_literals() {
    assert_extended(
        "explosion 4.25,22.75\nexplosion 0,-.5",
        &[
            (49, ExtendedParameter::FloatPair(4.25, 22.75)),
            (49, ExtendedParameter::FloatPair(0.0, -0.5)),
        ],
    );
}

#[test]
fn script_explosion_requires_a_live_program_owner_before_advancing() {
    let mut memory = Memory::default();
    let mut p = program(b"explosion 10,200", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let mut budget = DispatchBudget::new(1).unwrap();
    let error = p
        .call_owned_process(7, &mut budget, &mut memory)
        .unwrap_err();
    assert!(
        matches!(error, RuntimeError::Scheduler(message) if message.contains("requires a program actor"))
    );
    assert_eq!(budget.remaining(), 0);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    p.discard_runtime_host().unwrap();
}

#[test]
fn script_explosion_resume_matches_the_exact_call_and_is_single_use() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nexplosion 10,400\ncommandblock 0",
        &mut memory,
    );
    let actor = ActorReferenceId::from_existing(13);
    p.set_owner(Some(actor)).unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    let mut budget = DispatchBudget::new(3).unwrap();
    let Err(RuntimeError::ExplosionRequiresSession(command)) =
        p.call_owned_process(7, &mut budget, &mut memory)
    else {
        panic!("session call expected");
    };
    assert_eq!(command.source, actor);
    assert_eq!(command.pc, 1);
    assert_eq!(command.range_bits, 10.0f32.to_bits());
    assert_eq!(command.power_bits, 400.0f32.to_bits());
    assert_eq!(budget.remaining(), 1);
    for changed in [
        ScriptExplosion { pc: 2, ..command },
        ScriptExplosion {
            source: ActorReferenceId::from_existing(14),
            ..command
        },
    ] {
        assert!(p
            .complete_session_command(SessionCommand::Explosion(changed))
            .is_err());
    }
    let wrong_opcode = SessionCommand::Energy(ScriptEnergyCommand {
        issuer: actor,
        pc: command.pc,
        target: actor,
        change: ScriptEnergyChange::PopCharacter,
    });
    assert!(p.complete_session_command(wrong_opcode).is_err());
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    let command = SessionCommand::Explosion(command);
    assert!(p.complete_session_command(command).unwrap());
    assert!(p.complete_session_command(command).is_err());
    p.call_owned_process(7, &mut budget, &mut memory).unwrap();
    assert_eq!(budget.remaining(), 0);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}

#[test]
fn person_animation_keeps_quoted_names_and_positional_flags() {
    for (suffix, result_reg, simple, load_track) in [
        ("", -1, false, true),
        (",5", 5, false, true),
        (",2,sImPlE", 2, true, true),
        (",-1,SIMPLE,0", -1, true, false),
        (",6,other,-2", 6, false, true),
    ] {
        assert_extended(
            &format!("person_playanim 3,\"Walk Loop\"{suffix}"),
            &[(
                96,
                ExtendedParameter::PersonPlayAnim {
                    actor_reg: 3,
                    name: b"Walk Loop".as_slice().into(),
                    result_reg,
                    simple,
                    load_track,
                },
            )],
        );
    }
}

#[test]
fn physics_and_sound_retain_fractional_values_in_instruction_order() {
    assert_extended(
        "create_physicalobject 2,-3,-1.25,0.375\nplaysound \"Hit.WAV\",-1,12.5,.75",
        &[
            (
                205,
                ExtendedParameter::CreatePhysicalObject {
                    frame_reg: 2,
                    impulse: -3,
                    vertical_speed: -1.25,
                    weight: 0.375,
                },
            ),
            (
                21,
                ExtendedParameter::PlaySound {
                    name: b"Hit.WAV".as_slice().into(),
                    frame_reg: -1,
                    range: 12.5,
                    volume: 0.75,
                    result_reg: 0,
                    fade: 0.0,
                },
            ),
        ],
    );
    for (suffix, fade) in [
        ("", 0.0),
        (",.25", 0.25),
        (",1", 1.0),
        (",2.5", 0.4),
        (",-2", -2.0),
    ] {
        assert_extended(
            &format!("playsound \"tick\",1,20,1,7{suffix}"),
            &[(
                21,
                ExtendedParameter::PlaySound {
                    name: b"tick".as_slice().into(),
                    frame_reg: 1,
                    range: 20.0,
                    volume: 1.0,
                    result_reg: 7,
                    fade,
                },
            )],
        );
    }
}

#[test]
fn garage_priority_and_register_operands_survive_working_source_release() {
    let literal = |value| FlowOperand {
        register: -1,
        value,
    };
    let register = |register| FlowOperand {
        register,
        value: 0.0,
    };
    assert_extended(
        "garage_enablesteal bEta\nfreeride_enablecar wEsT\nsetaipriority 102.75\n\
         police_speed_factor .625\npolice_speed_factor FLT[4]\n\
         camera_setfov 67.5\ncamera_setfov flt[3]\n\
         car_setactlevel 2,-3.75\ncar_setactlevel 1,Flt[6]",
        &[
            (111, ExtendedParameter::CarPermissionLetter(b'B')),
            (380, ExtendedParameter::CarPermissionLetter(b'W')),
            (72, ExtendedParameter::SetAiPriority(102.75)),
            (377, ExtendedParameter::Operand(literal(0.625))),
            (377, ExtendedParameter::Operand(register(4))),
            (358, ExtendedParameter::Operand(literal(67.5))),
            (358, ExtendedParameter::Operand(register(3))),
            (
                363,
                ExtendedParameter::CarSetActLevel {
                    actor_reg: 2,
                    level: literal(-3.75),
                },
            ),
            (
                363,
                ExtendedParameter::CarSetActLevel {
                    actor_reg: 1,
                    level: register(6),
                },
            ),
        ],
    );
}

#[test]
fn police_factor_requires_a_live_ai_owner_before_advancing() {
    let mut memory = Memory::default();
    let mut p = program(b"police_speed_factor 0.57\ndim_flt 1", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (2, 0));
    let error = p
        .call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        matches!(error, RuntimeError::Scheduler(message) if message.contains("AI police owner unavailable"))
    );
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 0);
    assert!(runtime.fields.floats.is_none());
    p.discard_runtime_host().unwrap();
}

#[test]
fn entity_compiler_keeps_both_sides_of_a_space_only_line() {
    let mut memory = Memory::default();
    let source = b"enemy_changeanim \"Idle\",\"Run\"\r\n \r\nhuman_addweapon 0,4,2,8";
    let mut p = program(source, &mut memory);
    p.set_entity_vtable();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(
        progress,
        CompileProgress {
            accepted: 2,
            errors: 1
        }
    );
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert_eq!(
        runtime.diagnostic,
        CompileDiagnostic {
            position: b"enemy_changeanim \"Idle\",\"Run\"\r\n ".len(),
            length: 0,
        }
    );
    let [before, after] = runtime.instructions.active() else {
        panic!("expected both commands in the live instruction bank");
    };
    assert_eq!(before.opcode, 76);
    assert_eq!(
        before.parameter.as_ref().unwrap().extended_parameter(),
        Some(&ExtendedParameter::EnemyChangeAnim {
            primary: b"Idle".as_slice().into(),
            secondary: b"Run".as_slice().into(),
        }),
    );
    assert_eq!(after.opcode, 59);
    assert_eq!(
        after
            .parameter
            .as_ref()
            .unwrap()
            .quad_parameter()
            .unwrap()
            .values(),
        [Some(0), Some(4), Some(2), Some(8)]
    );
    p.discard_runtime_host().unwrap();

    for source in [
        "enemy_changeanim \"Idle\"",
        "enemy_changeanim \"Idle\",unquoted",
    ] {
        assert_extended(
            source,
            &[(
                76,
                ExtendedParameter::EnemyChangeAnim {
                    primary: b"Idle".as_slice().into(),
                    secondary: Box::default(),
                },
            )],
        );
    }
}

#[test]
fn human_changeanim_preserves_the_signed_register_and_both_name_fields() {
    for (suffix, secondary) in [
        (",\"New.I3D\"", "New.I3D"),
        ("", ""),
        (",\"\"", ""),
        (",unquoted", ""),
    ] {
        assert_extended(
            &format!("human_changeanim -2tail,\"WaLK1.i3d\"{suffix}"),
            &[(
                77,
                ExtendedParameter::HumanChangeAnim {
                    actor_reg: -2,
                    primary: b"WaLK1.i3d".as_slice().into(),
                    secondary: secondary.as_bytes().into(),
                },
            )],
        );
    }
}

#[test]
fn malformed_commands_are_rejected_without_falling_back_to_integer_words() {
    for invalid in [
        "explosion 1",
        "explosion 1,2,3",
        "person_playanim 1",
        "person_playanim 1,unquoted,3",
        "person_playanim 1,\"clip\",2,simple,1,0",
        "enemy_changeanim unquoted",
        "enemy_changeanim \"a\",\"b\",\"c\"",
        "human_changeanim 0",
        "human_changeanim 0,unquoted,\"b\"",
        "human_changeanim 0,\"a\",\"b\",\"c\"",
        "create_physicalobject 1,2,3",
        "create_physicalobject 1,2,3,4,5",
        "playsound \"tick\",1,2",
        "playsound unquoted,1,2,3",
        "playsound \"tick\",1,2,3,4,5,6",
        "detector_waitforuse 1,2,3",
        "garage_enablesteal",
        "garage_enablesteal a,b",
        "freeride_enablecar",
        "freeride_enablecar c,z",
        "setaipriority 1,2",
        "police_speed_factor flt[5",
        "camera_setfov 1,2",
        "car_setactlevel 1",
        "car_setactlevel 1,flt[3",
    ] {
        let mut memory = Memory::default();
        let mut p = program(format!("{invalid}\nend").as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.errors, progress.accepted), (1, 1), "{invalid}");
        let runtime = p.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::Ready);
        assert_eq!(runtime.instructions.active()[0].opcode, 6);
        assert_eq!(
            runtime.diagnostic,
            CompileDiagnostic {
                position: 0,
                length: invalid.len()
            }
        );
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn sound_and_animation_names_must_fit_the_original_terminated_fields() {
    for (prefix, suffix) in [
        ("playsound \"", "\",1,2,3"),
        ("person_playanim 1,\"", "\""),
        ("enemy_changeanim \"first\",\"", "\""),
        ("human_changeanim 0,\"", "\""),
        ("human_changeanim 0,\"first\",\"", "\""),
    ] {
        for len in [63, 64] {
            let source = format!("dim_flt 1\n{prefix}{}{suffix}", "x".repeat(len));
            let mut memory = Memory::default();
            let mut p = program(source.as_bytes(), &mut memory);
            let result = p.init_fresh_runtime(&mut memory);
            let runtime = p.runtime().unwrap();
            if len == 63 {
                assert_eq!(
                    result.unwrap(),
                    CompileProgress {
                        accepted: 2,
                        errors: 0
                    }
                );
            } else {
                assert!(matches!(result, Err(RuntimeError::Compile(_))));
                assert_eq!(runtime.stage, RuntimeStage::CompileInterrupted);
                assert_eq!(runtime.instructions.active().len(), 1);
                assert!(runtime.pending.is_some());
            }
            p.discard_runtime_host().unwrap();
        }
    }
}
