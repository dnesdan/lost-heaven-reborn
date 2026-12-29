use super::*;
use crate::frame_lookup::{FrameLifetime, ModelFrameLookup};
use crate::human_actor::{HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties};
use crate::original_program::{ProgramAllocation, ProgramBuffer, ProgramVtable};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};
#[test]
fn entity_program_host_disposal_preserves_source_until_actual_destructor() {
    struct Storage;
    impl crate::original_program::RuntimeBackend for Storage {
        fn effect(
            &mut self,
            _: crate::original_program::RuntimeView<'_>,
            _: crate::original_program::RuntimeEffect,
            _: Option<&crate::program_parameters::ScalarParameter>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    let mut world = world();
    let mut heap = Heap::default();
    let actor = world.create_actor(27, &mut heap).unwrap().unwrap();
    let index = world.index(actor).unwrap();
    let program = world.actors[index]
        .entity
        .as_mut()
        .unwrap()
        .program
        .as_mut()
        .unwrap();
    program
        .set_source_code(Some(b"dim_frm 2"), &mut heap)
        .unwrap();
    program.init_fresh_runtime(&mut Storage).unwrap();
    let allocations = heap.allocations.clone();
    assert!(world.program_disposal_pending());
    let reports = world.discard_embedded_program_runtimes_host().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].actor, actor);
    assert_eq!(reports[0].kind, ActorProgramKind::Entity);
    assert_eq!(reports[0].resources.scalar_allocations, 1);
    assert!(!world.program_disposal_pending());
    assert_eq!(heap.allocations, allocations);
    let program = world.entity(actor).unwrap().program().unwrap();
    assert!(program.runtime().is_none());
    assert_eq!(
        program.source().unwrap().c_bytes(),
        Some(b"dim_frm 2".as_slice())
    );
    assert!(world
        .discard_embedded_program_runtimes_host()
        .unwrap()
        .is_empty());
    let mut frames = Frames::new(heap.log.clone());
    world
        .delete_entity(actor, 1, &mut frames, &mut heap)
        .unwrap();
    assert!(heap.allocations.is_empty());
}
fn base() -> BaseActorSeed {
    BaseActorSeed {
        word_0e: 3,
        actor_id: 4,
        state_1c: 5,
        bytes_21_5f: [6; 63],
        bytes_64_65: [7; 2],
        byte_67: 8,
        release_frame: 0,
        bytes_6d_6f: [9; 3],
    }
}
fn human() -> HumanSeed {
    HumanSeed {
        allocator_tag: 0x3c,
        animation_machine: HumanAnimationMachineSeed {
            untouched_word: 0xa5a5a5a5,
        },
        previous_animation_code: 0x11111111,
        requested_animation_code: 0x22222222,
        human_type_mask: 0xa5a5a5a5,
        current_properties: HumanProperties::from_record([0xa5; 64]),
        target_e: None,
        target_n: None,
        base_frame: None,
        auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
            untouched_word: 0xa5a5a5a5,
            padding: [0xa5; 3],
            untouched_tail: [0xa5; 16],
        }),
    }
}
fn program() -> ProgramSeed {
    ProgramSeed {
        address_high_byte: 0xff,
        padding_0d: [0xa5; 3],
        words_1c_2c: [0xa5a5a5a5; 5],
        padding_31: [0xa5; 3],
        word_40: 0xa5a5a5a5,
        bytes_64: [0xa5; 4],
    }
}
fn entity() -> EntitySeed {
    EntitySeed {
        human: human(),
        program: program(),
        allocator_tag_a: 0x12,
        allocator_tag_b: 0x9a,
        untouched_word: 0xa5a5a5a5,
        untouched_padding: [0xa5; 3],
    }
}
fn car_seed() -> CarSeed {
    CarSeed {
        allocator_fill: 0xa5,
        constructor_allocator_tag: 0x12,
        vehicle_allocator_tag: 0x9a,
    }
}
fn world() -> ActorWorld {
    let b = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    ActorWorld::new(0, 0, b, b, b).unwrap()
}
#[derive(Default)]
struct Heap {
    next: u32,
    log: Rc<RefCell<Vec<String>>>,
    null: bool,
    fail_source_free: bool,
    fail_human: Option<HumanResourceSlot>,
    allocations: BTreeSet<u64>,
}
impl ActorAllocationBackend for Heap {
    fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        panic!("derived allocation must not use base extent")
    }
    fn allocate_player(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, PlayerSeed)>, String> {
        assert_eq!(bytes, 0xb00);
        self.log.borrow_mut().push("allocate-player".into());
        if self.null {
            return Ok(None);
        }
        self.next += 1;
        Ok(Some((
            self.next,
            base(),
            PlayerSeed {
                human: human(),
                allocator_tag: 0xd7,
            },
        )))
    }
    fn allocate_entity(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, EntitySeed)>, String> {
        assert_eq!(bytes, 0x128c);
        self.log.borrow_mut().push("allocate-entity".into());
        if self.null {
            return Ok(None);
        }
        self.next += 1;
        Ok(Some((self.next, base(), entity())))
    }
    fn allocate_car(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, CarSeed)>, String> {
        assert_eq!(bytes, 0x221c);
        self.log.borrow_mut().push("allocate-car".into());
        if self.null {
            return Ok(None);
        }
        self.next += 1;
        Ok(Some((self.next, base(), car_seed())))
    }
}
impl ActorCollectionBackend for Heap {
    fn allocate_collection(
        &mut self,
        _: &ActorWorld,
        _: ActorSource,
        _: u32,
    ) -> Result<ActorStorageId, String> {
        Err("unexpected source growth".into())
    }
    fn free_collection(
        &mut self,
        _: &ActorWorld,
        _: ActorSource,
        _: Option<ActorStorageId>,
    ) -> Result<(), String> {
        panic!("preallocated sources")
    }
}
impl ActorDeallocationBackend for Heap {
    fn free_human_collection(
        &mut self,
        w: &ActorWorld,
        a: ActorReferenceId,
        slot: HumanResourceSlot,
    ) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("human:{slot:?}:{:?}", w.state(a).unwrap().vtable));
        if self.fail_human == Some(slot) {
            Err("human free unavailable".into())
        } else {
            Ok(())
        }
    }
    fn free_entity_collection(
        &mut self,
        w: &ActorWorld,
        a: ActorReferenceId,
        slot: EntityResourceSlot,
    ) -> Result<(), String> {
        assert_eq!(
            w.entity(a).unwrap().program().unwrap().vtable(),
            ProgramVtable::Entity
        );
        self.log.borrow_mut().push(format!("entity:{slot:?}"));
        Ok(())
    }
    fn free_actor(&mut self, w: &ActorWorld, id: u32) -> Result<(), String> {
        assert_eq!(w.actor_count, 0);
        assert!(w.source(ActorSource::Static).is_empty());
        self.log.borrow_mut().push(format!("actor:{id}"));
        Ok(())
    }
}
impl ProgramBackend for Heap {
    fn allocate(
        &mut self,
        _: &CProgram,
        b: ProgramBuffer,
        _: u32,
    ) -> Result<ProgramAllocation, String> {
        self.next += 1;
        let id = self.next as u64;
        self.allocations.insert(id);
        self.log
            .borrow_mut()
            .push(format!("allocate-program:{b:?}"));
        Ok(ProgramAllocation(id))
    }
    fn free(
        &mut self,
        p: &CProgram,
        b: ProgramBuffer,
        a: Option<ProgramAllocation>,
    ) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("program:{b:?}:{:?}", p.vtable()));
        if self.fail_source_free && b == ProgramBuffer::Source && a.is_some() {
            return Err("source free unavailable".into());
        }
        if let Some(a) = a {
            assert!(self.allocations.remove(&a.0));
        }
        Ok(())
    }
}
struct Frames {
    leases: Vec<FrameLifetime>,
    actor: Option<ActorReferenceId>,
    log: Rc<RefCell<Vec<String>>>,
    model: bool,
    e_calls: usize,
    n_calls: usize,
    mutate: bool,
}
impl Frames {
    fn new(log: Rc<RefCell<Vec<String>>>) -> Self {
        Self {
            leases: (10..20).map(FrameLifetime::for_existing).collect(),
            actor: None,
            log,
            model: true,
            e_calls: 0,
            n_calls: 0,
            mutate: false,
        }
    }
    fn r(&self, index: usize) -> FrameReferenceId {
        self.leases[index].reference()
    }
}
impl ActorFrameBackend for Frames {
    fn frame_is_model(&mut self, _: &mut ActorWorld, f: FrameReferenceId) -> Result<bool, String> {
        self.log.borrow_mut().push(format!("type:{}", f.identity()));
        Ok(self.model)
    }
    fn stop_model_animation(
        &mut self,
        _: &mut ActorWorld,
        f: FrameReferenceId,
        i: u32,
    ) -> Result<(), String> {
        assert_eq!(i, 0);
        self.log.borrow_mut().push(format!("stop:{}", f.identity()));
        Ok(())
    }
    fn actor_data(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        self.log.borrow_mut().push("data".into());
        Ok(FrameActorData::Null)
    }
    fn clear_actor_data(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
        self.log.borrow_mut().push("clear".into());
        Ok(())
    }
    fn find_child(
        &mut self,
        w: &mut ActorWorld,
        f: FrameReferenceId,
        name: &[u8],
        flags: u32,
    ) -> Result<Option<FrameReferenceId>, String> {
        self.log.borrow_mut().push(format!(
            "find:{}:{}:{flags:x}",
            f.identity(),
            String::from_utf8_lossy(name)
        ));
        let a = self.actor.unwrap();
        if name == b"targetE" {
            self.e_calls += 1;
            if self.mutate {
                *w.actor_frame_mut(a).unwrap() =
                    Some(self.r(if self.e_calls == 1 { 1 } else { 2 }));
            }
            Ok(Some(self.r(if self.e_calls == 1 { 4 } else { 6 })))
        } else if name == b"targetN" {
            self.n_calls += 1;
            Ok(Some(self.r(if self.n_calls == 1 { 5 } else { 7 })))
        } else {
            assert_eq!(flags, 0xffff);
            Ok(Some(self.r(9)))
        }
    }
    fn set_child_enabled(
        &mut self,
        w: &mut ActorWorld,
        f: FrameReferenceId,
        e: u32,
    ) -> Result<(), String> {
        assert_eq!(e, 0);
        self.log
            .borrow_mut()
            .push(format!("disable:{}", f.identity()));
        if self.mutate && f == self.r(6) {
            let a = self.actor.unwrap();
            let i = w.index(a).unwrap();
            w.actors[i].human.as_mut().unwrap().target_n = Some(self.r(8));
            *w.actor_frame_mut(a).unwrap() = Some(self.r(3));
        }
        Ok(())
    }
    fn release_frame(&mut self, _: &mut ActorWorld, f: FrameReferenceId) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("release-frame:{}", f.identity()));
        Ok(())
    }
}
#[test]
fn actor_dead_round_trips_via_setter() {
    // GAME 0x47afc0 C_human::GetDead read; stale actors propagate.
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    assert_eq!(w.actor_dead(actor), Ok(false));
    w.set_actor_dead(actor, true).unwrap();
    assert_eq!(w.actor_dead(actor), Ok(true));
    w.set_actor_dead(actor, false).unwrap();
    assert_eq!(w.actor_dead(actor), Ok(false));
}
#[test]
fn set_act_state_applies_guards_none_and_identity() {
    // Working-name guard of C_actor::SetActState (mafia-re 113b5b6
    // game/actors/C_actor.cpp:1357-1364, inlined early-return, no RVA).
    // ACTSTATE_INACTIVE is 1 per game/actors/C_actor.h:62.
    assert!(!set_act_state_applies(ACTSTATE_NONE, ACTSTATE_ACTIVE));
    assert!(!set_act_state_applies(ACTSTATE_ACTIVE, ACTSTATE_ACTIVE));
    assert!(set_act_state_applies(ACTSTATE_ACTIVE, 1));
    assert!(set_act_state_applies(1, ACTSTATE_ACTIVE));
    assert!(!set_act_state_applies(ACTSTATE_NONE, ACTSTATE_NONE));
}
#[test]
fn set_actor_act_state_raises_the_game_flag_only_when_it_stores() {
    // GAME 0x406da0: NONE (2) and the same state return before the game
    // flag; a store raises C_game +0x10c first. Without the game's flag
    // a store that would run refuses with no effect.
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    w.base_state_mut_for_test(actor).state_1c = ACTSTATE_ACTIVE;
    let mut changed = false;
    assert_eq!(
        w.set_actor_act_state(actor, ACTSTATE_ACTIVE, Some(&mut changed)),
        Ok(false)
    );
    assert!(!changed);
    // The guard needs no flag.
    assert_eq!(
        w.set_actor_act_state(actor, ACTSTATE_ACTIVE, None),
        Ok(false)
    );
    assert!(matches!(
        w.set_actor_act_state(actor, 1, None),
        Err(ActorWorldError::Effect {
            stage: "SetActState",
            ..
        })
    ));
    assert_eq!(w.actor_act_state_word(actor), Ok(ACTSTATE_ACTIVE));
    assert_eq!(
        w.set_actor_act_state(actor, 1, Some(&mut changed)),
        Ok(true)
    );
    assert!(changed);
    assert_eq!(w.actor_act_state_word(actor), Ok(1));
    // Entering NONE is an ordinary store (the detector commands push 2).
    let mut changed = false;
    assert_eq!(
        w.set_actor_act_state(actor, ACTSTATE_NONE, Some(&mut changed)),
        Ok(true)
    );
    assert!(changed);
    assert_eq!(w.actor_act_state_word(actor), Ok(ACTSTATE_NONE));
    // NONE is sticky: no store, no flag, any requested state.
    let mut changed = false;
    for state in [ACTSTATE_ACTIVE, 1, ACTSTATE_NONE, 7] {
        assert_eq!(
            w.set_actor_act_state(actor, state, Some(&mut changed)),
            Ok(false)
        );
    }
    assert!(!changed);
    assert_eq!(w.actor_act_state_word(actor), Ok(ACTSTATE_NONE));
}
#[test]
fn world_pos_select_prefers_staged_frame() {
    // Working-name select of C_actor::GetWorldPos (mafia-re 113b5b6
    // game/actors/C_actor.cpp:1682-1688, inlined frame gate, no new RVA).
    assert_eq!(
        world_pos_select(Some([1.0, 2.0, 3.0]), [4.0, 5.0, 6.0]),
        [1.0, 2.0, 3.0]
    );
    assert_eq!(world_pos_select(None, [4.0, 5.0, 6.0]), [4.0, 5.0, 6.0]);
}
#[test]
fn game_init_unknown65_working_name_selects_plain_actor() {
    // Working-name select of C_actor::GameInit (mafia-re 113b5b6
    // game/actors/C_actor.cpp:998, inlined assignment, no RVA claimed):
    // the latch is set only for the plain ACTOR_ACTOR type (1 per
    // game/actors/C_actor.h:18).
    assert!(game_init_unknown65_select(1));
    assert!(!game_init_unknown65_select(2));
    assert!(!game_init_unknown65_select(0));
    assert!(!game_init_unknown65_select(u32::MAX));
}
#[test]
fn game_init_frame_actor_working_name_selects_free_slot() {
    // Working-name select of C_actor::GameInit (mafia-re 113b5b6
    // game/actors/C_actor.cpp:1007-1012, inlined branch, no RVA
    // claimed): the latch is set unless the frame slot is present and
    // set.
    assert!(game_init_frame_actor_select(false));
    assert!(!game_init_frame_actor_select(true));
}
#[test]
fn game_done_frame_actor_working_name_gates_release() {
    // Working-name release gate of C_actor::GameDone (mafia-re 113b5b6
    // game/actors/C_actor.cpp:1082-1089, inlined gate, no RVA claimed):
    // the pointer is taken back only with the latch and a present set
    // slot.
    assert!(game_done_frame_actor_release_gate(true, true));
    assert!(!game_done_frame_actor_release_gate(true, false));
    assert!(!game_done_frame_actor_release_gate(false, true));
    assert!(!game_done_frame_actor_release_gate(false, false));
}
#[test]
fn actor_subtype_projects_typed_word() {
    // Working-name world projection of C_actor::GetSubtype (mafia-re
    // 113b5b6 game/actors/C_actor.h:393-397, rides base entry, no new RVA).
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    let expected = w.state(actor).unwrap().subtype();
    assert_eq!(w.actor_subtype(actor), Ok(expected));
}
#[test]
fn actor_type_word_projects_typed_word() {
    // Working-name world projection of C_actor::GetType (mafia-re 113b5b6
    // game/actors/C_actor.h:296-299, inline folded copy, no RVA).
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    let expected = w.state(actor).unwrap().actor_type();
    assert_eq!(w.actor_type_word(actor), Ok(expected));
}
#[test]
fn actor_act_state_word_round_trips_via_setter() {
    // Working-name world projection of C_actor::GetActState (mafia-re
    // 113b5b6 game/actors/C_actor.h:283-286, inline read, no RVA).
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    let mut changed = false;
    w.set_actor_act_state(actor, 1, Some(&mut changed)).unwrap();
    assert_eq!(w.actor_act_state_word(actor), Ok(1));
    w.set_actor_act_state(actor, ACTSTATE_ACTIVE, Some(&mut changed))
        .unwrap();
    assert_eq!(w.actor_act_state_word(actor), Ok(ACTSTATE_ACTIVE));
}
#[test]
fn actor_act_flags_word_projects_staged_word() {
    // Working-name world projection of C_actor::GetActFlags (mafia-re
    // 113b5b6 game/actors/C_actor.h:447-450, folded copy, no new RVA).
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    let expected = w.state(actor).unwrap().act_flags();
    assert_eq!(w.actor_act_flags_word(actor), Ok(expected));
}
#[test]
fn actor_alive_projects_liveness_word() {
    // Working-name world projection of C_actor::GetAlive (mafia-re 113b5b6
    // game/actors/C_actor.h:427-430, rides base entry, no new RVA).
    let mut w = world();
    let mut heap = Heap::default();
    let actor = w.create_actor(27, &mut heap).unwrap().unwrap();
    let expected = w.state(actor).unwrap().alive();
    assert_eq!(w.actor_alive(actor), Ok(expected));
}
#[test]
fn record_key_is_always_minus_one() {
    // GAME 0x404f30 C_actor::RecordKey always returns -1 (mafia-re
    // 113b5b6 game/actors/C_actor.cpp:670-674, C_actor.h:166).
    let state = BaseActorState::construct(base());
    assert_eq!(state.record_key(0), -1);
    assert_eq!(state.record_key(12345), -1);
}
#[test]
fn human_car_latches_seat_owner_and_gates_non_humans() {
    // GAME 0x47b7b0 C_human::GetCar: ENTITY/PLAYER latch read; a
    // non-human resolves to None without a dest write (VM-owned null
    // branch). The three-conjunct nulling gate stays in the VM.
    let mut w = world();
    let mut heap = Heap::default();
    w.configure_car_resources(0x1234).unwrap();
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    let pedestrian = w.create_actor(27, &mut heap).unwrap().unwrap();
    assert_eq!(w.human_car(car), Ok(None));
    assert_eq!(w.human_car(pedestrian), Ok(Some(None)));
    w.set_human_car(pedestrian, Some(car)).unwrap();
    assert_eq!(w.human_car(pedestrian), Ok(Some(Some(car))));
    w.set_human_car(pedestrian, None).unwrap();
    assert_eq!(w.human_car(pedestrian), Ok(Some(None)));
}
#[test]
fn human_property_reads_max_bank_and_writes_current_bank() {
    // HUMAN_GETPROPERTY/SETPROPERTY: LHR `properties` is the native
    // max_properties and `current_properties` the native properties.
    let mut w = world();
    let mut heap = Heap::default();
    w.configure_car_resources(0x1234).unwrap();
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    let pedestrian = w.create_actor(27, &mut heap).unwrap().unwrap();
    assert_eq!(w.human_property(car, 1), Ok(None));
    let before = w.human_property(pedestrian, 1).unwrap().unwrap();
    // The constructor's maximum energy is 100.0 (0x42c80000).
    assert_eq!(before.max, 100.0);
    assert_eq!(before.wingman, -1);
    assert!(!before.game_player);
    w.set_human_property(pedestrian, 1, 30.0).unwrap();
    let after = w.human_property(pedestrian, 1).unwrap().unwrap();
    assert_eq!(
        (after.current, after.max, after.energy),
        (30.0, 100.0, 30.0)
    );
    assert_eq!(
        w.set_human_property(car, 1, 30.0),
        Err(ActorWorldError::NotHuman)
    );
}
#[test]
fn car_speed_none_for_non_car_and_zero_latch_for_fresh_car() {
    // GAME 0x47b0f0 C_Vehicle::GetSpeed: non-car resolves to None
    // (caller leaves the float bank untouched); fresh cars latch 0.0.
    let mut w = world();
    let mut heap = Heap::default();
    w.configure_car_resources(0x1234).unwrap();
    let pedestrian = w.create_actor(27, &mut heap).unwrap().unwrap();
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    assert_eq!(w.car_speed(pedestrian), Ok(None));
    assert_eq!(w.car_speed(car), Ok(Some(0.0)));
}
#[test]
fn is_car_usable_gates_non_cars_and_rejects_an_unpowered_car() {
    let mut w = world();
    let mut heap = Heap::default();
    w.configure_car_resources(0x1234).unwrap();
    let pedestrian = w.create_actor(27, &mut heap).unwrap().unwrap();
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    assert_eq!(w.is_car_usable(pedestrian), Ok(None));
    w.car_mut(car).unwrap().set_test_motor_energy(0.0);
    assert_eq!(w.is_car_usable(car), Ok(Some(false)));
}
#[test]
fn set_car_break_motor_false_for_pedestrian_true_for_car() {
    // GAME 0x47b3e0 C_car::SetBreakMotor: non-car stores nothing.
    let mut w = world();
    let mut heap = Heap::default();
    w.configure_car_resources(0x1234).unwrap();
    let pedestrian = w.create_actor(27, &mut heap).unwrap().unwrap();
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    assert_eq!(w.set_car_break_motor(pedestrian, true), Ok(false));
    assert_eq!(w.set_car_break_motor(car, true), Ok(true));
}
#[test]
fn player_controls_lock_accepts_release_cycle() {
    // GAME 0x595f00 STUB C_player::LockControls: game-player latch.
    let mut w = world();
    let mut heap = Heap::default();
    let _player = w.create_actor(2, &mut heap).unwrap().unwrap();
    assert!(w.set_player_controls_locked(true).is_ok());
    assert!(w.set_player_controls_locked(false).is_ok());
}
#[test]
fn human_player_entity_factories_own_real_derived_defaults_and_separate_program() {
    let mut w = world();
    let mut heap = Heap::default();
    let player = w.create_actor(2, &mut heap).unwrap().unwrap();
    let entity = w.create_actor(27, &mut heap).unwrap().unwrap();
    assert_eq!(
        (
            w.state(player).unwrap().vtable,
            w.state(player).unwrap().word_10,
            w.state(player).unwrap().word_14
        ),
        (ActorVtable::Player, 2, 2)
    );
    assert_eq!(w.player(player).unwrap().constructor_words(), &[0, 200]);
    assert_eq!(w.player(player).unwrap().allocator_tag(), 0xd7);
    assert_eq!(w.human(player).unwrap().voice_index(), 3);
    assert_eq!(w.human(player).unwrap().human_type_mask(), 0xa5a5a5a5);
    let bits = w.human(player).unwrap().properties().component_bits();
    assert_eq!(&bits[2..6], &[0x42200000; 4]);
    assert_eq!(bits[1], 0x43480000);
    assert_eq!(bits[10], 0x3f800000);
    assert_eq!(
        w.human(player).unwrap().current_properties().record(),
        &[0xa5; 64]
    );
    assert_eq!(w.state(entity).unwrap().vtable, ActorVtable::Entity);
    let e = w.entity(entity).unwrap();
    assert_eq!(e.program().unwrap().vtable(), ProgramVtable::Entity);
    assert_eq!(e.program().unwrap().owner(), None);
    assert_eq!(
        e.program().unwrap().seed().address_high_byte,
        ((entity.identity() + 0xa9c) >> 24) as u8
    );
    assert_eq!(e.untouched_word(), 0xa5a5a5a5);
    assert_eq!(e.untouched_padding(), &[0xa5; 3]);
    assert_eq!(e.constructor_words(), &[0; 8]);
    assert_eq!(e.allocator_tag(EntityResourceSlot::CharacterLogs), 0x12);
    assert_eq!(e.allocator_tag(EntityResourceSlot::SecondUnsigned), 0x12);
    assert_eq!(e.allocator_tag(EntityResourceSlot::ThirdUnsigned), 0x9a);
    assert_eq!(e.allocator_tag(EntityResourceSlot::Last), 0x9a);
    assert_eq!(w.source(ActorSource::Static), &[Some(player), Some(entity)]);
    assert!(w.source(ActorSource::Primary).is_empty());
    let mut empty = world();
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(2, &mut null).unwrap(), None);
    assert_eq!(empty.create_actor(27, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 0);
}
#[test]
fn human_init_repeats_lookups_and_rereads_saved_targets_after_callbacks() {
    let mut w = world();
    let mut heap = Heap::default();
    let a = w.create_actor(2, &mut heap).unwrap().unwrap();
    let mut frames = Frames::new(heap.log.clone());
    frames.actor = Some(a);
    frames.mutate = true;
    let root = frames.r(0);
    assert!(w.init(a, Some(root), &mut frames).unwrap());
    assert_eq!(w.human(a).unwrap().human_type_mask(), 1);
    assert_eq!(w.human(a).unwrap().target_e(), Some(frames.r(6)));
    assert_eq!(w.human(a).unwrap().target_n(), Some(frames.r(8)));
    assert_eq!(w.human(a).unwrap().base_frame(), Some(frames.r(9)));
    let log = heap.log.borrow();
    let actual: Vec<_> = log
        .iter()
        .filter(|s| s.starts_with("find:") || s.starts_with("disable:"))
        .cloned()
        .collect();
    assert_eq!(
        actual,
        [
            "find:10:targetE:40",
            "disable:14",
            "find:11:targetN:40",
            "disable:15",
            "find:11:targetE:40",
            "find:12:targetN:40",
            "disable:16",
            "disable:18",
            "find:13:base:ffff"
        ]
    );
}
#[test]
fn entity_process_state_round_trips_through_the_authoritative_owner() {
    let mut w = world();
    let mut heap = Heap::default();
    let entity = w.create_actor(27, &mut heap).unwrap().unwrap();
    assert_eq!(
        w.entity_process_state(entity).unwrap(),
        EntityProcessState::default()
    );
    let state = EntityProcessState {
        process_flags: 0x8100,
        visibility_bits: 3,
        shut_up: 7,
    };
    w.store_entity_process_state(entity, &state).unwrap();
    assert_eq!(w.entity_process_state(entity).unwrap(), state);
    assert_eq!(w.inspect_entity(entity).unwrap().process_state(), state);
    let player = w.create_actor(2, &mut heap).unwrap().unwrap();
    assert_eq!(
        w.entity_process_state(player),
        Err(ActorWorldError::NotEntity)
    );
    assert_eq!(
        w.store_entity_process_state(player, &state),
        Err(ActorWorldError::NotEntity)
    );
    assert_eq!(
        w.entity_process_state(ActorReferenceId::from_existing(999)),
        Err(ActorWorldError::StaleActor(
            ActorReferenceId::from_existing(999)
        ))
    );
}
#[test]
fn act_state_and_weapon_write_through_authoritative_owners() {
    let mut w = world();
    w.configure_car_resources(0x1234).unwrap();
    let mut heap = Heap::default();
    let entity = w.create_actor(27, &mut heap).unwrap().unwrap();
    let mut changed = false;
    w.set_actor_act_state(entity, 1, Some(&mut changed))
        .unwrap();
    assert_eq!(w.state(entity).unwrap().state_1c, 1);
    assert!(changed);
    use crate::inventory_system::{GameItem, ItemDef, ITEMF_WEAPON};
    let defs = [ItemDef {
        flags: ITEMF_WEAPON,
        ..ItemDef::default()
    }; 11];
    let inventory = w
        .script_inventory_owner(entity)
        .unwrap()
        .unwrap()
        .inventory_mut();
    assert!(inventory
        .system_mut()
        .insert(&mut GameItem::new(9, 7, 100), false, &defs));
    assert!(inventory
        .system_mut()
        .insert(&mut GameItem::new(10, 1, 2), false, &defs));
    let inventory = w.human(entity).unwrap().inventory();
    assert_eq!(inventory.right_hand().representation_bits(), [9, 7, 100, 0]);
    assert_eq!(inventory.pockets()[0], GameItem::new(10, 1, 2));
    assert!(inventory.items().is_empty());
    let player = w.create_actor(2, &mut heap).unwrap().unwrap();
    let inventory = w
        .script_inventory_owner(player)
        .unwrap()
        .unwrap()
        .inventory_mut();
    assert!(inventory
        .system_mut()
        .insert(&mut GameItem::new(5, 0, 0), false, &defs));
    assert_eq!(w.human(player).unwrap().inventory().right_hand().id, 5);
    assert_eq!(w.human(entity).unwrap().inventory().right_hand().id, 9);
    let car = w.create_actor(4, &mut heap).unwrap().unwrap();
    assert!(w.script_inventory_owner(car).unwrap().is_none());
    let stale = ActorReferenceId::from_existing(entity.identity());
    assert!(matches!(
        w.script_inventory_owner(stale),
        Err(ActorWorldError::StaleActor(id)) if id == stale
    ));
    assert_eq!(
        w.entity_process_state(ActorReferenceId::from_existing(999)),
        Err(ActorWorldError::StaleActor(
            ActorReferenceId::from_existing(999)
        ))
    );
}
#[test]
fn entity_owner_link_precedes_rejected_init_and_player_false_init_releases_derived_storage() {
    let mut w = world();
    let mut heap = Heap::default();
    let a = w.create_actor(27, &mut heap).unwrap().unwrap();
    let mut frames = Frames::new(heap.log.clone());
    frames.actor = Some(a);
    frames.model = false;
    assert!(!w.init(a, Some(frames.r(0)), &mut frames).unwrap());
    assert_eq!(w.entity(a).unwrap().program().unwrap().owner(), Some(a));
    assert_eq!(w.human(a).unwrap().human_type_mask(), 0xa5a5a5a5);
    assert_eq!(w.state(a).unwrap().frame, None);
    w.delete_entity(a, 1, &mut frames, &mut heap).unwrap();
    assert_eq!(w.actor_count, 0);
    let mut w = world();
    let a = w.create_actor(2, &mut heap).unwrap().unwrap();
    frames.actor = Some(a);
    assert!(!w.init(a, None, &mut frames).unwrap());
    assert_eq!(w.release_player(a, &mut frames, &mut heap).unwrap(), 0);
    assert_eq!(w.inspect(a).unwrap().0, ActorPhase::Dead);
    let log = heap.log.borrow();
    assert!(log.iter().any(|e| e == "human:Player:Player"));
}
fn payload(code: &[u8], short_human: bool) -> Vec<u8> {
    let mut p = vec![6];
    p.extend(7u32.to_le_bytes());
    p.extend(9u32.to_le_bytes());
    if !short_human {
        p.extend([0xff; 64]);
    }
    p.push(0xfe);
    p.push(1);
    p.extend(0u32.to_le_bytes());
    p.extend((code.len() as u32).to_le_bytes());
    p.extend(code);
    p
}
#[test]
fn entity_same_reader_supports_bounded_human_skips_and_real_program_lifetime() {
    for short in [false, true] {
        let mut w = world();
        let mut heap = Heap::default();
        let a = w.create_actor(27, &mut heap).unwrap().unwrap();
        let mut frames = Frames::new(heap.log.clone());
        frames.actor = Some(a);
        assert!(!w.init(a, None, &mut frames).unwrap());
        let data = payload(b"End;", short);
        let mut reader = ActorDataReader::new(&data);
        let arena = crate::model_loading::ModelArena::default();
        let lookup = ModelFrameLookup::borrow(&arena, true);
        w.load_entity_data(a, &mut reader, &[], None, &lookup, &mut heap)
            .unwrap();
        assert_eq!(reader.position(), data.len());
        assert_eq!(w.human(a).unwrap().human_type_mask(), 7);
        assert_eq!(w.human(a).unwrap().voice_index(), 9);
        assert_eq!(
            w.entity(a)
                .unwrap()
                .program()
                .unwrap()
                .source()
                .unwrap()
                .c_bytes(),
            Some(b"End;".as_slice())
        );
        if !short {
            assert_eq!(w.human(a).unwrap().properties().record(), &[0xff; 64]);
        }
        let log_start = heap.log.borrow().len();
        w.release_entity(a, &mut frames, &mut heap).unwrap();
        assert!(heap.allocations.is_empty());
        let log = heap.log.borrow();
        let tail = &log[log_start..];
        assert_eq!(
            &tail[..7],
            [
                "entity:Last",
                "entity:Auxiliary",
                "entity:ThirdUnsigned",
                "entity:SecondUnsigned",
                "entity:FirstUnsigned",
                "entity:SubstateLocks",
                "entity:CharacterLogs"
            ]
        );
        let program = tail
            .iter()
            .position(|s| s == "program:Source:Base")
            .unwrap();
        let human = tail
            .iter()
            .position(|s| s == "human:LastAuxiliary:Human")
            .unwrap();
        assert!(program < human);
        assert!(tail.last().unwrap().starts_with("actor:"));
    }
}
#[test]
fn entity_program_free_failure_preserves_prefix_and_prevents_human_stop_or_replay() {
    let mut w = world();
    let mut heap = Heap::default();
    let a = w.create_actor(27, &mut heap).unwrap().unwrap();
    let mut frames = Frames::new(heap.log.clone());
    frames.actor = Some(a);
    assert!(w.init(a, Some(frames.r(0)), &mut frames).unwrap());
    let data = payload(b"End;", false);
    let mut reader = ActorDataReader::new(&data);
    let arena = crate::model_loading::ModelArena::default();
    let lookup = ModelFrameLookup::borrow(&arena, true);
    w.load_entity_data(a, &mut reader, &[], None, &lookup, &mut heap)
        .unwrap();
    heap.fail_source_free = true;
    heap.log.borrow_mut().clear();
    assert!(w.delete_entity(a, 1, &mut frames, &mut heap).is_err());
    assert_eq!(w.phase(a).unwrap(), ActorPhase::DestructionInterrupted);
    assert_eq!(w.actor_count, 1);
    let log = heap.log.borrow().clone();
    assert!(!log
        .iter()
        .any(|s| s.starts_with("stop:") || s.starts_with("human:")));
    assert_eq!(
        w.entity(a).unwrap().program().unwrap().vtable(),
        ProgramVtable::Base
    );
    assert!(
        w.entity(a)
            .unwrap()
            .program()
            .unwrap()
            .source()
            .unwrap()
            .disposal_uncertain
    );
    assert!(w.delete_entity(a, 1, &mut frames, &mut heap).is_err());
    assert_eq!(*heap.log.borrow(), log);
}
#[test]
// GAME 0x4091f0 (RVA 0x91f0) C_actor::GetActorSpeed (mafia-re 113b5b6
// game/actors/C_actor.h:230-233): the base zeroes the caller's speed.
fn base_actor_speed_rva_91f0_zeroes_speed() {
    let state = BaseActorState::construct(base());
    let mut speed = [1.0f32, -2.0, 3.5];
    state.base_actor_speed_into(&mut speed);
    assert_eq!(speed, [0.0, 0.0, 0.0]);
}
#[test]
// GAME 0x409210 (RVA 0x9210) C_actor::GetMaterialID (mafia-re 113b5b6
// game/actors/C_actor.h:250-253): the base reports material 0.
fn material_id_rva_9210_returns_zero() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.material_id(), 0);
}
#[test]
// GAME 0x407590 (RVA 0x7590) C_actor::IsPossibleColl (mafia-re 113b5b6
// game/actors/C_actor.h:254-258): the base never collides.
fn is_possible_coll_rva_7590_returns_false() {
    let state = BaseActorState::construct(base());
    assert!(!state.is_possible_coll());
}
#[test]
// GAME 0x4aa450 (RVA 0x4a450) C_actor::Collision (mafia-re 113b5b6
// game/actors/C_actor.h:238-242): the base never collides.
fn collision_rva_4a450_returns_false() {
    let state = BaseActorState::construct(base());
    assert!(!state.collision());
}
#[test]
// GAME 0x404e00 (RVA 0x4e00) C_actor::AddToCutscene (mafia-re 113b5b6
// game/actors/C_actor.cpp:623-629): one record kind of 0x5c bytes, no
// other kinds, verdict true.
fn add_to_cutscene_rva_4e00_stages_single_kind_sizes() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.add_to_cutscene(), ([0x5c, 0, 0], true));
}
#[test]
// GAME 0x4075a0 (RVA 0x75a0) C_actor::GetBoundPoints2D (mafia-re
// game/actors/C_actor.cpp:1542-1619): upright 4-corner projection,
// tilted 8-corner extreme selection with native -0.2 max quirk and
// reverse push order (-z, +z, -x, +x), and no-frame guard.
fn bound_points_2d_rva_75a0_projects_upright_tilted_and_no_frame() {
    use crate::native_transform::SMatrix;
    assert_eq!(ACTOR_GET_BOUND_POINTS_2D_ENTRY, 0x4075a0);

    let mut state = BaseActorState::construct(base());
    let mut pts = vec![[99.0, 99.0]];
    let input = ActorFrameBound2DInput {
        bbox_min: [-1.0, 0.0, -2.0],
        bbox_max: [3.0, 4.0, 5.0],
        matrix: SMatrix::identity(),
    };
    // No frame attached -> false, points untouched.
    assert!(!state.get_bound_points_2d(Some(input), &mut pts));
    assert_eq!(pts, vec![[99.0, 99.0]]);

    state.frame = Some(FrameReferenceId::from_existing(0x1234));
    // Missing input -> false, points untouched.
    assert!(!state.get_bound_points_2d(None, &mut pts));
    assert_eq!(pts, vec![[99.0, 99.0]]);

    // Upright identity + translation (10, 20, 30): appends 4 padded corners.
    let mut translated = SMatrix::identity();
    translated.elements[12] = 10.0;
    translated.elements[13] = 20.0;
    translated.elements[14] = 30.0;
    assert!(state.get_bound_points_2d(
        Some(ActorFrameBound2DInput {
            bbox_min: [-1.0, 0.0, -2.0],
            bbox_max: [3.0, 4.0, 5.0],
            matrix: translated,
        }),
        &mut pts
    ));
    assert_eq!(pts.len(), 5);
    assert_eq!(pts[0], [99.0, 99.0]);
    let expected_upright = [
        [-1.2 + 10.0, -2.2 + 30.0],
        [3.2 + 10.0, -2.2 + 30.0],
        [3.2 + 10.0, 5.2 + 30.0],
        [-1.2 + 10.0, 5.2 + 30.0],
    ];
    for (actual, expected) in pts[1..].iter().zip(expected_upright.iter()) {
        assert!((actual[0] - expected[0]).abs() < 1e-5);
        assert!((actual[1] - expected[1]).abs() < 1e-5);
    }

    // Exact threshold 0.7071 takes tilted branch (strict `> 0.7071f`).
    // 90-degree rotation around Z maps (x, y, z) -> (y, -x, z):
    // row0 = (0, -1, 0), row1 = (1, 0, 0) -> m(1).y == 0.0 <= 0.7071.
    let tilted = SMatrix {
        elements: [
            0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    };
    let mut tilted_pts = Vec::new();
    assert!(state.get_bound_points_2d(
        Some(ActorFrameBound2DInput {
            bbox_min: [0.0, 1.0, 2.0],
            bbox_max: [4.0, 5.0, 6.0],
            matrix: tilted,
        }),
        &mut tilted_pts
    ));
    // Native quirk: all 8 corners subtract 0.2 from min AND max:
    // x' = y - 0.2 in {0.8, 4.8}, z' = z - 0.2 in {1.8, 5.8}.
    // Scanning i = 6..=0 from c[7]=(4.8, -3.8, 5.8):
    //   +x (idx[0]) stays 7 -> (4.8, 5.8)
    //   -x (idx[1]) becomes 6 (first < 4.8) -> (0.8, 5.8)
    //   +z (idx[2]) stays 7 -> (4.8, 5.8)
    //   -z (idx[3]) becomes 5 (first < 5.8) -> (4.8, 1.8)
    // Pushed in reverse order: idx[3], idx[2], idx[1], idx[0].
    let expected_tilted = [[4.8, 1.8], [4.8, 5.8], [0.8, 5.8], [4.8, 5.8]];
    assert_eq!(tilted_pts.len(), 4);
    for (actual, expected) in tilted_pts.iter().zip(expected_tilted.iter()) {
        assert!((actual[0] - expected[0]).abs() < 1e-5);
        assert!((actual[1] - expected[1]).abs() < 1e-5);
    }

    // Exact boundary m(1).y == 0.7071 takes tilted branch (max - 0.2 quirk),
    // while 0.7072 takes upright branch (max + 0.2).
    #[allow(clippy::approx_constant)]
    const EXACT_THRESHOLD: f32 = 0.7071_f32;
    let mut at_thresh = SMatrix::identity();
    at_thresh.elements[5] = EXACT_THRESHOLD;
    let mut thresh_pts = Vec::new();
    assert!(state.get_bound_points_2d(
        Some(ActorFrameBound2DInput {
            bbox_min: [0.0, 0.0, 0.0],
            bbox_max: [2.0, 2.0, 2.0],
            matrix: at_thresh,
        }),
        &mut thresh_pts
    ));
    assert!((thresh_pts[3][0] - 1.8).abs() < 1e-5);
    at_thresh.elements[5] = 0.7072_f32;
    let mut above_pts = Vec::new();
    assert!(state.get_bound_points_2d(
        Some(ActorFrameBound2DInput {
            bbox_min: [0.0, 0.0, 0.0],
            bbox_max: [2.0, 2.0, 2.0],
            matrix: at_thresh,
        }),
        &mut above_pts
    ));
    assert!((above_pts[1][0] - 2.2).abs() < 1e-5);
}
#[test]
// Inline C_actor::GetActState (mafia-re 113b5b6
// game/actors/C_actor.h:281-286; working name, no RVA claimed): reads
// the staged 0x1c act-state word.
fn act_state_working_name_reads_state_word() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.act_state(), 5);
}
#[test]
// Inline C_actor::GetType (mafia-re 113b5b6 game/actors/C_actor.h:294-299
// with ACTOR_ACTOR 1 at :18; working name, no RVA claimed): reads the
// staged 0x10 type word.
fn actor_type_working_name_reads_actor_word() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.actor_type(), 1);
}
#[test]
// Inline C_actor::GetActFlags (mafia-re 113b5b6
// game/actors/C_actor.h:446-450; working name, folded GAME 0x604d80
// occupied so no RVA claimed): reads the staged 0x04 flags word.
fn act_flags_working_name_reads_flags_word() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.act_flags(), 0);
}
#[test]
// C_actor::SetFromMission word read (mafia-re 113b5b6
// game/actors/C_actor.h:271-276; working name, setter GAME 0x547220
// occupied so no RVA claimed): false until the setter marks it.
fn from_mission_working_name_reads_setter_word() {
    let mut state = BaseActorState::construct(base());
    assert!(!state.from_mission());
    state.set_from_mission();
    assert!(state.from_mission());
}
#[test]
// Base C_actor::GetProgram (mafia-re 113b5b6
// game/actors/C_actor.h:260-265; working name, no address claimed: the
// NULL-returning bodies folded into the group kept at GAME 0x409220):
// the base carries no script.
fn base_program_working_name_returns_none() {
    let state = BaseActorState::construct(base());
    assert!(state.program().is_none());
}
#[test]
// Working-name C_actor 0x20 net-direct latch (mafia-re 113b5b6
// game/actors/C_actor.h:344-346; no standalone FUNCTION, read in place
// by Tick, so no RVA claimed): clear at construction, settable.
fn net_direct_working_name_round_trips_tick_selector() {
    let mut state = BaseActorState::construct(base());
    assert!(!state.is_net_direct());
    state.set_net_direct(true);
    assert!(state.is_net_direct());
    state.set_net_direct(false);
    assert!(!state.is_net_direct());
}
#[test]
// Working-name C_actor 0x64 frame-actor-set latch (mafia-re 113b5b6
// game/actors/C_actor.h:360-364; no standalone FUNCTION, read in place
// by GameDone, so no RVA claimed): clear at construction, settable.
fn frame_actor_set_working_name_round_trips_pointer_latch() {
    let mut state = BaseActorState::construct(base());
    state.set_frame_actor_set(false);
    assert!(!state.frame_actor_set());
    state.set_frame_actor_set(true);
    assert!(state.frame_actor_set());
}
#[test]
// Working-name C_actor 0x65 unknown latch reader (mafia-re 113b5b6
// game/actors/C_actor.h:365; no standalone getter, read in place, so no
// RVA claimed): mirrors the set_unknown65 writer.
fn unknown65_working_name_reads_writer_byte() {
    let mut state = BaseActorState::construct(base());
    state.set_unknown65(false);
    assert!(!state.is_unknown65());
    state.set_unknown65(true);
    assert!(state.is_unknown65());
}
#[test]
// Working-name C_actor 0x0c reference-count reader (mafia-re 113b5b6
// game/actors/C_actor.h:196-203; no standalone getter, read in place by
// Release, so no RVA claimed): construction stages 1, release_one
// decrements with wrap.
fn reference_count_working_name_tracks_release_word() {
    let mut state = BaseActorState::construct(base());
    assert_eq!(state.reference_count(), 1);
    assert_eq!(state.release_one(), 0);
    assert_eq!(state.reference_count(), 0);
}
#[test]
// Working-name C_actor 0x18 actor-number reader (mafia-re 113b5b6
// game/actors/C_actor.h:342; no standalone getter, read in place by
// SaveGameLoadGuid, so no RVA claimed): stages the seed number.
fn actor_number_working_name_reads_mission_word() {
    let state = BaseActorState::construct(base());
    assert_eq!(state.actor_number(), 4);
}
fn record_key_at(time: i32, pos: [f32; 3], rot: [f32; 4]) -> StagedActorRecord {
    StagedActorRecord {
        time,
        pos,
        rot,
        tangent_out: [0.0, 0.0, 0.0],
        tangent_in: [0.0, 0.0, 0.0],
        ease_from: 0.0,
        ease_to: 0.0,
        rot_ease_from: 0.0,
        rot_ease_to: 0.0,
    }
}
#[test]
// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos (mafia-re 113b5b6
// game/actors/C_actor.cpp:849-853): the zero vector without records.
fn record_pos_rva_5a00_empty_is_zero() {
    assert_eq!(record_pos_at(&[], 200, 150), [0.0, 0.0, 0.0]);
}
#[test]
// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos (mafia-re 113b5b6
// game/actors/C_actor.cpp:866-867): at or before the previous key the
// leaf returns that key's own position.
fn record_pos_rva_5a00_at_or_before_key_returns_key_pos() {
    let records = [
        record_key_at(0, [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [9.0, 9.0, 9.0], [0.0, 0.0, 0.0, 1.0]),
    ];
    assert_eq!(record_pos_at(&records, 100, 0), [1.0, 2.0, 3.0]);
    assert_eq!(record_pos_at(&records, 100, -10), [1.0, 2.0, 3.0]);
}
#[test]
// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos (mafia-re 113b5b6
// game/actors/C_actor.cpp:868-882): mid-span Hermite blend with zero
// eases and zero tangents averages the bracketing positions (f = 0.5
// eased to s = 0.5, weights 0.5/0.5/0.125/-0.125, all exact in f32).
// The three-key walk settles the 100..200 bracket for time 150.
fn record_pos_rva_5a00_midpoint_blend_is_exact() {
    let records = [
        record_key_at(0, [-4.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(200, [8.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]),
    ];
    assert_eq!(record_pos_at(&records, 200, 150), [4.0, 0.0, 0.0]);
}
#[test]
// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos (mafia-re 113b5b6
// game/actors/C_actor.cpp:868-873): Ease(0.5, 1.0, 0.0) eases the
// fraction to exactly 0.25 (k = 1, u < a arm), so the 16-unit span
// blends to exactly 2.5.
fn record_pos_rva_5a00_eased_fraction_blend_is_exact() {
    let mut prev = record_key_at(0, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
    prev.ease_from = 1.0;
    let mut next = record_key_at(100, [16.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
    next.ease_to = 0.0;
    assert_eq!(record_pos_at(&[prev, next], 100, 50), [2.5, 0.0, 0.0]);
}
#[test]
// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos (mafia-re 113b5b6
// game/actors/C_actor.cpp:883): past the last key the leaf returns the
// next (last) key's position.
fn record_pos_rva_5a00_past_end_returns_next_pos() {
    let records = [
        record_key_at(0, [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [7.0, 8.0, 9.0], [0.0, 0.0, 0.0, 1.0]),
    ];
    assert_eq!(record_pos_at(&records, 100, 250), [7.0, 8.0, 9.0]);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot (mafia-re 113b5b6
// game/actors/C_actor.cpp:1865-1869): the zero quaternion without
// records.
fn record_rot_rva_2cc20_empty_is_zero_quat() {
    assert_eq!(record_rot_at(&[], 200, 150), [0.0, 0.0, 0.0, 0.0]);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot (mafia-re 113b5b6
// game/actors/C_actor.cpp:1882-1883): at or before the previous key the
// leaf returns that key's own rotation.
fn record_rot_rva_2cc20_at_or_before_key_returns_key_rot() {
    let prev_rot = [0.0, 0.0, 0.0, 1.0];
    let records = [
        record_key_at(0, [0.0; 3], prev_rot),
        record_key_at(100, [0.0; 3], [0.0, 0.0, 1.0, 0.0]),
    ];
    assert_eq!(record_rot_at(&records, 100, 0), prev_rot);
    assert_eq!(record_rot_at(&records, 100, -10), prev_rot);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot (mafia-re 113b5b6
// game/actors/C_actor.cpp:1884-1891): the end fraction reproduces the
// next key's rotation exactly (scale0 = sin 0 / sinom = 0, scale1 = 1),
// and a shared rotation slerps to itself exactly through the linear
// branch (dot 1).
fn record_rot_rva_2cc20_endpoints_are_exact() {
    let next_rot = [0.0, 0.0, 0.70710677, 0.70710677];
    let records = [
        record_key_at(0, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0; 3], next_rot),
    ];
    assert_eq!(record_rot_at(&records, 100, 100), next_rot);
    let shared = [
        record_key_at(0, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
    ];
    assert_eq!(record_rot_at(&shared, 100, 50), [0.0, 0.0, 0.0, 1.0]);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot with LS3DF
// S_quat::Slerp (mafia-re 113b5b6 ls3df/I3D/I3d_math.cpp:1190-1223):
// opposite quaternions negate to the same rotation first (the native
// `shorten` flag never changes that select), so the midpoint slerp is
// exactly the shared rotation through the linear branch.
fn record_rot_rva_2cc20_opposite_quats_take_shorter_arc() {
    let records = [
        record_key_at(0, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0; 3], [0.0, 0.0, 0.0, -1.0]),
    ];
    assert_eq!(record_rot_at(&records, 100, 50), [0.0, 0.0, 0.0, 1.0]);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot, spherical branch:
// halfway between the identity and a quarter turn about y the slerp
// weights are sin(pi/4)/sin(pi/2), i.e. 0.70710678 up to host
// transcendental rounding (pinned separately from the exact branch
// tests above), with exact zeros off-axis.
fn record_rot_rva_2cc20_quarter_turn_midpoint() {
    let records = [
        record_key_at(0, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0; 3], [0.0, 1.0, 0.0, 0.0]),
    ];
    let mid = record_rot_at(&records, 100, 50);
    assert_eq!(mid[0], 0.0);
    assert_eq!(mid[2], 0.0);
    assert!((mid[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    assert!((mid[3] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    let norm = (mid[0] * mid[0] + mid[1] * mid[1] + mid[2] * mid[2] + mid[3] * mid[3]).sqrt();
    assert!((norm - 1.0).abs() < 1e-6);
}
#[test]
// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot (mafia-re 113b5b6
// game/actors/C_actor.cpp:1892): past the last key the leaf returns the
// next (last) key's rotation.
fn record_rot_rva_2cc20_past_end_returns_next_rot() {
    let next_rot = [0.0, 0.0, 1.0, 0.0];
    let records = [
        record_key_at(0, [0.0; 3], [0.0, 0.0, 0.0, 1.0]),
        record_key_at(100, [0.0; 3], next_rot),
    ];
    assert_eq!(record_rot_at(&records, 100, 250), next_rot);
}
