//! Synthetic execution tests over one CProgram and a borrowed lookup world.
use super::super::{
    CProgram, ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramSeed, RuntimeStage,
};
use super::*;
use crate::frame_lookup::{
    FrameLifetime, FrameLookupBackend, FrameLookupError, FrameView, SceneRoots,
};
use crate::script_lookup::ActorLifetime;
use crate::script_scheduler::DispatchBudget;

#[derive(Default)]
struct Memory {
    next: u64,
}
impl ProgramBackend for Memory {
    fn allocate(
        &mut self,
        _: &CProgram,
        _: ProgramBuffer,
        _: u32,
    ) -> Result<ProgramAllocation, String> {
        self.next += 1;
        Ok(ProgramAllocation(self.next))
    }
    fn free(
        &mut self,
        _: &CProgram,
        _: ProgramBuffer,
        _: Option<ProgramAllocation>,
    ) -> Result<(), String> {
        Ok(())
    }
}
impl RuntimeBackend for Memory {
    fn effect(
        &mut self,
        _: RuntimeView<'_>,
        _: RuntimeEffect,
        _: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        Ok(())
    }
}
fn compiled(source: &[u8], memory: &mut Memory) -> CProgram {
    compiled_with_owner(source, memory, None)
}
fn compiled_with_owner(
    source: &[u8],
    memory: &mut Memory,
    owner: Option<ActorReferenceId>,
) -> CProgram {
    let mut program = CProgram::construct(ProgramSeed {
        address_high_byte: 0x81,
        padding_0d: [5; 3],
        words_1c_2c: [0xdeadbeef; 5],
        padding_31: [7; 3],
        word_40: 0x12345678,
        bytes_64: [0xff; 4],
    });
    program.set_source_code(Some(source), memory).unwrap();
    program.set_owner(owner).unwrap();
    program.init_fresh_runtime(memory).unwrap();
    program
}
fn finish(program: &mut CProgram, memory: &mut Memory) {
    program.done_fresh_runtime(memory).unwrap();
    program.discard_runtime_host().unwrap();
    program.destruct(memory).unwrap();
}

struct World {
    actor: ActorLifetime,
    other_actor: ActorLifetime,
    frame: FrameLifetime,
    backdrop: FrameLifetime,
    frame_reads: std::cell::Cell<usize>,
    name: Vec<u8>,
    primary: Vec<Option<ActorReferenceId>>,
    diagnostics: usize,
    redirect: bool,
    panic_after_redirect: bool,
}
impl World {
    fn new(name: &[u8]) -> Self {
        let actor = ActorLifetime::for_existing(17);
        Self {
            primary: vec![Some(actor.reference())],
            actor,
            other_actor: ActorLifetime::for_existing(18),
            frame: FrameLifetime::for_existing(42),
            backdrop: FrameLifetime::for_existing(43),
            frame_reads: std::cell::Cell::new(0),
            name: name.to_vec(),
            diagnostics: 0,
            redirect: false,
            panic_after_redirect: false,
        }
    }
}
impl FrameLookupBackend for World {
    fn default_c_locale(&self) -> bool {
        true
    }
    fn frame(&self, key: FrameReferenceId) -> Result<FrameView<'_>, FrameLookupError> {
        self.frame_reads.set(self.frame_reads.get() + 1);
        if key == self.backdrop.reference() {
            return Ok(FrameView {
                name: Some(b"backdrop"),
                child: None,
                next: None,
            });
        }
        if key != self.frame.reference() {
            return Err(FrameLookupError::StaleFrame(key));
        }
        Ok(FrameView {
            name: Some(&self.name),
            child: None,
            next: None,
        })
    }
}
impl LookupWorldBackend for World {
    fn diagnostic_default_c_locale(&self) -> bool {
        true
    }
    fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
        panic!("CProgram must supply its own owner")
    }
    fn actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, LookupError> {
        if actor != self.actor.reference() {
            return Err(LookupError::StaleActor(actor));
        }
        Ok(Some(self.frame.reference()))
    }
    fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(&self.primary)
    }
    fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
        Ok([None; 2])
    }
    fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(&[])
    }
    fn frames(&self) -> Result<&dyn FrameLookupBackend, LookupError> {
        Ok(self)
    }
    fn scene(&self) -> Result<SceneRoots, LookupError> {
        Ok(SceneRoots {
            primary: Some(self.frame.reference()),
            backdrop: Some(self.backdrop.reference()),
        })
    }
    fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
        panic!("diagnostic must receive actual CProgram owner")
    }
}
impl RuntimeLookupWorld for World {
    fn runtime_message_beep(
        &mut self,
        mut fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        value: i32,
    ) -> Result<(), LookupError> {
        assert_eq!(value, -1);
        assert_eq!(*owner, Some(self.actor.reference()));
        self.diagnostics += 1;
        if self.redirect {
            fields.set_program_counter(2);
            *fields.actor_count = 2;
            *fields.actors = Some(vec![RuntimeReferenceSlot::Empty; 2].into_boxed_slice());
            *owner = Some(self.other_actor.reference());
        }
        if self.panic_after_redirect {
            panic!("diagnostic mutated actual program before unwind");
        }
        Ok(())
    }
}
fn execute(
    program: &mut CProgram,
    memory: &mut Memory,
    world: &mut World,
) -> Result<(), RuntimeError> {
    program.call_owned_process(
        7,
        &mut DispatchBudget::new(16).unwrap(),
        &mut LookupRuntimeBackend::new(memory, world),
    )
}
#[test]
fn source_owned_program_writes_directly_to_both_register_banks() {
    let mut memory = Memory::default();
    let mut world = World::new(b"alpha");
    let mut program = compiled(
        b"commandblock 1\ndim_act 1\ndim_frm 1\nfindactor 0,\"alpha\"\nfindframe 0,\"alpha\"\ncommandblock 0",
        &mut memory,
    );
    let original = program.source().unwrap().bytes.clone();
    execute(&mut program, &mut memory, &mut world).unwrap();
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert_eq!(runtime.fields.program_counter(), 6);
    assert_eq!(
        runtime.fields.actors.as_ref().unwrap()[0]
            .reference()
            .unwrap()
            .copied(),
        Some(world.actor.reference())
    );
    assert_eq!(
        runtime.fields.frames.as_ref().unwrap()[0]
            .reference()
            .unwrap()
            .copied(),
        Some(world.frame.reference())
    );
    assert_eq!(program.source().unwrap().bytes, original);
    finish(&mut program, &mut memory);
}
#[test]
fn diagnostic_precedes_live_name_lookup_and_runs_once() {
    let mut memory = Memory::default();
    let mut world = World::new(b"chcipnuti chlapka");
    let mut program = compiled_with_owner(
        b"dim_act 1\nfindactor 0\nfindactor 1",
        &mut memory,
        Some(world.actor.reference()),
    );
    // With continuation zero, each call executes one command. Reach both
    // lookups through the actual scheduler after DIM_ACT has yielded.
    execute(&mut program, &mut memory, &mut world).unwrap();
    assert_eq!(world.diagnostics, 0);
    execute(&mut program, &mut memory, &mut world).unwrap();
    assert_eq!(world.diagnostics, 1);
    execute(&mut program, &mut memory, &mut world).unwrap();
    assert_eq!(world.diagnostics, 2);
    assert_eq!(
        program.runtime().unwrap().fields.actors.as_ref().unwrap()[0]
            .reference()
            .unwrap()
            .copied(),
        Some(world.actor.reference()),
    );
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 3);
    finish(&mut program, &mut memory);
}
#[test]
fn an_unbound_world_is_a_terminal_lookup_error_not_a_synthetic_success() {
    let mut memory = Memory::default();
    let mut program = compiled(b"dim_frm 1\nfindframe 0,\"alpha\"", &mut memory);
    program
        .call_owned_process(0, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 1);
    let result = program.call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut memory);
    assert_eq!(
        result,
        Err(RuntimeError::Lookup(LookupError::UnsupportedWorldBackend)),
    );
    assert_eq!(
        program.runtime().unwrap().stage,
        RuntimeStage::ProcessInterrupted
    );
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 1);
    finish(&mut program, &mut memory);
}

#[test]
fn diagnostic_reloads_current_instruction_owner_and_live_bank_after_mutation() {
    let mut memory = Memory::default();
    let mut world = World::new(b"chcipnuti chlapka");
    world.redirect = true;
    let original = world.actor.reference();
    let replacement = world.other_actor.reference();
    let mut program = compiled_with_owner(
        b"dim_act 1\nfindactor 0,\"must not look up\"\nfindactor 1",
        &mut memory,
        Some(original),
    );
    execute(&mut program, &mut memory, &mut world).unwrap();
    assert_eq!(world.diagnostics, 0);
    execute(&mut program, &mut memory, &mut world).unwrap();
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert_eq!(runtime.fields.program_counter(), 3);
    assert_eq!(runtime.fields.actor_count, 2);
    assert_eq!(runtime.fields.actors.as_ref().unwrap().len(), 2);
    assert_eq!(
        runtime.fields.actors.as_ref().unwrap()[0].reference(),
        Ok(None)
    );
    assert_eq!(
        runtime.fields.actors.as_ref().unwrap()[1]
            .reference()
            .unwrap()
            .copied(),
        Some(replacement)
    );
    assert_eq!(program.owner(), Some(replacement));
    assert_eq!(world.diagnostics, 1);
    finish(&mut program, &mut memory);
}

#[test]
fn out_of_range_named_lookup_is_the_native_no_op_without_a_world() {
    let mut memory = Memory::default();
    let mut program = compiled(
        b"findframe 99,\"unread\"\nfindactor 99,\"unread\"",
        &mut memory,
    );
    program
        .call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 1);
    program
        .call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert_eq!(runtime.fields.program_counter(), 2);
    assert!(runtime.fields.frames.is_none());
    assert!(runtime.fields.actors.is_none());
    finish(&mut program, &mut memory);
}

#[test]
fn diagnostic_unwind_retains_actual_mutations_and_blocks_execution_replay() {
    let mut memory = Memory::default();
    let mut world = World::new(b"chcipnuti chlapka");
    world.redirect = true;
    world.panic_after_redirect = true;
    let replacement = world.other_actor.reference();
    let mut program = compiled_with_owner(
        b"dim_act 1\nfindactor 0,\"must not look up\"\nfindactor 1",
        &mut memory,
        Some(world.actor.reference()),
    );
    let source = program.source().unwrap().bytes.clone();
    execute(&mut program, &mut memory, &mut world).unwrap();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        execute(&mut program, &mut memory, &mut world)
    }))
    .is_err());
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(
        (
            runtime.fields.program_counter(),
            runtime.fields.last_pc,
            runtime.fields.elapsed
        ),
        (2, 0, 7)
    );
    assert_eq!(runtime.fields.actor_count, 2);
    let actors = runtime.fields.actors.as_ref().unwrap();
    assert_eq!(actors.len(), 2);
    assert!(actors.iter().all(|slot| slot.reference() == Ok(None)));
    assert_eq!(program.owner(), Some(replacement));
    assert_eq!(program.source().unwrap().bytes, source);
    assert_eq!(world.diagnostics, 1);
    world.panic_after_redirect = false;
    assert!(execute(&mut program, &mut memory, &mut world).is_err());
    assert_eq!(world.diagnostics, 1);
    // The diagnostic is nondestructive: explicit Done may still release the
    // retained actual bank and payloads, without replaying the diagnostic.
    finish(&mut program, &mut memory);
    assert_eq!(world.diagnostics, 1);
}

#[test]
fn live_counts_control_admission_independently_of_existing_backing() {
    for actor in [false, true] {
        for count in [1, u32::MAX] {
            let mut memory = Memory::default();
            let source = if actor {
                b"findactor 1,\"unread\"".as_slice()
            } else {
                b"findframe 1,\"unread\"".as_slice()
            };
            let mut program = compiled(source, &mut memory);
            let fields = &mut program.runtime.as_mut().unwrap().fields;
            if actor {
                fields.actor_count = count;
                fields.actors = Some(vec![RuntimeReferenceSlot::Empty; 2].into_boxed_slice());
            } else {
                fields.frame_count = count;
                fields.frames = Some(vec![RuntimeReferenceSlot::Empty; 2].into_boxed_slice());
            }
            // Index1 exists in host backing but is outside the native signed
            // count. Even an unbound world must remain unread on this branch.
            program
                .call_owned_process(7, &mut DispatchBudget::new(4).unwrap(), &mut memory)
                .unwrap();
            let runtime = program.runtime().unwrap();
            assert_eq!(runtime.stage, RuntimeStage::Ready);
            assert_eq!(runtime.fields.program_counter(), 1);
            if actor {
                assert_eq!(runtime.fields.actor_count, count);
                assert_eq!(
                    runtime.fields.actors.as_ref().unwrap()[1].reference(),
                    Ok(None)
                );
            } else {
                assert_eq!(runtime.fields.frame_count, count);
                assert_eq!(
                    runtime.fields.frames.as_ref().unwrap()[1].reference(),
                    Ok(None)
                );
            }
            finish(&mut program, &mut memory);
        }
    }
}

#[test]
fn backing_mismatch_is_checked_only_after_lookup_reaches_a_write() {
    for actor in [false, true] {
        for matched in [false, true] {
            let mut memory = Memory::default();
            let mut world = World::new(b"alpha");
            let name = if matched { "alpha" } else { "missing" };
            let source = format!(
                "{} 1,\"{name}\"",
                if actor { "findactor" } else { "findframe" }
            );
            let mut program = compiled(source.as_bytes(), &mut memory);
            let fields = &mut program.runtime.as_mut().unwrap().fields;
            if actor {
                fields.actor_count = 2;
                fields.actors =
                    matched.then(|| vec![RuntimeReferenceSlot::Empty; 1].into_boxed_slice());
            } else {
                fields.frame_count = 2;
                fields.frames =
                    matched.then(|| vec![RuntimeReferenceSlot::Empty; 1].into_boxed_slice());
            }
            let result = execute(&mut program, &mut memory, &mut world);
            let runtime = program.runtime().unwrap();
            if actor && !matched {
                // FINDACTOR miss leaves the slot untouched, so missing backing
                // has not been reached and cannot become an eager error.
                result.unwrap();
                assert_eq!(runtime.stage, RuntimeStage::Ready);
                assert_eq!(runtime.fields.program_counter(), 1);
                assert!(runtime.fields.actors.is_none());
            } else {
                // FINDFRAME also writes a null miss; both hit paths write only
                // after the real world search, then expose unavailable backing.
                let message = if actor {
                    "actor register backing unavailable"
                } else {
                    "frame register backing unavailable"
                };
                assert_eq!(
                    result,
                    Err(RuntimeError::Lookup(LookupError::Backend(message.into())))
                );
                assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
                assert_eq!(
                    (runtime.fields.program_counter(), runtime.fields.elapsed),
                    (0, 7)
                );
                if matched {
                    if actor {
                        assert_eq!(
                            runtime.fields.actors.as_ref().unwrap()[0].reference(),
                            Ok(None)
                        );
                    } else {
                        assert_eq!(
                            runtime.fields.frames.as_ref().unwrap()[0].reference(),
                            Ok(None)
                        );
                    }
                }
            }
            assert_eq!(
                world.frame_reads.get(),
                if !actor && !matched { 2 } else { 1 }
            );
            finish(&mut program, &mut memory);
        }
    }
}

#[test]
fn lookup_runtime_backend_forwards_m59a_queries_to_runtime_lookup_world() {
    struct QueryWorld {
        base: World,
        near_actor: Option<ActorReferenceId>,
        local_pos: [f32; 3],
        world_pos: [f32; 3],
        in_area: Option<bool>,
        active_cam: Option<FrameReferenceId>,
        ai_state: u32,
        can_see: bool,
        seen_args: Vec<(ActorReferenceId, ActorReferenceId, f32, f32)>,
    }

    impl LookupWorldBackend for QueryWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            self.base.diagnostic_default_c_locale()
        }
        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Ok(Some(self.base.actor.reference()))
        }
        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            self.base.actor_frame(actor)
        }
        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            self.base.primary()
        }
        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            self.base.players()
        }
        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            self.base.secondary()
        }
        fn frames(&self) -> Result<&dyn FrameLookupBackend, LookupError> {
            self.base.frames()
        }
        fn scene(&self) -> Result<SceneRoots, LookupError> {
            self.base.scene()
        }
        fn message_beep(&mut self, arg: i32) -> Result<(), LookupError> {
            self.base.message_beep(arg)
        }
        fn load_entity_process_state(
            &mut self,
            _: Option<ActorReferenceId>,
        ) -> Result<crate::entity_actor::EntityProcessState, LookupError> {
            Ok(Default::default())
        }
        fn store_entity_process_state(
            &mut self,
            _: Option<ActorReferenceId>,
            _: &crate::entity_actor::EntityProcessState,
        ) -> Result<(), LookupError> {
            Ok(())
        }
    }

    impl RuntimeLookupWorld for QueryWorld {
        fn find_near_actor(
            &mut self,
            _: ActorReferenceId,
            actor_type: i32,
            _: Option<ActorReferenceId>,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            assert_eq!(actor_type, 4);
            Ok(self.near_actor)
        }
        fn frame_local_position(&mut self, _: FrameReferenceId) -> Result<[f32; 3], RuntimeError> {
            Ok(self.local_pos)
        }
        fn frame_world_pos(&mut self, _: FrameReferenceId) -> Result<[f32; 3], RuntimeError> {
            Ok(self.world_pos)
        }
        fn is_point_in_area(
            &mut self,
            _: FrameReferenceId,
            _: [f32; 3],
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.in_area)
        }
        fn active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
            Ok(self.active_cam)
        }
        fn enemy_state(&mut self, _: ActorReferenceId) -> Result<u32, RuntimeError> {
            Ok(self.ai_state)
        }
        fn enemy_can_see(
            &mut self,
            observer: ActorReferenceId,
            target: ActorReferenceId,
            max_dist: f32,
            fov_cos: f32,
            _: Option<&crate::game_collision::GameCollision>,
        ) -> Result<bool, RuntimeError> {
            self.seen_args.push((observer, target, max_dist, fov_cos));
            Ok(self.can_see)
        }
        fn runtime_message_beep(
            &mut self,
            fields: RuntimeView<'_>,
            owner: &mut Option<ActorReferenceId>,
            value: i32,
        ) -> Result<(), LookupError> {
            self.base.runtime_message_beep(fields, owner, value)
        }
    }

    let mut memory = Memory::default();
    let base = World::new(b"alpha");
    let owner = base.actor.reference();
    let other = base.other_actor.reference();
    let frame = base.frame.reference();
    let cam = base.backdrop.reference();
    let mut world = QueryWorld {
        base,
        near_actor: Some(other),
        local_pos: [1.0, 2.0, 3.0],
        world_pos: [4.0, 5.0, 6.0],
        in_area: Some(true),
        active_cam: Some(cam),
        ai_state: 4,
        can_see: true,
        seen_args: Vec::new(),
    };

    let source = concat!(
        "commandblock 1\n",
        "dim_flt 9\n",
        "findnearactor 0, 1, Car\n",
        "frm_getpos 0, 0\n",
        "frm_getworldpos 0, 3\n",
        "ispointinarea 3, 0, 6\n",
        "getactivecamera 1\n",
        "enemy_getstate flt[7]\n",
        "enemy_watch act[0], act[1], flt[8], 0.5, 20.0\n",
        "commandblock 0"
    );
    let mut program = CProgram::construct(ProgramSeed {
        address_high_byte: 0x81,
        padding_0d: [5; 3],
        words_1c_2c: [0xdeadbeef; 5],
        padding_31: [7; 3],
        word_40: 0x12345678,
        bytes_64: [0xff; 4],
    });
    program
        .set_source_code(Some(source.as_bytes()), &mut memory)
        .unwrap();
    program.set_entity_vtable();
    program.set_owner(Some(owner)).unwrap();
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    {
        let fields = &mut program.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(owner),
                RuntimeReferenceSlot::Empty,
            ]
            .into_boxed_slice(),
        );
        fields.frame_count = 2;
        fields.frames = Some(
            vec![
                RuntimeReferenceSlot::Reference(frame),
                RuntimeReferenceSlot::Empty,
            ]
            .into_boxed_slice(),
        );
    }

    program
        .call_owned_process(
            16,
            &mut DispatchBudget::new(64).unwrap(),
            &mut LookupRuntimeBackend::new(&mut memory, &mut world),
        )
        .unwrap();

    let fields = &program.runtime().unwrap().fields;
    assert_eq!(fields.get_actor_reg(1), Some(other));
    assert_eq!(fields.get_frame_reg(1), Some(cam));
    let floats = fields.floats.as_deref().unwrap();
    assert_eq!(&floats[0..3], &[1.0, 2.0, 3.0]);
    assert_eq!(&floats[3..6], &[4.0, 5.0, 6.0]);
    assert_eq!(floats[6], 1.0);
    assert_eq!(floats[7], 4.0);
    assert_eq!(floats[8], 1.0);
    assert_eq!(world.seen_args, vec![(owner, other, 20.0, 0.5)]);

    finish(&mut program, &mut memory);
}

#[test]
fn lookup_runtime_backend_forwards_m62a_queries_and_remote_writes_to_runtime_lookup_world() {
    struct M62aQueryWorld {
        base: World,
        duplicated: ActorLifetime,
        frame_on: bool,
        plane_destroyed: Option<bool>,
        wagon_node: Option<i32>,
        car_water: Option<bool>,
        human_box: Option<Option<i32>>,
        ctrl_calls: Vec<(i32, bool)>,
        is_phone: bool,
        pumper: i32,
        car_boxes: Option<i32>,
        anim_id: Option<i32>,
        valid_taxi: bool,
        remote_writes: Vec<(ActorReferenceId, i32, super::super::RemoteRegisterValue)>,
    }

    impl LookupWorldBackend for M62aQueryWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            self.base.diagnostic_default_c_locale()
        }
        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Ok(Some(self.base.actor.reference()))
        }
        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            self.base.actor_frame(actor)
        }
        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            self.base.primary()
        }
        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            self.base.players()
        }
        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            self.base.secondary()
        }
        fn frames(&self) -> Result<&dyn FrameLookupBackend, LookupError> {
            self.base.frames()
        }
        fn scene(&self) -> Result<SceneRoots, LookupError> {
            self.base.scene()
        }
        fn message_beep(&mut self, arg: i32) -> Result<(), LookupError> {
            self.base.message_beep(arg)
        }
    }

    impl RuntimeLookupWorld for M62aQueryWorld {
        fn frame_is_on(&mut self, _: FrameReferenceId) -> Result<bool, RuntimeError> {
            Ok(self.frame_on)
        }
        fn airplane_is_destroyed(
            &mut self,
            _: ActorReferenceId,
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.plane_destroyed)
        }
        fn wagon_last_node(&mut self, _: ActorReferenceId) -> Result<Option<i32>, RuntimeError> {
            Ok(self.wagon_node)
        }
        fn car_in_water(&mut self, _: ActorReferenceId) -> Result<Option<bool>, RuntimeError> {
            Ok(self.car_water)
        }
        fn actor_duplicate(
            &mut self,
            _: ActorReferenceId,
            plain_actor: bool,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            assert!(plain_actor);
            Ok(Some(self.duplicated.reference()))
        }
        fn human_have_box(
            &mut self,
            _: ActorReferenceId,
        ) -> Result<Option<Option<i32>>, RuntimeError> {
            Ok(self.human_box)
        }
        fn set_remote_register(
            &mut self,
            target: ActorReferenceId,
            remote_reg: i32,
            value: super::super::RemoteRegisterValue,
        ) -> Result<bool, String> {
            self.remote_writes.push((target, remote_reg, value));
            Ok(true)
        }
        fn ctrl_read(&mut self, control_id: i32, pressed: bool) -> Result<f32, RuntimeError> {
            self.ctrl_calls.push((control_id, pressed));
            Ok(if pressed { 1.0 } else { 0.5 })
        }
        fn frame_is_telephone(&mut self, _: FrameReferenceId) -> Result<bool, RuntimeError> {
            Ok(self.is_phone)
        }
        fn pumper_can_work(&mut self, pumper_id: u32) -> Result<i32, RuntimeError> {
            assert_eq!(pumper_id, 4);
            Ok(self.pumper)
        }
        fn car_box_count(
            &mut self,
            _: ActorReferenceId,
            group_id: i32,
        ) -> Result<Option<i32>, RuntimeError> {
            assert_eq!(group_id, 2);
            Ok(self.car_boxes)
        }
        fn human_act_anim_id(&mut self, _: ActorReferenceId) -> Result<Option<i32>, RuntimeError> {
            Ok(self.anim_id)
        }
        fn is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
            Ok(self.valid_taxi)
        }
        fn runtime_message_beep(
            &mut self,
            fields: RuntimeView<'_>,
            owner: &mut Option<ActorReferenceId>,
            value: i32,
        ) -> Result<(), LookupError> {
            self.base.runtime_message_beep(fields, owner, value)
        }
    }

    let mut memory = Memory::default();
    let base = World::new(b"alpha");
    let owner = base.actor.reference();
    let other = base.other_actor.reference();
    let frame = base.frame.reference();
    let duplicated = ActorLifetime::for_existing(19);
    let dup_ref = duplicated.reference();
    let mut world = M62aQueryWorld {
        base,
        duplicated,
        frame_on: true,
        plane_destroyed: Some(true),
        wagon_node: Some(9),
        car_water: Some(true),
        human_box: Some(Some(3)),
        ctrl_calls: Vec::new(),
        is_phone: true,
        pumper: 1,
        car_boxes: Some(5),
        anim_id: Some(77),
        valid_taxi: true,
        remote_writes: Vec::new(),
    };

    let source = concat!(
        "commandblock 1\n",
        "dim_flt 12\n",
        "let flt[11] = 3.25\n",
        "frm_ison 0, 0\n",
        "airplane_isdestroyed 1, 1\n",
        "wagon_getlastnode 1, 2\n",
        "car_inwater 1, 3\n",
        "human_havebox 1, 4\n",
        "ctrl_read 5, ACTION\n",
        "ctrl_readex 6, HORN\n",
        "frameistelephone 0, 7\n",
        "pumper_canwork 4, 8\n",
        "poczkurvenychbedencar 1, 9, 2\n",
        "human_getactanimid 1, 10\n",
        "isvalidtaxipassenger 11\n",
        "actor_duplicate 1, 2, 1\n",
        "set_remote_float 2, 1, 3\n",
        "set_remote_frame 0, 1, 4\n",
        "set_remote_actor 2, 1, 5\n",
        "commandblock 0"
    );
    let mut program = compiled_with_owner(source.as_bytes(), &mut memory, Some(owner));
    {
        let fields = &mut program.runtime.as_mut().unwrap().fields;
        fields.actor_count = 3;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(owner),
                RuntimeReferenceSlot::Reference(other),
                RuntimeReferenceSlot::Empty,
            ]
            .into_boxed_slice(),
        );
        fields.frame_count = 1;
        fields.frames = Some(vec![RuntimeReferenceSlot::Reference(frame)].into_boxed_slice());
    }

    program
        .call_owned_process(
            16,
            &mut DispatchBudget::new(64).unwrap(),
            &mut LookupRuntimeBackend::new(&mut memory, &mut world),
        )
        .unwrap();

    let fields = &program.runtime().unwrap().fields;
    assert_eq!(fields.get_actor_reg(2), Some(dup_ref));
    let floats = fields.floats.as_deref().unwrap();
    assert_eq!(floats[0], 1.0); // FRM_ISON
    assert_eq!(floats[1], 1.0); // AIRPLANE_ISDESTROYED
    assert_eq!(floats[2], 9.0); // WAGON_GETLASTNODE
    assert_eq!(floats[3], 1.0); // CAR_INWATER
    assert_eq!(floats[4], 1.0); // HUMAN_HAVEBOX
    assert_eq!(floats[5], 0.5); // CTRL_READ ACTION
    assert_eq!(floats[6], 1.0); // CTRL_READEX HORN
    assert_eq!(floats[7], 1.0); // FRAMEISTELEPHONE
    assert_eq!(floats[8], 1.0); // PUMPER_CANWORK
    assert_eq!(floats[9], 5.0); // POCZKURVENYCHBEDENCAR
    assert_eq!(floats[10], 77.0); // HUMAN_GETACTANIMID
    assert_eq!(floats[11], 1.0); // ISVALIDTAXIPASSENGER
    assert_eq!(world.ctrl_calls, vec![(0x0a, false), (0x31, true)]);
    assert_eq!(
        world.remote_writes,
        vec![
            (
                other,
                3,
                super::super::RemoteRegisterValue::Float(9.0f32.to_bits())
            ),
            (
                other,
                4,
                super::super::RemoteRegisterValue::Frame(Some(frame))
            ),
            (
                other,
                5,
                super::super::RemoteRegisterValue::Actor(Some(dup_ref))
            ),
        ]
    );

    finish(&mut program, &mut memory);
}
