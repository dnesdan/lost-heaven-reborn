use super::*;
use crate::entity_actor::EntityProcessState;
use crate::script_lookup::{
    DetectorCollisionFlags, FrameSetOnOutcome, LookupError, LookupWorldBackend,
};
use std::collections::{HashMap, HashSet};
#[derive(Default)]
struct Memory {
    clock: crate::game_housekeeping::GameClock,
    random: crate::game_housekeeping::GameRandom,
    particles: Option<i32>,
    next: u64,
    events: Vec<(RuntimeEffect, u32, u32, u32, u32)>,
    change: Option<(Vec<u8>, Vec<u8>, u32)>,
    entity_clips: Vec<(Vec<u8>, i32, bool)>,
    fail: Option<RuntimeEffect>,
    redirect_release: bool,
    entity_world: FakeEntityWorld,
    door_states: HashMap<ActorReferenceId, u32>,
    car_seats: HashMap<ActorReferenceId, usize>,
    sound_volumes: HashMap<FrameReferenceId, f32>,
    car_table_lines: HashMap<ActorReferenceId, u32>,
    enemy_hostile_states: HashMap<ActorReferenceId, bool>,
}
#[derive(Default)]
struct FakeEntityWorld {
    states: HashMap<ActorReferenceId, EntityProcessState>,
    act_states: HashMap<ActorReferenceId, u32>,
    inventories: HashMap<ActorReferenceId, crate::human_actor::HumanInventory>,
    item_defs: Vec<crate::inventory_system::ItemDef>,
    inventory_player: Option<ActorReferenceId>,
    carrying: HashSet<ActorReferenceId>,
    fail_writes: bool,
    set_event_calls: Vec<(ActorReferenceId, i32)>,
    set_event_results: HashMap<(ActorReferenceId, i32), bool>,
    set_event_fail: Option<ActorReferenceId>,
    actor_frames: HashMap<ActorReferenceId, FrameReferenceId>,
    frame_switches: Vec<(FrameReferenceId, bool)>,
    frame_states: HashMap<FrameReferenceId, bool>,
    sound_frames: HashSet<FrameReferenceId>,
    fail_frame_switch: bool,
    detector_signals: HashMap<ActorReferenceId, bool>,
    detector_sets: Vec<(ActorReferenceId, bool)>,
    non_detectors: HashSet<ActorReferenceId>,
    fail_detector: Option<ActorReferenceId>,
    dead: HashMap<ActorReferenceId, bool>,
    fail_dead: Option<ActorReferenceId>,
    frame_positions: HashMap<FrameReferenceId, [f32; 3]>,
    fail_frame_pos: Option<FrameReferenceId>,
    human_cars: HashMap<ActorReferenceId, Option<ActorReferenceId>>,
    non_humans: HashSet<ActorReferenceId>,
    fail_human_car: Option<ActorReferenceId>,
    human_properties: HashMap<(ActorReferenceId, usize), crate::script_lookup::HumanPropertyRead>,
    property_sets: Vec<(ActorReferenceId, usize, f32)>,
    wingman_sets: Vec<(ActorReferenceId, i32, u32)>,
    car_speeds: HashMap<ActorReferenceId, f32>,
    usable_cars: HashSet<ActorReferenceId>,
    non_cars: HashSet<ActorReferenceId>,
    fail_car: Option<ActorReferenceId>,
    break_motors: HashMap<ActorReferenceId, bool>,
    force_stops: Vec<ActorReferenceId>,
    player_locked: Option<bool>,
    fail_player_lock: bool,
    detector_types: HashMap<ActorReferenceId, u32>,
    fail_detector_types: Option<ActorReferenceId>,
    active_list: Vec<Option<ActorReferenceId>>,
    fail_active_list: bool,
    scan_candidates: HashMap<ActorReferenceId, Option<(Option<FrameReferenceId>, u32)>>,
    fail_candidate: Option<ActorReferenceId>,
    collision_flags: HashMap<ActorReferenceId, DetectorCollisionFlags>,
    fail_collision_flags: Option<ActorReferenceId>,
    primary_actors: Vec<Option<ActorReferenceId>>,
    frame_names: FakeFrameNames,
}
#[derive(Default)]
struct FakeFrameNames {
    names: HashMap<FrameReferenceId, Vec<u8>>,
}
impl crate::frame_lookup::FrameLookupBackend for FakeFrameNames {
    fn default_c_locale(&self) -> bool {
        true
    }
    fn frame(
        &self,
        frame: FrameReferenceId,
    ) -> Result<crate::frame_lookup::FrameView<'_>, crate::frame_lookup::FrameLookupError> {
        Ok(crate::frame_lookup::FrameView {
            name: self.names.get(&frame).map(Vec::as_slice),
            child: None,
            next: None,
        })
    }
}
impl crate::script_lookup::ScriptItemDefinitions for Vec<crate::inventory_system::ItemDef> {
    fn items(&self) -> Option<&[crate::inventory_system::ItemDef]> {
        (!self.is_empty()).then_some(self.as_slice())
    }
}
impl FakeEntityWorld {
    fn add_inventory(&mut self, actor: ActorReferenceId, id: u16) {
        use crate::human_actor::{HumanInventory, HumanInventorySeed};
        use crate::inventory_system::{ItemDef, ITEMF_WEAPON};
        self.inventories.insert(
            actor,
            HumanInventory::construct(HumanInventorySeed { allocator_tag: 0 }),
        );
        if self.item_defs.len() <= usize::from(id) {
            self.item_defs
                .resize(usize::from(id) + 1, ItemDef::default());
        }
        self.item_defs[usize::from(id)].flags = ITEMF_WEAPON;
    }
}
impl LookupWorldBackend for FakeEntityWorld {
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
        if let Some(frame) = self.actor_frames.get(&actor) {
            return Ok(Some(*frame));
        }
        Err(LookupError::StaleActor(actor))
    }
    fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(&self.primary_actors)
    }
    fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
        Err(LookupError::UnsupportedWorldBackend)
    }
    fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Err(LookupError::UnsupportedWorldBackend)
    }
    fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
        Ok(&self.frame_names)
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
        let actor =
            owner.ok_or_else(|| LookupError::Backend("entity command without owner".into()))?;
        Ok(self.states.get(&actor).copied().unwrap_or_default())
    }
    fn store_entity_process_state(
        &mut self,
        owner: Option<ActorReferenceId>,
        state: &EntityProcessState,
    ) -> Result<(), LookupError> {
        let actor =
            owner.ok_or_else(|| LookupError::Backend("entity command without owner".into()))?;
        self.states.insert(actor, *state);
        Ok(())
    }
    fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
        _game_act_state_changed: Option<&mut bool>,
    ) -> Result<(), LookupError> {
        if self.fail_writes {
            return Err(LookupError::Backend("injected write failure".into()));
        }
        self.act_states.insert(actor, state);
        Ok(())
    }
    fn human_inventory(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<crate::script_lookup::ScriptHumanInventory<'_>>, LookupError> {
        if self.non_humans.contains(&actor) {
            return Ok(None);
        }
        let inventory = self
            .inventories
            .get_mut(&actor)
            .ok_or(LookupError::StaleActor(actor))?;
        Ok(Some(crate::script_lookup::ScriptHumanInventory {
            inventory,
            holster_requires_carry_drop: self.carrying.contains(&actor),
            definitions: Some(&self.item_defs),
        }))
    }
    fn set_program_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
        _game_act_state_changed: Option<&mut bool>,
    ) -> Result<bool, LookupError> {
        if let Some(fail_actor) = self.set_event_fail {
            if fail_actor == actor {
                return Err(LookupError::Backend("injected set-event failure".into()));
            }
        }
        self.set_event_calls.push((actor, event_id));
        Ok(self
            .set_event_results
            .get(&(actor, event_id))
            .copied()
            .unwrap_or(true))
    }
    fn set_frame_on(
        &mut self,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<FrameSetOnOutcome, LookupError> {
        if self.fail_frame_switch {
            return Err(LookupError::Backend("injected frame-switch failure".into()));
        }
        self.frame_switches.push((frame, on));
        if self.sound_frames.contains(&frame) {
            // Sound frames take the device switch; no arena store runs.
            return Ok(FrameSetOnOutcome {
                core_applied: false,
                device_effects_deferred: true,
            });
        }
        self.frame_states.insert(frame, on);
        Ok(FrameSetOnOutcome {
            core_applied: true,
            device_effects_deferred: true,
        })
    }
    fn detector_signal(&self, actor: ActorReferenceId) -> Result<Option<bool>, LookupError> {
        if self.fail_detector == Some(actor) {
            return Err(LookupError::Backend(
                "injected detector-signal failure".into(),
            ));
        }
        if self.non_detectors.contains(&actor) {
            return Ok(None);
        }
        Ok(Some(
            self.detector_signals.get(&actor).copied().unwrap_or(false),
        ))
    }
    fn set_detector_signal(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<(), LookupError> {
        if self.fail_detector == Some(actor) {
            return Err(LookupError::Backend(
                "injected detector-signal failure".into(),
            ));
        }
        if self.non_detectors.contains(&actor) {
            return Ok(());
        }
        self.detector_sets.push((actor, on));
        self.detector_signals.insert(actor, on);
        Ok(())
    }
    fn actor_dead(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        if self.fail_dead == Some(actor) {
            return Err(LookupError::Backend("injected dead failure".into()));
        }
        Ok(self.dead.get(&actor).copied().unwrap_or(false))
    }
    fn frame_world_position(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], LookupError> {
        if self.fail_frame_pos == Some(frame) {
            return Err(LookupError::Backend("injected frame-pos failure".into()));
        }
        self.frame_positions
            .get(&frame)
            .copied()
            .ok_or(LookupError::Backend("frame position unavailable".into()))
    }
    fn human_car(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<ActorReferenceId>>, LookupError> {
        if self.fail_human_car == Some(actor) {
            return Err(LookupError::Backend("injected human-car failure".into()));
        }
        if self.non_humans.contains(&actor) {
            return Ok(None);
        }
        if let Some(car) = self.human_cars.get(&actor) {
            return Ok(Some(*car));
        }
        Err(LookupError::StaleActor(actor))
    }
    fn human_property(
        &self,
        actor: ActorReferenceId,
        property: usize,
    ) -> Result<Option<crate::script_lookup::HumanPropertyRead>, LookupError> {
        if self.non_humans.contains(&actor) {
            return Ok(None);
        }
        self.human_properties
            .get(&(actor, property))
            .copied()
            .map(Some)
            .ok_or(LookupError::StaleActor(actor))
    }
    fn set_human_property(
        &mut self,
        actor: ActorReferenceId,
        property: usize,
        value: f32,
    ) -> Result<(), LookupError> {
        self.property_sets.push((actor, property, value));
        if let Some(read) = self.human_properties.get_mut(&(actor, property)) {
            read.current = value;
            if property == crate::human_actor::HUMAN_PROPERTY_ENERGY {
                read.energy = value;
            }
        }
        Ok(())
    }
    fn set_human_wingman(
        &mut self,
        actor: ActorReferenceId,
        slot: i32,
        name: u32,
    ) -> Result<(), LookupError> {
        self.wingman_sets.push((actor, slot, name));
        Ok(())
    }
    fn car_speed(&self, actor: ActorReferenceId) -> Result<Option<f32>, LookupError> {
        if self.fail_car == Some(actor) {
            return Err(LookupError::Backend("injected car failure".into()));
        }
        if self.non_cars.contains(&actor) {
            return Ok(None);
        }
        if let Some(speed) = self.car_speeds.get(&actor) {
            return Ok(Some(*speed));
        }
        Err(LookupError::StaleActor(actor))
    }
    fn is_car(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        if self.non_cars.contains(&actor) {
            return Ok(false);
        }
        if self.car_speeds.contains_key(&actor) || self.break_motors.contains_key(&actor) {
            return Ok(true);
        }
        Err(LookupError::StaleActor(actor))
    }
    fn is_car_usable(&self, actor: ActorReferenceId) -> Result<Option<bool>, LookupError> {
        if self.fail_car == Some(actor) {
            return Err(LookupError::Backend("injected car failure".into()));
        }
        Ok(self
            .is_car(actor)?
            .then(|| self.usable_cars.contains(&actor)))
    }
    fn set_car_break_motor(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<bool, LookupError> {
        if self.fail_car == Some(actor) {
            return Err(LookupError::Backend("injected car failure".into()));
        }
        if self.non_cars.contains(&actor) {
            return Ok(false);
        }
        if self.car_speeds.contains_key(&actor) || self.break_motors.contains_key(&actor) {
            self.break_motors.insert(actor, on);
            return Ok(true);
        }
        Err(LookupError::StaleActor(actor))
    }
    fn force_stop_car(&mut self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        if self.fail_car == Some(actor) {
            return Err(LookupError::Backend("injected car failure".into()));
        }
        if self.non_cars.contains(&actor) {
            return Ok(false);
        }
        if self.car_speeds.contains_key(&actor) || self.break_motors.contains_key(&actor) {
            self.force_stops.push(actor);
            return Ok(true);
        }
        Err(LookupError::StaleActor(actor))
    }
    fn set_player_controls_locked(&mut self, locked: bool) -> Result<(), LookupError> {
        if self.fail_player_lock {
            return Err(LookupError::Backend("injected player-lock failure".into()));
        }
        self.player_locked = Some(locked);
        Ok(())
    }
    fn detector_human_types(&self, actor: ActorReferenceId) -> Result<u32, LookupError> {
        if self.fail_detector_types == Some(actor) {
            return Err(LookupError::Backend("injected human-types failure".into()));
        }
        if let Some(types) = self.detector_types.get(&actor) {
            return Ok(*types);
        }
        if self.non_detectors.contains(&actor) {
            return Err(LookupError::Backend("actor is not a detector".into()));
        }
        Err(LookupError::StaleActor(actor))
    }
    fn active_actor_count(&self) -> Result<usize, LookupError> {
        if self.fail_active_list {
            return Err(LookupError::Backend("injected active-list failure".into()));
        }
        Ok(self.active_list.len())
    }
    fn active_actor_at(&self, index: usize) -> Result<Option<ActorReferenceId>, LookupError> {
        Ok(self.active_list[index])
    }
    fn detector_inrange_candidate(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<(Option<FrameReferenceId>, u32)>, LookupError> {
        if self.fail_candidate == Some(actor) {
            return Err(LookupError::Backend("injected candidate failure".into()));
        }
        if let Some(candidate) = self.scan_candidates.get(&actor) {
            return Ok(*candidate);
        }
        Err(LookupError::StaleActor(actor))
    }
    fn detector_collision_flags(
        &self,
        actor: ActorReferenceId,
    ) -> Result<DetectorCollisionFlags, LookupError> {
        if self.fail_collision_flags == Some(actor) {
            return Err(LookupError::Backend(
                "injected collision-flags failure".into(),
            ));
        }
        if let Some(flags) = self.collision_flags.get(&actor) {
            return Ok(*flags);
        }
        Err(LookupError::StaleActor(actor))
    }
    fn set_detector_collision_flags(
        &mut self,
        actor: ActorReferenceId,
        flags: DetectorCollisionFlags,
    ) -> Result<(), LookupError> {
        if self.fail_collision_flags == Some(actor) {
            return Err(LookupError::Backend(
                "injected collision-flags failure".into(),
            ));
        }
        if let Some(slot) = self.collision_flags.get_mut(&actor) {
            *slot = flags;
            return Ok(());
        }
        Err(LookupError::StaleActor(actor))
    }
    // detector_erase_colls, detector_create_colls and detector_create_use_object
    // keep the trait default refusal (UnsupportedWorldBackend): no
    // dynamic-collision or using-object owner exists in the test world, which
    // is exactly the deferred production state.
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
    // This VM fixture supplies ready humans and nearby, empty test cars.
    // The session tests exercise the real seat, frame and speed checks.
    fn script_car_use(
        &mut self,
        actor: ActorReferenceId,
        _pc: u32,
        request: ScriptCarUse,
    ) -> Result<ScriptCarStep, RuntimeError> {
        let current = self
            .entity_world
            .human_car(actor)
            .map_err(RuntimeError::Lookup)?
            .ok_or(RuntimeError::Domain("USECAR expected a human"))?;
        Ok(match (request, current) {
            (ScriptCarUse::Enter { .. }, Some(_)) | (ScriptCarUse::Leave, None) => {
                ScriptCarStep::Advance
            }
            (ScriptCarUse::Leave, Some(car)) => {
                ScriptCarStep::Issue(ScriptEntityAction::LeaveCar { car })
            }
            (ScriptCarUse::Enter { target: None, .. }, None) => ScriptCarStep::Wait,
            (
                ScriptCarUse::Enter {
                    target: Some(car),
                    seat,
                },
                None,
            ) => match self
                .entity_world
                .car_speed(car)
                .map_err(RuntimeError::Lookup)?
            {
                Some(speed) if speed.abs() <= 0.1 => {
                    ScriptCarStep::Issue(ScriptEntityAction::EnterCar { car, seat })
                }
                _ => ScriptCarStep::Wait,
            },
        })
    }

    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(self.entity_world.inventory_player)
    }
    fn script_door_state(&mut self, actor: ActorReferenceId) -> Result<Option<u32>, RuntimeError> {
        Ok(self.door_states.get(&actor).copied())
    }
    fn script_car_seat_count(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<usize>, RuntimeError> {
        Ok(self.car_seats.get(&actor).copied())
    }
    fn script_sound_volume(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<Option<f32>, RuntimeError> {
        Ok(self.sound_volumes.get(&frame).copied())
    }
    fn script_car_table_line(
        &mut self,
        car: ActorReferenceId,
    ) -> Result<Option<u32>, RuntimeError> {
        Ok(self.car_table_lines.get(&car).copied())
    }
    fn script_enemy_hostile_state(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(self.enemy_hostile_states.get(&actor).copied())
    }
    fn particles_option(&self) -> Option<i32> {
        self.particles.or(Some(crate::mission_options::OPTION_HIGH))
    }
    fn random_source(&self) -> Option<crate::game_housekeeping::GameRandomSource> {
        Some(self.random.source())
    }
    fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
        Some(self.clock.reader())
    }
    fn effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        if matches!(
            effect,
            RuntimeEffect::Presentation(ScriptPresentationCommand::EntityPlayAnim(_))
        ) {
            let (name, register, simple) = fields.entity_animation()?;
            self.entity_clips.push((name.to_vec(), register, simple));
        }
        if matches!(effect, RuntimeEffect::ChangeMission { .. }) {
            let (mission, entry, speed) = fields.mission_change()?;
            self.change = Some((mission.to_vec(), entry.to_vec(), speed.to_bits()));
        }
        self.events.push((
            effect,
            fields.scheduler.program_counter,
            *fields.elapsed,
            *fields.actor_count,
            *fields.frame_count,
        ));
        if effect == RuntimeEffect::ConvertScalar {
            assert!(published.is_some());
            assert_eq!(published.unwrap().value(), None);
        }
        if self.redirect_release && effect == RuntimeEffect::ReleaseActors {
            fields.scheduler.program_counter = 2;
            self.redirect_release = false;
        }
        if self.fail == Some(effect) {
            return Err("required boundary interrupted".into());
        }
        Ok(())
    }
    fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
        Ok(&mut self.entity_world)
    }
}
fn program(source: &[u8], memory: &mut Memory) -> CProgram {
    let mut p = CProgram::construct(ProgramSeed {
        address_high_byte: 0x81,
        padding_0d: [5; 3],
        words_1c_2c: [0xdeadbeef; 5],
        padding_31: [7; 3],
        word_40: 0x12345678,
        bytes_64: [0xff; 4],
    });
    p.set_source_code(Some(source), memory).unwrap();
    p
}
#[test]
fn actual_source_compile_init_and_process_use_one_owned_runtime() {
    let mut m = Memory::default();
    let source = b"commandblock 1\ndim_act 3\ndim_frm 2\ncommandblock 0";
    let mut p = program(source, &mut m);
    let original = p.source().unwrap().bytes.clone();
    let progress = p.init_fresh_runtime(&mut m).unwrap();
    assert_eq!((progress.accepted, progress.errors), (4, 0));
    assert_eq!(p.source().unwrap().bytes, original);
    assert!(p.runtime().unwrap().working_source.is_none());
    assert_eq!(p.runtime().unwrap().fields.scheduler.program_counter, 0);
    assert_eq!(p.runtime().unwrap().fields.command_budget_bits, 0x3f000000);
    let mut budget = DispatchBudget::new(20).unwrap();
    p.call_owned_process(7, &mut budget, &mut m).unwrap();
    let r = p.runtime().unwrap();
    assert_eq!(
        (
            r.fields.scheduler.program_counter,
            r.fields.last_pc,
            r.fields.elapsed,
            r.fields.scheduler.continuation
        ),
        (4, 3, 0, 0)
    );
    assert_eq!((r.fields.actor_count, r.fields.frame_count), (3, 2));
    assert_eq!(r.fields.actors.as_ref().unwrap().len(), 3);
    assert_eq!(r.fields.frames.as_ref().unwrap().len(), 2);
    assert!(r
        .fields
        .actors
        .as_ref()
        .unwrap()
        .iter()
        .all(|s| matches!(s, RuntimeReferenceSlot::Empty)));
    assert!(matches!(
        p.set_source_code(Some(b"dim_act 0"), &mut m),
        Err(ProgramError::Unavailable)
    ));
}
#[test]
fn dim_flt_allocates_zeroed_bank_and_advances() {
    let mut m = Memory::default();
    let mut p = program(b"commandblock 1\ndim_flt 2\ncommandblock 0", &mut m);
    p.init_fresh_runtime(&mut m).unwrap();
    let mut budget = DispatchBudget::new(10).unwrap();
    p.call_owned_process(9, &mut budget, &mut m).unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(
        (f.scheduler.program_counter, f.last_pc, f.elapsed),
        (3, 2, 0)
    );
    assert_eq!(f.float_count, 2);
    assert_eq!(f.floats.as_ref().unwrap().as_ref(), &[0.0f32, 0.0f32]);
    assert!(m
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::AllocateFloats(2)));
}
#[test]
fn incomplete_compile_retains_source_pending_and_prefix_but_is_not_executable() {
    let mut m = Memory::default();
    let mut p = program(b"commandblock 1\ndim_act 2\nfindactor 0,\"person\"", &mut m);
    m.fail = Some(RuntimeEffect::AllocateName);
    let source = p.source().unwrap().bytes.clone();
    assert!(p.init_fresh_runtime(&mut m).is_err());
    let r = p.runtime().unwrap();
    assert_eq!(r.stage, RuntimeStage::CompileInterrupted);
    assert_eq!(r.instructions.active().len(), 2);
    assert_eq!(r.pending.as_ref().unwrap().opcode, 18);
    assert!(r.working_source.is_some());
    assert_eq!(p.source().unwrap().bytes, source);
    assert!(p
        .call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut m)
        .is_err());
    assert_eq!(p.runtime().unwrap().fields.scheduler.program_counter, 0);
}
#[test]
fn ordinary_native_parameter_rejection_counts_error_and_continues_compile() {
    let mut m = Memory::default();
    let mut p = program(b"dim_act 1,2\ndim_frm 3", &mut m);
    let progress = p.init_fresh_runtime(&mut m).unwrap();
    assert_eq!((progress.errors, progress.accepted), (1, 1));
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::Ready);
    assert_eq!(p.runtime().unwrap().instructions.active()[0].opcode, 11);
}
#[test]
fn done_releases_reverse_parameters_then_frame_actor_and_preserves_capacity() {
    let mut m = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_act 3\ndim_frm 2\ncommandblock 0",
        &mut m,
    );
    p.init_fresh_runtime(&mut m).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut m)
        .unwrap();
    let cap = p.runtime().unwrap().instructions.capacity();
    m.events.clear();
    p.done_fresh_runtime(&mut m).unwrap();
    assert_eq!(
        m.events.iter().map(|e| e.0).collect::<Vec<_>>(),
        vec![
            RuntimeEffect::ReleaseScalar(34),
            RuntimeEffect::ReleaseScalar(11),
            RuntimeEffect::ReleaseScalar(12),
            RuntimeEffect::ReleaseScalar(34),
            RuntimeEffect::ReleaseFrames,
            RuntimeEffect::ReleaseActors
        ]
    );
    let r = p.runtime().unwrap();
    assert_eq!(r.stage, RuntimeStage::Done);
    assert_eq!(r.instructions.capacity(), cap);
    assert_eq!(r.instructions.records.len(), 4);
    assert!(r.instructions.records.iter().all(|i| i.parameter.is_none()));
    assert!(r.instructions.active().is_empty());
    assert_eq!((r.fields.actor_count, r.fields.frame_count), (0, 0));
    assert!(p.destruct(&mut m).is_err());
    assert_eq!(p.discard_runtime_host().unwrap().scalar_allocations, 0);
    assert!(p.destruct(&mut m).is_ok());
}
#[test]
fn failed_done_retains_reached_reverse_prefix_and_blocks_destructive_replay() {
    let mut m = Memory::default();
    let mut p = program(b"dim_act 3\ndim_frm 2", &mut m);
    p.init_fresh_runtime(&mut m).unwrap();
    m.fail = Some(RuntimeEffect::ReleaseScalar(12));
    assert!(p.done_fresh_runtime(&mut m).is_err());
    let r = p.runtime().unwrap();
    assert_eq!(r.stage, RuntimeStage::DisposalInterrupted);
    assert!(r.instructions.records[1].parameter.is_none());
    assert!(r.instructions.records[0].parameter.is_some());
    let events = m.events.len();
    assert!(p.done_fresh_runtime(&mut m).is_err());
    assert_eq!(m.events.len(), events);
}
#[test]
fn native_declaration_rereads_actual_pc_parameter_after_release_callback() {
    let mut m = Memory::default();
    let mut p = program(b"dim_act 2\ndim_act 4\ndim_act 1", &mut m);
    p.init_fresh_runtime(&mut m).unwrap();
    let mut budget = DispatchBudget::new(20).unwrap();
    p.call_owned_process(1, &mut budget, &mut m).unwrap();
    assert_eq!(p.runtime().unwrap().fields.actor_count, 2);
    m.redirect_release = true;
    p.call_owned_process(1, &mut budget, &mut m).unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.actor_count, 1);
    assert_eq!(f.actors.as_ref().unwrap().len(), 1);
    assert_eq!(f.scheduler.program_counter, 3);
}
#[test]
fn allocation_failure_keeps_published_count_after_free_before_new_allocation() {
    let mut m = Memory::default();
    let mut p = program(b"dim_act 2\ndim_act 4", &mut m);
    p.init_fresh_runtime(&mut m).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut m)
        .unwrap();
    m.fail = Some(RuntimeEffect::AllocateActors(4));
    assert!(p
        .call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut m)
        .is_err());
    let f = &p.runtime().unwrap().fields;
    assert_eq!(
        (f.actor_count, f.scheduler.program_counter, f.elapsed),
        (4, 1, 5)
    );
    assert!(f.actors.is_none());
}
#[test]
fn explicit_host_discard_releases_partial_runtime_without_claiming_done_or_reinitializing() {
    let mut m = Memory::default();
    let mut p = program(b"dim_act 2\nfindactor 0,\"person\"", &mut m);
    m.fail = Some(RuntimeEffect::AllocateName);
    assert!(p.init_fresh_runtime(&mut m).is_err());
    assert!(p.destruct(&mut m).is_err());
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.scalar_allocations, 1);
    assert!(report.working_source_bytes > 0);
    assert!(p.runtime().is_none());
    assert!(p.init_fresh_runtime(&mut m).is_err());
    assert!(p.destruct(&mut m).is_ok());
}
#[test]
fn allocation_callback_reduced_count_leaves_unreached_tail_uninitialized() {
    struct Shrink;
    impl RuntimeBackend for Shrink {
        fn effect(
            &mut self,
            fields: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            match effect {
                RuntimeEffect::AllocateActors(4) => *fields.actor_count = 2,
                RuntimeEffect::AllocateFrames(4) => *fields.frame_count = 2,
                _ => {}
            }
            Ok(())
        }
    }
    for source in [b"dim_act 4".as_slice(), b"dim_frm 4".as_slice()] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut Shrink)
            .unwrap();
        let f = &p.runtime().unwrap().fields;
        let slots: Vec<_> = if let Some(a) = &f.actors {
            a.iter()
                .map(|s| s.reference().map(|v| v.is_none()))
                .collect()
        } else {
            f.frames
                .as_ref()
                .unwrap()
                .iter()
                .map(|s| s.reference().map(|v| v.is_none()))
                .collect()
        };
        assert_eq!(
            slots,
            vec![
                Ok(true),
                Ok(true),
                Err(RuntimeReferenceError::Uninitialized),
                Err(RuntimeReferenceError::Uninitialized)
            ]
        );
        p.discard_runtime_host().unwrap();
    }
}
#[test]
fn oversized_zero_fill_keeps_allocated_written_prefix_before_first_unavailable_slot() {
    struct Grow;
    impl RuntimeBackend for Grow {
        fn effect(
            &mut self,
            fields: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            match effect {
                RuntimeEffect::AllocateActors(2) => *fields.actor_count = 4,
                RuntimeEffect::AllocateFrames(2) => *fields.frame_count = 4,
                _ => {}
            }
            Ok(())
        }
    }
    for source in [b"dim_act 2".as_slice(), b"dim_frm 2".as_slice()] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        assert!(p
            .call_owned_process(7, &mut DispatchBudget::new(4).unwrap(), &mut Grow)
            .is_err());
        let r = p.runtime().unwrap();
        assert_eq!(r.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(r.fields.program_counter(), 0);
        assert_eq!(r.fields.elapsed, 7);
        if let Some(a) = &r.fields.actors {
            assert_eq!(r.fields.actor_count, 4);
            assert_eq!(a.len(), 2);
            assert!(a.iter().all(|s| s.reference() == Ok(None)));
        } else {
            let a = r.fields.frames.as_ref().unwrap();
            assert_eq!(r.fields.frame_count, 4);
            assert_eq!(a.len(), 2);
            assert!(a.iter().all(|s| s.reference() == Ok(None)));
        }
        p.discard_runtime_host().unwrap();
    }
}
#[test]
fn host_count_limit_keeps_native_free_clear_and_count_store_prefix() {
    let mut memory = Memory::default();
    let mut p = program(b"dim_act 2\ndim_act 70000", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    memory.events.clear();
    assert!(p
        .call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .is_err());
    let f = &p.runtime().unwrap().fields;
    assert!(f.actors.is_none());
    assert_eq!(f.actor_count, 70000);
    assert_eq!(f.elapsed, 5);
    assert_eq!(
        memory.events.iter().map(|e| e.0).collect::<Vec<_>>(),
        vec![RuntimeEffect::ReleaseActors]
    );
    p.discard_runtime_host().unwrap();
}
#[test]
fn initially_oversized_request_uses_callback_reloaded_allowed_parameter() {
    let mut memory = Memory::default();
    let mut p = program(b"dim_act 2\ndim_act 70000\ndim_act 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    memory.redirect_release = true;
    p.call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.actor_count, 1);
    assert_eq!(f.actors.as_ref().unwrap().len(), 1);
    assert_eq!(f.program_counter(), 3);
    p.discard_runtime_host().unwrap();
}
#[test]
fn detector_source_compiles_with_base_table_but_refuses_subroutine_entry() {
    // C_detector::DecodeInstruction/DecodeParams forward to C_program
    // (mafia-re 113b5b6 game/actors/C_detector.cpp:433ce0-433d00), so the
    // C_detector::GameInit (GAME 0x432a00) C_program::Init prefix admits
    // detector sources with the base table. Detector Process dispatch (GAME
    // RVA 0x33d10) runs through the Detector vtable inside CallProcess;
    // CallSubroutine stays base-only.
    let mut memory = Memory::default();
    let mut p = program(
        b"dim_act 2\ndetector_setsignal -1, 1\ndetector_inrange 0, 10",
        &mut memory,
    );
    p.set_detector_vtable();
    let before = p.source().unwrap().bytes.clone();
    memory.events.clear();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(
        progress,
        CompileProgress {
            errors: 0,
            accepted: 3
        }
    );
    assert!(p.runtime().is_some());
    assert!(p.runtime_started);
    assert_eq!(p.vtable(), ProgramVtable::Detector);
    assert_eq!(p.source().unwrap().bytes, before);
    // A repeated Init refuses with the source lifetime intact.
    assert_eq!(
        p.init_fresh_runtime(&mut memory),
        Err(RuntimeError::Domain("fresh source program required"))
    );
    assert!(p.runtime().is_some());
    assert_eq!(p.source().unwrap().bytes, before);
    // Subroutine entry stays base-only for derived programs.
    assert_eq!(
        p.call_owned_subroutine(&mut DispatchBudget::new(8).unwrap(), &mut memory),
        Err(RuntimeError::UnsupportedDerivedRuntime(
            ProgramVtable::Detector
        ))
    );
    // The admitted INRANGE now runs the detector scan, which needs the
    // script owner: each call runs one instruction, so dim_act and the
    // ownerless setsignal (silent gate, base dispatch) advance first, and the
    // third call stops loudly at the scan instead of advancing.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory),
        Err(RuntimeError::Lookup(LookupError::Backend(
            "detector command without owner".into()
        )))
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.pair_allocations, 1);
    assert_eq!(report.remaining_allocations, 1);
    p.destruct(&mut memory).unwrap();
    assert_eq!(p.phase(), ProgramPhase::Dead);
}
#[test]
fn entity_source_compiles_mixed_tables_but_refuses_derived_execution() {
    let mut memory = Memory::default();
    let mut p = program(
        b"enemy_wait\nenemy_vidim 0\nlabel start\ngoto start",
        &mut memory,
    );
    p.set_entity_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(9)))
        .unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(
        progress,
        CompileProgress {
            errors: 0,
            accepted: 4
        }
    );
    let opcodes: Vec<u32> = p
        .runtime()
        .unwrap()
        .instructions
        .active()
        .iter()
        .map(|instruction| instruction.opcode)
        .collect();
    assert_eq!(opcodes, [0x1004, 0x101a, 0, 1]);
    let payloads: Vec<Option<usize>> = p
        .runtime()
        .unwrap()
        .instructions
        .active()
        .iter()
        .map(|instruction| {
            instruction
                .parameter
                .as_ref()
                .and_then(|parameter| parameter.entity_parameter())
                .map(|parameter| parameter.count())
        })
        .collect();
    assert_eq!(payloads, [Some(0), Some(1), None, None]);
    assert_eq!(
        p.runtime().unwrap().instructions.active()[1]
            .parameter
            .as_ref()
            .and_then(|parameter| parameter.entity_parameter())
            .and_then(|parameter| parameter.word(0)),
        Some(b"0".as_slice())
    );
    // A fresh WAIT parks the program counter: the no-flag path stays.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    // Armed by the wait protocol flag, the same WAIT advances; VIDIM "0"
    // decodes beside both blind branches and advances unchanged.
    memory.entity_world.states.insert(
        ActorReferenceId::from_existing(9),
        EntityProcessState {
            process_flags: 0x10,
            visibility_bits: 3,
            shut_up: 9,
        },
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        memory
            .entity_world
            .states
            .get(&ActorReferenceId::from_existing(9)),
        Some(&EntityProcessState {
            process_flags: 0x10,
            visibility_bits: 3,
            shut_up: 9,
        })
    );
    // The subroutine entry stays refused for entity programs.
    assert_eq!(
        p.call_owned_subroutine(&mut DispatchBudget::new(8).unwrap(), &mut memory),
        Err(RuntimeError::UnsupportedDerivedRuntime(
            ProgramVtable::Entity
        ))
    );
    p.discard_runtime_host().unwrap();
}
#[test]
fn entity_source_rejects_nonconforming_word_counts_like_the_native_compiler() {
    let mut memory = Memory::default();
    let mut p = program(b"enemy_lookto 1, 2", &mut memory);
    p.set_entity_vtable();
    assert!(p.init_fresh_runtime(&mut memory).is_err());
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::CompileInterrupted);
}
#[test]
fn entity_owner_words_apply_state_and_advance() {
    let mut memory = Memory::default();
    let mut p = program(
        b"enemy_vidim 1\nenemy_shut_up yes\nenemy_naprdelivaute no\nenemy_followplayer yes",
        &mut memory,
    );
    p.set_entity_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    memory.entity_world.states.insert(
        ActorReferenceId::from_existing(7),
        EntityProcessState {
            process_flags: 0,
            visibility_bits: 3,
            shut_up: 9,
        },
    );
    for expected in 1..=4 {
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(
            p.runtime().unwrap().fields.program_counter(),
            expected,
            "after dispatch {expected}"
        );
    }
    // VIDIM "1" clears the blind bit, SHUT_UP "yes" clears the mute byte,
    // NAPRDELIVAUTE "no" clears its flag, FOLLOWPLAYER "yes" sets its flag.
    assert_eq!(
        memory
            .entity_world
            .states
            .get(&ActorReferenceId::from_existing(7)),
        Some(&EntityProcessState {
            process_flags: 0x10000,
            visibility_bits: 1,
            shut_up: 0,
        })
    );
    // Past the end the scheduler stops without touching state.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
}
#[test]
fn entity_wait_parks_until_armed_and_unimplemented_commands_refuse() {
    let mut memory = Memory::default();
    let mut p = program(b"enemy_wait\nenemy_kickdriver 0", &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(8)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    // The timer branch has no game-condition source yet: it parks like the
    // native wait while its condition is unmet.
    memory.entity_world.states.insert(
        ActorReferenceId::from_existing(8),
        EntityProcessState {
            process_flags: 0x20,
            visibility_bits: 0,
            shut_up: 0,
        },
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    memory.entity_world.states.insert(
        ActorReferenceId::from_existing(8),
        EntityProcessState {
            process_flags: 0x10,
            visibility_bits: 0,
            shut_up: 0,
        },
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("UnsupportedCommand(4137)"),
        "{error:?}"
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
}
#[test]
fn entity_commands_without_owner_or_world_refuse_explicitly() {
    let mut memory = Memory::default();
    let mut p = program(b"enemy_vidim 1", &mut memory);
    p.set_entity_vtable();
    p.init_fresh_runtime(&mut memory).unwrap();
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("without owner"), "{error:?}");
}
fn interrupted_process_release_blocks_done_and_execution(
    source: &[u8],
    release: RuntimeEffect,
    unwind: bool,
) {
    struct UncertainRelease {
        release: RuntimeEffect,
        calls: usize,
        observable_frees: usize,
        unwind: bool,
    }
    impl RuntimeBackend for UncertainRelease {
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            self.calls += 1;
            if effect == self.release {
                self.observable_frees += 1;
                if self.unwind {
                    panic!("external free completed before unwind");
                }
                return Err("external free completed before interruption".into());
            }
            Ok(())
        }
    }
    let mut memory = Memory::default();
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    let mut backend = UncertainRelease {
        release,
        calls: 0,
        observable_frees: 0,
        unwind,
    };
    if unwind {
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            p.call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut backend)
        }))
        .is_err());
    } else {
        assert!(
            matches!(p.call_owned_process(5,&mut DispatchBudget::new(4).unwrap(),&mut backend),Err(RuntimeError::DestructiveEffect{effect,..}) if effect==release)
        );
    }
    // Assert before Done can latch its own disposal stage. Moving the Process
    // guard after the callback would leave ProcessInterrupted on unwind.
    assert_eq!(
        p.runtime().unwrap().stage,
        RuntimeStage::DisposalInterrupted
    );
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(
        (fields.program_counter(), fields.last_pc, fields.elapsed),
        (1, 0, 5)
    );
    if release == RuntimeEffect::ReleaseActors {
        assert_eq!((fields.actor_count, fields.frame_count), (2, 0));
        assert_eq!(fields.actors.as_ref().unwrap().len(), 2);
        assert!(fields.frames.is_none());
    } else {
        assert_eq!((fields.actor_count, fields.frame_count), (0, 2));
        assert_eq!(fields.frames.as_ref().unwrap().len(), 2);
        assert!(fields.actors.is_none());
    }
    assert_eq!(backend.calls, 1);
    assert_eq!(backend.observable_frees, 1);
    let calls = backend.calls;
    assert!(p.done_fresh_runtime(&mut backend).is_err());
    assert!(p
        .call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut backend)
        .is_err());
    assert_eq!((backend.calls, backend.observable_frees), (calls, 1));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.actor_slots + report.frame_slots, 2);
    assert_eq!((backend.calls, backend.observable_frees), (calls, 1));
    assert!(p.destruct(&mut memory).is_ok());
}

#[test]
fn act_setstate_and_addweapon_resolve_owners_and_registers() {
    use crate::original_program::RuntimeReferenceSlot;
    let mut memory = Memory::default();
    let actor = ActorReferenceId::from_existing(11);
    memory.entity_world.add_inventory(actor, 9);
    let mut p = program(
        b"act_setstate -1,inactive\nhuman_addweapon 0,9,7,100",
        &mut memory,
    );
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (2, 0));
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    // INACTIVE maps to ACTSTATE_1 on the owner.
    assert_eq!(
        memory
            .entity_world
            .act_states
            .get(&ActorReferenceId::from_existing(7)),
        Some(&1)
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        memory.entity_world.inventories[&actor]
            .right_hand()
            .representation_bits(),
        [9, 7, 100, 0]
    );
}
#[test]
fn act_setstate_in_range_empty_slot_resolves_to_no_actor() {
    use crate::original_program::RuntimeReferenceSlot;
    let mut memory = Memory::default();
    let mut p = program(b"act_setstate 0,active", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    // Slot 0 exists but is empty: the native overwrite with NULL applies,
    // so the owner must NOT be mutated.
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.entity_world.act_states.is_empty());
    // An out-of-range register keeps the owner instead.
    let mut memory = Memory::default();
    let mut p = program(b"act_setstate 9,active", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        memory
            .entity_world
            .act_states
            .get(&ActorReferenceId::from_existing(7)),
        Some(&0)
    );
}
#[test]
fn weapon_id_truncates_to_u16_and_host_failures_propagate() {
    use crate::original_program::RuntimeReferenceSlot;
    let mut memory = Memory::default();
    let actor = ActorReferenceId::from_existing(11);
    memory.entity_world.add_inventory(actor, u16::MAX);
    let mut p = program(b"human_addweapon 0,-1,7,100", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        memory.entity_world.inventories[&actor]
            .right_hand()
            .representation_bits(),
        [0xffff, 7, 100, 0]
    );
    // A failing world write propagates instead of advancing silently.
    memory.entity_world.fail_writes = true;
    let mut p = program(b"act_setstate -1,active", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected write failure"),
        "{error:?}"
    );
}
#[test]
fn timeron_reports_staged_request_through_backend() {
    let mut memory = Memory::default();
    let mut p = program(b"timeron 1,2,3,4", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(
        memory
            .events
            .iter()
            .any(|event| event.0 == RuntimeEffect::TimerOn(1, 2, 3, 4)),
        "missing TimerOn(1, 2, 3, 4) effect"
    );
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.quad_allocations, 1);
    assert_eq!(report.act_state_allocations, 0);
}
#[test]
fn event_marker_advances_like_label_and_counts_in_discard() {
    let mut memory = Memory::default();
    let mut p = program(b"event 60001\nevent death,7\nlabel after", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (3, 0));
    // Both events advance without effect, like LABEL.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.event_allocations, 2);
    assert_eq!(report.set_event_allocations, 0);
}
#[test]
fn setevent_resolves_register_and_jumps_on_event_busy() {
    use crate::original_program::RuntimeReferenceSlot;
    // Program: setevent 0,60001,retry -> dim 55 -> label retry -> dim 99
    // Success (ok true) advances to dim 55; busy (ok false) jumps to retry.
    let mut memory = Memory::default();
    let mut p = program(
        b"setevent 0,60001,retry\ndim_flt 1\nlabel retry\ndim_flt 2",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    // Success path: world returns true (no jump)
    memory
        .entity_world
        .set_event_results
        .insert((ActorReferenceId::from_existing(11), 60001), true);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        memory.entity_world.set_event_calls,
        vec![(ActorReferenceId::from_existing(11), 60001)]
    );
    // Reset to setevent and test busy path (jump)
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.command_time = 0;
    memory.entity_world.set_event_calls.clear();
    memory
        .entity_world
        .set_event_results
        .insert((ActorReferenceId::from_existing(11), 60001), false);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    // Jumped to label retry at index 2
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // Missing actor (empty slot) advances without calling world
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    memory.entity_world.set_event_calls.clear();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.entity_world.set_event_calls.is_empty());
    // Host failure propagates
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    memory.entity_world.set_event_fail = Some(ActorReferenceId::from_existing(11));
    let err = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{err:?}").contains("injected set-event failure"),
        "{err:?}"
    );
    memory.entity_world.set_event_fail = None;
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.set_event_allocations, 1);
}
#[test]
fn detector_setsignal_then_issignal_round_trip_jumps_by_signal() {
    use crate::original_program::RuntimeReferenceSlot;
    // 0: setsignal 0,1 | 1: issignal 0,hit1,miss1 | 2: label hit1
    // 3: setsignal 0,0 | 4: issignal 0,hit2,miss2 | 5: label miss1
    // 6: label hit2 | 7: label miss2
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_setsignal 0,1\ndetector_issignal 0,hit1,miss1\nlabel hit1\ndetector_setsignal 0,0\ndetector_issignal 0,hit2,miss2\nlabel miss1\nlabel hit2\nlabel miss2",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (8, 0));
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    // SETSIGNAL stores p[1] != 0 through dispatch.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        memory.entity_world.detector_sets,
        vec![(ActorReferenceId::from_existing(11), true)]
    );
    // ISSIGNAL reads the set bit and jumps to label1.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // LABEL advances past hit1 to the clearing store.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    // SETSIGNAL with 0 clears the bit through dispatch.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    assert_eq!(
        memory
            .entity_world
            .detector_signals
            .get(&ActorReferenceId::from_existing(11)),
        Some(&false)
    );
    // ISSIGNAL reads the cleared bit and jumps to label2 (miss2 at 7).
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 7);
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.detector_signal_allocations, 2);
}
#[test]
fn detector_issignal_empty_label_falls_through() {
    use crate::original_program::RuntimeReferenceSlot;
    // 0: setsignal 0,1 | 1: issignal 0,,miss | 2: setsignal 0,0 | 3: label miss.
    // The empty first label decodes (interior empty arguments count) and, like
    // NextCommand(NULL), advances instead of jumping.
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_setsignal 0,1\ndetector_issignal 0,,miss\ndetector_setsignal 0,0\nlabel miss",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (4, 0));
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    // Signal reads set but label1 is empty: fall through to the next command.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // Clear the bit, then reread: label2 still jumps.
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.detector_signal_allocations, 1);
}
#[test]
fn detector_arms_resolve_owner_and_gate_non_detectors() {
    use crate::original_program::RuntimeReferenceSlot;
    // Negative registers keep the script's own actor for both arms.
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_setsignal -1,5\ndetector_issignal -1,hit,miss\nlabel hit\nlabel miss",
        &mut memory,
    );
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        memory.entity_world.detector_sets,
        vec![(ActorReferenceId::from_existing(7), true)]
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // An out-of-range register keeps the owner instead of the empty slot.
    let mut memory = Memory::default();
    let mut p = program(b"detector_setsignal 9,1", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        memory.entity_world.detector_sets,
        vec![(ActorReferenceId::from_existing(7), true)]
    );
    // A resolved non-detector advances both arms without effect or jump.
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_setsignal 0,1\ndetector_issignal 0,hit,miss\nlabel hit\nlabel miss",
        &mut memory,
    );
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    memory
        .entity_world
        .non_detectors
        .insert(ActorReferenceId::from_existing(12));
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(12),
        )]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.entity_world.detector_sets.is_empty());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // An in-range empty slot resolves to no actor: the owner stays untouched.
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.entity_world.detector_sets.is_empty());
    assert!(!memory
        .entity_world
        .detector_signals
        .contains_key(&ActorReferenceId::from_existing(7)));
    // A missing label advances like the empty label.
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_setsignal 0,1\ndetector_issignal 0,nowhere1,nowhere2",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(11),
        )]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    // Host failures on either arm propagate instead of advancing silently.
    memory.entity_world.fail_detector = Some(ActorReferenceId::from_existing(11));
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected detector-signal failure"),
        "{error:?}"
    );
    // A failed call latches ProcessInterrupted; re-arm the host stage to
    // probe the second arm on the same program (test-harness stepping, like
    // the program_counter sets above).
    p.runtime.as_mut().unwrap().stage = RuntimeStage::Ready;
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected detector-signal failure"),
        "{error:?}"
    );
}
#[test]
fn detector_inrange_counts_live_in_range_humans() {
    // Detector vtable, owner 7 with human-type mask 0b11, frame 100 at the
    // origin; range word 10 scans range² = 100.0 (C_detector.cpp:205-227).
    let mut memory = Memory::default();
    let mut p = program(b"dim_flt 1\ndetector_inrange 0, 10", &mut memory);
    p.set_detector_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    let world = &mut memory.entity_world;
    world
        .detector_types
        .insert(ActorReferenceId::from_existing(7), 0b11);
    world.actor_frames.insert(
        ActorReferenceId::from_existing(7),
        FrameReferenceId::from_existing(100),
    );
    world
        .frame_positions
        .insert(FrameReferenceId::from_existing(100), [0.0, 0.0, 0.0]);
    world.active_list = vec![
        Some(ActorReferenceId::from_existing(20)),
        None,
        Some(ActorReferenceId::from_existing(21)),
        Some(ActorReferenceId::from_existing(22)),
        Some(ActorReferenceId::from_existing(23)),
        Some(ActorReferenceId::from_existing(24)),
        Some(ActorReferenceId::from_existing(25)),
    ];
    // 20: ENTITY/PLAYER type with matching bit 0, distance 5 (3,4,0).
    world.scan_candidates.insert(
        ActorReferenceId::from_existing(20),
        Some((Some(FrameReferenceId::from_existing(200)), 0b01)),
    );
    world
        .frame_positions
        .insert(FrameReferenceId::from_existing(200), [3.0, 4.0, 0.0]);
    // 21: matching bit 1 exactly at range (10,0,0); the native `<=` counts it.
    world.scan_candidates.insert(
        ActorReferenceId::from_existing(21),
        Some((Some(FrameReferenceId::from_existing(201)), 0b10)),
    );
    world
        .frame_positions
        .insert(FrameReferenceId::from_existing(201), [10.0, 0.0, 0.0]);
    // 22: no shared bit with 0b11, skipped despite proximity.
    world.scan_candidates.insert(
        ActorReferenceId::from_existing(22),
        Some((Some(FrameReferenceId::from_existing(202)), 0b100)),
    );
    world
        .frame_positions
        .insert(FrameReferenceId::from_existing(202), [1.0, 0.0, 0.0]);
    // 23: native ENTITY/PLAYER type gate, skipped.
    world
        .scan_candidates
        .insert(ActorReferenceId::from_existing(23), None);
    // 24: frameless host-only actor, skipped like GETACTORSDIST.
    world
        .scan_candidates
        .insert(ActorReferenceId::from_existing(24), Some((None, 0b11)));
    // 25: matching bits but out of range (11,0,0), skipped.
    world.scan_candidates.insert(
        ActorReferenceId::from_existing(25),
        Some((Some(FrameReferenceId::from_existing(203)), 0b11)),
    );
    world
        .frame_positions
        .insert(FrameReferenceId::from_existing(203), [11.0, 0.0, 0.0]);
    // Each call runs one instruction: dim_flt first, then the scan.
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 2);
    assert_eq!(fields.floats.as_ref().unwrap()[0], 2.0);
    // NextCommand zeroed the clock, then the arm added this tick's delta.
    assert_eq!(fields.command_time, 5);
    // A refusing frame position stops the scan loudly instead of skipping.
    p.runtime.as_mut().unwrap().stage = RuntimeStage::Ready;
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    memory.entity_world.fail_frame_pos = Some(FrameReferenceId::from_existing(200));
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected frame-pos failure"),
        "{error:?}"
    );
    // The failed frame is the first list entry. The reverse scan has
    // already counted the boundary hit and leaves the PC at INRANGE.
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 1);
    assert_eq!(fields.floats.as_deref().unwrap(), &[1.0]);
}
#[test]
fn detector_inrange_out_of_range_register_still_advances() {
    // The native register guard (`0 <= reg < num_float_regs`) skips the
    // zeroing and the scan but still takes NextCommand plus the tick's delta.
    let mut memory = Memory::default();
    let mut p = program(b"dim_flt 1\ndetector_inrange 9, 10", &mut memory);
    p.set_detector_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 2);
    assert_eq!(fields.floats.as_ref().unwrap()[0], 0.0);
    assert_eq!(fields.command_time, 5);
    assert!(memory.entity_world.detector_types.is_empty());
}
#[test]
fn detector_inrange_ignores_base_programs() {
    // Opcode 29 in a base program has no case in the base Process switch: no scan,
    // no float store, and the shared tail zeroes the clock.
    let mut memory = Memory::default();
    let mut p = program(b"dim_flt 1\ndetector_inrange 0, 10", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 2);
    assert_eq!(fields.floats.as_ref().unwrap()[0], 0.0);
    assert_eq!(fields.command_time, 0);
}
#[test]
fn detector_storage_parks_with_actstate_none() {
    // No saved-code chain exists in fresh admission, so STORAGE always takes
    // the SetActState(ACTSTATE_NONE = 2) branch and stays on the command,
    // accumulating the tick's delta like the native `command_time += time`.
    let mut memory = Memory::default();
    let mut p = program(b"program_storage", &mut memory);
    p.set_detector_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(3, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(
        memory
            .entity_world
            .act_states
            .get(&ActorReferenceId::from_existing(7)),
        Some(&2)
    );
    assert_eq!(p.runtime().unwrap().fields.command_time, 3);
    p.call_owned_process(4, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(p.runtime().unwrap().fields.command_time, 7);
}
#[test]
fn detector_waitforhit_latches_then_defers_to_collisions() {
    let mut memory = Memory::default();
    let mut p = program(b"detector_waitforhit", &mut memory);
    p.set_detector_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    memory.entity_world.collision_flags.insert(
        ActorReferenceId::from_existing(7),
        DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: false,
        },
    );
    // Latch first: wait_for_hit stores, ACTSTATE_INACTIVE (1) stores, then the
    // missing static collisions refuse loudly; the command does not advance.
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert_eq!(
        error,
        RuntimeError::Lookup(LookupError::UnsupportedWorldBackend)
    );
    assert_eq!(
        memory
            .entity_world
            .collision_flags
            .get(&ActorReferenceId::from_existing(7)),
        Some(&DetectorCollisionFlags {
            wait_for_hit: true,
            dyn_colls: false,
        })
    );
    assert_eq!(
        memory
            .entity_world
            .act_states
            .get(&ActorReferenceId::from_existing(7)),
        Some(&1)
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    // With dynamic collisions already running, the arm advances past the
    // command with no stores and no collision touch.
    p.runtime.as_mut().unwrap().stage = RuntimeStage::Ready;
    memory.entity_world.collision_flags.insert(
        ActorReferenceId::from_existing(7),
        DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: true,
        },
    );
    memory.entity_world.act_states.clear();
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(p.runtime().unwrap().fields.command_time, 5);
    assert!(memory.entity_world.act_states.is_empty());
    assert_eq!(
        memory
            .entity_world
            .collision_flags
            .get(&ActorReferenceId::from_existing(7)),
        Some(&DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: true,
        })
    );
}
#[test]
fn detector_create_and_erase_colls_latch_around_unavailable_collisions() {
    let mut memory = Memory::default();
    let mut p = program(
        b"detector_createdyncoll\ndetector_erasedyncoll",
        &mut memory,
    );
    p.set_detector_vtable();
    p.set_owner(Some(ActorReferenceId::from_existing(7)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    memory.entity_world.collision_flags.insert(
        ActorReferenceId::from_existing(7),
        DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: false,
        },
    );
    // CREATE latches dyn_colls, then the missing collision registry refuses.
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert_eq!(
        error,
        RuntimeError::Lookup(LookupError::UnsupportedWorldBackend)
    );
    assert_eq!(
        memory
            .entity_world
            .collision_flags
            .get(&ActorReferenceId::from_existing(7)),
        Some(&DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: true,
        })
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    // ERASE clears the latched flag, then the missing registry refuses.
    p.runtime.as_mut().unwrap().stage = RuntimeStage::Ready;
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert_eq!(
        error,
        RuntimeError::Lookup(LookupError::UnsupportedWorldBackend)
    );
    assert_eq!(
        memory
            .entity_world
            .collision_flags
            .get(&ActorReferenceId::from_existing(7)),
        Some(&DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: false,
        })
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    // While waiting for a hit, CREATE advances without touching anything.
    p.runtime.as_mut().unwrap().stage = RuntimeStage::Ready;
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    memory.entity_world.collision_flags.insert(
        ActorReferenceId::from_existing(7),
        DetectorCollisionFlags {
            wait_for_hit: true,
            dyn_colls: false,
        },
    );
    p.call_owned_process(5, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(p.runtime().unwrap().fields.command_time, 5);
    assert_eq!(
        memory
            .entity_world
            .collision_flags
            .get(&ActorReferenceId::from_existing(7)),
        Some(&DetectorCollisionFlags {
            wait_for_hit: true,
            dyn_colls: false,
        })
    );
}
#[test]
fn detector_waitforuse_parks_and_advances_when_triggered() {
    // When a backend consumes a use trigger (advancing PC in `effect`),
    // WAITFORUSE advances cleanly via DetectorNext to the next instruction.
    struct TriggerBackend {
        clock: crate::game_housekeeping::GameClock,
        world: FakeEntityWorld,
        triggered: bool,
    }
    impl RuntimeBackend for TriggerBackend {
        fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
            Some(self.clock.reader())
        }
        fn effect(
            &mut self,
            mut fields: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            if let RuntimeEffect::DetectorWaitForUse { .. } = effect {
                if self.triggered {
                    self.triggered = false;
                    fields.set_program_counter(fields.program_counter() + 1);
                }
            }
            Ok(())
        }
        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }
    }
    for (args, action, second) in [("", 0, 0), (" 5", 5, 0), (" 4, 0", 4, 0), (" 8, 1", 8, 1)] {
        let mut memory = Memory::default();
        let owner = ActorReferenceId::from_existing(7);
        let source =
            format!("commandblock 1\ndetector_waitforuse{args}\ndim_flt 1\ncommandblock 0");
        let mut p = program(source.as_bytes(), &mut memory);
        p.set_detector_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (4, 0));
        let wait = &p.runtime().unwrap().instructions.active()[1];
        assert_eq!(wait.opcode, 32);
        assert_eq!(
            wait.parameter
                .as_ref()
                .unwrap()
                .remaining_parameter()
                .unwrap()
                .values(),
            &[Some(action), Some(second)]
        );

        // A second tick without a use trigger still cannot run the next command.
        for delta in [5, 6] {
            p.call_owned_process(delta, &mut DispatchBudget::new(8).unwrap(), &mut memory)
                .unwrap();
            let fields = &p.runtime().unwrap().fields;
            assert_eq!(fields.program_counter(), 1);
            assert!(!fields.continuation());
            assert!(fields.floats.is_none());
            assert_eq!(memory.entity_world.act_states.get(&owner), Some(&1));
        }
        let expected = RuntimeEffect::DetectorWaitForUse {
            actor: owner,
            action,
            in_sector: second == 0,
        };
        assert!(memory.events.iter().any(|event| event.0 == expected));

        let mut trigger = TriggerBackend {
            clock: crate::game_housekeeping::GameClock::default(),
            world: FakeEntityWorld::default(),
            triggered: true,
        };
        p.call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut trigger)
            .unwrap();
        assert!(!trigger.triggered);
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
        assert_eq!(p.runtime().unwrap().fields.command_time, 7);
        p.call_owned_process(8, &mut DispatchBudget::new(8).unwrap(), &mut trigger)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 3);
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref().unwrap(),
            &[0.0]
        );
        p.discard_runtime_host().unwrap();
    }
}
#[test]
fn event_use_cb_toggles_top_flag_and_needs_stack() {
    let mut memory = Memory::default();
    // event_use_cb 1 sets GOSUB_EVENT_TIME (0x4000) on the top entry
    let mut p = program(b"event_use_cb 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.gosub_stack = vec![1];
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.gosub_stack, vec![0x4001]);
    // event_use_cb 0 clears it
    let mut p2 = program(b"event_use_cb 0", &mut memory);
    p2.init_fresh_runtime(&mut memory).unwrap();
    p2.runtime.as_mut().unwrap().fields.gosub_stack = vec![0x4001];
    p2.runtime
        .as_mut()
        .unwrap()
        .fields
        .scheduler
        .program_counter = 0;
    p2.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p2.runtime().unwrap().fields.gosub_stack, vec![0x0001]);
    // Empty stack advances without effect
    let mut p3 = program(b"event_use_cb 1", &mut memory);
    p3.init_fresh_runtime(&mut memory).unwrap();
    p3.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p3.runtime().unwrap().fields.program_counter(), 1);
    assert!(p3.runtime().unwrap().fields.gosub_stack.is_empty());
}
#[test]
fn dialogue_commands_without_effect_owners_refuse_to_advance() {
    let cases: &[(&[u8], u32)] = &[(b"dialog_begin 0,1", 78), (b"dialog_end", 79)];
    for &(source, opcode) in cases {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0));
        let effects_before = memory.events.len();
        let result = p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory);
        match result {
            Err(RuntimeError::Scheduler(message)) => {
                assert!(
                    message.contains(&format!("UnsupportedCommand({opcode})")),
                    "{message}"
                );
            }
            other => panic!("expected unsupported opcode {opcode}, got {other:?}"),
        }
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
        assert_eq!(memory.events.len(), effects_before);
        let report = p.discard_runtime_host().unwrap();
        assert_eq!(report.human_talk_allocations, 0);
    }
    // HUMAN_TALK (132) now executes and emits RuntimeEffect::HumanTalk.
    let mut memory = Memory::default();
    let mut p = program(b"human_talk 0,100", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.events.iter().any(|e| e.0
        == RuntimeEffect::HumanTalk {
            actor: None,
            speech_id: 100,
            kind: 0,
        }));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.human_talk_allocations, 1);
}
#[test]
fn commands_without_reconstructed_owners_stop_instead_of_advancing() {
    assert!(
        std::mem::size_of::<RuntimeEffect>() <= 80,
        "RuntimeEffect grew beyond 80 bytes: {}",
        std::mem::size_of::<RuntimeEffect>()
    );
    let cases: &[(&[u8], u32)] = &[(b"recloadfull \"cut.rep\"", 45)];
    for &(source, opcode) in cases {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0), "{opcode}");
        let result = p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory);
        match result {
            Err(RuntimeError::Scheduler(message)) => {
                assert!(
                    message.contains(&format!("UnsupportedCommand({opcode})")),
                    "{message}"
                );
            }
            other => panic!("expected unsupported opcode {opcode}, got {other:?}"),
        }
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    }
    // LOADDIFFERENCES (68), SOUNDFADE (36), HUMAN_FORCE_SETTOCAR (106),
    // EMITPARTICLE (113), and HUMAN_CANDIE (352) now emit live RuntimeEffects.
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nloaddifferences \"dif.chg\"\nsoundfade 0,1000,0.0,1.0\nhuman_force_settocar 0,1,0\nemitparticle 1,42\nemitparticle 1,42,5\nhuman_candie 0\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    let parent = FrameReferenceId::from_existing(17);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.frame_count = 2;
    fields.frames = Some(Box::new([
        RuntimeReferenceSlot::Empty,
        RuntimeReferenceSlot::Reference(parent),
    ]));
    // The compact block repeats even an untargeted fade with the same delta.
    let mut budget = DispatchBudget::new(1007).unwrap();
    p.call_owned_process(1, &mut budget, &mut memory).unwrap();
    assert_eq!(budget.remaining(), 0);
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    let mut expected_diff = [0u8; 64];
    expected_diff[..7].copy_from_slice(b"dif.chg");
    assert!(effects.contains(&RuntimeEffect::LoadDifferences {
        path: expected_diff,
        path_len: 7,
    }));
    let fade = RuntimeEffect::Presentation(ScriptPresentationCommand::SoundFade(ScriptSoundFade {
        frame: None,
        duration_ms: 1000,
        from_vol_bits: 0.0f32.to_bits(),
        to_vol_bits: 1.0f32.to_bits(),
    }));
    assert_eq!(
        effects.iter().filter(|effect| **effect == fade).count(),
        1000
    );
    assert!(
        effects.contains(&RuntimeEffect::Vehicle(ScriptVehicleCommand::ForceSeat {
            human: None,
            car: None,
            seat: 0,
        }))
    );
    for result_reg in [-1, 5] {
        assert!(effects.contains(&RuntimeEffect::Presentation(
            ScriptPresentationCommand::EmitParticle {
                parent,
                effect_index: 42,
                result_reg,
            }
        )));
    }
    assert!(effects.contains(&RuntimeEffect::HumanCanDie {
        actor: None,
        can_die: false,
    }));
    p.discard_runtime_host().unwrap();
}
#[test]
fn policemanager_add_and_del_resolve_human_and_car_back_to_front() {
    let mut memory = Memory::default();
    let human_a = ActorReferenceId::from_existing(10);
    let human_b = ActorReferenceId::from_existing(11);
    let car = ActorReferenceId::from_existing(12);
    let non_human = ActorReferenceId::from_existing(13);
    let frame_a = FrameReferenceId::from_existing(110);
    let frame_b = FrameReferenceId::from_existing(111);
    let frame_nh = FrameReferenceId::from_existing(113);
    memory.entity_world.primary_actors = vec![Some(human_a), Some(human_b), Some(non_human)];
    memory.entity_world.actor_frames.insert(human_a, frame_a);
    memory.entity_world.actor_frames.insert(human_b, frame_b);
    memory.entity_world.actor_frames.insert(non_human, frame_nh);
    memory
        .entity_world
        .frame_names
        .names
        .insert(frame_a, b"Paulie".to_vec());
    memory
        .entity_world
        .frame_names
        .names
        .insert(frame_b, b"paulie".to_vec());
    memory
        .entity_world
        .frame_names
        .names
        .insert(frame_nh, b"Paulie".to_vec());
    memory.entity_world.human_cars.insert(human_a, None);
    memory.entity_world.human_cars.insert(human_b, Some(car));
    memory.entity_world.car_speeds.insert(car, 0.0);
    memory.entity_world.non_humans.insert(non_human);
    // The car type resolves even if the condition cannot be read.
    memory.entity_world.fail_car = Some(car);

    let mut p = program(
        b"commandblock 1\npolicemanager_add \"Paulie\"\npolicemanager_del \"PAULIE\"\npolicemanager_add \"Missing\"\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (5, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(16).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    // Reverse scan skips trailing `non_human` and matches `human_b` (with `car`),
    // not `human_a`; `"Missing"` emits nothing.
    assert!(effects.contains(&RuntimeEffect::PoliceManagerAdd {
        human: 11,
        car: Some(12),
    }));
    assert!(effects.contains(&RuntimeEffect::PoliceManagerDel(11)));
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, RuntimeEffect::PoliceManagerAdd { .. }))
            .count(),
        1
    );
}
#[test]
fn mission_flow_commands_emit_effects_and_dispose_parameters() {
    let mut memory = Memory::default();
    let mut p = program(b"endofmission 1,2", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.events.iter().any(|e| e.0
        == RuntimeEffect::EndOfMission {
            status: 1,
            text_id: 2,
            sound_name: [0u8; 64],
            sound_name_len: 0,
        }));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.end_of_mission_allocations, 1);
    assert_eq!(report.change_mission_allocations, 0);

    let mut memory = Memory::default();
    let mut p = program(b"change_mission \"a\",\"b\",1.0", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory
        .events
        .iter()
        .any(|e| e.0 == RuntimeEffect::ChangeMission { owner: None }));
    assert_eq!(
        memory.change,
        Some((b"a".to_vec(), b"b".to_vec(), 1.0f32.to_bits()))
    );
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.end_of_mission_allocations, 0);
    assert_eq!(report.change_mission_allocations, 1);
}

#[test]
fn mission_objectives_dispatch_emits_staging_effects_in_order() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nmission_objectivesclear\nmission_objectives 5\nmission_objectives 5\nmission_objectivesremove 7\nmission_objectivesremove 5\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let staged: Vec<RuntimeEffect> = memory
        .events
        .iter()
        .map(|event| event.0)
        .filter(|effect| {
            matches!(
                effect,
                RuntimeEffect::MissionObjectivesAdd(_)
                    | RuntimeEffect::MissionObjectivesRemove(_)
                    | RuntimeEffect::MissionObjectivesClear
            )
        })
        .collect();
    assert_eq!(
        staged,
        vec![
            RuntimeEffect::MissionObjectivesClear,
            RuntimeEffect::MissionObjectivesAdd(5),
            RuntimeEffect::MissionObjectivesAdd(5),
            RuntimeEffect::MissionObjectivesRemove(7),
            RuntimeEffect::MissionObjectivesRemove(5),
        ]
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 7);
    p.discard_runtime_host().unwrap();
}

#[test]
fn mission_subtitles_dispatch_emits_staging_effects_in_order() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nintro_subtitle_add 6,7\nsubtitle_add 9\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let staged: Vec<RuntimeEffect> = memory
        .events
        .iter()
        .map(|event| event.0)
        .filter(|effect| {
            matches!(
                effect,
                RuntimeEffect::IntroSubtitleAdd(_, _) | RuntimeEffect::SubtitleAdd(_)
            )
        })
        .collect();
    assert_eq!(
        staged,
        vec![
            RuntimeEffect::IntroSubtitleAdd(6, 7),
            RuntimeEffect::SubtitleAdd(9),
        ]
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    p.discard_runtime_host().unwrap();
}
#[test]
fn get_tick_and_game_time_write_float_regs() {
    let mut memory = Memory::default();
    memory.clock.set(21);
    let mut p = program(b"dim_flt 2\ngetticktime 0\ngetgametime 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    // Caller-owned game time is independent of instruction count and delta.
    p.call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let floats = p.runtime().unwrap().fields.floats.as_ref().unwrap();
    assert_eq!(floats[0], 7.0);
    p.call_owned_process(7, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let floats = p.runtime().unwrap().fields.floats.as_ref().unwrap();
    assert_eq!(floats[1], 21.0);
    let before = memory.clock.get();
    p.call_owned_process(3, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    // At PC 3 (past end), run_scheduler returns immediately without dispatch, so game_time stays
    assert_eq!(memory.clock.get(), before);
}
#[test]
fn try_set_event_on_program_jumps_and_pushes_event_stack() {
    let mut memory = Memory::default();
    // Program with two events, the last (index 1) should be found
    let mut p = program(b"event 60001\nevent 60001\nlabel after", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    // First SetEvent should succeed and jump to last EVENT (index 1)
    let ok = p.try_set_event(60001).unwrap();
    assert_eq!(ok, crate::original_program::SetEventOutcome::Started);
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        p.runtime().unwrap().fields.gosub_stack,
        vec![0x8000 | 0x4000]
    );
    assert_eq!(p.runtime().unwrap().fields.event_command_time, 0);
    assert_eq!(p.runtime().unwrap().fields.command_time, 0);
    // Already inside event -> second call should return false (jump to label)
    let ok2 = p.try_set_event(60001).unwrap();
    assert_eq!(ok2, crate::original_program::SetEventOutcome::Busy);
    // Missing event id -> true (no jump)
    let ok3 = p.try_set_event(99999).unwrap();
    assert_eq!(ok3, crate::original_program::SetEventOutcome::NoEvent);
    // Plain return should pop and restore
    p.runtime.as_mut().unwrap().fields.command_time = 7;
    p.runtime.as_mut().unwrap().fields.event_command_time = 42;
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    // The program at PC 1 is EVENT, which advances to 2 (label) on next tick
    // But we set PC to 1 and have stack with event, then return at PC 1? Actually
    // we need to test return: set PC to a return instruction
    memory.clock.set(1);
    let mut p2 = program(b"return", &mut memory);
    p2.init_fresh_runtime(&mut memory).unwrap();
    p2.runtime.as_mut().unwrap().fields.gosub_stack = vec![0x8000 | 0x4000 | 5];
    p2.runtime.as_mut().unwrap().fields.event_command_time = 11;
    p2.runtime.as_mut().unwrap().fields.command_time = 3;
    p2.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p2.runtime().unwrap().fields.program_counter(), 5);
    assert_eq!(p2.runtime().unwrap().fields.command_time, 12);
}
#[test]
fn return_handles_event_time_restoration_and_plain_pop() {
    let mut memory = Memory::default();
    memory.clock.set(1);
    // Event return with back_in_time set should restore event_command_time
    let mut p = program(b"return", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.gosub_stack = vec![0x8000 | 0x4000 | 5]; // event + time
        fields.event_command_time = 42;
        fields.command_time = 7;
        fields.scheduler.program_counter = 0;
    }
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
    // With game_time, command_time = event_command_time + (game_time - event_time) = 42 + (1) = 43
    assert_eq!(p.runtime().unwrap().fields.command_time, 43);
    assert!(p.runtime().unwrap().fields.gosub_stack.is_empty());
    // Plain gosub return just jumps without time restore
    memory.clock.set(1);
    let mut p2 = program(b"return", &mut memory);
    p2.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p2.runtime.as_mut().unwrap().fields;
        fields.gosub_stack = vec![9];
        fields.command_time = 7;
        fields.event_command_time = 99;
        fields.scheduler.program_counter = 0;
    }
    p2.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p2.runtime().unwrap().fields.program_counter(), 9);
    assert_eq!(p2.runtime().unwrap().fields.command_time, 0);
}
#[test]
fn act_setstate_and_addweapon_advance_silently_without_resolution() {
    let mut memory = Memory::default();
    let mut p = program(
        b"act_setstate 5,active\nhuman_addweapon 5,9,7,100",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    // No registers and no owner: both advance without effect or error.
    for expected in 1..=2 {
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), expected);
    }
    assert!(memory.entity_world.act_states.is_empty());
    assert!(memory.entity_world.inventories.is_empty());
}

#[test]
fn failed_process_actor_release_is_uncertain_and_never_retried_by_done() {
    interrupted_process_release_blocks_done_and_execution(
        b"dim_act 2\ndim_act 4",
        RuntimeEffect::ReleaseActors,
        false,
    );
}
#[test]
fn failed_process_frame_release_is_uncertain_and_never_retried_by_done() {
    interrupted_process_release_blocks_done_and_execution(
        b"dim_frm 2\ndim_frm 4",
        RuntimeEffect::ReleaseFrames,
        false,
    );
}
#[test]
fn unwound_process_actor_release_is_uncertain_and_never_retried_by_done() {
    interrupted_process_release_blocks_done_and_execution(
        b"dim_act 2\ndim_act 4",
        RuntimeEffect::ReleaseActors,
        true,
    );
}
#[test]
fn unwound_process_frame_release_is_uncertain_and_never_retried_by_done() {
    interrupted_process_release_blocks_done_and_execution(
        b"dim_frm 2\ndim_frm 4",
        RuntimeEffect::ReleaseFrames,
        true,
    );
}
#[test]
fn nondestructive_process_failure_still_allows_done_cleanup() {
    let mut memory = Memory::default();
    // FRM_SETON1 (15) stays unimplemented and stops dispatch without effects.
    let mut p = program(b"dim_act 2\nfrm_seton1 0, 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .unwrap();
    assert!(p
        .call_owned_process(5, &mut DispatchBudget::new(4).unwrap(), &mut memory)
        .is_err());
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    memory.events.clear();
    p.done_fresh_runtime(&mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::Done);
    assert!(memory
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::ReleaseActors));
    p.discard_runtime_host().unwrap();
}
#[test]
fn no_payload_instructions_compile_without_scalar_allocation_and_stop_at_dispatch_dependency() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nuse_lightcache ignored, arguments",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (2, 0));
    assert!(p.runtime().unwrap().instructions.active()[1]
        .parameter
        .is_none());
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|event| event.0 == RuntimeEffect::AllocateScalar)
            .count(),
        1
    );
    // Opcode 180 executes through the backend boundary; inject its failure
    // to keep the dispatch-dependency stop this test pins.
    memory.fail = Some(RuntimeEffect::UseLightCache);
    assert!(p
        .call_owned_process(7, &mut DispatchBudget::new(5).unwrap(), &mut memory)
        .unwrap_err()
        .to_debug()
        .contains("required boundary interrupted"));
    assert_eq!(p.runtime().unwrap().fields.elapsed, 7);
    p.done_fresh_runtime(&mut memory).unwrap();
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|event| matches!(event.0, RuntimeEffect::ReleaseScalar(_)))
            .count(),
        1
    );
    p.discard_runtime_host().unwrap();
}
#[test]
fn compiled_end_keeps_scheduler_preclear_and_the_ownerless_pc() {
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\nend", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    // Without an owner or saved code, a repeated call observes the same END.
    p.call_owned_process(9, &mut DispatchBudget::new(5).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 1);
    assert_eq!(f.last_pc, 1);
    assert!(!f.continuation());
    assert_eq!(f.elapsed, 0);
    p.call_owned_process(9, &mut DispatchBudget::new(5).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(memory.entity_world.act_states.is_empty());
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}
#[test]
fn compiled_end_preserves_the_reached_pc_when_parking_the_owner_fails() {
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\nend\ndim_flt 1", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(9)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    memory.entity_world.fail_writes = true;
    assert!(matches!(
        p.call_owned_process(9, &mut DispatchBudget::new(5).unwrap(), &mut memory),
        Err(RuntimeError::Lookup(LookupError::Backend(_)))
    ));
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 1);
    assert!(!runtime.fields.continuation());
    assert!(runtime.fields.floats.is_none());
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}
#[test]
fn owned_subroutine_resets_actual_owner_and_pc_before_synchronous_delta_one_process() {
    let mut memory = Memory::default();
    let mut p = program(b"dim_act 2", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(9)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let f = &mut p.runtime.as_mut().unwrap().fields;
        f.scheduler.program_counter = 37;
        f.last_pc = 19;
        f.elapsed = 55;
        f.scheduler.continuation = 0;
    }
    p.call_owned_subroutine(&mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(
        (f.program_counter(), f.last_pc, f.elapsed, f.actor_count),
        (1, 0, 0, 2)
    );
    assert!(f.continuation());
    assert_eq!(p.owner(), None);
    // Native CallSubroutine passes delta1 without resetting elapsed55.
    // DIM sees56 at allocation; common advance resets elapsed afterward.
    assert!(memory
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::AllocateActors(2) && event.1 == 0 && event.2 == 56));
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}
#[test]
fn owned_subroutine_required_effect_failure_keeps_reset_prefix_and_delta_one_elapsed() {
    let mut memory = Memory::default();
    let mut p = program(b"use_lightcache", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(9)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 12;
    // Opcode 180 executes now; fail its backend effect to keep the failure
    // path (reset prefix, delta-one elapsed, cleared owner) this test pins.
    memory.fail = Some(RuntimeEffect::UseLightCache);
    assert!(p
        .call_owned_subroutine(&mut DispatchBudget::new(8).unwrap(), &mut memory)
        .is_err());
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 0);
    assert_eq!(f.elapsed, 1);
    assert!(f.continuation());
    assert_eq!(p.owner(), None);
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    p.done_fresh_runtime(&mut memory).unwrap();
    p.discard_runtime_host().unwrap();
}
impl RuntimeError {
    fn to_debug(&self) -> String {
        format!("{self:?}")
    }
}

#[test]
fn frm_seton_switches_register_frames_and_leaves_seton1_unsupported() {
    use crate::original_program::RuntimeReferenceSlot;
    // Empty slots advance without a world call.
    let mut memory = Memory::default();
    let mut empty = program(b"dim_frm 2\nfrm_seton 0, 1\nfrm_seton 1, 0", &mut memory);
    let progress = empty.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (3, 0));
    let instructions = empty.runtime().unwrap().instructions.active();
    assert_eq!(instructions[1].opcode, 14);
    assert_eq!(
        instructions[1]
            .parameter
            .as_ref()
            .unwrap()
            .pair_parameter()
            .unwrap()
            .values(),
        [Some(0), Some(1)]
    );
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|event| event.0 == RuntimeEffect::AllocatePair)
            .count(),
        2
    );
    empty
        .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    empty
        .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    empty
        .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(empty.runtime().unwrap().fields.program_counter(), 3);
    assert!(memory.entity_world.frame_switches.is_empty());
    empty.done_fresh_runtime(&mut memory).unwrap();
    empty.discard_runtime_host().unwrap();

    // Live slots switch through the world: the plain frame stores the core
    // state, the sound frame only records the deferred device switch.
    let mut memory = Memory::default();
    let mut live = program(b"dim_frm 2\nfrm_seton 0, 1\nfrm_seton 1, 0", &mut memory);
    live.init_fresh_runtime(&mut memory).unwrap();
    live.call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert!(memory.entity_world.frame_switches.is_empty());
    let plain = FrameReferenceId::from_existing(41);
    let sound = FrameReferenceId::from_existing(42);
    live.runtime.as_mut().unwrap().fields.frames = Some(
        vec![
            RuntimeReferenceSlot::Reference(plain),
            RuntimeReferenceSlot::Reference(sound),
        ]
        .into_boxed_slice(),
    );
    memory.entity_world.sound_frames.insert(sound);
    live.runtime
        .as_mut()
        .unwrap()
        .fields
        .scheduler
        .program_counter = 1;
    live.call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    live.call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        memory.entity_world.frame_switches,
        vec![(plain, true), (sound, false)]
    );
    assert_eq!(memory.entity_world.frame_states.get(&plain), Some(&true));
    assert!(!memory.entity_world.frame_states.contains_key(&sound));
    assert_eq!(live.runtime().unwrap().fields.program_counter(), 3);
    live.done_fresh_runtime(&mut memory).unwrap();
    live.discard_runtime_host().unwrap();

    // FRM_SETON1 decodes beside FRM_SETON but stays an explicit stop, with
    // reverse release order.
    let mut memory = Memory::default();
    let mut program = program(b"dim_frm 1\nfrm_seton1 2, 0", &mut memory);
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (2, 0));
    assert_eq!(
        program.runtime().unwrap().instructions.active()[1]
            .parameter
            .as_ref()
            .unwrap()
            .pair_parameter()
            .unwrap()
            .values(),
        [Some(2), Some(0)]
    );
    let error = {
        program
            .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        program
            .call_owned_process(9, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap_err()
    };
    assert!(
        format!("{error:?}").contains("UnsupportedCommand(15)"),
        "{error:?}"
    );
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 1);
    memory.events.clear();
    program.done_fresh_runtime(&mut memory).unwrap();
    let releases: Vec<_> = memory
        .events
        .iter()
        .filter_map(|event| matches!(event.0, RuntimeEffect::ReleasePair(_)).then_some(event.0))
        .collect();
    assert_eq!(releases, [RuntimeEffect::ReleasePair(15)]);
    assert_eq!(program.runtime().unwrap().instructions.active().len(), 0);
    let report = program.discard_runtime_host().unwrap();
    assert_eq!(report.pair_allocations, 0);
}

#[test]
fn frm_seton_guard_paths_advance_silently_or_stop_explicitly() {
    use crate::original_program::RuntimeReferenceSlot;
    // Out-of-range and negative registers without an owner advance silently.
    for source in [b"frm_seton 5, 1".as_slice(), b"frm_seton -1, 1".as_slice()] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(memory.entity_world.frame_switches.is_empty());
        p.discard_runtime_host().unwrap();
    }
    // Either form falls back to the script actor's frame when owned.
    for (source, on) in [
        (b"frm_seton 9, 0".as_slice(), false),
        (b"frm_seton -1, 1".as_slice(), true),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        let owner = ActorReferenceId::from_existing(7);
        let frame = FrameReferenceId::from_existing(43);
        p.set_owner(Some(owner)).unwrap();
        p.init_fresh_runtime(&mut memory).unwrap();
        memory.entity_world.actor_frames.insert(owner, frame);
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert_eq!(memory.entity_world.frame_switches, vec![(frame, on)]);
        assert_eq!(memory.entity_world.frame_states.get(&frame), Some(&on));
        p.discard_runtime_host().unwrap();
    }
    // A stale owner stops dispatch instead of switching a wrong frame.
    let mut memory = Memory::default();
    let mut p = program(b"frm_seton 9, 1", &mut memory);
    p.set_owner(Some(ActorReferenceId::from_existing(8)))
        .unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("StaleActor"), "{error:?}");
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    p.discard_runtime_host().unwrap();
    // A refusing world is a nondestructive stop: Done still runs.
    let mut memory = Memory::default();
    let mut p = program(b"dim_frm 1\nfrm_seton 0, 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert!(memory.entity_world.frame_switches.is_empty());
    // Seed a live slot and rewind to the switch; DIM_FRM owns the first pass.
    p.runtime.as_mut().unwrap().fields.frames = Some(
        vec![RuntimeReferenceSlot::Reference(
            FrameReferenceId::from_existing(44),
        )]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    memory.entity_world.fail_frame_switch = true;
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected frame-switch failure"),
        "{error:?}"
    );
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    memory.entity_world.fail_frame_switch = false;
    p.done_fresh_runtime(&mut memory).unwrap();
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::Done);
    p.discard_runtime_host().unwrap();
}

#[test]
fn frm_seton_outcome_marks_core_and_deferred_device_effects() {
    let mut world = FakeEntityWorld::default();
    let plain = FrameReferenceId::from_existing(7);
    let sound = FrameReferenceId::from_existing(8);
    world.sound_frames.insert(sound);
    assert_eq!(
        world.set_frame_on(plain, true).unwrap(),
        FrameSetOnOutcome {
            core_applied: true,
            device_effects_deferred: true,
        }
    );
    assert_eq!(
        world.set_frame_on(sound, true).unwrap(),
        FrameSetOnOutcome {
            core_applied: false,
            device_effects_deferred: true,
        }
    );
    assert_eq!(world.frame_states.get(&plain), Some(&true));
    assert!(!world.frame_states.contains_key(&sound));
}

#[test]
fn block_begin_end_set_clear_and_nest_modes() {
    // Each program parks on a WAIT so one call observes the flags mid-script.
    for (source, accepted, in_block, mode) in [
        (&b"{\nwait 1000"[..], 2, true, BLOCK_MODE_NONE),
        (&b"{ UP\nwait 1000"[..], 2, true, BLOCK_MODE_UP),
        (&b"{ DOWN\nwait 1000"[..], 2, true, BLOCK_MODE_DOWN),
        (&b"{ sideways\nwait 1000"[..], 2, true, BLOCK_MODE_NONE),
        (&b"{ UP\n}\nwait 1000"[..], 3, false, BLOCK_MODE_NONE),
        (&b"}\nwait 1000"[..], 2, false, BLOCK_MODE_NONE),
        (&b"{ UP\n{ DOWN\nwait 1000"[..], 3, true, BLOCK_MODE_DOWN),
        (
            &b"{ DOWN\n{ UP\n}\nwait 1000"[..],
            4,
            false,
            BLOCK_MODE_NONE,
        ),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!(
            (progress.accepted, progress.errors),
            (accepted, 0),
            "{source:?}"
        );
        // One owned-process call retires exactly one instruction (the
        // continuation starts cleared); step through the whole prefix so a
        // trailing WAIT parks mid-script and the flags are observable.
        for _ in 0..accepted {
            p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
                .unwrap();
        }
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(
            (fields.flags.in_block, fields.flags.block_mode),
            (in_block, mode),
            "{source:?}"
        );
        p.discard_runtime_host().unwrap();
    }
    // The opener takes the allocation boundary and releases in reverse order.
    let mut memory = Memory::default();
    let mut p = program(b"{ UP\n}", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    assert!(memory
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::AllocateBlock));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert!(!p.runtime().unwrap().fields.flags.in_block);
    memory.events.clear();
    p.done_fresh_runtime(&mut memory).unwrap();
    assert!(memory
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::ReleaseBlock(70)));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!((report.block_allocations, report.ifflt_allocations), (0, 0));
    // A two-word opener rejects the instruction but keeps the rest admitted.
    let mut memory = Memory::default();
    let mut p = program(b"{ UP, DOWN\ndim_flt 4", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 1));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.float_count, 4);
    assert!(!p.runtime().unwrap().fields.flags.in_block);
    p.discard_runtime_host().unwrap();
}

#[test]
fn iffltinrange_jumps_only_inside_the_closed_range() {
    for (value, range, expected) in [
        ("5", "iffltinrange 0, 1.0, 10.0, hit", 5.0f32),
        ("1.0", "iffltinrange 0, 1.0, 10.0, hit", 1.0f32),
        ("10.0", "iffltinrange 0, 1.0, 10.0, hit", 10.0f32),
        ("0", "iffltinrange 0, 1.0, 10.0, hit", 99.0f32),
        ("11", "iffltinrange 0, 1.0, 10.0, hit", 99.0f32),
        ("nan", "iffltinrange 0, 1.0, 10.0, hit", 99.0f32),
        ("5", "iffltinrange 9, 1.0, 10.0, hit", 99.0f32),
        ("5", "iffltinrange -1, 1.0, 10.0, hit", 99.0f32),
        ("5", "iffltinrange 0, 1.0, 10.0, nowhere", 99.0f32),
        ("5", "iffltinrange 0, 10.0, 1.0, hit", 99.0f32),
    ] {
        let source =
            format!("dim_flt 1\nlet flt[0] = {value}\n{range}\nlet flt[0] = 99\nlabel hit");
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (5, 0), "{source:?}");
        // Single-step semantics: one call retires one instruction; the
        // conditional jump skips the overwritten store when taken.
        for _ in 0..6 {
            if p.runtime().unwrap().fields.program_counter() == 5 {
                break;
            }
            p.call_owned_process(1, &mut DispatchBudget::new(12).unwrap(), &mut memory)
                .unwrap();
        }
        let bank = p.runtime().unwrap().fields.floats.as_ref().unwrap().clone();
        assert_eq!(bank[0].to_bits(), expected.to_bits(), "{source:?}");
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
        p.discard_runtime_host().unwrap();
    }
    // The range takes the allocation/conversion boundary and releases by opcode.
    let mut memory = Memory::default();
    let mut p = program(b"iffltinrange 0, 1.0, 10.0, hit", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    for effect in [
        RuntimeEffect::AllocateIfFlt,
        RuntimeEffect::ConvertIfFlt(0),
        RuntimeEffect::ConvertIfFlt(1),
        RuntimeEffect::ConvertIfFlt(2),
    ] {
        assert!(
            memory.events.iter().any(|event| event.0 == effect),
            "{effect:?}"
        );
    }
    memory.events.clear();
    p.done_fresh_runtime(&mut memory).unwrap();
    assert!(memory
        .events
        .iter()
        .any(|event| event.0 == RuntimeEffect::ReleaseIfFlt(20)));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.ifflt_allocations, 0);
    // Bad shapes reject the instruction without becoming executable.
    for source in [
        b"iffltinrange 0, 1, 2".as_slice(),
        b"iffltinrange 0, 1, 2, 0123456789abcdef".as_slice(),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{source:?}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn interrupted_second_pair_conversion_keeps_the_first_word_owned_until_host_discard() {
    let mut memory = Memory::default();
    let mut program = program(b"frm_seton 3, 1", &mut memory);
    memory.fail = Some(RuntimeEffect::ConvertPair(1));
    assert!(program.init_fresh_runtime(&mut memory).is_err());
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::CompileInterrupted);
    let pending = runtime.pending.as_ref().unwrap();
    assert_eq!(pending.opcode, 14);
    assert_eq!(
        pending
            .parameter
            .as_ref()
            .unwrap()
            .pair_parameter()
            .unwrap()
            .values(),
        [Some(3), None]
    );
    assert!(runtime.working_source.is_some());
    let report = program.discard_runtime_host().unwrap();
    assert_eq!(report.pair_allocations, 1);
    assert_eq!(report.scalar_allocations, 0);
    assert_eq!(report.name_allocations, 0);
}

#[test]
fn callsubroutine_stops_at_named_global_owner_without_advancing_or_replaying() {
    let mut memory = Memory::default();
    let mut caller = program(
        b"commandblock 1\ncallsubroutine \"Town Hub\"\ndim_flt 7",
        &mut memory,
    );
    let progress = caller.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (3, 0));
    let mut budget = DispatchBudget::new(8).unwrap();
    assert_eq!(
        caller.call_owned_process(1, &mut budget, &mut memory),
        Err(RuntimeError::GlobalProgramOwnerUnavailable(
            "Town Hub".into()
        ))
    );
    let runtime = caller.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 1);
    assert_eq!(runtime.fields.float_count, 0);
    assert_eq!(budget.remaining(), 6);
    assert!(caller
        .call_owned_process(1, &mut budget, &mut memory)
        .is_err());
    assert_eq!(budget.remaining(), 6);
    assert_eq!(caller.discard_runtime_host().unwrap().flow_allocations, 1);
}

#[test]
fn traffic_sector_sound_dispatches_each_name_once_in_script_order() {
    #[derive(Default)]
    struct Sectors(Vec<Vec<u8>>);
    impl RuntimeBackend for Sectors {
        fn set_traffic_sector_sound(&mut self, name: &[u8]) -> Result<(), RuntimeError> {
            self.0.push(name.to_vec());
            Ok(())
        }
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            _: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            panic!("unexpected runtime effect")
        }
    }
    let mut memory = Memory::default();
    let mut program = program(
        b"commandblock 1\nsettraffsectorsnd \"Town Hub\"\nsettraffsectorsnd unquoted\nsettraffsectorsnd \"Town Hub\"\ncommandblock 0",
        &mut memory,
    );
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (5, 0));
    let mut sectors = Sectors::default();
    let mut budget = DispatchBudget::new(5).unwrap();
    program
        .call_owned_process(2, &mut budget, &mut sectors)
        .unwrap();
    assert_eq!(sectors.0, [b"Town Hub".as_slice(), b"unknown", b"Town Hub"]);
    assert_eq!(program.runtime().unwrap().fields.program_counter(), 5);
    assert_eq!(budget.remaining(), 0);
    program.done_fresh_runtime(&mut memory).unwrap();
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|event| event.0 == RuntimeEffect::ReleaseFlow(317))
            .count(),
        3
    );
}

#[test]
fn traffic_sector_sound_without_owner_stops_before_advancing() {
    let mut memory = Memory::default();
    let mut program = program(b"settraffsectorsnd \"Town Hub\"\ndim_flt 1", &mut memory);
    program.init_fresh_runtime(&mut memory).unwrap();
    let mut budget = DispatchBudget::new(2).unwrap();
    assert_eq!(
        program.call_owned_process(3, &mut budget, &mut memory),
        Err(RuntimeError::Scheduler(
            "Backend(Domain(\"traffic sector sound owner unavailable\"))".into()
        ))
    );
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 0);
    assert_eq!(runtime.fields.command_time, 3);
    assert_eq!(runtime.fields.float_count, 0);
    assert_eq!(budget.remaining(), 1);
    assert_eq!(
        program.call_owned_process(3, &mut budget, &mut memory),
        Err(RuntimeError::Domain("runtime not ready"))
    );
    assert_eq!(budget.remaining(), 1);
}

#[derive(Default)]
struct FreerideTrafficSetupBackend {
    calls: usize,
    fail_on_call: Option<usize>,
}

impl RuntimeBackend for FreerideTrafficSetupBackend {
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        self.calls += 1;
        if self.fail_on_call == Some(self.calls) {
            return Err(RuntimeError::Domain(
                "synthetic freeride traffic setup failure",
            ));
        }
        Ok(())
    }

    fn effect(
        &mut self,
        _: RuntimeView<'_>,
        _: RuntimeEffect,
        _: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        panic!("unexpected runtime effect")
    }
}

#[test]
fn freeride_traffic_setup_dispatches_once_per_zero_parameter_instruction() {
    let mut memory = Memory::default();
    let mut program = program(
        b"commandblock 1\nfreeride_traffsetup\nfreeride_traffsetup\ncommandblock 0",
        &mut memory,
    );
    let progress = program.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (4, 0));
    let runtime = program.runtime().unwrap();
    for index in [1, 2] {
        assert_eq!(runtime.instructions.records[index].opcode, 389);
        assert!(runtime.instructions.records[index].parameter.is_none());
    }

    let mut backend = FreerideTrafficSetupBackend::default();
    let mut budget = DispatchBudget::new(4).unwrap();
    program
        .call_owned_process(2, &mut budget, &mut backend)
        .unwrap();
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::Ready);
    assert_eq!(runtime.fields.program_counter(), 4);
    assert_eq!(budget.remaining(), 0);
    assert_eq!(backend.calls, 2);

    program
        .call_owned_process(2, &mut budget, &mut backend)
        .unwrap();
    assert_eq!(backend.calls, 2);
}

#[test]
fn freeride_traffic_setup_without_owner_interrupts_at_the_instruction() {
    let mut memory = Memory::default();
    let mut program = program(b"freeride_traffsetup", &mut memory);
    program.init_fresh_runtime(&mut memory).unwrap();
    let mut budget = DispatchBudget::new(2).unwrap();
    assert_eq!(
        program.call_owned_process(3, &mut budget, &mut memory),
        Err(RuntimeError::Scheduler(
            "Backend(Domain(\"freeride traffic setup owner unavailable\"))".into()
        ))
    );
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 0);
    assert_eq!(runtime.fields.command_time, 3);
    assert_eq!(budget.remaining(), 1);
}

#[test]
fn freeride_traffic_setup_backend_error_preserves_the_prefix_without_replay() {
    let mut memory = Memory::default();
    let mut program = program(
        b"commandblock 1\nfreeride_traffsetup\nfreeride_traffsetup\nfreeride_traffsetup",
        &mut memory,
    );
    program.init_fresh_runtime(&mut memory).unwrap();
    let mut backend = FreerideTrafficSetupBackend {
        calls: 0,
        fail_on_call: Some(2),
    };
    let mut budget = DispatchBudget::new(4).unwrap();
    assert_eq!(
        program.call_owned_process(3, &mut budget, &mut backend),
        Err(RuntimeError::Scheduler(
            "Backend(Domain(\"synthetic freeride traffic setup failure\"))".into()
        ))
    );
    let runtime = program.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 2);
    assert_eq!(runtime.fields.command_time, 3);
    assert_eq!(budget.remaining(), 1);
    assert_eq!(backend.calls, 2);
    assert_eq!(
        program.call_owned_process(3, &mut budget, &mut backend),
        Err(RuntimeError::Domain("runtime not ready"))
    );
    assert_eq!(budget.remaining(), 1);
    assert_eq!(backend.calls, 2);
}

#[test]
fn goto_label_jumps_forward_and_skips_unreached_bank() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngoto target\ndim_flt 99\nlabel target\ndim_flt 2\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 6);
    assert_eq!(f.float_count, 2);
    assert_eq!(f.floats.as_ref().unwrap().as_ref(), &[0.0f32, 0.0f32]);
}

#[test]
fn goto_missing_label_falls_through_and_backward_jump_loops() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngoto nowhere\ndim_flt 5\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.float_count, 5);

    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nlabel top\ngoto top\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    let result = p.call_owned_process(1, &mut DispatchBudget::new(3).unwrap(), &mut memory);
    assert!(result.is_err());
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
}

#[test]
fn goto_register_indirect_uses_truncated_bank_value() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 2\nlet flt[0] = 1\ngoto flt[0]\ndim_flt 7\nlabel 1\ndim_flt 3\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(20).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 8);
    assert_eq!(f.float_count, 3);
}

#[test]
fn label_search_prefers_last_match_case_insensitively() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\nlabel X\ngoto x\nlabel X\ndim_flt 8\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.float_count, 8);
}

#[test]
fn gosub_return_nests_and_empty_stack_advances() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngosub sub\ndim_flt 9\nlabel sub\ndim_flt 4\nreturn\ndim_flt 5\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(20).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 8);
    // DIM only grows the bank (or frees it), so the later smaller sizes keep
    // the first nine zeroed slots; the count proves the re-entry happened.
    assert_eq!(f.float_count, 9);
    assert!(f.gosub_stack.is_empty());
    // The second bank allocation lands back on the gosub return target: the
    // program-counter trail proves the backward jump instead of a fallthrough.
    let allocations: Vec<u32> = memory
        .events
        .iter()
        .filter(|event| matches!(event.0, RuntimeEffect::AllocateFloats(_)))
        .map(|event| event.1)
        .collect();
    assert_eq!(allocations, vec![4, 2]);
}

#[test]
fn return_with_stop_flag_clears_and_stops_loop() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngosub s\nlabel s\nreturn\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.flags.stop_at_return = true;
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 2);
    assert!(!f.continuation());
    assert!(!f.flags.stop_at_return);
}

#[test]
fn wait_holds_pc_across_calls_until_clock_reaches_threshold() {
    let mut memory = Memory::default();
    let mut p = program(b"wait 30", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    p.call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
}

#[test]
fn wait_register_operand_holds_then_releases() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 50\nwait flt[0]\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
}

#[test]
fn jump_resets_command_clock_while_stay_preserves_it() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngoto w\nlabel w\nwait 40\ndim_flt 3\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    // goto, label, then three held WAIT dispatches, the DIM and the closing
    // block: eight dispatches. A budget of four must exhaust instead. The
    // exhausted first call leaves the runtime interrupted, so the full run
    // uses a fresh program with the same source.
    let result = p.call_owned_process(16, &mut DispatchBudget::new(4).unwrap(), &mut memory);
    assert!(result.is_err());
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ngoto w\nlabel w\nwait 40\ndim_flt 3\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(16, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.float_count, 3);
}

#[test]
fn let_executes_all_operators_over_live_bank() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 5\nlet flt[0] = 6\nlet flt[1] = flt[0] + 4\nlet flt[2] = flt[1] - 20\nlet flt[3] = flt[1] * flt[2]\nlet flt[4] = flt[3] / flt[1]\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(20).unwrap(), &mut memory)
        .unwrap();
    let bank = p.runtime().unwrap().fields.floats.as_ref().unwrap().clone();
    assert_eq!(
        bank.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        [6.0f32, 10.0, -10.0, -100.0, -10.0]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
}

#[test]
fn let_division_guards_zero_and_mrg_zero_boundary() {
    for (source, expected) in [
        (
            &b"commandblock 1\ndim_flt 1\nlet flt[0] = 1 / 0\ncommandblock 0"[..],
            0.0f32,
        ),
        (
            &b"commandblock 1\ndim_flt 1\nlet flt[0] = 1 / 0.000000001\ncommandblock 0"[..],
            0.0f32,
        ),
        (
            &b"commandblock 1\ndim_flt 1\nlet flt[0] = 1 / 0.0000001\ncommandblock 0"[..],
            10000000.0f32,
        ),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
            expected.to_bits()
        );
    }
}

#[test]
fn let_guard_failure_and_bad_register_leave_bank_untouched() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 2\nlet flt[9] = 1\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let f = &p.runtime().unwrap().fields;
    assert_eq!(f.program_counter(), 4);
    assert_eq!(f.floats.as_ref().unwrap().as_ref(), &[0.0f32, 0.0f32]);

    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 2\nlet flt[0] = flt[9] + 1\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 4);
    assert_eq!(
        p.runtime()
            .unwrap()
            .fields
            .floats
            .as_ref()
            .unwrap()
            .as_ref(),
        &[0.0f32, 0.0f32]
    );
}

#[test]
fn if_out_of_range_register_skips_without_reading_it() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 2\nif flt[9] = 0, yes, no\nlet flt[0] = 17\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (5, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 5);
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0],
        17.0
    );
}

#[test]
fn if_branches_taken_not_taken_and_missing_labels() {
    let taken = b"commandblock 1\ndim_flt 2\nlet flt[0] = 5\nlet flt[1] = 5\nif flt[0] = flt[1], yes, no\nlabel no\nlet flt[0] = 222\ngoto done\nlabel yes\nlet flt[0] = 111\nlabel done\ncommandblock 0";
    let mut memory = Memory::default();
    let mut p = program(taken, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(20).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        111.0f32.to_bits()
    );

    let not_taken = b"commandblock 1\ndim_flt 2\nlet flt[0] = 5\nlet flt[1] = 5\nif flt[0] < flt[1], yes, no\nlabel no\nlet flt[0] = 222\ngoto done\nlabel yes\nlet flt[0] = 111\nlabel done\ncommandblock 0";
    let mut memory = Memory::default();
    let mut p = program(not_taken, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(20).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        222.0f32.to_bits()
    );

    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 1\nif flt[0] = 0, missing, also_missing\nlet flt[0] = 333\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        333.0f32.to_bits()
    );
}

#[test]
fn rnd_follows_msvc_sequence_range_rule_and_guards() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 3\nrnd 0, 100\nrnd 1, 1\nrnd 2, 0\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let bank = p.runtime().unwrap().fields.floats.as_ref().unwrap().clone();
    // LCG from seed 1 draws 41, 18467, 6334; 41 % 100 is 41.
    assert_eq!(bank[0].to_bits(), 0x42240000);
    assert_eq!(bank[1].to_bits(), 0x3f104721);
    assert_eq!(bank[2].to_bits(), 0x3e45f18c);
    assert_eq!(memory.random.state(), 415139642);

    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 1\nrnd 9, 100\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime()
            .unwrap()
            .fields
            .floats
            .as_ref()
            .unwrap()
            .as_ref(),
        &[0.0f32]
    );

    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 1\nrnd -1, 5\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    assert!(p
        .call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .is_err());
}

#[test]
fn done_releases_float_bank_before_frames_and_actors() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 2\ndim_frm 1\ndim_act 1\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    p.done_fresh_runtime(&mut memory).unwrap();
    let floats = memory
        .events
        .iter()
        .position(|event| event.0 == RuntimeEffect::ReleaseFloats)
        .unwrap();
    let frames = memory
        .events
        .iter()
        .position(|event| event.0 == RuntimeEffect::ReleaseFrames)
        .unwrap();
    let actors = memory
        .events
        .iter()
        .position(|event| event.0 == RuntimeEffect::ReleaseActors)
        .unwrap();
    assert!(floats < frames && frames < actors);
    let f = &p.runtime().unwrap().fields;
    assert_eq!((f.float_count, f.frame_count, f.actor_count), (0, 0, 0));
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.float_slots, 0);
    assert_eq!(report.flow_allocations, 0);
}

#[test]
fn game_nightmission_reports_nonzero_test_through_backend() {
    for (argument, expected) in [(1, true), (0, false), (-5, true)] {
        let mut memory = Memory::default();
        let source = format!("game_nightmission {argument}");
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0));
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(
            memory
                .events
                .iter()
                .any(|event| event.0 == RuntimeEffect::SetNightMission(expected)),
            "missing SetNightMission({expected}) for argument {argument}"
        );
    }
}

#[test]
fn use_lightcache_reports_operandless_request_through_backend() {
    let mut memory = Memory::default();
    let mut p = program(b"use_lightcache", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(
        memory
            .events
            .iter()
            .any(|event| event.0 == RuntimeEffect::UseLightCache),
        "missing UseLightCache effect"
    );
}

#[test]
fn stream_play_out_of_range_register_advances_silently() {
    for tail in ["stream_play 7", "stream_play -1"] {
        let mut memory = Memory::default();
        let source = format!("commandblock 1\ndim_flt 2\n{tail}\ncommandblock 0");
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (4, 0));
        p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
            .unwrap();
        // Register outside [0, float_count): the native short-circuit skips
        // the bank read, so no handle is resolved and no effect fires.
        assert!(
            !memory
                .events
                .iter()
                .any(|event| matches!(event.0, RuntimeEffect::PlayStream(_))),
            "out-of-range stream_play must not report a handle"
        );
    }
}

#[test]
fn stream_play_reports_resolved_handle_through_backend() {
    let mut memory = Memory::default();
    let mut p = program(b"stream_play 1", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    // Admitted bank with a stored show handle, like the detector float
    // setup in the scan tests: register 1 reads 9.0.
    p.runtime.as_mut().unwrap().fields.float_count = 2;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32, 9.0].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert!(
        memory
            .events
            .iter()
            .any(|event| event.0 == RuntimeEffect::PlayStream(9)),
        "missing PlayStream(9) effect"
    );
}

#[test]
fn timeron_reports_staged_words_through_backend() {
    let mut memory = Memory::default();
    let mut p = program(b"timeron 7,8,9,10", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(
        memory
            .events
            .iter()
            .any(|event| event.0 == RuntimeEffect::TimerOn(7, 8, 9, 10)),
        "missing TimerOn(7, 8, 9, 10) effect"
    );
}

#[test]
fn getactorsdist_measures_world_distance_and_dead_sign() {
    use crate::original_program::RuntimeReferenceSlot;
    // Hand-derived: A at [0,0,0], B at [3,4,0] gives 5.0; fourth word 0
    // skips the dead gate. One call retires one instruction.
    let mut memory = Memory::default();
    let mut p = program(b"getactorsdist 0,1,0", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    let actor_a = ActorReferenceId::from_existing(11);
    let actor_b = ActorReferenceId::from_existing(12);
    let frame_a = FrameReferenceId::from_existing(21);
    let frame_b = FrameReferenceId::from_existing(22);
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(actor_a),
            RuntimeReferenceSlot::Reference(actor_b),
        ]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32].into_boxed_slice());
    memory.entity_world.actor_frames.insert(actor_a, frame_a);
    memory.entity_world.actor_frames.insert(actor_b, frame_b);
    memory
        .entity_world
        .frame_positions
        .insert(frame_a, [0.0, 0.0, 0.0]);
    memory
        .entity_world
        .frame_positions
        .insert(frame_b, [3.0, 4.0, 0.0]);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        5.0f32.to_bits()
    );
    let report = p.discard_runtime_host().unwrap();
    assert_eq!(report.getactorsdist_allocations, 1);

    // Dead gate: same point gives 0.0, clamped to 0.1 then negated to -0.1.
    let mut memory = Memory::default();
    let mut p = program(b"getactorsdist 0,1,0,1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(actor_a),
            RuntimeReferenceSlot::Reference(actor_b),
        ]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32].into_boxed_slice());
    memory.entity_world.actor_frames.insert(actor_a, frame_a);
    memory.entity_world.actor_frames.insert(actor_b, frame_b);
    memory
        .entity_world
        .frame_positions
        .insert(frame_a, [1.0, 2.0, 2.0]);
    memory
        .entity_world
        .frame_positions
        .insert(frame_b, [1.0, 2.0, 2.0]);
    memory.entity_world.dead.insert(actor_b, true);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        (-0.1f32).to_bits()
    );

    // Alive second actor with the flag set keeps the positive distance.
    memory.entity_world.dead.insert(actor_b, false);
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![9.0f32].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        0.0f32.to_bits()
    );

    // Bad float register leaves the bank untouched and advances.
    let mut memory = Memory::default();
    let mut p = program(b"getactorsdist 0,1,9", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(actor_a),
            RuntimeReferenceSlot::Reference(actor_b),
        ]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![7.0f32].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        7.0f32.to_bits()
    );

    // Missing source actor stores 0.0 first and advances.
    let mut memory = Memory::default();
    let mut p = program(b"getactorsdist 0,1,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Empty,
            RuntimeReferenceSlot::Reference(actor_b),
        ]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![7.0f32].into_boxed_slice());
    memory.entity_world.actor_frames.insert(actor_b, frame_b);
    memory
        .entity_world
        .frame_positions
        .insert(frame_b, [3.0, 4.0, 0.0]);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        0.0f32.to_bits()
    );

    // Stale actor frame stops dispatch instead of inventing a distance.
    let mut memory = Memory::default();
    let mut p = program(b"getactorsdist 0,1,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let stale = ActorReferenceId::from_existing(99);
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(stale),
            RuntimeReferenceSlot::Reference(actor_b),
        ]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32].into_boxed_slice());
    memory.entity_world.actor_frames.insert(actor_b, frame_b);
    memory
        .entity_world
        .frame_positions
        .insert(frame_b, [0.0, 0.0, 0.0]);
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("StaleActor"), "{error:?}");
    p.discard_runtime_host().unwrap();
}

#[test]
fn human_getowner_copies_live_car_and_gates_non_humans() {
    use crate::original_program::RuntimeReferenceSlot;
    // Human with a car writes the car; one call retires one instruction.
    let mut memory = Memory::default();
    let mut p = program(b"human_getowner 0,1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let human = ActorReferenceId::from_existing(11);
    let car = ActorReferenceId::from_existing(12);
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(human),
            RuntimeReferenceSlot::Empty,
        ]
        .into_boxed_slice(),
    );
    memory.entity_world.human_cars.insert(human, Some(car));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        p.runtime().unwrap().fields.actors.as_ref().unwrap()[1],
        RuntimeReferenceSlot::Reference(car)
    );

    // Human with no car writes null (empty).
    memory.entity_world.human_cars.insert(human, None);
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(human),
            RuntimeReferenceSlot::Reference(car),
        ]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.actors.as_ref().unwrap()[1],
        RuntimeReferenceSlot::Empty
    );

    // Resolved non-human advances without touching the destination.
    let mut memory = Memory::default();
    let mut p = program(b"human_getowner 0,1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let other = ActorReferenceId::from_existing(13);
    let keep = ActorReferenceId::from_existing(14);
    p.runtime.as_mut().unwrap().fields.actor_count = 2;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Reference(other),
            RuntimeReferenceSlot::Reference(keep),
        ]
        .into_boxed_slice(),
    );
    memory.entity_world.non_humans.insert(other);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.actors.as_ref().unwrap()[1],
        RuntimeReferenceSlot::Reference(keep)
    );

    // Empty source leaves the destination untouched.
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![
            RuntimeReferenceSlot::Empty,
            RuntimeReferenceSlot::Reference(keep),
        ]
        .into_boxed_slice(),
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.actors.as_ref().unwrap()[1],
        RuntimeReferenceSlot::Reference(keep)
    );

    // Out-of-range source breaks without a world call.
    let mut memory = Memory::default();
    let mut p = program(b"human_getowner 9,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    p.discard_runtime_host().unwrap();
}

fn property_program(
    source: &[u8],
    memory: &mut Memory,
    actors: Vec<crate::original_program::RuntimeReferenceSlot<ActorReferenceId>>,
    floats: Vec<f32>,
) -> CProgram {
    let mut p = program(source, memory);
    let progress = p.init_fresh_runtime(memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = actors.len() as u32;
    fields.actors = Some(actors.into_boxed_slice());
    fields.float_count = floats.len() as u32;
    fields.floats = Some(floats.into_boxed_slice());
    p
}

fn property_read(current: f32, max: f32) -> crate::script_lookup::HumanPropertyRead {
    crate::script_lookup::HumanPropertyRead {
        current,
        max,
        energy: current,
        alive: true,
        game_player: false,
        wingman: -1,
    }
}

#[test]
fn human_getproperty_reads_percent_of_maximum() {
    use crate::original_program::RuntimeReferenceSlot::{Empty, Reference};
    let human = ActorReferenceId::from_existing(21);
    let cases: &[(&[u8], crate::script_lookup::HumanPropertyRead, f32)] = &[
        // 45 of 60 energy is 75 percent.
        (
            b"human_getproperty 0,1,Energy",
            property_read(45.0, 60.0),
            75.0,
        ),
        // A zero maximum reads 0 instead of dividing.
        (
            b"human_getproperty 0,1,energy",
            property_read(5.0, 0.0),
            0.0,
        ),
        // A human that is not alive reads 0 energy.
        (
            b"human_getproperty 0,1,Energy",
            crate::script_lookup::HumanPropertyRead {
                alive: false,
                ..property_read(45.0, 60.0)
            },
            0.0,
        ),
    ];
    for (source, read, expected) in cases {
        let mut memory = Memory::default();
        memory
            .entity_world
            .human_properties
            .insert((human, 1), *read);
        let mut p = property_program(source, &mut memory, vec![Reference(human)], vec![9.0, 9.0]);
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(fields.program_counter(), 1);
        assert_eq!(fields.floats.as_ref().unwrap()[..], [9.0, *expected]);
    }
    // A dead alive latch does not zero other properties.
    let mut memory = Memory::default();
    memory.entity_world.human_properties.insert(
        (human, 7),
        crate::script_lookup::HumanPropertyRead {
            alive: false,
            ..property_read(0.5, 1.0)
        },
    );
    let mut p = property_program(
        b"human_getproperty 0,0,Speed",
        &mut memory,
        vec![Reference(human)],
        vec![9.0],
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0],
        50.0
    );
    // Empty and out-of-range actors, non-humans and a bad float register
    // advance without a store.
    for (source, actors) in [
        (&b"human_getproperty 0,0,Energy"[..], vec![Empty]),
        (&b"human_getproperty 3,0,Energy"[..], vec![Reference(human)]),
        (&b"human_getproperty 0,4,Energy"[..], vec![Reference(human)]),
    ] {
        let mut memory = Memory::default();
        memory
            .entity_world
            .human_properties
            .insert((human, 1), property_read(1.0, 1.0));
        let mut p = property_program(source, &mut memory, actors, vec![9.0]);
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert_eq!(p.runtime().unwrap().fields.floats.as_ref().unwrap()[0], 9.0);
    }
    let mut memory = Memory::default();
    memory.entity_world.non_humans.insert(human);
    let mut p = property_program(
        b"human_getproperty 0,0,Energy",
        &mut memory,
        vec![Reference(human)],
        vec![9.0],
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.floats.as_ref().unwrap()[0], 9.0);
}

#[test]
fn human_setproperty_stores_percent_of_maximum() {
    use crate::original_program::RuntimeReferenceSlot::Reference;
    let human = ActorReferenceId::from_existing(22);
    // 80 percent of a 200 maximum, in the original single-precision order
    // (value * .01f * max); the register form reads flt[1].
    for (source, expected) in [
        (
            &b"human_setproperty 0,80,Energy"[..],
            80.0f32 * 0.01 * 200.0,
        ),
        (
            &b"human_setproperty 0,flt[1],Energy"[..],
            25.0f32 * 0.01 * 200.0,
        ),
        // An out-of-range register keeps the zero literal.
        (&b"human_setproperty 0,flt[5],Strenght"[..], 0.0),
    ] {
        let mut memory = Memory::default();
        let property = if expected == 0.0 { 0 } else { 1 };
        memory
            .entity_world
            .human_properties
            .insert((human, property), property_read(100.0, 200.0));
        let mut p = property_program(source, &mut memory, vec![Reference(human)], vec![0.0, 25.0]);
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert_eq!(
            memory.entity_world.property_sets,
            vec![(human, property, expected)]
        );
    }
}

#[test]
fn human_setproperty_stops_before_the_unowned_death_hit() {
    use crate::original_program::RuntimeReferenceSlot::Reference;
    let human = ActorReferenceId::from_existing(23);
    // Energy falling below 0.01 needs C_human::Hit.
    let mut memory = Memory::default();
    memory
        .entity_world
        .human_properties
        .insert((human, 1), property_read(50.0, 100.0));
    let mut p = property_program(
        b"human_setproperty 0,0,Energy",
        &mut memory,
        vec![Reference(human)],
        vec![],
    );
    let result = p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory);
    assert!(
        matches!(&result, Err(RuntimeError::Scheduler(m)) if m.contains("UnsupportedCommand(102)")),
        "{result:?}"
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert!(memory.entity_world.property_sets.is_empty());
    // An already-dead human can be set to zero again without a Hit.
    let mut memory = Memory::default();
    memory.entity_world.human_properties.insert(
        (human, 1),
        crate::script_lookup::HumanPropertyRead {
            energy: 0.0,
            ..property_read(0.0, 100.0)
        },
    );
    let mut p = property_program(
        b"human_setproperty 0,0,Energy",
        &mut memory,
        vec![Reference(human)],
        vec![],
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(memory.entity_world.property_sets, vec![(human, 1, 0.0)]);
}

#[test]
fn human_setproperty_shows_player_and_wingman_lives() {
    use crate::original_program::RuntimeReferenceSlot::Reference;
    let human = ActorReferenceId::from_existing(24);
    for (read, expected) in [
        (
            crate::script_lookup::HumanPropertyRead {
                game_player: true,
                ..property_read(50.0, 100.0)
            },
            // Lives follow the stored energy: 90 percent.
            RuntimeEffect::HudPlayerLives(90),
        ),
        (
            crate::script_lookup::HumanPropertyRead {
                wingman: 2,
                ..property_read(45.0, 60.0)
            },
            // 90 percent of 60, back as a percentage, in the original's
            // single-precision order (the stored value, then lives).
            RuntimeEffect::HudWingmanLives(
                2,
                ftol_low_word(90.0f32 * 0.01 * 60.0 / 60.0 * 100.0) as u32,
            ),
        ),
    ] {
        let mut memory = Memory::default();
        memory
            .entity_world
            .human_properties
            .insert((human, 1), read);
        let mut p = property_program(
            b"human_setproperty 0,90,Energy",
            &mut memory,
            vec![Reference(human)],
            vec![],
        );
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert_eq!(memory.entity_world.property_sets.len(), 1);
        let lives: Vec<RuntimeEffect> = memory
            .events
            .iter()
            .map(|event| event.0)
            .filter(|effect| {
                matches!(
                    effect,
                    RuntimeEffect::HudPlayerLives(_) | RuntimeEffect::HudWingmanLives(..)
                )
            })
            .collect();
        assert_eq!(lives, vec![expected]);
    }
}

#[test]
fn hud_lives_cast_matches_the_ftol_low_word() {
    assert_eq!(ftol_low_word(89.9), 89);
    assert_eq!(ftol_low_word(-0.5), 0);
    // Indefinite i64::MIN keeps a zero low word; large values wrap.
    assert_eq!(ftol_low_word(f32::INFINITY), 0);
    assert_eq!(ftol_low_word(f32::NAN), 0);
    assert_eq!(ftol_low_word(3.0e9), -1_294_967_296);
}

#[test]
fn zatmyse_fades_with_the_default_time() {
    for (source, expected) in [
        (&b"zatmyse 1,1"[..], RuntimeEffect::HudFadeInOut(true, 1)),
        (b"zatmyse 0", RuntimeEffect::HudFadeInOut(false, 500)),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(memory.events.iter().any(|event| event.0 == expected));
    }
}

#[test]
fn wingman_setindicator_sets_the_human_and_the_hud() {
    use crate::original_program::RuntimeReferenceSlot::{Empty, Reference};
    let human = ActorReferenceId::from_existing(25);
    let mut memory = Memory::default();
    memory
        .entity_world
        .human_properties
        .insert((human, 1), property_read(30.0, 60.0));
    let mut p = property_program(
        b"wingman_setindicator 0,5,1",
        &mut memory,
        vec![Reference(human)],
        vec![],
    );
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(memory.entity_world.wingman_sets, vec![(human, 1, 5)]);
    let hud: Vec<RuntimeEffect> = memory
        .events
        .iter()
        .map(|event| event.0)
        .filter(|effect| {
            matches!(
                effect,
                RuntimeEffect::HudWingmanName(..)
                    | RuntimeEffect::HudWingmanLives(..)
                    | RuntimeEffect::HudAddFlags(_)
            )
        })
        .collect();
    assert_eq!(
        hud,
        vec![
            RuntimeEffect::HudWingmanName(1, 5),
            RuntimeEffect::HudWingmanLives(1, 50),
            RuntimeEffect::HudAddFlags(crate::indicators::INDF_WINGMAN2),
        ]
    );
    // Fewer than three words are rejected when the line compiles.
    let mut memory = Memory::default();
    let mut p = program(b"wingman_setindicator 0,5", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (0, 1));
    // A slot outside MAX_WINGMEN, an empty register or a non-human: nothing.
    for (source, actors, non_human) in [
        (
            &b"wingman_setindicator 0,5,4"[..],
            vec![Reference(human)],
            false,
        ),
        (b"wingman_setindicator 0,5,0", vec![Empty], false),
        (b"wingman_setindicator 0,5,0", vec![Reference(human)], true),
    ] {
        let mut memory = Memory::default();
        memory
            .entity_world
            .human_properties
            .insert((human, 1), property_read(30.0, 60.0));
        if non_human {
            memory.entity_world.non_humans.insert(human);
        }
        let mut p = property_program(source, &mut memory, actors, vec![]);
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(memory.entity_world.wingman_sets.is_empty());
    }
}

#[test]
fn car_getspeed_scales_mps_to_kmh_and_gates_non_cars() {
    use crate::original_program::RuntimeReferenceSlot;
    // Hand-derived: 10.0 m/s * 3.6 = 36.0 km/h.
    let mut memory = Memory::default();
    let mut p = program(b"car_getspeed 0,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let car = ActorReferenceId::from_existing(11);
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(car)].into_boxed_slice());
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32].into_boxed_slice());
    memory.entity_world.car_speeds.insert(car, 10.0);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        36.0f32.to_bits()
    );

    // Resolved non-car leaves the float bank untouched.
    let mut memory = Memory::default();
    let mut p = program(b"car_getspeed 0,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let other = ActorReferenceId::from_existing(13);
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(other)].into_boxed_slice());
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![7.0f32].into_boxed_slice());
    memory.entity_world.non_cars.insert(other);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
        7.0f32.to_bits()
    );

    // Bad actor register breaks without a world call.
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 0;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Empty].into_boxed_slice());
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);

    // Stale car stops dispatch.
    let mut memory = Memory::default();
    let mut p = program(b"car_getspeed 0,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors = Some(
        vec![RuntimeReferenceSlot::Reference(
            ActorReferenceId::from_existing(99),
        )]
        .into_boxed_slice(),
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    p.runtime.as_mut().unwrap().fields.floats = Some(vec![0.0f32].into_boxed_slice());
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("StaleActor"), "{error:?}");
    p.discard_runtime_host().unwrap();
}

#[test]
fn iscarusable_stores_both_results_and_gates_non_cars() {
    use crate::original_program::RuntimeReferenceSlot;
    let actor = ActorReferenceId::from_existing(11);
    for (usable, expected) in [(Some(false), 0.0_f32), (Some(true), 1.0), (None, 7.0)] {
        let mut memory = Memory::default();
        let mut p = program(b"iscarusable 0,0", &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors = Some(vec![RuntimeReferenceSlot::Reference(actor)].into_boxed_slice());
        fields.float_count = 1;
        fields.floats = Some(vec![7.0_f32].into_boxed_slice());
        if let Some(condition) = usable {
            memory.entity_world.car_speeds.insert(actor, 0.0);
            if condition {
                memory.entity_world.usable_cars.insert(actor);
            }
        } else {
            memory.entity_world.non_cars.insert(actor);
        }
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_ref().unwrap()[0].to_bits(),
            expected.to_bits()
        );
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn car_breakmotor_and_forcestop_latch_on_car_owner() {
    use crate::original_program::RuntimeReferenceSlot;
    // BREAKMOTOR stores p[1] != 0 on the car.
    let mut memory = Memory::default();
    let mut p = program(b"car_breakmotor 0,1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let car = ActorReferenceId::from_existing(11);
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(car)].into_boxed_slice());
    memory.entity_world.car_speeds.insert(car, 0.0);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(memory.entity_world.break_motors.get(&car), Some(&true));

    // Clearing stores false through the same latch.
    let mut memory = Memory::default();
    let mut p = program(b"car_breakmotor 0,0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(car)].into_boxed_slice());
    memory.entity_world.car_speeds.insert(car, 0.0);
    memory.entity_world.break_motors.insert(car, true);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(memory.entity_world.break_motors.get(&car), Some(&false));

    // Non-car advances without storing.
    let mut memory = Memory::default();
    let mut p = program(b"car_breakmotor 0,1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let other = ActorReferenceId::from_existing(13);
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(other)].into_boxed_slice());
    memory.entity_world.non_cars.insert(other);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert!(memory.entity_world.break_motors.is_empty());

    // FORCESTOP latches Deactivate+Reset as a flag; physics stays deferred.
    let mut memory = Memory::default();
    let mut p = program(b"car_forcestop 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(car)].into_boxed_slice());
    memory.entity_world.car_speeds.insert(car, 5.0);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(memory.entity_world.force_stops, vec![car]);

    // Non-car forcestop advances without effect.
    let mut memory = Memory::default();
    let mut p = program(b"car_forcestop 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.runtime.as_mut().unwrap().fields.actor_count = 1;
    p.runtime.as_mut().unwrap().fields.actors =
        Some(vec![RuntimeReferenceSlot::Reference(other)].into_boxed_slice());
    memory.entity_world.non_cars.insert(other);
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert!(memory.entity_world.force_stops.is_empty());
    p.discard_runtime_host().unwrap();
}

#[test]
fn player_lockcontrols_stores_bool_and_defers_breath() {
    // Hand-derived: LockControls(param != 0); Do_Breath is not run here.
    for (argument, expected) in [(1, true), (0, false), (-5, true)] {
        let mut memory = Memory::default();
        let source = format!("player_lockcontrols {argument}");
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0));
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert_eq!(memory.entity_world.player_locked, Some(expected));
    }
    // A refusing world stops dispatch instead of faking the lock.
    let mut memory = Memory::default();
    let mut p = program(b"player_lockcontrols 1", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    memory.entity_world.fail_player_lock = true;
    let error = p
        .call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("injected player-lock failure"),
        "{error:?}"
    );
    p.discard_runtime_host().unwrap();
}

#[test]
fn setcitytrafficvisible_and_noanimpreload_record_game_flags() {
    for (argument, expected) in [(1, true), (0, false), (-5, true)] {
        let mut memory = Memory::default();
        let source = format!("setcitytrafficvisible {argument}");
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0));
        p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(
            memory
                .events
                .iter()
                .any(|event| event.0 == RuntimeEffect::SetCityTrafficVisible(expected)),
            "missing SetCityTrafficVisible({expected}) for argument {argument}"
        );
    }
    let mut memory = Memory::default();
    let mut p = program(b"noanimpreload", &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (1, 0));
    p.call_owned_process(1, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert!(
        memory
            .events
            .iter()
            .any(|event| event.0 == RuntimeEffect::DisableAnimPreload),
        "missing DisableAnimPreload effect"
    );
    p.discard_runtime_host().unwrap();
}

#[test]
fn rva_6ca80_get_float_reg_reads_bank_or_zero() {
    // GAME VA 0x46ca80 (RVA 0x6ca80): in-range reads the bank, anything else
    // reads 0.0.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_flt 2\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.get_float_reg(0), 0.0);
    assert_eq!(fields.get_float_reg(1), 0.0);
    assert_eq!(fields.get_float_reg(2), 0.0);
    assert_eq!(fields.get_float_reg(-1), 0.0);
    assert_eq!(fields.get_float_reg(i32::MAX), 0.0);
}

#[test]
fn rva_6cae0_set_float_reg_stores_in_range_only() {
    // GAME VA 0x46cae0 (RVA 0x6cae0): negative, out-of-range and missing-bank
    // stores are no-ops.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_flt 2\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.set_float_reg(1, 2.5);
    assert_eq!(fields.get_float_reg(1), 2.5);
    fields.set_float_reg(2, 9.0);
    fields.set_float_reg(-1, 9.0);
    assert_eq!(fields.get_float_reg(0), 0.0);
    assert_eq!(fields.get_float_reg(2), 0.0);
    let mut bare = program(b"commandblock 1\ncommandblock 0", &mut memory);
    bare.init_fresh_runtime(&mut memory).unwrap();
    let bare_fields = &mut bare.runtime.as_mut().unwrap().fields;
    bare_fields.set_float_reg(0, 1.0);
    assert_eq!(bare_fields.get_float_reg(0), 0.0);
}

#[test]
fn rva_6caa0_get_frame_reg_reads_reference_or_none() {
    // GAME VA 0x46caa0 (RVA 0x6caa0): a stored reference reads back, empty
    // slots and out-of-range indexes read as None.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_frm 2\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let frame = FrameReferenceId::from_existing(11);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    assert_eq!(fields.get_frame_reg(0), None);
    fields.set_frame_reg(0, Some(frame));
    assert_eq!(fields.get_frame_reg(0), Some(frame));
    assert_eq!(fields.get_frame_reg(1), None);
    assert_eq!(fields.get_frame_reg(2), None);
    assert_eq!(fields.get_frame_reg(-1), None);
}

#[test]
fn rva_6cb00_set_frame_reg_stores_reference_or_null() {
    // GAME VA 0x46cb00 (RVA 0x6cb00): None stores the empty (native null)
    // slot; out-of-range and missing-bank stores are no-ops.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_frm 1\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let frame = FrameReferenceId::from_existing(7);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.set_frame_reg(0, Some(frame));
    fields.set_frame_reg(0, None);
    assert_eq!(fields.get_frame_reg(0), None);
    fields.set_frame_reg(5, Some(frame));
    fields.set_frame_reg(-1, Some(frame));
    assert_eq!(fields.get_frame_reg(5), None);
}

#[test]
fn rva_6cac0_get_actor_reg_reads_reference_or_none() {
    // GAME VA 0x46cac0 (RVA 0x6cac0): a stored reference reads back, empty
    // slots and out-of-range indexes read as None.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_act 2\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let actor = ActorReferenceId::from_existing(11);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    assert_eq!(fields.get_actor_reg(0), None);
    fields.set_actor_reg(0, Some(actor));
    assert_eq!(fields.get_actor_reg(0), Some(actor));
    assert_eq!(fields.get_actor_reg(1), None);
    assert_eq!(fields.get_actor_reg(2), None);
    assert_eq!(fields.get_actor_reg(-1), None);
}

#[test]
fn rva_6cb20_set_actor_reg_stores_reference_or_null() {
    // GAME VA 0x46cb20 (RVA 0x6cb20): None stores the empty (native null)
    // slot; out-of-range and missing-bank stores are no-ops.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_act 1\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let actor = ActorReferenceId::from_existing(13);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.set_actor_reg(0, Some(actor));
    fields.set_actor_reg(0, None);
    assert_eq!(fields.get_actor_reg(0), None);
    fields.set_actor_reg(4, Some(actor));
    fields.set_actor_reg(-1, Some(actor));
    assert_eq!(fields.get_actor_reg(4), None);
}

#[test]
fn rva_6cec0_invalidate_actor_reg_clears_matching_slots() {
    // GAME VA 0x46cec0 (RVA 0x6cec0): every register holding the actor goes
    // back to empty; other slots keep their contents.
    let mut memory = Memory::default();
    let mut p = program(b"commandblock 1\ndim_act 3\ncommandblock 0", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(1, &mut DispatchBudget::new(10).unwrap(), &mut memory)
        .unwrap();
    let target = ActorReferenceId::from_existing(21);
    let other = ActorReferenceId::from_existing(22);
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.set_actor_reg(0, Some(target));
    fields.set_actor_reg(1, Some(other));
    fields.set_actor_reg(2, Some(target));
    fields.invalidate_actor_reg(target);
    assert_eq!(fields.get_actor_reg(0), None);
    assert_eq!(fields.get_actor_reg(1), Some(other));
    assert_eq!(fields.get_actor_reg(2), None);
    fields.invalidate_actor_reg(ActorReferenceId::from_existing(99));
    assert_eq!(fields.get_actor_reg(1), Some(other));
}

#[test]
fn rva_6ce70_program_is_event_id_scans_back_to_front() {
    // GAME VA 0x46ce70 (RVA 0x6ce70): decoded EVENT ids report found with
    // their stored extra (0 for a parameterless `event <id>`, like the
    // native unconditional `*param = p[1]` write); anything else reports
    // not found.
    let mut memory = Memory::default();
    let mut p = program(b"event 60001\nevent 60002\nlabel after", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let runtime = p.runtime().unwrap();
    assert_eq!(
        program_is_event_id(&runtime.instructions, 60001),
        (true, Some(0))
    );
    assert_eq!(
        program_is_event_id(&runtime.instructions, 60002),
        (true, Some(0))
    );
    assert_eq!(program_is_event_id(&runtime.instructions, 7), (false, None));
}

#[test]
fn rva_6d380_program_find_actor_later_reports_unsupported() {
    // GAME VA 0x46d380 (RVA 0x6d380): the game actor-by-GUID owner stays
    // outside this contract.
    assert_eq!(FIND_ACTOR_LATER_ENTRY, 0x46d380);
    assert_eq!(
        program_find_actor_later(0, 11),
        Err(ProgramRegistryError::Unsupported {
            entry: FIND_ACTOR_LATER_ENTRY
        })
    );
}

#[test]
fn rva_6ccf0_program_clear_after_end_reports_unsupported() {
    // GAME VA 0x46ccf0 (RVA 0x6ccf0): the saved-code chain and the program
    // actor owners stay outside this contract.
    assert_eq!(CLEAR_AFTER_END_ENTRY, 0x46ccf0);
    assert_eq!(
        program_clear_after_end(),
        Err(ProgramRegistryError::Unsupported {
            entry: CLEAR_AFTER_END_ENTRY
        })
    );
}

#[test]
fn rva_6cef0_program_save_game_size_reports_unsupported() {
    // GAME VA 0x46cef0 (RVA 0x6cef0): the original only logs; the save-chunk
    // owner stays outside this contract.
    assert_eq!(PROGRAM_SAVE_GAME_SIZE_ENTRY, 0x46cef0);
    assert_eq!(
        program_save_game_size(),
        Err(ProgramRegistryError::Unsupported {
            entry: PROGRAM_SAVE_GAME_SIZE_ENTRY
        })
    );
}

#[test]
fn rva_6cf70_program_save_game_save_reports_unsupported() {
    // GAME VA 0x46cf70 (RVA 0x6cf70): the original only logs; the save-chunk
    // owner stays outside this contract.
    assert_eq!(PROGRAM_SAVE_GAME_SAVE_ENTRY, 0x46cf70);
    assert_eq!(
        program_save_game_save(),
        Err(ProgramRegistryError::Unsupported {
            entry: PROGRAM_SAVE_GAME_SAVE_ENTRY
        })
    );
}

#[test]
fn rva_6d100_program_save_game_load_reports_unsupported() {
    // GAME VA 0x46d100 (RVA 0x6d100): the original only logs; the save-chunk
    // owner stays outside this contract.
    assert_eq!(PROGRAM_SAVE_GAME_LOAD_ENTRY, 0x46d100);
    assert_eq!(
        program_save_game_load(),
        Err(ProgramRegistryError::Unsupported {
            entry: PROGRAM_SAVE_GAME_LOAD_ENTRY
        })
    );
}

#[test]
fn rva_7b010_program_set_ai_priority_stores_word() {
    // GAME VA 0x47b010 (RVA 0x7b010): the caller-owned priority word store.
    let mut slot = 0.0f32;
    program_set_ai_priority(&mut slot, 2.5);
    assert_eq!(slot, 2.5);
    program_set_ai_priority(&mut slot, -1.0);
    assert_eq!(slot, -1.0);
}

#[test]
fn autosavegame_and_policemanager_on_and_stream_and_game_flags_emit_effects() {
    let mut memory = Memory::default();
    let mut p = program(
        b"commandblock 1\ndim_flt 1\nautosavegame 5001\nautosavegame 5002,0\nautosavegamefull 5003,1\npolicemanager_on\npolicemanager_on 980005,1\nstream_create 0,\"music\\01.ogg\"\nstream_setloop 0,1\nstream_fadevol 0,1500,0.25,1.0\nstream_pause 0\nstream_stop 0\nstream_destroy 0\ntimeroff\ncleardifferences\ncitymusic_off\ncitymusic_on\ncommandblock 0",
        &mut memory,
    );
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (18, 0));
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();
    let mut expected_name = [0u8; 64];
    expected_name[..12].copy_from_slice(b"music\\01.ogg");
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::AutoSaveGame {
        slot: 5001,
        full: false,
        message: true,
    }));
    assert!(effects.contains(&RuntimeEffect::AutoSaveGame {
        slot: 5002,
        full: false,
        message: false,
    }));
    assert!(effects.contains(&RuntimeEffect::AutoSaveGame {
        slot: 5003,
        full: true,
        message: true,
    }));
    assert!(effects.contains(&RuntimeEffect::PoliceManagerOn {
        arrest_text: 980_000,
        unknown2: false,
    }));
    assert!(effects.contains(&RuntimeEffect::PoliceManagerOn {
        arrest_text: 980_005,
        unknown2: true,
    }));
    assert!(effects.contains(&RuntimeEffect::CreateStream {
        register: 0,
        name: expected_name,
        name_len: 12,
    }));
    assert!(effects.contains(&RuntimeEffect::LoopStream {
        handle: 0,
        looping: true,
    }));
    assert!(effects.contains(&RuntimeEffect::FadeStream {
        handle: 0,
        from_bits: 0.25_f32.to_bits(),
        to_bits: 1.0_f32.to_bits(),
        time_ms: 1500,
    }));
    assert!(effects.contains(&RuntimeEffect::PauseStream(0)));
    assert!(effects.contains(&RuntimeEffect::StopStream(0)));
    assert!(effects.contains(&RuntimeEffect::DestroyStream(0)));
    assert!(effects.contains(&RuntimeEffect::TimerOff));
    assert!(effects.contains(&RuntimeEffect::ClearDifferences));
    assert!(effects.contains(&RuntimeEffect::CityMusicPaused(true)));
    assert!(effects.contains(&RuntimeEffect::CityMusicPaused(false)));
    p.discard_runtime_host().unwrap();
}

#[test]
fn compareownerwithex_branches_on_equal_unequal_and_empty_car() {
    use crate::original_program::RuntimeReferenceSlot;
    let source = b"commandblock 1\ndim_flt 1\ncompareownerwithex 0,1,yes,no\nlet flt[0] = 9\ngoto done\nlabel yes\nlet flt[0] = 1\ngoto done\nlabel no\nlet flt[0] = 2\nlabel done\ncommandblock 0";
    let human = ActorReferenceId::from_existing(21);
    let car_a = ActorReferenceId::from_existing(22);
    let car_b = ActorReferenceId::from_existing(23);
    for (human_car, slot1, expected) in [
        (Some(car_a), RuntimeReferenceSlot::Reference(car_a), 1.0),
        (Some(car_a), RuntimeReferenceSlot::Reference(car_b), 2.0),
        (None, RuntimeReferenceSlot::Empty, 1.0),
        (None, RuntimeReferenceSlot::Reference(car_a), 2.0),
    ] {
        let mut memory = Memory::default();
        memory.entity_world.human_cars.insert(human, human_car);
        let mut p = program(source, &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors =
            Some(vec![RuntimeReferenceSlot::Reference(human), slot1].into_boxed_slice());
        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref().unwrap(),
            &[expected]
        );
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn police_queries_math_compare_null_score_and_hud_opcodes_execute_faithfully() {
    let mut memory = Memory::default();
    let human = ActorReferenceId::from_existing(31);
    let other = ActorReferenceId::from_existing(32);
    let frame_a = FrameReferenceId::from_existing(41);
    let frame_b = FrameReferenceId::from_existing(42);
    memory.entity_world.human_cars.insert(human, None);
    memory.entity_world.non_humans.insert(other);

    let source = b"commandblock 1\ndim_flt 8\ndim_act 2\ndim_frm 2\nlet flt[0] = 60\nmath_cos 0\nlet flt[1] = 30\nmath_sin 1\nlet flt[2] = -7.5\nmath_abs 2\nlet flt[3] = 0.5\nmath_acos 3\nlet flt[4] = 0.5\nmath_asin 4\nlet flt[5] = 1.0\nmath_atan 5\nversion_is_germany 6\nversion_is_editor 7\npolicemanager_setspeed 72.0,108.0\nget_pm_state 0,6,3\nget_pm_crashtime 0,6\nget_pm_firetime 0,6\nget_pm_humanstate 0,6\nsetmissionnameid 5001\ngetactiveplayer 1\nenablemap 1\npm_showsymbol 2\npm_showprogress 1\nlet flt[7] = 1.5\npm_setprogress 7\nweather_preparebuffer 3\nfreeride_scoreon 1\nfreeride_scoreset 500\nfreeride_scoreadd 250\nfreeride_scoreget 6\ntimer_getinterval 6\nlet flt[7] = 10\ntimer_setinterval 7\ngetlastsavenum 6\ncommandblock 0";
    let mut p = program(source, &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    // Run `dim_*` first by stepping once? Easier: pre-populate actor/frame regs after dim_act/dim_frm?
    // Actually `dim_act 2` allocates fresh Empty slots, so put actor/frame compare in a second test.
    p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut memory)
        .unwrap();
    let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert!((floats[0] - 0.5).abs() < 1e-5, "cos(60)={}", floats[0]);
    assert!((floats[1] - 0.5).abs() < 1e-5, "sin(30)={}", floats[1]);
    assert!((floats[2] - 7.5).abs() < 1e-5, "abs(-7.5)={}", floats[2]);
    assert!((floats[3] - 60.0).abs() < 1e-4, "acos(0.5)={}", floats[3]);
    assert!((floats[4] - 30.0).abs() < 1e-4, "asin(0.5)={}", floats[4]);
    assert!((floats[5] - 45.0).abs() < 1e-4, "atan(1.0)={}", floats[5]);
    assert_eq!(floats[6], 0.0);

    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::PoliceManagerSetSpeed {
        limit_bits: (72.0f32 / 3.6).to_bits(),
        arrest_bits: (108.0f32 / 3.6).to_bits(),
    }));
    assert!(effects.contains(&RuntimeEffect::SetMissionNameId(5001)));
    assert!(effects.contains(&RuntimeEffect::GetActivePlayer(1)));
    assert!(effects.contains(&RuntimeEffect::HudEnableMap(true)));
    assert!(effects.contains(&RuntimeEffect::PmShowSymbol(2)));
    assert!(effects.contains(&RuntimeEffect::PmShowProgress(true)));
    assert!(effects.contains(&RuntimeEffect::PmSetProgress(1.0f32.to_bits())));
    assert!(effects.contains(&RuntimeEffect::WeatherPrepareBuffer(3)));
    assert!(effects.contains(&RuntimeEffect::FreerideScoreOn(true)));
    assert!(effects.contains(&RuntimeEffect::FreerideScoreSet(500)));
    assert!(effects.contains(&RuntimeEffect::FreerideScoreAdd(250)));
    assert!(effects.contains(&RuntimeEffect::FreerideScoreGet(6)));
    assert!(effects.contains(&RuntimeEffect::TimerGetInterval(6)));
    assert!(effects.contains(&RuntimeEffect::TimerSetInterval(10)));
    assert!(effects.contains(&RuntimeEffect::GetLastSaveNum(6)));
    p.discard_runtime_host().unwrap();

    // Test COMPAREACTORS, COMPAREFRAMES, SETNULLACTOR, SETNULLFRAME, and GET_PM_* with live actor slots.
    let mut memory2 = Memory::default();
    memory2.entity_world.human_cars.insert(human, None);
    let source2 = b"commandblock 1\ndim_flt 6\ncompareactors 0,1,0\nsetnullactor 1\ncompareactors 0,1,1\nsetnullactor 0\ncompareactors 0,1,2\ncompareframes 0,1,3\nsetnullframe 1\ncompareframes 0,1,4\ncommandblock 0";
    let mut p2 = program(source2, &mut memory2);
    p2.init_fresh_runtime(&mut memory2).unwrap();
    {
        let fields = &mut p2.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(human),
                RuntimeReferenceSlot::Reference(human),
            ]
            .into_boxed_slice(),
        );
        fields.frame_count = 2;
        fields.frames = Some(
            vec![
                RuntimeReferenceSlot::Reference(frame_a),
                RuntimeReferenceSlot::Reference(frame_b),
            ]
            .into_boxed_slice(),
        );
    }
    p2.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory2)
        .unwrap();
    let f2 = p2.runtime().unwrap().fields.floats.as_deref().unwrap();
    // Same actor -> 1.0; after setnullactor 1 -> 0.0; after setnullactor 0 (NULL==NULL) -> 1.0.
    // Different frames -> 0.0; frame_a vs NULL -> 0.0.
    assert_eq!(&f2[..5], &[1.0, 0.0, 1.0, 0.0, 0.0]);
    p2.discard_runtime_host().unwrap();

    // Test GET_PM_STATE / GET_PM_CRASHTIME / GET_PM_FIRETIME / GET_PM_HUMANSTATE emit exact effects for a human.
    let mut memory3 = Memory::default();
    memory3.entity_world.human_cars.insert(human, None);
    let source3 = b"commandblock 1\ndim_flt 4\nget_pm_state 0,0,5\nget_pm_crashtime 0,1\nget_pm_firetime 0,2\nget_pm_humanstate 0,3\ncommandblock 0";
    let mut p3 = program(source3, &mut memory3);
    p3.init_fresh_runtime(&mut memory3).unwrap();
    {
        let fields = &mut p3.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors = Some(vec![RuntimeReferenceSlot::Reference(human)].into_boxed_slice());
    }
    p3.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory3)
        .unwrap();
    let e3: Vec<RuntimeEffect> = memory3.events.iter().map(|e| e.0).collect();
    assert!(e3.contains(&RuntimeEffect::GetPoliceHumanStatusBit {
        human: 31,
        float_register: 0,
        mask: 1 << 5,
    }));
    assert!(e3.contains(&RuntimeEffect::GetPoliceCrashTime {
        human: 31,
        float_register: 1,
    }));
    assert!(e3.contains(&RuntimeEffect::GetPoliceFireTime {
        human: 31,
        float_register: 2,
    }));
    assert!(e3.contains(&RuntimeEffect::GetPoliceHumanState {
        human: 31,
        float_register: 3,
    }));
    p3.discard_runtime_host().unwrap();
}

#[test]
fn human_set8slot_emits_effect_for_human_and_skips_non_human() {
    let mut memory = Memory::default();
    let human = ActorReferenceId::from_existing(51);
    let non_human = ActorReferenceId::from_existing(52);
    memory.entity_world.add_inventory(human, 9);
    let item = crate::inventory_system::GameItem::new(9, 7, 14);
    memory
        .entity_world
        .inventories
        .get_mut(&human)
        .unwrap()
        .set_right_hand(item);
    memory.entity_world.non_humans.insert(non_human);

    let source = b"commandblock 1\nhuman_set8slot 0, 1\nhuman_set8slot 0, 0\nhuman_set8slot 1, 1\nhuman_set8slot 9, 1\nhuman_holster 0\nhuman_holster 1\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(human),
                RuntimeReferenceSlot::Reference(non_human),
            ]
            .into_boxed_slice(),
        );
    }
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let slot_effects: Vec<RuntimeEffect> = memory
        .events
        .iter()
        .map(|e| e.0)
        .filter(|e| matches!(e, RuntimeEffect::HumanSet8Slot { .. }))
        .collect();
    assert_eq!(
        slot_effects,
        vec![
            RuntimeEffect::HumanSet8Slot {
                human: 51,
                enabled: true,
            },
            RuntimeEffect::HumanSet8Slot {
                human: 51,
                enabled: false,
            },
        ]
    );
    let inventory = &memory.entity_world.inventories[&human];
    assert!(!inventory.can_have_big_weapon());
    assert_eq!(inventory.right_hand().item_id(), 0);
    assert_eq!(inventory.pockets()[0], item);
    p.discard_runtime_host().unwrap();
}

#[test]
fn getmissionnumber_and_frm_setpos_emit_exact_effects() {
    let mut memory = Memory::default();
    let frame = FrameReferenceId::from_existing(77);
    let source = b"commandblock 1\ndim_flt 4\ngetmissionnumber 0\nlet flt[1] = 10.5\nlet flt[2] = 2.0\nlet flt[3] = -3.25\nfrm_setpos 0, 1\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.frame_count = 1;
        fields.frames = Some(vec![RuntimeReferenceSlot::Reference(frame)].into_boxed_slice());
    }
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::GetMissionNumber(0)));
    assert!(effects.contains(&RuntimeEffect::FrameSetPos {
        frame,
        pos_bits: [10.5f32.to_bits(), 2.0f32.to_bits(), (-3.25f32).to_bits()],
    }));
    p.discard_runtime_host().unwrap();
}

#[test]
fn racing_mission6_init_emits_quad_effect() {
    let mut memory = Memory::default();
    let source = b"commandblock 1\nracing_mission6_init 5, 16, 0, 12\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::RacingMission6Init {
        laps: 5,
        opponents: 16,
        circuit: 0,
        car_id: 12,
    }));
    p.discard_runtime_host().unwrap();
}

#[test]
fn particle_level_is_checked_before_reading_the_frame_but_the_smoke_bomb_still_needs_it() {
    let mut memory = Memory {
        particles: Some(crate::mission_options::OPTION_LOW),
        ..Default::default()
    };
    let mut p = program(
        b"commandblock 1\nemitparticle 0,1\nemitparticle 0,90\ncommandblock 0",
        &mut memory,
    );
    p.init_fresh_runtime(&mut memory).unwrap();
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.frame_count = 1;
    fields.frames = Some(Box::new([RuntimeReferenceSlot::Uninitialized]));
    // Exclude the source compiler's allocations and parameter conversions.
    memory.events.clear();
    let error = p
        .call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("uninitialized"), "{error:?}");
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert!(memory.events.is_empty(), "{:?}", memory.events);
    p.discard_runtime_host().unwrap();
}

#[test]
fn frame_commands_stop_at_an_uninitialized_operand_instead_of_using_an_empty_slot() {
    for instruction in [
        "frm_linkto 0,1",
        "frm_linkto 1,0",
        "frm_seton 1,0",
        "frm_setpos 1,0",
        "setcompass 1",
        "model_playanim 1,\"wave.5ds\"",
        "model_stopanim 1",
    ] {
        let mut memory = Memory::default();
        let source = format!("commandblock 1\n{instruction}\nsetmissionnumber 7\ncommandblock 0");
        let mut p = program(source.as_bytes(), &mut memory);
        p.init_fresh_runtime(&mut memory).unwrap();
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.frame_count = 2;
        fields.frames = Some(Box::new([
            RuntimeReferenceSlot::Reference(FrameReferenceId::from_existing(88)),
            RuntimeReferenceSlot::Uninitialized,
        ]));
        let error = p
            .call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
            .unwrap_err();
        let command = instruction
            .split_whitespace()
            .next()
            .unwrap()
            .to_ascii_uppercase();
        let reason = format!("{error:?}");
        assert!(
            reason.contains(&format!("{command} frame register 1")),
            "{reason}"
        );
        assert!(reason.contains("uninitialized"), "{reason}");
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(memory.entity_world.frame_switches.is_empty());
        assert!(!memory
            .events
            .iter()
            .any(|e| e.0 == RuntimeEffect::SetMissionNumber(7)));
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn model_playanim_decodes_and_emits_effect() {
    let mut memory = Memory::default();
    let frame = FrameReferenceId::from_existing(88);
    let source = b"commandblock 1\nmodel_playanim 0, \"flag_wave.5ds\"\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.frame_count = 1;
        fields.frames = Some(vec![RuntimeReferenceSlot::Reference(frame)].into_boxed_slice());
    }
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let mut expected_name = [0u8; 64];
    let anim = b"flag_wave.5ds";
    expected_name[..anim.len()].copy_from_slice(anim);
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::Presentation(
        ScriptPresentationCommand::ModelPlayAnim(frame)
    )));
    let instruction = &p.runtime().unwrap().instructions.active()[1];
    assert!(matches!(
        instruction.parameter.as_ref().and_then(InstructionParameter::extended_parameter),
        Some(ExtendedParameter::ModelPlayAnim { register: 0, name, name_len })
            if *name == expected_name && *name_len as usize == anim.len()
    ));
    p.discard_runtime_host().unwrap();
}

#[test]
fn enemy_playanim_decodes_register_before_simple_and_preserves_the_full_name() {
    let owner = ActorReferenceId::from_existing(91);
    let long = "x".repeat(55) + ".i3d";
    for (args, name, register, simple) in [
        ("\"walk.i3d\", SIMPLE", "walk.i3d", 0, false),
        ("\"sit down.i3d\", -1, SiMpLe", "sit down.i3d", -1, true),
        ("unquoted, 1", "unknown", 1, false),
        (&format!("\"{long}\"")[..], &long[..], -1, false),
    ] {
        let mut memory = Memory::default();
        memory.entity_world.states.insert(
            owner,
            EntityProcessState {
                process_flags: 0x10,
                visibility_bits: 0,
                shut_up: 0,
            },
        );
        let source = format!("commandblock 1\ndim_flt 2\nenemy_playanim {args}\ncommandblock 0");
        let mut p = program(source.as_bytes(), &mut memory);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        p.init_fresh_runtime(&mut memory).unwrap();
        p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
            .unwrap();
        assert_eq!(
            memory.entity_clips,
            [(name.as_bytes().to_vec(), register, simple)]
        );
        assert!(memory.events.iter().any(|e| e.0
            == RuntimeEffect::Presentation(ScriptPresentationCommand::EntityPlayAnim(owner))));
        assert_eq!(memory.entity_world.states[&owner].process_flags, 0x12);
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn negative_score_add_set_and_mission_number_round_without_truncation_bias() {
    let mut memory = Memory::default();
    let source = b"commandblock 1\nfreeride_scoreadd -100\nfreeride_scoreset -50\nsetmissionnumber -2\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::FreerideScoreAdd(-100)));
    assert!(effects.contains(&RuntimeEffect::FreerideScoreSet(-50)));
    assert!(effects.contains(&RuntimeEffect::SetMissionNumber(-2)));
    p.discard_runtime_host().unwrap();
}

#[test]
fn enemy_lookto_honors_act_frm_and_rejects_unrecognized_tokens_and_group_add_zero() {
    let mut memory = Memory::default();
    let owner = ActorReferenceId::from_existing(92);
    let target_actor = ActorReferenceId::from_existing(93);
    let target_frame = FrameReferenceId::from_existing(94);
    memory.entity_world.states.insert(
        owner,
        EntityProcessState {
            process_flags: 0,
            visibility_bits: 0,
            shut_up: 0,
        },
    );
    let source = b"commandblock 1\ndim_flt 3\nenemy_lookto bogus\nenemy_lookto act[0]\nenemy_lookto frm[0]\nenemy_group_add 1, 0, 0\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(owner)).unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors =
            Some(vec![RuntimeReferenceSlot::Reference(target_actor)].into_boxed_slice());
        fields.frame_count = 1;
        fields.frames =
            Some(vec![RuntimeReferenceSlot::Reference(target_frame)].into_boxed_slice());
    }
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let look_effects: Vec<Option<ScriptLookTarget>> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::EntityLookTo { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    assert_eq!(
        look_effects,
        vec![
            None,
            Some(ScriptLookTarget::Actor(target_actor)),
            Some(ScriptLookTarget::Frame(target_frame)),
        ]
    );
    let group_ids: Vec<u32> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::EntityGroupAdd { group_id, .. } => Some(group_id),
            _ => None,
        })
        .collect();
    assert_eq!(group_ids, vec![0]);
    p.discard_runtime_host().unwrap();
}

#[test]
fn enemy_move_to_car_and_group_opcodes_honor_indexed_regs_and_reject_bogus_tokens() {
    let mut memory = Memory::default();
    let owner = ActorReferenceId::from_existing(96);
    let actor0 = ActorReferenceId::from_existing(97);
    let actor1 = ActorReferenceId::from_existing(98);
    let actor2 = ActorReferenceId::from_existing(99);
    // The approach controller now asks the world whether this generic group
    // member has a car owner before admitting an actual movement order.
    memory.entity_world.non_cars.insert(actor2);
    memory.entity_world.states.insert(
        owner,
        EntityProcessState {
            process_flags: 0,
            visibility_bits: 0,
            shut_up: 0,
        },
    );
    let source = concat!(
        "commandblock 1\n",
        "dim_flt 3\n",
        "let flt[0] = 99\n",
        "let flt[2] = 7\n",
        "enemy_group_new flt[2]\n",
        "enemy_group_new bogus\n",
        "enemy_group_add flt[2], act[2], 1\n",
        "enemy_group_add bogus, bogus, 0\n",
        "enemy_move_to_car act[2], 0, run\n",
        "enemy_move_to_car bogus, 1\n",
        "commandblock 0",
    )
    .as_bytes();
    let mut p = program(source, &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(owner)).unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 3;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(actor0),
                RuntimeReferenceSlot::Reference(actor1),
                RuntimeReferenceSlot::Reference(actor2),
            ]
            .into_boxed_slice(),
        );
    }
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();

    // Register 0 must never be clobbered or misread as fallback for flt[2]/act[2]/bogus.
    let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(floats[0], 99.0);

    let group_new: Vec<usize> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::EntityGroupNew { float_register, .. } => Some(float_register),
            _ => None,
        })
        .collect();
    assert_eq!(group_new, vec![2]);

    let group_add: Vec<(u32, Option<ActorReferenceId>, i32)> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::EntityGroupAdd {
                group_id,
                member,
                priority,
                ..
            } => Some((group_id, member, priority)),
            _ => None,
        })
        .collect();
    assert_eq!(group_add, vec![(7, Some(actor2), 1), (0, None, 0)]);

    let move_to_car: Vec<(Option<ActorReferenceId>, i32, bool)> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::EntityMoveToCar { car, seat, run, .. } => Some((car, seat, run)),
            _ => None,
        })
        .collect();
    assert_eq!(move_to_car, vec![(Some(actor2), 0, true), (None, 1, false)]);
    p.discard_runtime_host().unwrap();
}

#[test]
fn human_canaddweapon_preserves_float_reg_for_invalid_or_non_human_actor() {
    let mut memory = Memory::default();
    let non_human = ActorReferenceId::from_existing(95);
    memory.entity_world.non_humans.insert(non_human);
    let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = 9.0\nlet flt[1] = 8.0\nhuman_canaddweapon 0, 7, 0\nhuman_canaddweapon 99, 7, 1\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors = Some(vec![RuntimeReferenceSlot::Reference(non_human)].into_boxed_slice());
    }
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(floats, &[9.0, 8.0]);
    p.discard_runtime_host().unwrap();
}

#[test]
fn m53a_frame_door_car_and_weather_opcodes_execute_faithfully() {
    assert!(
        std::mem::size_of::<RuntimeEffect>() <= 80,
        "RuntimeEffect grew to {} bytes",
        std::mem::size_of::<RuntimeEffect>()
    );

    let mut memory = Memory::default();
    let actor_a = ActorReferenceId::from_existing(101);
    let door = ActorReferenceId::from_existing(102);
    let car = ActorReferenceId::from_existing(103);
    let frame_a = FrameReferenceId::from_existing(201);
    memory.entity_world.actor_frames.insert(actor_a, frame_a);
    memory.door_states.insert(door, 2);
    memory.car_seats.insert(car, 4);

    let source = b"commandblock 1\ndim_flt 4\nlet flt[3] = 2.5\ngetactorframe 0, 0\ngetframefromactor 1, 0\ndoor_getstate 1, 0\ncar_getseatcount 2, 1\ncar_unbreakable 2, 1\ncar_repair 2\nweather_reset\nweather_setparam ON, 1\nweather_setparam SPEED, 12.5\nweather_setparam LEN, flt[3]\ncommandblock 0";
    let mut p = program(source, &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 3;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(actor_a),
                RuntimeReferenceSlot::Reference(door),
                RuntimeReferenceSlot::Reference(car),
            ]
            .into_boxed_slice(),
        );
        fields.frame_count = 2;
        fields.frames =
            Some(vec![RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Empty].into_boxed_slice());
    }
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();

    let fields = &p.runtime().unwrap().fields;
    assert_eq!(fields.get_frame_reg(0), Some(frame_a));
    assert_eq!(fields.get_frame_reg(1), Some(frame_a));
    let floats = fields.floats.as_deref().unwrap();
    assert_eq!(floats[0], 2.0);
    assert_eq!(floats[1], 4.0);

    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::CarUnbreakable {
        car,
        unbreakable: true,
    }));
    assert!(effects.contains(&RuntimeEffect::CarRepair { car }));
    assert!(effects.contains(&RuntimeEffect::WeatherReset));
    assert!(effects.contains(&RuntimeEffect::WeatherSetParam {
        param: 0,
        value_bits: 1,
    }));
    assert!(effects.contains(&RuntimeEffect::WeatherSetParam {
        param: 5,
        value_bits: 12.5f32.to_bits(),
    }));
    assert!(effects.contains(&RuntimeEffect::WeatherSetParam {
        param: 6,
        value_bits: 2.5f32.to_bits(),
    }));
    p.discard_runtime_host().unwrap();
}

#[test]
fn m53a_entity_opcodes_dispatch_and_emit_effects() {
    let mut memory = Memory::default();
    let owner = ActorReferenceId::from_existing(301);
    let door = ActorReferenceId::from_existing(302);
    let target = ActorReferenceId::from_existing(303);
    let frame = FrameReferenceId::from_existing(401);
    memory
        .entity_world
        .states
        .insert(owner, EntityProcessState::default());

    let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = 5.0\nlet flt[1] = 7.0\nenemy_enter_door 0, CLOSE\nenemy_action_runcloserto 1, 2.5, 6.0\nenemy_move_to_frame 0, 1.5, run\nenemy_getstate 0\nenemy_action_stepaway 1\nenemy_action_strafe 1.25, LEFT, RUN, TESTCOL\nenemy_action_jump RIGHT, STANDUP\nenemy_watch 0, 1, 1, 0.5, 25.0\nenemy_blastfire\ncommandblock 0";
    let mut p = program(source, &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(owner)).unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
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
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();

    let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(floats[0], 0.0);
    assert_eq!(floats[1], 0.0);
    assert_ne!(
        memory.entity_world.states[&owner].process_flags
            & crate::ai_entity_core::ESCRIPTF_BLASTFIRE,
        0
    );

    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();
    assert!(effects.contains(&RuntimeEffect::EntityEnterDoor {
        actor: owner,
        door: Some(door),
        close: true,
    }));
    assert!(effects.contains(&RuntimeEffect::EntityRunCloserTo {
        actor: owner,
        target: Some(target),
        min_dist_bits: 2.5f32.to_bits(),
        max_dist_bits: 6.0f32.to_bits(),
    }));
    assert!(effects.contains(&RuntimeEffect::EntityMoveToFrame {
        actor: owner,
        frame: Some(frame),
        distance_bits: 1.5f32.to_bits(),
        run: true,
    }));
    assert!(effects.contains(&RuntimeEffect::EntityStepAway {
        actor: owner,
        target: Some(target),
    }));
    assert!(effects.contains(&RuntimeEffect::EntityStrafe {
        actor: owner,
        time_bits: 1.25f32.to_bits(),
        flags: crate::ai_entity_core::STRAFEF_LEFT
            | crate::ai_entity_core::STRAFEF_RUN
            | crate::ai_entity_core::STRAFEF_TESTCOL,
    }));
    assert!(effects.contains(&RuntimeEffect::EntityJump {
        actor: owner,
        flags: crate::ai_entity_core::JUMPF_RIGHT | crate::ai_entity_core::JUMPF_STANDUP,
    }));
    p.discard_runtime_host().unwrap();
}

#[test]
fn m63a_beep_break_and_runtime_effect_size_within_80_bytes() {
    assert!(
        std::mem::size_of::<RuntimeEffect>() <= 80,
        "RuntimeEffect grew to {} bytes (limit 80)",
        std::mem::size_of::<RuntimeEffect>()
    );
    let mut memory = Memory::default();
    let source = b"commandblock 1\nbeep\nbeep 1\n[break]\n[break] \"halt\"\ncommandblock 0";
    let mut p = program(source, &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!((progress.accepted, progress.errors), (6, 0));
    p.call_owned_process(16, &mut DispatchBudget::new(16).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 6);
    let debug_ops: Vec<(u32, Vec<u8>)> = memory
        .events
        .iter()
        .filter_map(|e| match e.0 {
            RuntimeEffect::DebugText { opcode, text, len } => {
                Some((opcode, text[..usize::from(len)].to_vec()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        debug_ops,
        vec![
            (5, b"".to_vec()),
            (5, b"1".to_vec()),
            (171, b"".to_vec()),
            (171, b"halt".to_vec()),
        ]
    );
    p.discard_runtime_host().unwrap();
}

#[test]
fn m63a_vector_opcodes_copy_mul_scl_sub_and_magnitude() {
    let mut memory = Memory::default();
    // Normal operations + sequential aliasing + OOB no-ops.
    let source = concat!(
        "commandblock 1\n",
        "dim_flt 12\n",
        // Seed flt[0..3] = [3, 4, 0], flt[3..6] = [1, 2, 3]
        "vect_set 0, 3.0, 4.0, 0.0\n",
        "vect_set 3, 1.0, 2.0, 3.0\n",
        // 271 VECT_MAGNITUDE: |[3,4,0]| -> flt[6] = 5.0
        "vect_magnitude 0, 6\n",
        // 262 VECT_COPY: flt[7..10] <- flt[3..6] = [1, 2, 3]
        "vect_copy 7, 3\n",
        // 268 VECT_SUB_VECT: flt[7..10] -= flt[0..3] -> [-2, -2, 3]
        "vect_sub_vect 7, 0\n",
        // 263 VECT_MUL_SCL literal: flt[7..10] *= 2.0 -> [-4, -4, 6]
        "vect_mul_scl 7, 2.0\n",
        // 263 VECT_MUL_SCL register: flt[10] = 0.5, flt[7..10] *= flt[10] -> [-2, -2, 3]
        "let flt[10] = 0.5\n",
        "vect_mul_scl 7, flt[10]\n",
        // OOB vector & scalar no-ops must leave flt[11] untouched
        "let flt[11] = 42.0\n",
        "vect_copy 10, 0\n",
        "vect_sub_vect -1, 0\n",
        "vect_magnitude 10, 11\n",
        "vect_mul_scl 7, flt[99]\n",
        "commandblock 0"
    );
    let mut p = program(source.as_bytes(), &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();
    let flts = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(flts[6], 5.0);
    assert_eq!(&flts[7..10], &[-2.0, -2.0, 3.0]);
    assert_eq!(flts[11], 42.0);
    p.discard_runtime_host().unwrap();

    // Sequential C++ aliasing verification for VECT_COPY (dst=1, src=0),
    // VECT_MUL_SCL (dst=0, flt[0]), VECT_SUB_VECT (dst=1, src=0), and aliased VECT_MAGNITUDE.
    let mut memory = Memory::default();
    let alias_src = concat!(
        "commandblock 1\n",
        "dim_flt 8\n",
        // VECT_COPY overlapping forward: [10, 20, 30, 40] -> dst=1, src=0 => [10, 10, 10, 10]
        "vect_set 0, 10.0, 20.0, 30.0\n",
        "let flt[3] = 40.0\n",
        "vect_copy 1, 0\n",
        // VECT_MUL_SCL self-aliasing: [2, 3, 5] *= flt[0] => i=0: 4, i=1: 3*4=12, i=2: 5*4=20
        "vect_set 4, 2.0, 3.0, 5.0\n",
        "vect_mul_scl 4, flt[4]\n",
        "commandblock 0"
    );
    let mut p = program(alias_src.as_bytes(), &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut memory)
        .unwrap();
    let flts = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(&flts[0..4], &[10.0, 10.0, 10.0, 10.0]);
    assert_eq!(&flts[4..7], &[4.0, 12.0, 20.0]);
    p.discard_runtime_host().unwrap();

    // Malformed arity rejection for VECT_MUL_SCL (263).
    for bad in ["vect_mul_scl 0", "vect_mul_scl 0, 1.0, 2.0"] {
        let mut memory = Memory::default();
        let mut p = program(bad.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{bad}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn m63a_remaining_base_opcodes_execute_and_reject_malformed_arities() {
    let mut memory = Memory::default();
    let human = ActorReferenceId::from_existing(601);
    let car = ActorReferenceId::from_existing(602);
    let enemy_hostile = ActorReferenceId::from_existing(603);
    let enemy_calm = ActorReferenceId::from_existing(604);
    let box_actor = ActorReferenceId::from_existing(605);
    let frm_target = FrameReferenceId::from_existing(701);
    let frm_sound = FrameReferenceId::from_existing(702);
    let frm_nonsound = FrameReferenceId::from_existing(703);

    memory.entity_world.non_cars.insert(human);
    memory.sound_volumes.insert(frm_sound, 0.625);
    memory.car_table_lines.insert(car, 17);
    memory.enemy_hostile_states.insert(enemy_hostile, true);
    memory.enemy_hostile_states.insert(enemy_calm, false);

    let source = concat!(
        "commandblock 1\n",
        "dim_flt 14\n",
        // Vectors for PHOBJ_IMPULS: point = [1, 2, 3], impulse = [4, 5, 6]
        "vect_set 0, 1.0, 2.0, 3.0\n",
        "vect_set 3, 4.0, 5.0, 6.0\n",
        "let flt[7] = 99.0\n",
        "let flt[9] = 88.0\n",
        "let flt[12] = 77.0\n",
        // 83 HUMAN_LOOKTOFRAME: mode 1, mode 0, in-range Empty (no-op!), omitted clear, OOB clear
        "human_looktoframe 0, 0, 1\n",
        "human_looktoframe 0, 0\n",
        "human_looktoframe 0, 3, 1\n",
        "human_looktoframe 0\n",
        "human_looktoframe 0, 9\n",
        // 199 CAR_SETPROJECTOR: valid car + non-car skipped
        "car_setprojector 1, 2.5, 1.25, 12.0\n",
        "car_setprojector 0, 1.0, 1.0, 1.0\n",
        // 325 SOUND_GETVOLUME: sound frame -> 0.625, non-sound preserves 99.0
        "sound_getvolume 1, 6\n",
        "sound_getvolume 2, 7\n",
        // 345 HUMAN_THROWGRENADE: normal (20), PC quirk (-60 -> +45!), clamp high (120 -> 80)
        "human_throwgrenade 0, 20.0, 15.5\n",
        "human_throwgrenade 0, -60.0, 10.0\n",
        "human_throwgrenade 0, 120.0, 8.0\n",
        // 349 PHOBJ_IMPULS: valid + OOB vector skipped
        "phobj_impuls 4, 0, 3\n",
        "phobj_impuls 4, 0, 12\n",
        // 379 NPC_SHUTUP: 1 -> valid_scream=0, 0 -> valid_scream=1
        "npc_shutup 1\n",
        "npc_shutup 0\n",
        // 381 GETCARLINENUMFROMTABLE: car -> 17.0, non-car preserves 88.0
        "getcarlinenumfromtable 1, 8\n",
        "getcarlinenumfromtable 0, 9\n",
        // 382 ENEMY_GETHOSTILESTATE: hostile -> 1.0, calm -> 0.0, non-entity preserves 77.0
        "enemy_gethostilestate 2, 10\n",
        "enemy_gethostilestate 3, 11\n",
        "enemy_gethostilestate 1, 12\n",
        // 383 HUMAN_SHUTUP: 1 and 0
        "human_shutup 0, 1\n",
        "human_shutup 0, 0\n",
        "commandblock 0"
    );

    let mut p = program(source.as_bytes(), &mut memory);
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 5;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(human),
                RuntimeReferenceSlot::Reference(car),
                RuntimeReferenceSlot::Reference(enemy_hostile),
                RuntimeReferenceSlot::Reference(enemy_calm),
                RuntimeReferenceSlot::Reference(box_actor),
            ]
            .into_boxed_slice(),
        );
        fields.frame_count = 4;
        fields.frames = Some(
            vec![
                RuntimeReferenceSlot::Reference(frm_target),
                RuntimeReferenceSlot::Reference(frm_sound),
                RuntimeReferenceSlot::Reference(frm_nonsound),
                RuntimeReferenceSlot::Empty,
            ]
            .into_boxed_slice(),
        );
    }

    p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut memory)
        .unwrap();

    let flts = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!(flts[6], 0.625);
    assert_eq!(flts[7], 99.0);
    assert_eq!(flts[8], 17.0);
    assert_eq!(flts[9], 88.0);
    assert_eq!(flts[10], 1.0);
    assert_eq!(flts[11], 0.0);
    assert_eq!(flts[12], 77.0);

    let effects: Vec<RuntimeEffect> = memory.events.iter().map(|e| e.0).collect();

    // 83 HUMAN_LOOKTOFRAME: exactly 4 effects (in-range Empty slot emitted NOTHING).
    let look_ops: Vec<RuntimeEffect> = effects
        .iter()
        .copied()
        .filter(|e| {
            matches!(
                e,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::HumanLookToFrame,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(
        look_ops,
        vec![
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanLookToFrame,
                target: SetpieceTarget::ActorFrame(human, frm_target),
                arg0: 1,
                arg1: 1,
                arg2_bits: 0,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanLookToFrame,
                target: SetpieceTarget::ActorFrame(human, frm_target),
                arg0: 0,
                arg1: 1,
                arg2_bits: 0,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanLookToFrame,
                target: SetpieceTarget::Actor(human),
                arg0: 0,
                arg1: 0,
                arg2_bits: 0,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanLookToFrame,
                target: SetpieceTarget::Actor(human),
                arg0: 0,
                arg1: 0,
                arg2_bits: 0,
            },
        ]
    );

    // 199 CAR_SETPROJECTOR: only car emitted (human in non_cars skipped).
    let proj_ops: Vec<RuntimeEffect> = effects
        .iter()
        .copied()
        .filter(|e| {
            matches!(
                e,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::CarSetProjector,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(
        proj_ops,
        vec![RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetProjector,
            target: SetpieceTarget::Actor(car),
            arg0: 2.5f32.to_bits() as i32,
            arg1: 1.25f32.to_bits() as i32,
            arg2_bits: 12.0f32.to_bits(),
        }]
    );

    // 345 HUMAN_THROWGRENADE: verify exact PC angle quirk (< -45 => +45).
    let grenade_ops: Vec<RuntimeEffect> = effects
        .iter()
        .copied()
        .filter(|e| {
            matches!(
                e,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::HumanThrowGrenade,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(
        grenade_ops,
        vec![
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanThrowGrenade,
                target: SetpieceTarget::Actor(human),
                arg0: 20.0f32.to_bits() as i32,
                arg1: 0,
                arg2_bits: 15.5f32.to_bits(),
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanThrowGrenade,
                target: SetpieceTarget::Actor(human),
                arg0: 45.0f32.to_bits() as i32,
                arg1: 0,
                arg2_bits: 10.0f32.to_bits(),
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanThrowGrenade,
                target: SetpieceTarget::Actor(human),
                arg0: 80.0f32.to_bits() as i32,
                arg1: 0,
                arg2_bits: 8.0f32.to_bits(),
            },
        ]
    );

    // 349 PHOBJ_IMPULS: distinct point vs impulse, OOB skipped.
    let impulse_ops: Vec<RuntimeEffect> = effects
        .iter()
        .copied()
        .filter(|e| matches!(e, RuntimeEffect::PhObjImpuls { .. }))
        .collect();
    assert_eq!(
        impulse_ops,
        vec![RuntimeEffect::PhObjImpuls {
            actor: box_actor,
            point_bits: [1.0f32.to_bits(), 2.0f32.to_bits(), 3.0f32.to_bits()],
            impulse_bits: [4.0f32.to_bits(), 5.0f32.to_bits(), 6.0f32.to_bits()],
        }]
    );

    // 379 NPC_SHUTUP & 383 HUMAN_SHUTUP.
    assert!(effects.contains(&RuntimeEffect::SetpieceOp {
        op: SetpieceOpKind::NpcShutUp,
        target: SetpieceTarget::None,
        arg0: 0,
        arg1: 1,
        arg2_bits: 0,
    }));
    assert!(effects.contains(&RuntimeEffect::SetpieceOp {
        op: SetpieceOpKind::NpcShutUp,
        target: SetpieceTarget::None,
        arg0: 1,
        arg1: 0,
        arg2_bits: 0,
    }));
    assert!(effects.contains(&RuntimeEffect::SetpieceOp {
        op: SetpieceOpKind::HumanShutUp,
        target: SetpieceTarget::Actor(human),
        arg0: 1,
        arg1: 0,
        arg2_bits: 0,
    }));
    assert!(effects.contains(&RuntimeEffect::SetpieceOp {
        op: SetpieceOpKind::HumanShutUp,
        target: SetpieceTarget::Actor(human),
        arg0: 0,
        arg1: 0,
        arg2_bits: 0,
    }));
    p.discard_runtime_host().unwrap();

    // Malformed arity rejection for moved/exact opcodes (199, 345, 349).
    for bad in [
        "car_setprojector 0, 1.0, 2.0",
        "car_setprojector 0, 1.0, 2.0, 3.0, 4.0",
        "human_throwgrenade 0, 20.0",
        "human_throwgrenade 0, 20.0, 10.0, 1.0",
        "phobj_impuls 0, 1",
        "phobj_impuls 0, 1, 2, 3",
    ] {
        let mut memory = Memory::default();
        let mut p = program(bad.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{bad}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn m63a_entity_opcodes_flags_group_del_corners_and_look_jobs() {
    use crate::ai_entity_core::{
        ESCRIPTF_AZ_PO_PANICE, ESCRIPTF_IGNORE_CORPSE, ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_DONE2,
        ESCRIPTF_JOB_RUNNING, ESCRIPTF_NEVYHAZUJ,
    };

    // Part 1: Normal script execution for all 7 entity opcodes.
    let mut memory = Memory::default();
    let owner = ActorReferenceId::from_existing(801);
    let target = ActorReferenceId::from_existing(802);
    let member = ActorReferenceId::from_existing(803);
    memory
        .entity_world
        .states
        .insert(owner, EntityProcessState::default());

    let rng_before = memory.random.state();
    let source = concat!(
        "commandblock 1\n",
        "dim_flt 2\n",
        "let flt[0] = 7.0\n",
        "enemy_action_sidelook 0, 1500\n",
        "enemy_action_backlook 9999\n",
        "entity_group_del 0, 1\n",
        "enemy_group_del flt[0], act[1]\n",
        "enemy_group_del 9, 1\n",
        "enemy_narohysevyser\n",
        "entity_az_po_panice_hovno\n",
        "enemy_nevyhazuj\n",
        "enemy_ignore_corpse\n",
        "commandblock 0"
    );
    let mut p = program(source.as_bytes(), &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(owner)).unwrap();
    let progress = p.init_fresh_runtime(&mut memory).unwrap();
    assert_eq!(progress.errors, 0);
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 2;
        fields.actors = Some(
            vec![
                RuntimeReferenceSlot::Reference(target),
                RuntimeReferenceSlot::Reference(member),
            ]
            .into_boxed_slice(),
        );
    }

    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 13);

    // BACKLOOK must have advanced shared RNG by exactly 1 raw draw.
    let expected_rng = rng_before.wrapping_mul(214013).wrapping_add(2531011);
    assert_eq!(memory.random.state(), expected_rng);

    // All three flag opcodes + ESCRIPTF_JOB_RUNNING must be latched on entity state.
    let flags = memory.entity_world.states[&owner].process_flags;
    assert_ne!(flags & ESCRIPTF_JOB_RUNNING, 0);
    assert_ne!(flags & ESCRIPTF_AZ_PO_PANICE, 0);
    assert_ne!(flags & ESCRIPTF_NEVYHAZUJ, 0);
    assert_ne!(flags & ESCRIPTF_IGNORE_CORPSE, 0);

    let setpiece_ops: Vec<RuntimeEffect> = memory
        .events
        .iter()
        .map(|e| e.0)
        .filter(|e| matches!(e, RuntimeEffect::SetpieceOp { .. }))
        .collect();
    assert_eq!(
        setpiece_ops,
        vec![
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::EntitySideLook,
                target: SetpieceTarget::ActorPair(owner, target),
                arg0: 1500,
                arg1: 0,
                arg2_bits: 0,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::EntityBackLook,
                target: SetpieceTarget::Actor(owner),
                arg0: 2000,
                arg1: 0,
                arg2_bits: 0,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::EntityGroupDel,
                target: SetpieceTarget::Actor(member),
                arg0: 7,
                arg1: 0,
                arg2_bits: 7,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::EntityGroupDel,
                target: SetpieceTarget::Actor(member),
                arg0: 7,
                arg1: 0,
                arg2_bits: 7,
            },
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::EnemyIgnoreCorners,
                target: SetpieceTarget::Actor(owner),
                arg0: 0,
                arg1: 0,
                arg2_bits: 0,
            },
        ]
    );
    p.discard_runtime_host().unwrap();

    // Part 2: Event-job tail lifecycle for 0x1017 SIDELOOK and 0x1018 BACKLOOK
    // when ESCRIPTF_JOB_DONE is active (issue once -> park -> resume on ESCRIPTF_JOB_DONE2).
    let mut memory = Memory::default();
    memory.entity_world.states.insert(
        owner,
        EntityProcessState {
            process_flags: ESCRIPTF_JOB_DONE,
            visibility_bits: 0,
            shut_up: 0,
        },
    );
    let event_src = b"enemy_action_sidelook 0, 1200\nenemy_action_backlook 500\nend";
    let mut p = program(event_src, &mut memory);
    p.set_entity_vtable();
    p.set_owner(Some(owner)).unwrap();
    p.init_fresh_runtime(&mut memory).unwrap();
    {
        let fields = &mut p.runtime.as_mut().unwrap().fields;
        fields.actor_count = 1;
        fields.actors = Some(vec![RuntimeReferenceSlot::Reference(target)].into_boxed_slice());
    }

    // Tick 1 on SIDELOOK: issues once, sets JOB_RUNNING, yields on PC 0.
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(
        memory.entity_world.states[&owner].process_flags,
        ESCRIPTF_JOB_DONE | ESCRIPTF_JOB_RUNNING
    );
    // Tick 2 on SIDELOOK (still running): stays parked on PC 0 without re-emitting.
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|e| matches!(
                e.0,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntitySideLook,
                    ..
                }
            ))
            .count(),
        1
    );
    // Tick 3: AI marks ESCRIPTF_JOB_DONE2 -> clears JOB_DONE2|JOB_RUNNING and advances to PC 1.
    memory
        .entity_world
        .states
        .get_mut(&owner)
        .unwrap()
        .process_flags |= ESCRIPTF_JOB_DONE2;
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(
        memory.entity_world.states[&owner].process_flags,
        ESCRIPTF_JOB_DONE
    );

    // Tick 4 on BACKLOOK: draws RNG once, emits EntityBackLook(2000), yields on PC 1.
    let rng_before_backlook = memory.random.state();
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    let rng_after_backlook = memory.random.state();
    assert_eq!(
        rng_after_backlook,
        rng_before_backlook
            .wrapping_mul(214013)
            .wrapping_add(2531011)
    );
    // Tick 5 on BACKLOOK (still running): must NOT re-draw RNG or re-emit.
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    assert_eq!(memory.random.state(), rng_after_backlook);
    assert_eq!(
        memory
            .events
            .iter()
            .filter(|e| matches!(
                e.0,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBackLook,
                    ..
                }
            ))
            .count(),
        1
    );
    // Tick 6: AI marks ESCRIPTF_JOB_DONE2 -> clears JOB_DONE2|JOB_RUNNING and advances to PC 2.
    memory
        .entity_world
        .states
        .get_mut(&owner)
        .unwrap()
        .process_flags |= ESCRIPTF_JOB_DONE2;
    p.call_owned_process(16, &mut DispatchBudget::new(8).unwrap(), &mut memory)
        .unwrap();
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 2);
    assert_eq!(
        memory.entity_world.states[&owner].process_flags,
        ESCRIPTF_JOB_DONE
    );
    p.discard_runtime_host().unwrap();
}

#[path = "program_extended_parameters_tests.rs"]
mod extended_parameters_tests;

#[path = "program_runtime/inventory_tests.rs"]
mod inventory_tests;

#[path = "program_runtime/garage_tests.rs"]
mod garage_tests;

#[path = "program_runtime/gun_shop_tests.rs"]
mod gun_shop_tests;

#[path = "program_runtime/presentation_tests.rs"]
mod presentation_tests;

#[path = "program_runtime/vehicle_tests.rs"]
mod vehicle_tests;

#[path = "program_runtime/placement_tests.rs"]
mod placement_tests;

#[path = "program_runtime/action_tests.rs"]
mod action_tests;

#[path = "program_runtime/control_event_tests.rs"]
mod control_events;

#[path = "program_flow_register_guards_tests.rs"]
mod flow_register_guards_tests;

#[path = "program_game_clock_tests.rs"]
mod game_clock_tests;

#[path = "program_shared_random_tests.rs"]
mod shared_random_tests;
