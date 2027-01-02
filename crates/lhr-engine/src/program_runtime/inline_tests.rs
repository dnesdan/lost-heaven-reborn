//! Inline regression tests extracted from `program_runtime.rs`.
#![forbid(unsafe_code)]

#[cfg(test)]
mod review_b_tests {
    use super::super::*;
    use crate::entity_actor::EntityProcessState;
    use crate::script_lookup::{LookupError, LookupWorldBackend};
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestWorld {
        states: HashMap<ActorReferenceId, EntityProcessState>,
    }

    impl LookupWorldBackend for TestWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            true
        }

        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            Err(LookupError::StaleActor(actor))
        }

        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Ok(&[])
        }

        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn scene(&self) -> Result<crate::frame_lookup::SceneRoots, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn load_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
        ) -> Result<EntityProcessState, LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            Ok(self.states.get(&actor).copied().unwrap_or_default())
        }

        fn store_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
            state: &EntityProcessState,
        ) -> Result<(), LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            self.states.insert(actor, *state);
            Ok(())
        }
    }

    #[derive(Default)]
    struct TestBackend {
        next: u64,
        events: Vec<RuntimeEffect>,
        world: TestWorld,
    }

    impl ProgramBackend for TestBackend {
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

    impl RuntimeBackend for TestBackend {
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            self.events.push(effect);
            Ok(())
        }

        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }
    }

    fn build_program(source: &[u8], backend: &mut TestBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m53_entity_opcodes_accept_bracketed_register_syntax() {
        let mut backend = TestBackend::default();
        let owner = ActorReferenceId::from_existing(501);
        let door = ActorReferenceId::from_existing(502);
        let target = ActorReferenceId::from_existing(503);
        let frame = FrameReferenceId::from_existing(601);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());

        let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = 5.0\nlet flt[1] = 7.0\nenemy_enter_door act[0], CLOSE\nenemy_action_runcloserto act[1], 2.5, 6.0\nenemy_move_to_frame frm[0], 1.5, run\nenemy_getstate flt[0]\nenemy_action_stepaway act[1]\nenemy_watch act[0], act[1], flt[1], 0.5, 25.0\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(door),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 1;
            fields.frames = Some(vec![RuntimeReferenceSlot::Reference(frame)].into_boxed_slice());
        }
        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
        assert_eq!(floats[0], 0.0, "ENEMY_GETSTATE should write flt[0]");
        assert_eq!(floats[1], 0.0, "ENEMY_WATCH should write flt[1]");

        assert!(backend.events.contains(&RuntimeEffect::EntityEnterDoor {
            actor: owner,
            door: Some(door),
            close: true,
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityRunCloserTo {
            actor: owner,
            target: Some(target),
            min_dist_bits: 2.5f32.to_bits(),
            max_dist_bits: 6.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityMoveToFrame {
            actor: owner,
            frame: Some(frame),
            distance_bits: 1.5f32.to_bits(),
            run: true,
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityStepAway {
            actor: owner,
            target: Some(target),
        }));
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn restore_vm_state_clears_stale_stack_timers_and_floats() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\nlet flt[0] = 1.0\nlet flt[1] = 2.0\nlet flt[2] = 3.0\nlet flt[3] = 4.0\nend";
        let mut p = build_program(source, &mut backend);
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.gosub_stack.push(3);
            fields.event_command_time = 999;
            fields.event_time = 888;
            fields.float_count = 4;
            fields.floats = Some(vec![10.0, 20.0, 30.0, 40.0].into_boxed_slice());
        }

        assert!(p.restore_vm_state(1, 50, 25, true, &[1.5, f32::NAN]));
        let fields = &p.runtime().unwrap().fields;
        assert!(fields.gosub_stack.is_empty());
        assert_eq!(fields.event_command_time, 0);
        assert_eq!(fields.event_time, 0);
        assert_eq!(fields.floats.as_deref().unwrap(), &[1.5, 0.0, 0.0, 0.0]);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m60a_full_vm_state_capture_and_restore_survives_volatile_id_rebind() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\ndim_act 3\ndim_frm 2\nlet flt[0] = 1.0\nlet flt[1] = 2.0\nend";
        let mut p1 = build_program(source, &mut backend);
        assert_eq!(p1.init_fresh_runtime(&mut backend).unwrap().errors, 0);

        let old_paulie = ActorReferenceId::from_existing(101);
        let old_salieri = ActorReferenceId::from_existing(102);
        let old_door = FrameReferenceId::from_existing(201);

        {
            let fields = &mut p1.runtime.as_mut().unwrap().fields;
            fields.scheduler.program_counter = 4;
            fields.elapsed = 12_345;
            fields.command_time = 678;
            fields.event_time = 910;
            fields.event_command_time = 1112;
            fields.scheduler.continuation = 1;
            fields.flags.in_block = true;
            fields.flags.block_mode = BLOCK_MODE_DOWN;
            fields.command_budget_bits = ((100.0 - 75.0_f32) * 0.01).to_bits();
            fields.gosub_stack = vec![2, 5];
            fields.float_count = 4;
            fields.floats = Some(vec![1.25, -3.5, 0.0, 42.0].into_boxed_slice());
            fields.actor_count = 3;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(old_paulie),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(old_salieri),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 2;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(old_door),
                ]
                .into_boxed_slice(),
            );
        }

        let snap = p1
            .capture_full_vm_state(
                |id| {
                    if id == old_paulie {
                        Some("paulie".to_string())
                    } else if id == old_salieri {
                        Some("salieri".to_string())
                    } else {
                        None
                    }
                },
                |id| (id == old_door).then(|| "bar_door01".to_string()),
            )
            .expect("Ready program should capture full VM snapshot");

        assert_eq!(snap.pc, 4);
        assert_eq!(snap.elapsed, 12_345);
        assert_eq!(snap.command_time, 678);
        assert_eq!(snap.event_time, 910);
        assert_eq!(snap.event_command_time, 1112);
        assert!(snap.continuation);
        assert!(snap.in_block);
        assert_eq!(snap.block_mode, BLOCK_MODE_DOWN);
        assert_eq!(snap.ai_priority, 75);
        assert_eq!(snap.gosub_stack, vec![2, 5]);
        assert_eq!(snap.floats, vec![1.25, -3.5, 0.0, 42.0]);
        assert_eq!(
            snap.actor_reg_names,
            vec![
                Some("paulie".to_string()),
                None,
                Some("salieri".to_string()),
            ]
        );
        assert_eq!(
            snap.frame_reg_names,
            vec![None, Some("bar_door01".to_string())]
        );

        // Restore onto a freshly compiled program (no DIM_* executed yet) with brand-new IDs.
        let mut p2 = build_program(source, &mut backend);
        assert_eq!(p2.init_fresh_runtime(&mut backend).unwrap().errors, 0);
        let new_paulie = ActorReferenceId::from_existing(9001);
        let new_salieri = ActorReferenceId::from_existing(9002);
        let new_door = FrameReferenceId::from_existing(8001);

        assert!(p2.restore_full_vm_state(
            &snap,
            |name| match name {
                "paulie" => Some(new_paulie),
                "salieri" => Some(new_salieri),
                _ => None,
            },
            |name| (name == "bar_door01").then_some(new_door),
        ));

        let f2 = &p2.runtime().unwrap().fields;
        assert_eq!(f2.program_counter(), 4);
        assert_eq!(f2.elapsed, 12_345);
        assert_eq!(f2.command_time, 678);
        assert_eq!(f2.event_time, 910);
        assert_eq!(f2.event_command_time, 1112);
        assert!(f2.continuation());
        assert!(f2.flags.in_block);
        assert_eq!(f2.flags.block_mode, BLOCK_MODE_DOWN);
        assert!((f2.ai_priority() - 0.25).abs() < 1e-6);
        assert_eq!(f2.gosub_stack, vec![2, 5]);
        assert_eq!(f2.float_count, 4);
        assert_eq!(f2.floats.as_deref().unwrap(), &[1.25, -3.5, 0.0, 42.0]);
        assert_eq!(f2.actor_count, 3);
        assert_eq!(f2.get_actor_reg(0), Some(new_paulie));
        assert_eq!(f2.get_actor_reg(1), None);
        assert_eq!(f2.get_actor_reg(2), Some(new_salieri));
        assert_eq!(f2.frame_count, 2);
        assert_eq!(f2.get_frame_reg(0), None);
        assert_eq!(f2.get_frame_reg(1), Some(new_door));

        p1.discard_runtime_host().unwrap();
        p2.discard_runtime_host().unwrap();
    }

    #[test]
    fn m60a_full_vm_state_restore_clamps_bounds_sanitizes_floats_and_zero_pads() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\nlet flt[0] = 1.0\nend";
        let mut p = build_program(source, &mut backend);
        // Program without runtime rejects capture & restore.
        assert!(p.capture_full_vm_state(|_| None, |_| None).is_none());
        assert!(!p.restore_full_vm_state(&FullVmProgramSnapshot::default(), |_| None, |_| None));

        assert_eq!(p.init_fresh_runtime(&mut backend).unwrap().errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.float_count = 4;
            fields.floats = Some(vec![9.0, 8.0, 7.0, 6.0].into_boxed_slice());
        }

        let max_pc = p.runtime().unwrap().instructions.active().len() as u32;
        let snap = FullVmProgramSnapshot {
            pc: 9999,
            elapsed: 50,
            command_time: 10,
            event_time: 20,
            event_command_time: 30,
            continuation: false,
            in_block: true,
            block_mode: 99,
            ai_priority: 250,
            gosub_stack: vec![0, 5000, max_pc],
            floats: vec![2.5, f32::NAN, f32::INFINITY],
            actor_reg_names: vec![Some("missing_actor".to_string())],
            frame_reg_names: vec![Some("missing_frame".to_string())],
        };
        assert!(p.restore_full_vm_state(&snap, |_| None, |_| None));
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(fields.program_counter(), max_pc);
        assert_eq!(fields.gosub_stack, vec![0, max_pc, max_pc]);
        assert_eq!(fields.flags.block_mode, BLOCK_MODE_NONE);
        assert_eq!(fields.ai_priority(), 0.0);
        assert_eq!(fields.floats.as_deref().unwrap(), &[2.5, 0.0, 0.0, 0.0]);
        assert_eq!(fields.get_actor_reg(0), None);
        assert_eq!(fields.get_frame_reg(0), None);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn direct_remote_reg_writes_and_restore_preserve_high_slots_and_end_pc() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 2\ndim_act 70\ndim_frm 70\nend";
        let mut p = build_program(source, &mut backend);
        assert_eq!(p.init_fresh_runtime(&mut backend).unwrap().errors, 0);

        let a_low = ActorReferenceId::from_existing(101);
        let a_high = ActorReferenceId::from_existing(202);
        let f_high = FrameReferenceId::from_existing(303);
        let instr_count = p.runtime().unwrap().instructions.active().len() as u32;
        {
            let rt = p.runtime.as_mut().unwrap();
            rt.fields.float_count = 2;
            rt.fields.floats = Some(vec![1.0, 2.0].into_boxed_slice());
            let mut actors = vec![RuntimeReferenceSlot::Uninitialized; 70];
            actors[0] = RuntimeReferenceSlot::Reference(a_low);
            actors[68] = RuntimeReferenceSlot::Reference(a_high);
            rt.fields.actor_count = 70;
            rt.fields.actors = Some(actors.into_boxed_slice());
            let mut frames = vec![RuntimeReferenceSlot::Uninitialized; 70];
            frames[69] = RuntimeReferenceSlot::Reference(f_high);
            rt.fields.frame_count = 70;
            rt.fields.frames = Some(frames.into_boxed_slice());
            rt.fields.scheduler.program_counter = instr_count;
            rt.fields.last_pc = instr_count - 1;
            rt.fields.flags.stop_at_return = true;
            rt.fields.command_budget_bits = 0.37f32.to_bits();
        }

        // Direct remote writes work past index 64 and preserve all untouched state.
        let a_new = ActorReferenceId::from_existing(404);
        let f_new = FrameReferenceId::from_existing(505);
        assert!(p.set_remote_float_reg(1, 9.25));
        assert!(p.set_remote_actor_reg(67, Some(a_new)));
        assert!(p.set_remote_frame_reg(66, Some(f_new)));
        assert!(!p.set_remote_actor_reg(70, Some(a_new)));
        {
            let rt = p.runtime().unwrap();
            assert_eq!(rt.fields.program_counter(), instr_count);
            assert_eq!(rt.fields.last_pc, instr_count - 1);
            assert!(rt.fields.flags.stop_at_return);
            assert_eq!(rt.fields.command_budget_bits, 0.37f32.to_bits());
            assert_eq!(rt.fields.floats.as_deref(), Some(&[1.0, 9.25][..]));
            assert_eq!(
                rt.fields.actors.as_deref().unwrap()[2],
                RuntimeReferenceSlot::Uninitialized
            );
            assert_eq!(rt.fields.get_actor_reg(67), Some(a_new));
            assert_eq!(rt.fields.get_actor_reg(68), Some(a_high));
            assert_eq!(rt.fields.get_frame_reg(66), Some(f_new));
            assert_eq!(rt.fields.get_frame_reg(69), Some(f_high));
        }

        // `restore_full_vm_state` keeps `pc == count` and preserves trailing slots >= 64.
        let snap = p
            .capture_full_vm_state(|id| (id == a_low).then(|| "a_low".to_string()), |_| None)
            .expect("Ready program captures snapshot");
        assert_eq!(snap.pc, instr_count);
        assert_eq!(
            snap.actor_reg_names.len(),
            crate::original_program::owned_runtime::vm_snapshot::FULL_VM_MAX_REG_REFS
        );
        assert_eq!(
            snap.frame_reg_names.len(),
            crate::original_program::owned_runtime::vm_snapshot::FULL_VM_MAX_REG_REFS
        );
        assert!(p.restore_full_vm_state(
            &snap,
            |name| (name == "a_low").then_some(a_low),
            |_| None,
        ));
        {
            let rt = p.runtime().unwrap();
            assert_eq!(
                rt.fields.program_counter(),
                instr_count,
                "finished script at pc == count must not be rewound"
            );
            assert_eq!(rt.fields.get_actor_reg(0), Some(a_low));
            assert_eq!(rt.fields.get_actor_reg(67), Some(a_new));
            assert_eq!(rt.fields.get_actor_reg(68), Some(a_high));
            assert_eq!(rt.fields.get_frame_reg(66), Some(f_new));
            assert_eq!(rt.fields.get_frame_reg(69), Some(f_high));
        }

        // Direct remote writes also succeed on `Done` programs.
        p.runtime.as_mut().unwrap().stage = RuntimeStage::Done;
        assert!(p.set_remote_float_reg(0, -4.5));
        assert!(p.set_remote_actor_reg(68, None));
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref(),
            Some(&[-4.5, 9.25][..])
        );
        assert_eq!(p.runtime().unwrap().fields.get_actor_reg(68), None);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn weather_setparam_int_param_from_negative_float_register_preserves_signed_bits() {
        let mut backend = TestBackend::default();
        let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = -3.0\nweather_setparam ON, flt[0]\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();
        assert!(backend.events.contains(&RuntimeEffect::WeatherSetParam {
            param: 0,
            value_bits: (-3i32) as u32,
        }));
        p.discard_runtime_host().unwrap();
    }
}

#[cfg(test)]
mod m59a_tests {
    use super::super::*;
    use crate::entity_actor::EntityProcessState;
    use crate::script_lookup::{LookupError, LookupWorldBackend};
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    struct M59aWorld {
        states: HashMap<ActorReferenceId, EntityProcessState>,
        humans: HashSet<ActorReferenceId>,
        world_positions: HashMap<FrameReferenceId, [f32; 3]>,
    }

    impl LookupWorldBackend for M59aWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            true
        }
        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            Err(LookupError::StaleActor(actor))
        }
        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Ok(&[])
        }
        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn scene(&self) -> Result<crate::frame_lookup::SceneRoots, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn load_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
        ) -> Result<EntityProcessState, LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            Ok(self.states.get(&actor).copied().unwrap_or_default())
        }
        fn store_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
            state: &EntityProcessState,
        ) -> Result<(), LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            self.states.insert(actor, *state);
            Ok(())
        }
        fn human_car(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<Option<ActorReferenceId>>, LookupError> {
            Ok(self.humans.contains(&actor).then_some(None))
        }
        fn frame_world_position(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<[f32; 3], LookupError> {
            self.world_positions
                .get(&frame)
                .copied()
                .ok_or(LookupError::UnsupportedWorldBackend)
        }
    }

    #[derive(Default)]
    struct M59aBackend {
        next: u64,
        events: Vec<RuntimeEffect>,
        full_model_names: Vec<Vec<u8>>,
        world: M59aWorld,
        near_actor_calls: Vec<(ActorReferenceId, i32, Option<ActorReferenceId>)>,
        near_actor_results: HashMap<i32, Option<ActorReferenceId>>,
        local_positions: HashMap<FrameReferenceId, [f32; 3]>,
        area_results: HashMap<FrameReferenceId, Option<bool>>,
        area_calls: Vec<(FrameReferenceId, [f32; 3])>,
        active_camera: Option<FrameReferenceId>,
        enemy_states: HashMap<ActorReferenceId, u32>,
        watch_calls: Vec<(ActorReferenceId, ActorReferenceId, f32, f32)>,
        watch_result: bool,
    }

    impl ProgramBackend for M59aBackend {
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

    impl RuntimeBackend for M59aBackend {
        fn effect(
            &mut self,
            fields: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            if matches!(effect, RuntimeEffect::HumanChangeModel { .. }) {
                if let Some(name) = fields.human_change_model_name() {
                    self.full_model_names.push(name.to_vec());
                }
            }
            self.events.push(effect);
            Ok(())
        }

        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }

        fn script_find_near_actor(
            &mut self,
            source: ActorReferenceId,
            actor_type: i32,
            exclude: Option<ActorReferenceId>,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            self.near_actor_calls.push((source, actor_type, exclude));
            Ok(self.near_actor_results.get(&actor_type).copied().flatten())
        }

        fn script_frame_local_pos(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<[f32; 3], RuntimeError> {
            Ok(self
                .local_positions
                .get(&frame)
                .copied()
                .unwrap_or([0.0; 3]))
        }

        fn script_is_point_in_area(
            &mut self,
            frame: FrameReferenceId,
            point: [f32; 3],
        ) -> Result<Option<bool>, RuntimeError> {
            self.area_calls.push((frame, point));
            Ok(self.area_results.get(&frame).copied().flatten())
        }

        fn script_active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
            Ok(self.active_camera)
        }

        fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
            Ok(self.enemy_states.get(&actor).copied().unwrap_or(0))
        }

        fn enemy_can_see(
            &mut self,
            observer: ActorReferenceId,
            target: ActorReferenceId,
            max_dist: f32,
            fov_cos: f32,
        ) -> Result<bool, RuntimeError> {
            self.watch_calls.push((observer, target, max_dist, fov_cos));
            Ok(self.watch_result)
        }
    }

    fn build_program(source: &[u8], backend: &mut M59aBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m59a_runtime_effect_size_within_80_bytes() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect grew to {} bytes (limit 80)",
            std::mem::size_of::<RuntimeEffect>()
        );
    }

    #[test]
    fn m59a_top16_base_opcodes_and_group_disband_compile_and_execute() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(700);
        let human = ActorReferenceId::from_existing(701);
        let car = ActorReferenceId::from_existing(702);
        let found_car = ActorReferenceId::from_existing(703);
        let frm_lit = FrameReferenceId::from_existing(801);
        let frm_exit = FrameReferenceId::from_existing(802);
        let frm_area_in = FrameReferenceId::from_existing(803);
        let frm_area_out = FrameReferenceId::from_existing(804);
        let frm_non_area = FrameReferenceId::from_existing(805);
        let frm_cam = FrameReferenceId::from_existing(806);

        backend.world.humans.insert(human);
        backend.near_actor_results.insert(4, Some(found_car)); // ACTOR_CAR
        backend.near_actor_results.insert(0x1b, None); // ACTOR_ENTITY miss
        backend.local_positions.insert(frm_lit, [1.5, 2.5, -3.5]);
        backend
            .world
            .world_positions
            .insert(frm_lit, [10.0, 20.0, 30.0]);
        backend.area_results.insert(frm_area_in, Some(true));
        backend.area_results.insert(frm_area_out, Some(false));
        backend.area_results.insert(frm_non_area, None);
        backend.active_camera = Some(frm_cam);

        let long_model = "models/characters/very_long_disguise_model_name_54.i3d";
        assert!(long_model.len() > 48 && long_model.len() < 64);

        let source = format!(
            concat!(
                "commandblock 1\n",
                "dim_flt 12\n",
                "let flt[6] = 9.0\n",
                "let flt[7] = 9.0\n",
                "let flt[8] = 9.0\n",
                "let flt[9] = 4.0\n",
                "let flt[10] = 5.0\n",
                "let flt[11] = 12.0\n",
                "setlmlevel 0, 2\n",
                "disablecolls 0\n",
                "findnearactor 0, 2, Car\n",
                "findnearactor 0, 3, Enemy\n",
                "wingman_delindicator 0, 1\n",
                "human_changemodel 0, \"TommySailor.i3d\"\n",
                "human_changemodel 0, \"{long_model}\"\n",
                "human_death 0\n",
                "car_setspeed 1, 72\n",
                "human_fromcar 0, 1\n",
                "get_pm_numpredators 0, 9\n",
                "get_pm_numpredators 1, 10\n",
                "settankhitcount 1, 3\n",
                "destroy_physicalobject 1\n",
                "human_stoptalk 0\n",
                "cardamagevisible 1\n",
                "cardamagevisible 0\n",
                "frm_getpos 0, 0\n",
                "frm_getworldpos 0, 3\n",
                "ispointinarea 3, 2, 6\n",
                "ispointinarea 3, 3, 7\n",
                "ispointinarea 3, 4, 8\n",
                "getactivecamera 5\n",
                "group_disband 11\n",
                "commandblock 0"
            ),
            long_model = long_model
        );

        let mut p = build_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 4;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(human),
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(car),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 6;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(frm_lit),
                    RuntimeReferenceSlot::Reference(frm_exit),
                    RuntimeReferenceSlot::Reference(frm_area_in),
                    RuntimeReferenceSlot::Reference(frm_area_out),
                    RuntimeReferenceSlot::Reference(frm_non_area),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        // FINDNEARACTOR: reg 2 receives found_car, reg 3 cleared to Empty on miss.
        assert_eq!(fields.get_actor_reg(2), Some(found_car));
        assert_eq!(fields.get_actor_reg(3), None);
        assert_eq!(
            backend.near_actor_calls,
            vec![(human, 4, Some(owner)), (human, 0x1b, Some(owner))]
        );

        // FRM_GETPOS (local) -> flt[0..3], FRM_GETWORLDPOS (world) -> flt[3..6].
        let floats = fields.floats.as_deref().unwrap();
        assert_eq!(&floats[0..3], &[1.5, 2.5, -3.5]);
        assert_eq!(&floats[3..6], &[10.0, 20.0, 30.0]);

        // ISPOINTINAREA: inside -> 1.0, outside -> 0.0, non-area -> preserved (9.0).
        assert_eq!(floats[6], 1.0);
        assert_eq!(floats[7], 0.0);
        assert_eq!(floats[8], 9.0);
        assert_eq!(
            backend.area_calls,
            vec![
                (frm_area_in, [10.0, 20.0, 30.0]),
                (frm_area_out, [10.0, 20.0, 30.0]),
                (frm_non_area, [10.0, 20.0, 30.0]),
            ]
        );

        // GET_PM_NUMPREDATORS zeroes both before checking human type, and only emits for human.
        assert_eq!(floats[9], 0.0);
        assert_eq!(floats[10], 0.0);
        assert!(backend
            .events
            .contains(&RuntimeEffect::GetPoliceNumPredators {
                human: human.identity(),
                float_register: 9,
            }));
        assert!(!backend
            .events
            .contains(&RuntimeEffect::GetPoliceNumPredators {
                human: car.identity(),
                float_register: 10,
            }));

        // GETACTIVECAMERA stores active camera frame in frm[5].
        assert_eq!(fields.get_frame_reg(5), Some(frm_cam));

        // Verify all emitted effects.
        assert!(backend.events.contains(&RuntimeEffect::SetLmLevel {
            frame: frm_lit,
            level: 2,
        }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::DisableColls { frame: frm_lit }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::WingmanDelIndicator {
                actor: human,
                slot: 1,
            }));
        let mut expected_name = [0u8; 48];
        expected_name[..15].copy_from_slice(b"TommySailor.i3d");
        assert!(backend.events.contains(&RuntimeEffect::HumanChangeModel {
            actor: human,
            name: expected_name,
            name_len: 15,
        }));
        assert_eq!(
            backend.full_model_names,
            vec![b"TommySailor.i3d".to_vec(), long_model.as_bytes().to_vec()]
        );
        assert!(backend
            .events
            .contains(&RuntimeEffect::HumanDeath { actor: human }));
        assert!(backend.events.contains(&RuntimeEffect::CarSetSpeed {
            car,
            speed_mps_bits: (72.0f32 / 3.6).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::HumanFromCar {
            human,
            frame: frm_exit,
        }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::SetTankHitCount { car, count: 3 }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::DestroyPhysicalObject { frame: frm_exit }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::HumanStopTalk { actor: human }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::CarDamageVisible(true)));
        assert!(backend
            .events
            .contains(&RuntimeEffect::CarDamageVisible(false)));
        assert!(backend
            .events
            .contains(&RuntimeEffect::GroupDisband { group_id: 12 }));

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_base_opcodes_reject_malformed_parameters_and_handle_aliasing() {
        for invalid in [
            "human_changemodel 0, unquoted",
            "human_changemodel 0",
            "human_changemodel 0, \"a\", 1",
            "car_setspeed 0",
            "car_setspeed 0, 50, 1",
            "findnearactor 0, 1",
            "findnearactor 0, 1, Car, 2",
            "ispointinarea 0, 1",
            "group_disband",
            "group_disband 0, 1",
        ] {
            let mut backend = M59aBackend::default();
            let src = format!("{invalid}\nend");
            let mut p = build_program(src.as_bytes(), &mut backend);
            let progress = p.init_fresh_runtime(&mut backend).unwrap();
            assert_eq!((progress.accepted, progress.errors), (1, 1), "{invalid}");
            p.discard_runtime_host().unwrap();
        }

        // Aliasing test: ISPOINTINAREA with result_reg == point_reg reads [x, y, z] before writing result.
        let mut backend = M59aBackend::default();
        let area = FrameReferenceId::from_existing(810);
        backend.area_results.insert(area, Some(true));
        let mut p = build_program(
            b"commandblock 1\ndim_flt 3\nlet flt[0] = 3.0\nlet flt[1] = 4.0\nlet flt[2] = 5.0\nispointinarea 0, 0, 0\ncommandblock 0",
            &mut backend,
        );
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.frame_count = 1;
            fields.frames = Some(vec![RuntimeReferenceSlot::Reference(area)].into_boxed_slice());
        }
        p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut backend)
            .unwrap();
        assert_eq!(backend.area_calls, vec![(area, [3.0, 4.0, 5.0])]);
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref().unwrap(),
            &[1.0, 4.0, 5.0]
        );
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_entity_and_ai_group_opcodes_bare_and_bracketed_syntax() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(900);
        let car = ActorReferenceId::from_existing(901);
        let target = ActorReferenceId::from_existing(902);
        let dest_frame = FrameReferenceId::from_existing(950);
        backend.world.states.insert(
            owner,
            EntityProcessState {
                process_flags: 0,
                visibility_bits: crate::entity_actor::game_init::ENTITYF_NORETURNFROMPANIC,
                shut_up: 0,
            },
        );

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 3\n",
            "let flt[0] = 7.0\n",
            "let flt[1] = 42.0\n",
            "enemy_car_escape 0, 1, 0\n",
            "entity_car_escape act[0], act[1], frm[0], stop\n",
            "enemy_car_escape act[0], act[1], frm[0], 45.0, 500.0, 1.5\n",
            "enemy_car_escape 0, 1, 0, STOP, 60.0, 800.0, 2.0\n",
            "entity_setstate SLEEP\n",
            "enemy_setstate FREEZE, 3.5\n",
            "entity_setstate RUNAWAY\n",
            "entity_setstate HOSTILE, 12.0\n",
            "entity_setstate SEARCH\n",
            "entity_block_checkpoint 123\n",
            "enemy_block_checkpoint flt[1]\n",
            "enemy_group_addcar 0, 0\n",
            "entity_group_addcar flt[0], act[0], 0.75\n",
            "enemy_group_addcar bogus, act[0]\n",
            "enemy_group_chcipni_hajzle 0, 1\n",
            "entity_group_chcipni_hajzle flt[0], act[1]\n",
            "commandblock 0"
        );

        let mut p = build_program(source.as_bytes(), &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 1;
            fields.frames =
                Some(vec![RuntimeReferenceSlot::Reference(dest_frame)].into_boxed_slice());
        }

        // Each ENEMY_CAR_ESCAPE parks with ESCRIPTF_JOB_RUNNING (0x800) until the
        // escape AI signals ESCRIPTF_JOB_DONE2 (0x400), then advances to the next.
        let mut parked_escapes = 0usize;
        for _ in 0..32 {
            p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
                .unwrap();
            let state = backend.world.states.get_mut(&owner).unwrap();
            if state.process_flags & 0x800 != 0 {
                parked_escapes += 1;
                state.process_flags |= 0x400;
            }
        }
        assert_eq!(parked_escapes, 4);

        // ENTITY_SETSTATE sets ai_flags |= ENTITYF_NOSTATESWITCH (0x2), preserving prior bits.
        assert_ne!(
            backend.world.states[&owner].visibility_bits
                & crate::entity_actor::game_init::ENTITYF_NOSTATESWITCH,
            0
        );

        // Verify all 4 ENEMY_CAR_ESCAPE arities.
        let escapes: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityCarEscape { .. }))
            .collect();
        assert_eq!(
            escapes,
            vec![
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: false,
                    speed_bits: 30.0f32.to_bits(),
                    dist_bits: 1000.0f32.to_bits(),
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: true,
                    speed_bits: 30.0f32.to_bits(),
                    dist_bits: 1000.0f32.to_bits(),
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: false,
                    speed_bits: 45.0f32.to_bits(),
                    dist_bits: 500.0f32.to_bits(),
                    factor_bits: 1.5f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: true,
                    speed_bits: 60.0f32.to_bits(),
                    dist_bits: 800.0f32.to_bits(),
                    factor_bits: 2.0f32.to_bits(),
                },
            ]
        );

        // Verify all 5 ENTITY_SETSTATE keyword mappings.
        let set_states: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntitySetState { .. }))
            .collect();
        assert_eq!(
            set_states,
            vec![
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 0,
                    substate: 2,
                    time_bits: 0.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 4,
                    substate: 1,
                    time_bits: 3.5f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 4,
                    substate: 0,
                    time_bits: 0.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 2,
                    substate: 2,
                    time_bits: 12.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 2,
                    substate: 0,
                    time_bits: 0.0f32.to_bits(),
                },
            ]
        );

        // Verify ENTITY_BLOCK_CHECKPOINT literal and float-register forms.
        let checkpoints: Vec<u16> = backend
            .events
            .iter()
            .filter_map(|e| match *e {
                RuntimeEffect::EntityBlockCheckpoint { actor, node_id } if actor == owner => {
                    Some(node_id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(checkpoints, vec![123, 42]);

        // Verify ENEMY_GROUP_ADDCAR default + explicit factor, ignoring bogus token.
        let add_cars: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityGroupAddCar { .. }))
            .collect();
        assert_eq!(
            add_cars,
            vec![
                RuntimeEffect::EntityGroupAddCar {
                    actor: owner,
                    group_id: 7,
                    car,
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityGroupAddCar {
                    actor: owner,
                    group_id: 7,
                    car,
                    factor_bits: 0.75f32.to_bits(),
                },
            ]
        );

        // Verify ENEMY_GROUP_CHCIPNI_HAJZLE bare and bracketed forms.
        let attacks: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityGroupChcipniHajzle { .. }))
            .collect();
        assert_eq!(
            attacks,
            vec![
                RuntimeEffect::EntityGroupChcipniHajzle {
                    actor: owner,
                    group_id: 7,
                    target,
                },
                RuntimeEffect::EntityGroupChcipniHajzle {
                    actor: owner,
                    group_id: 7,
                    target,
                },
            ]
        );

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_enemy_getstate_and_enemy_watch_query_live_lookup_methods() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(910);
        let watcher = ActorReferenceId::from_existing(911);
        let target = ActorReferenceId::from_existing(912);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());
        // Raw STOPPED + FIGHT (10003) should normalize to 3.0.
        backend.enemy_states.insert(owner, 10_003);
        backend.watch_result = true;

        let source = b"commandblock 1\ndim_flt 2\nenemy_getstate flt[0]\nenemy_watch act[0], act[1], flt[1], 0.65, 35.0\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(watcher),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut backend)
            .unwrap();

        let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
        assert_eq!(floats[0], 3.0);
        assert_eq!(floats[1], 1.0);
        assert_eq!(backend.watch_calls, vec![(watcher, target, 35.0, 0.65)]);
        p.discard_runtime_host().unwrap();
    }

    #[derive(Default)]
    struct M62aBackend {
        next: u64,
        world: M59aWorld,
        events: Vec<RuntimeEffect>,
        frame_on: HashMap<FrameReferenceId, bool>,
        airplane_destroyed: HashMap<ActorReferenceId, Option<bool>>,
        wagon_last_node: HashMap<ActorReferenceId, Option<i32>>,
        car_in_water: HashMap<ActorReferenceId, Option<bool>>,
        duplicate_result: HashMap<(ActorReferenceId, bool), Option<ActorReferenceId>>,
        duplicate_calls: Vec<(ActorReferenceId, bool)>,
        human_box: HashMap<ActorReferenceId, Option<Option<i32>>>,
        ctrl_values: HashMap<(i32, bool), f32>,
        ctrl_calls: Vec<(i32, bool)>,
        telephone_frames: HashSet<FrameReferenceId>,
        pumper_status: HashMap<u32, i32>,
        car_boxes: HashMap<(ActorReferenceId, i32), Option<i32>>,
        human_anim_id: HashMap<ActorReferenceId, Option<i32>>,
        valid_taxi_passenger: bool,
        remote_programs: HashMap<ActorReferenceId, CProgram>,
        leased_actors: HashMap<ActorReferenceId, ProgramVtable>,
    }

    impl ProgramBackend for M62aBackend {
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

    impl RuntimeBackend for M62aBackend {
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            self.events.push(effect);
            Ok(())
        }
        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }
        fn script_register_source(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<ScriptRegisterSource<'_>, RuntimeError> {
            if let Some(&vtable) = self.leased_actors.get(&actor) {
                return Ok(ScriptRegisterSource::Leased(vtable));
            }
            if let Some(program) = self.remote_programs.get(&actor) {
                return Ok(ScriptRegisterSource::Stored(program));
            }
            Ok(ScriptRegisterSource::Unscripted)
        }
        fn script_frame_is_on(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
            Ok(self.frame_on.get(&frame).copied().unwrap_or(false))
        }
        fn script_airplane_is_destroyed(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.airplane_destroyed.get(&actor).copied().flatten())
        }
        fn script_wagon_last_node(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.wagon_last_node.get(&actor).copied().flatten())
        }
        fn script_car_in_water(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.car_in_water.get(&actor).copied().flatten())
        }
        fn script_actor_duplicate(
            &mut self,
            source: ActorReferenceId,
            plain_actor: bool,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            self.duplicate_calls.push((source, plain_actor));
            Ok(self
                .duplicate_result
                .get(&(source, plain_actor))
                .copied()
                .flatten())
        }
        fn script_human_have_box(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<Option<i32>>, RuntimeError> {
            Ok(self.human_box.get(&actor).copied().flatten())
        }
        fn script_ctrl_read(
            &mut self,
            control_id: i32,
            pressed: bool,
        ) -> Result<f32, RuntimeError> {
            self.ctrl_calls.push((control_id, pressed));
            Ok(self
                .ctrl_values
                .get(&(control_id, pressed))
                .copied()
                .unwrap_or(0.0))
        }
        fn script_frame_is_telephone(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<bool, RuntimeError> {
            Ok(self.telephone_frames.contains(&frame))
        }
        fn script_pumper_can_work(&mut self, pumper_id: u32) -> Result<i32, RuntimeError> {
            Ok(self.pumper_status.get(&pumper_id).copied().unwrap_or(-1))
        }
        fn script_car_box_count(
            &mut self,
            car: ActorReferenceId,
            group_id: i32,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.car_boxes.get(&(car, group_id)).copied().flatten())
        }
        fn script_human_act_anim_id(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.human_anim_id.get(&actor).copied().flatten())
        }
        fn script_is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
            Ok(self.valid_taxi_passenger)
        }
    }

    fn build_m62a_program(source: &[u8], backend: &mut M62aBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m62a_runtime_effect_size_remains_within_80_bytes() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect grew to {} bytes (limit 80)",
            std::mem::size_of::<RuntimeEffect>()
        );
    }

    #[test]
    fn m62a_setpiece_chapter_and_mode_base_opcodes_compile_and_execute() {
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(1000);
        let plane = ActorReferenceId::from_existing(1001);
        let wagon = ActorReferenceId::from_existing(1002);
        let car = ActorReferenceId::from_existing(1003);
        let human = ActorReferenceId::from_existing(1004);
        let bridge = ActorReferenceId::from_existing(1005);
        let dup_out = ActorReferenceId::from_existing(1006);
        let frm_on = FrameReferenceId::from_existing(2001);
        let frm_off = FrameReferenceId::from_existing(2002);
        let frm_phone = FrameReferenceId::from_existing(2003);
        let frm_swing = FrameReferenceId::from_existing(2004);

        backend.frame_on.insert(frm_on, true);
        backend.frame_on.insert(frm_off, false);
        backend.airplane_destroyed.insert(plane, Some(true));
        backend.airplane_destroyed.insert(car, None);
        backend.wagon_last_node.insert(wagon, Some(14));
        backend.car_in_water.insert(car, Some(true));
        backend.duplicate_result.insert((car, false), Some(dup_out));
        backend.duplicate_result.insert((plane, true), None);
        backend.human_box.insert(human, Some(Some(5)));
        backend.human_box.insert(car, None);
        backend.ctrl_values.insert((0x0c, false), 0.75); // FIRE
        backend.ctrl_values.insert((0x29, true), 1.0); // HANDBRAKE
        backend.telephone_frames.insert(frm_phone);
        backend.pumper_status.insert(7, 1);
        backend.pumper_status.insert(8, 0);
        backend.car_boxes.insert((car, 3), Some(6));
        backend.human_anim_id.insert(human, Some(42));
        backend.valid_taxi_passenger = true;

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 20\n",
            "let flt[2] = 99.0\n",
            "let flt[4] = 99.0\n",
            "let flt[7] = 99.0\n",
            "let flt[13] = 99.0\n",
            // Airplanes: 54, 55, 145, 341
            "airplane_start 0, 2, 180.0\n",
            "airplane_start2 0\n",
            "airplane_isdestroyed 0, 0\n",
            "airplane_isdestroyed 2, 2\n",
            "airplaneshowdamage 0, 1\n",
            // Frame / Wagons: 16, 160, 161
            "frm_ison 0, 1\n",
            "frm_ison 1, 3\n",
            "frm_ison 4, 4\n",
            "wagon_setevent 1, 77\n",
            "wagon_getlastnode 1, 5\n",
            // Crates / Trucks / Car Props: 141, 162, 173, 222, 338, 390
            "car_setdooropen 2, 1, 150.0\n",
            "car_setdooropen 2, 0, -25.0\n",
            "car_setdooropen 2, -1, 50.0\n",
            "car_setspeccoll 2, 1\n",
            "setmodeltocar 0\n",
            "human_havebox 3, 6\n",
            "human_havebox 2, 7\n",
            "human_havebox 3, 8, 9\n",
            "human_entertotruck 3, 2, 1\n",
            "poczkurvenychbedencar 2, 10, 3\n",
            // Steamboat / Bridge / Camera Swing: 53, 302, 316
            "camera_setswing 1, 45.0, 3\n",
            "camera_setswing 0, 0.0, 99\n",
            "setplayerwfallevent 3, 55\n",
            "setplayerwfallevent 99, 55\n",
            "bridge_shutdown 4, 1\n",
            // Actor Dup / Del / NPC Kill / M7 Police: 219, 220, 342, 393
            "actor_duplicate 2, 5, 0\n",
            "actor_duplicate 0, 6, 1\n",
            "actor_delete 5\n",
            "setnpckillevent 3, 88, \"enemy_guard\"\n",
            "m7_zastavzkurvenepolise\n",
            // Tutorial / Freeride / Extreme: 203, 297, 298, 314, 328, 368, 384, 391, 394
            "car_inwater 2, 11\n",
            "ctrl_read 12, FIRE\n",
            "ctrl_read 13, UNKNOWN_CTRL\n",
            "ctrl_readex 14, handbrake\n",
            "frameistelephone 2, 15\n",
            "frameistelephone 4, 16\n",
            "citycaching_tick\n",
            "taxidriver_enable 1\n",
            "pumper_canwork 7, 17\n",
            "pumper_canwork 8, 18\n",
            "human_getactanimid 3, 19\n",
            "isvalidtaxipassenger 9\n",
            "commandblock 0"
        );

        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 7;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(plane),
                    RuntimeReferenceSlot::Reference(wagon),
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Reference(human),
                    RuntimeReferenceSlot::Reference(bridge),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(car), // cleared by ACTOR_DUPLICATE miss
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 5;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(frm_on),
                    RuntimeReferenceSlot::Reference(frm_off),
                    RuntimeReferenceSlot::Reference(frm_phone),
                    RuntimeReferenceSlot::Reference(frm_swing),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        let flts = fields.floats.as_deref().unwrap();
        // AIRPLANE_ISDESTROYED: airplane -> 1.0, non-airplane preserves 99.0.
        assert_eq!(flts[0], 1.0);
        assert_eq!(flts[2], 99.0);
        // FRM_ISON: on -> 1.0, off -> 0.0, null frame preserves 99.0.
        assert_eq!(flts[1], 1.0);
        assert_eq!(flts[3], 0.0);
        assert_eq!(flts[4], 99.0);
        // WAGON_GETLASTNODE: 14.0.
        assert_eq!(flts[5], 14.0);
        // HUMAN_HAVEBOX: 2-arg -> 1.0, non-human preserves 99.0, 3-arg quirk writes box_index (5.0) to flt[8].
        assert_eq!(flts[6], 1.0);
        assert_eq!(flts[7], 99.0);
        assert_eq!(flts[8], 5.0);
        // ISVALIDTAXIPASSENGER -> flt[9] = 1.0.
        assert_eq!(flts[9], 1.0);
        // POCZKURVENYCHBEDENCAR -> 6.0.
        assert_eq!(flts[10], 6.0);
        // CAR_INWATER -> 1.0.
        assert_eq!(flts[11], 1.0);
        // CTRL_READ / CTRL_READEX: FIRE -> 0.75, unknown (-1) preserves 99.0, HANDBRAKE -> 1.0.
        assert_eq!(flts[12], 0.75);
        assert_eq!(flts[13], 99.0);
        assert_eq!(flts[14], 1.0);
        assert_eq!(backend.ctrl_calls, vec![(0x0c, false), (0x29, true)]);
        // FRAMEISTELEPHONE: phone -> 1.0, null frame -> 0.0.
        assert_eq!(flts[15], 1.0);
        assert_eq!(flts[16], 0.0);
        // PUMPER_CANWORK: id 7 -> 1.0, id 8 -> 0.0.
        assert_eq!(flts[17], 1.0);
        assert_eq!(flts[18], 0.0);
        // HUMAN_GETACTANIMID: 42.0.
        assert_eq!(flts[19], 42.0);

        // ACTOR_DUPLICATE: reg 5 receives dup_out, reg 6 cleared to Empty on miss.
        assert_eq!(fields.get_actor_reg(5), Some(dup_out));
        assert_eq!(fields.get_actor_reg(6), None);
        assert_eq!(backend.duplicate_calls, vec![(car, false), (plane, true)]);

        // Verify all emitted SetpieceOp and SetNpcKillEvent effects.
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneStart,
            target: SetpieceTarget::Actor(plane),
            arg0: 2,
            arg1: 0,
            arg2_bits: (180.0f32 / 3.6).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneStart2,
            target: SetpieceTarget::Actor(plane),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneShowDamage,
            target: SetpieceTarget::Actor(plane),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::WagonSetEvent,
            target: SetpieceTarget::ActorPair(wagon, owner),
            arg0: 77,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetDoorOpen,
            target: SetpieceTarget::Actor(car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 1.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetDoorOpen,
            target: SetpieceTarget::Actor(car),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0.0f32.to_bits(),
        }));
        // Negative seat must NOT emit CarSetDoorOpen.
        assert!(!backend.events.iter().any(|e| matches!(
            e,
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::CarSetDoorOpen,
                arg0: -1,
                ..
            }
        )));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetSpecColl,
            target: SetpieceTarget::Actor(car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetModelToCar,
            target: SetpieceTarget::Frame(frm_on),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::HumanEnterToTruck,
            target: SetpieceTarget::ActorPair(human, car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CameraSetSwing,
            target: SetpieceTarget::Frame(frm_swing),
            arg0: 1,
            arg1: 0,
            arg2_bits: (45.0f32 * 0.01).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CameraSetSwing,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetPlayerWFallEvent,
            target: SetpieceTarget::Actor(human),
            arg0: 55,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetPlayerWFallEvent,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::BridgeShutdown,
            target: SetpieceTarget::Actor(bridge),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::ActorDelete,
            target: SetpieceTarget::Actor(dup_out),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        let mut expected_kill_name = [0u8; 32];
        expected_kill_name[..11].copy_from_slice(b"enemy_guard");
        assert!(backend.events.contains(&RuntimeEffect::SetNpcKillEvent {
            actor: human,
            event_id: 88,
            name: expected_kill_name,
            name_len: 11,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::M7StopMotorizedPolice,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CityCachingTick,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::TaxiDriverEnable,
            target: SetpieceTarget::None,
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m62a_remote_register_reads_and_writes_cover_stored_self_and_unscripted() {
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(3000);
        let peer = ActorReferenceId::from_existing(3001);
        let unscripted = ActorReferenceId::from_existing(3002);
        let remote_actor_val = ActorReferenceId::from_existing(3003);
        let local_actor_val = ActorReferenceId::from_existing(3004);
        let remote_frame_val = FrameReferenceId::from_existing(4001);
        let local_frame_val = FrameReferenceId::from_existing(4002);

        // Prepare stored peer CProgram with populated registers.
        let mut peer_prog = build_m62a_program(b"end", &mut backend);
        peer_prog.set_owner(Some(peer)).unwrap();
        peer_prog.init_fresh_runtime(&mut backend).unwrap();
        {
            let fields = &mut peer_prog.runtime.as_mut().unwrap().fields;
            fields.frame_count = 2;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(remote_frame_val),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(remote_actor_val),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }
        backend.remote_programs.insert(peer, peer_prog);
        backend.leased_actors.insert(owner, ProgramVtable::Base);

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 3\n",
            "let flt[0] = 12.5\n",
            // GET_REMOTE_FRAME / GET_REMOTE_ACTOR from peer, unscripted, and self (leased)
            "get_remote_frame 1, 1, 0\n",
            "get_remote_frame 2, 2, 0\n",
            "get_remote_frame 3, 0, 0\n",
            "get_remote_actor 4, 1, 0\n",
            "get_remote_actor 5, 2, 0\n",
            "get_remote_actor 6, 0, 3\n",
            // SET_REMOTE_FLOAT/FRAME/ACTOR to peer (emits effect) and self (direct mutation)
            "set_remote_float 0, 1, 4\n",
            "set_remote_float 0, 0, 2\n",
            "set_remote_frame 0, 1, 5\n",
            "set_remote_frame 4, 1, 6\n",
            "set_remote_frame 0, 0, 4\n",
            "set_remote_actor 3, 1, 7\n",
            "set_remote_actor 7, 1, 8\n",
            "set_remote_actor 3, 0, 7\n",
            "commandblock 0"
        );

        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 8;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(owner),      // act[0] = self
                    RuntimeReferenceSlot::Reference(peer),       // act[1] = peer
                    RuntimeReferenceSlot::Reference(unscripted), // act[2] = unscripted
                    RuntimeReferenceSlot::Reference(local_actor_val), // act[3]
                    RuntimeReferenceSlot::Empty,                 // act[4] <- peer.act[0]
                    RuntimeReferenceSlot::Reference(local_actor_val), // act[5] preserved by unscripted
                    RuntimeReferenceSlot::Empty,                      // act[6] <- self.act[3]
                    RuntimeReferenceSlot::Empty, // act[7] null src, then self-written
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 5;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(local_frame_val), // frm[0]
                    RuntimeReferenceSlot::Empty,                      // frm[1] <- peer.frm[0]
                    RuntimeReferenceSlot::Reference(local_frame_val), // frm[2] preserved by unscripted
                    RuntimeReferenceSlot::Empty,                      // frm[3] <- self.frm[0]
                    RuntimeReferenceSlot::Empty, // frm[4] null src, then self-written
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        // Remote reads:
        assert_eq!(fields.get_frame_reg(1), Some(remote_frame_val));
        assert_eq!(fields.get_frame_reg(2), Some(local_frame_val));
        assert_eq!(fields.get_frame_reg(3), Some(local_frame_val));
        assert_eq!(fields.get_actor_reg(4), Some(remote_actor_val));
        assert_eq!(fields.get_actor_reg(5), Some(local_actor_val));
        assert_eq!(fields.get_actor_reg(6), Some(local_actor_val));
        // Self writes via SET_REMOTE_*:
        assert_eq!(fields.floats.as_deref().unwrap()[2], 12.5);
        assert_eq!(fields.get_frame_reg(4), Some(local_frame_val));
        assert_eq!(fields.get_actor_reg(7), Some(local_actor_val));

        // Emitted cross-script writes to peer (not for self!):
        let writes: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::RemoteRegisterWrite { .. }))
            .collect();
        assert_eq!(
            writes,
            vec![
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 4,
                    value: RemoteRegisterValue::Float(12.5f32.to_bits()),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 5,
                    value: RemoteRegisterValue::Frame(Some(local_frame_val)),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 6,
                    value: RemoteRegisterValue::Frame(None),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 7,
                    value: RemoteRegisterValue::Actor(Some(local_actor_val)),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 8,
                    value: RemoteRegisterValue::Actor(None),
                },
            ]
        );

        p.discard_runtime_host().unwrap();
        for mut rp in backend.remote_programs.into_values() {
            rp.discard_runtime_host().unwrap();
        }
    }

    #[test]
    fn m62a_entity_railway_and_box_opcodes_and_malformed_rejections() {
        // Verify malformed parameter rejection for all moved ExtendedParameter opcodes.
        for invalid in [
            "camera_setswing 1, 20.0",
            "camera_setswing 1, 20.0, 0, extra",
            "airplane_start 0, 1",
            "airplane_start 0, 1, 100.0, extra",
            "car_setdooropen 0, 1",
            "car_setdooropen 0, 1, 50.0, extra",
            "setnpckillevent 0, 1",
            "setnpckillevent 0, 1, unquoted",
            "setnpckillevent 0, 1, \"1234567890123456789012345678901\"",
            "setnpckillevent 0, 1, \"ok\", extra",
        ] {
            let mut backend = M62aBackend::default();
            let src = format!("{invalid}\nend");
            let mut p = build_m62a_program(src.as_bytes(), &mut backend);
            let progress = p.init_fresh_runtime(&mut backend).unwrap();
            assert_eq!((progress.accepted, progress.errors), (1, 1), "{invalid}");
            p.discard_runtime_host().unwrap();
        }

        // Verify all 5 entity railway/box opcodes (0x1015, 0x101b, 0x101e, 0x101f, 0x1020).
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(5000);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());

        let source = concat!(
            "commandblock 1\n",
            "enemy_use_railway 12.5\n",
            "enemy_exit_railway\n",
            "enemy_box_goto 3\n",
            "entity_box_goto 4, 1.25\n",
            "enemy_box_take 4\n",
            "enemy_box_put\n",
            "commandblock 0"
        );
        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let ops: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::SetpieceOp { .. }))
            .collect();
        assert_eq!(
            ops,
            vec![
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityUseRailway,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: (12.5f32 * 12.5).to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityExitRailway,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: 0,
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxGoto,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 3,
                    arg1: 0,
                    arg2_bits: 2.0f32.to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxGoto,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 4,
                    arg1: 0,
                    arg2_bits: 1.25f32.to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxTake,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 4,
                    arg1: 0,
                    arg2_bits: 0,
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxPut,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: 0,
                },
            ]
        );
        p.discard_runtime_host().unwrap();
    }
}
