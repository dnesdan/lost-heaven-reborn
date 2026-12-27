//! Synthetic CProgram sources. The mission tests verify real owner effects.
use super::*;
use crate::original_program::RuntimeReferenceSlot::{Empty, Reference, Uninitialized};
use ScriptVehicleCommand::*;

fn commands(memory: &Memory) -> Vec<(u32, ScriptVehicleCommand)> {
    memory
        .events
        .iter()
        .filter_map(|&(effect, pc, ..)| {
            if let RuntimeEffect::Vehicle(command) = effect {
                Some((pc, command))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn vehicle_commands_read_the_right_banks_and_dispatch_before_advancing() {
    let source = b"commandblock 1\n\
        human_force_settocar 0,1,2\n\
        car_invisible 1,-2\n\
        car_enableus 1,0\n\
        car_lock 1,1\n\
        car_lock_all 1,0\n\
        car_setdestroymotor 1,1\n\
        car_disable_uo 1,2,-1\n\
        car_setactlevel 1,-3.75\n\
        car_setactlevel 1,flt[0]\n\
        car_setactlevel 1,flt[7]\n\
        car_setaxis 1\n\
        car_explosion 1\n\
        commandblock 0";
    let mut memory = Memory::default();
    let mut p = program(source, &mut memory);
    let human = ActorReferenceId::from_existing(21);
    let car = ActorReferenceId::from_existing(22);
    let owner = Some(human);
    p.set_owner(owner).unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (14, 0));
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Reference(human), Reference(car)].into_boxed_slice());
    fields.float_count = 1;
    fields.floats = Some(vec![4.9].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        commands(&memory),
        vec![
            (
                1,
                ForceSeat {
                    human: Some(human),
                    car: Some(car),
                    seat: 2
                }
            ),
            (2, Invisible { car, hidden: true }),
            (
                3,
                EnableUse {
                    car,
                    enabled: false
                }
            ),
            (
                4,
                Lock {
                    car,
                    owner,
                    all: false,
                    lock: true
                }
            ),
            (
                5,
                Lock {
                    car,
                    owner,
                    all: true,
                    lock: false
                }
            ),
            (6, DestroyMotor { car, enabled: true }),
            (
                7,
                SetSeatUse {
                    car,
                    seat: 2,
                    enabled: true
                }
            ),
            (8, SetLevel { car, level: -3 }),
            (9, SetLevel { car, level: 4 }),
            (10, SetLevel { car, level: 0 }),
            (11, SetAxis { car }),
            (12, Explosion { car }),
        ]
    );
    p.discard_runtime_host().unwrap();
}

#[test]
fn carlight_commands_decode_each_mode_and_stop_on_the_failing_setter() {
    use ScriptCarLight::{IndicatorsOff, Left, Light, Main, Right};
    use ScriptLightMode::{Off, On, Projected};

    let mut memory = Memory::default();
    let car = ActorReferenceId::from_existing(19);
    let mut program = program(
        b"commandblock 1\n\
        carlight_main -1,2\ncarlight_light 2,1\ncarlight_indic_l 1,1\n\
        carlight_main 0,2\ncarlight_main 0,1\ncarlight_main 0,-1\n\
        carlight_light 0,2\ncarlight_light 0,3\n\
        carlight_indic_l 0,1\ncarlight_indic_r 0,2\n\
        carlight_indic_off 0,-1\ncarlight_indic_off 0,0\n\
        carlight_main 0,1\ncommandblock 0",
        &mut memory,
    );
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (15, 0));
    let fields = &mut program.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Reference(car), Empty].into_boxed_slice());
    let lights = |command| Lights { car, command };
    memory.fail = Some(RuntimeEffect::Vehicle(lights(IndicatorsOff {
        automatic: false,
    })));
    let error = program
        .call_owned_process(1, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("required boundary interrupted"));
    assert_eq!(
        commands(&memory),
        [
            (4, lights(Main(Projected))),
            (5, lights(Main(On))),
            (6, lights(Main(Off))),
            (7, lights(Light(Projected))),
            (8, lights(Light(Off))),
            (9, lights(Left(On))),
            (10, lights(Right(Projected))),
            (11, lights(IndicatorsOff { automatic: true })),
            (12, lights(IndicatorsOff { automatic: false })),
        ]
    );
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 12);
    program.discard_runtime_host().unwrap();
}

#[test]
fn vehicle_register_guards_and_failed_effect_preserve_the_reached_pc() {
    let mut memory = Memory::default();
    let car = ActorReferenceId::from_existing(9);
    let mut p = program(
        b"commandblock 1\ncar_lock -1,1\ncar_disable_uo 1,1,0\n\
        car_setactlevel 7,flt[0]\ncar_invisible 0,1\ncar_explosion 0\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (7, 0));
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Reference(car), Empty].into_boxed_slice());
    fields.float_count = 1;
    fields.floats = None;
    let hide = Invisible { car, hidden: true };
    memory.fail = Some(RuntimeEffect::Vehicle(hide));
    let err = p
        .call_owned_process(1, &mut DispatchBudget::new(16).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{err:?}").contains("required boundary interrupted"));
    assert_eq!(commands(&memory), vec![(4, hide)]);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    p.discard_runtime_host().unwrap();
}

#[test]
fn vehicle_seat_opcodes_require_three_words() {
    for source in [
        "human_force_settocar 0,1",
        "car_disable_uo 0,1",
        "car_disable_uo 0,1,2,3",
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{source}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn getcardamage_and_car_muststeal_require_exactly_two_words() {
    for source in [
        "getcardamage 0",
        "getcardamage 0,1,2",
        "showcardamage 1",
        "showcardamage 1,0,2",
        "car_switchshowenergy 1",
        "car_switchshowenergy 1,2,3",
        "car_muststeal 1",
        "car_muststeal 1,0,2",
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{source}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn getcardamage_guards_destination_then_zeroes_before_actor_lookup() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngetcardamage 0,-1\ngetcardamage 0,3\n\
          getcardamage 1,0\ngetcardamage -1,1\ngetcardamage 2,2\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (7, 0));
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 3;
    fields.actors = Some(
        vec![
            Uninitialized,
            Empty,
            Reference(ActorReferenceId::from_existing(1)),
        ]
        .into_boxed_slice(),
    );
    fields.float_count = 3;
    fields.floats = Some(vec![4.0, 5.0, 6.0].into_boxed_slice());
    // This backend deliberately has no live vehicle. The zero reaches the
    // destination before that failure, and both invalid destinations skipped
    // even the uninitialized source.
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(16).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("UnsupportedWorldBackend"));
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 5);
    assert_eq!(fields.floats.as_deref().unwrap(), &[0.0, 0.0, 0.0]);
    p.discard_runtime_host().unwrap();
}

#[test]
fn vehicle_queries_and_steal_report_only_reached_unavailable_banks() {
    for (source, bank, float, diagnostic) in [
        (
            "getcardamage 0,0",
            None,
            false,
            "float register unavailable",
        ),
        ("getcardamage 0,0", None, true, "actor register unavailable"),
        (
            "getcardamage 0,0",
            Some(Uninitialized),
            true,
            "actor register uninitialized",
        ),
        (
            "car_muststeal 0,1",
            None,
            true,
            "actor register unavailable",
        ),
        (
            "car_muststeal 0,1",
            Some(Uninitialized),
            true,
            "actor register uninitialized",
        ),
        (
            "showcardamage 0,-1",
            None,
            false,
            "actor register unavailable",
        ),
        (
            "car_switchshowenergy 0,2",
            Some(Uninitialized),
            false,
            "actor register uninitialized",
        ),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors = bank.map(|slot| vec![slot].into_boxed_slice());
        fields.float_count = 1;
        fields.floats = float.then(|| vec![9.0].into_boxed_slice());
        let error = p
            .call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
            .unwrap_err();
        assert!(
            format!("{error:?}").contains(diagnostic),
            "{source}: {error:?}"
        );
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(fields.program_counter(), 0);
        if let Some(bank) = &fields.floats {
            assert_eq!(bank[0], if source.starts_with("get") { 0.0 } else { 9.0 });
        }
        assert!(commands(&memory).is_empty());
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn car_muststeal_dispatches_nonzero_and_zero_to_the_live_actor_before_advance() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ncar_muststeal -1,1\ncar_muststeal 2,1\ncar_muststeal 0,1\n\
          car_muststeal 1,-2\ncar_muststeal 1,0\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (7, 0));
    let car = ActorReferenceId::from_existing(17);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 2;
    fields.actors = Some(vec![Empty, Reference(car)].into_boxed_slice());
    let clear = MustSteal {
        car,
        enabled: false,
    };
    memory.fail = Some(RuntimeEffect::Vehicle(clear));
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(16).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("required boundary interrupted"));
    assert_eq!(
        commands(&memory),
        [(4, MustSteal { car, enabled: true }), (5, clear)]
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
    p.discard_runtime_host().unwrap();
}

#[test]
fn car_display_opcodes_preserve_signed_selectors_and_the_interrupted_pc() {
    let car = ActorReferenceId::from_existing(17);
    let effects = [
        (5, ShowDamage { car, show: true }),
        (
            6,
            SwitchShowEnergy {
                car,
                selector: -65534,
            },
        ),
        (7, ShowDamage { car, show: false }),
        (8, SwitchShowEnergy { car, selector: 2 }),
    ];
    for (index, &(pc, effect)) in effects.iter().enumerate() {
        let mut memory = Memory::default();
        let mut p = program(
            b"commandblock 1\nshowcardamage -1,1\ncar_switchshowenergy 2,1\n\
              showcardamage 0,1\ncar_switchshowenergy 0,3\nshowcardamage 1,-256\n\
              car_switchshowenergy 1,-65534\nshowcardamage 1,0\ncar_switchshowenergy 1,2\n\
              commandblock 0",
            &mut memory,
        );
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (10, 0));
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors = Some(vec![Empty, Reference(car)].into_boxed_slice());
        memory.fail = Some(RuntimeEffect::Vehicle(effect));
        let error = p
            .call_owned_process(1, &mut DispatchBudget::new(16).unwrap(), &mut memory)
            .unwrap_err();
        assert!(format!("{error:?}").contains("required boundary interrupted"));
        assert_eq!(commands(&memory), &effects[..=index]);
        assert_eq!(p.runtime().unwrap().fields.program_counter(), pc);
        p.discard_runtime_host().unwrap();
    }
}
