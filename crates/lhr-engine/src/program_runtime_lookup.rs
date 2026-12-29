//! Original FINDFRAME / FINDACTOR runtime over the actual CProgram registers.
//! Reference: mafia-re 6c9f71c C_program::Process (Game RVA 0x6d3b0).
//! Recording, derived VMs and GameInit remain unsupported.
#![forbid(unsafe_code)]

use super::{
    ActorReferenceId, FrameReferenceId, NameParameter, Process, ResetState, RuntimeBackend,
    RuntimeEffect, RuntimeError, RuntimeReferenceSlot, RuntimeView, ScalarParameter,
};
use crate::script_lookup::{self, LookupError, LookupRegisters, LookupWorldBackend};

#[path = "program_runtime/frame_effects.rs"]
mod frame_effects;

/// A bound world must perform diagnostics against the live CProgram owner.
pub trait RuntimeLookupWorld: LookupWorldBackend {
    fn script_register_actors(&mut self) -> Result<&crate::actor_world::ActorWorld, String> {
        let (actors, _) = self.mission_actor_owners()?;
        Ok(actors)
    }
    fn show_mission_failure(&mut self, _text_id: i32) -> Result<(), String> {
        Err("mission failure menu owner unavailable".into())
    }
    fn script_gun_shop(
        &mut self,
        _call: &super::ScriptGunShopCall,
    ) -> Result<super::GunShopStatus, RuntimeError> {
        Err(RuntimeError::Domain("mission gun shop owner unavailable"))
    }
    fn script_garage(
        &mut self,
        _command: super::ScriptGarageCommand,
    ) -> Result<super::ScriptGarageResult, RuntimeError> {
        Err(RuntimeError::Domain("mission garage owner unavailable"))
    }
    fn presentation_owners(&mut self) -> Result<super::ScriptPresentationWorld<'_>, String> {
        Err("script presentation world unavailable".into())
    }
    fn scene_object_owners(&mut self) -> Result<super::ScriptObjectWorld<'_>, String> {
        Ok(super::ScriptObjectWorld {
            view: self.presentation_owners()?,
            lists: None,
            factory: None,
        })
    }
    fn mission_actor_owners(
        &mut self,
    ) -> Result<
        (
            &mut crate::actor_world::ActorWorld,
            &mut crate::model_loading::ModelArena,
        ),
        String,
    > {
        Err("script mission world unavailable".into())
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "freeride traffic setup owner unavailable",
        ))
    }
    fn set_traffic_sector_sound(&mut self, _name: &[u8]) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "traffic sector sound lookup unavailable",
        ))
    }
    /// `CMD_FINDNEARACTOR` (`116`, `C_program.cpp:4895-4924`): nearest live
    /// actor matching `actor_type` (excluding `exclude` and cutscene-recorded
    /// actors) to `source`'s world position. Default returns `Ok(None)` for
    /// mock worlds; M59-B wires live global-actor scanning.
    fn find_near_actor(
        &mut self,
        _source: ActorReferenceId,
        _actor_type: i32,
        _exclude: Option<ActorReferenceId>,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_FRM_GETPOS` (`249`, `C_program.cpp:6674-6689`): reads the frame's
    /// local `[x, y, z]` position. Uses `presentation_owners().arena` when
    /// available; otherwise defaults to `[0.0; 3]` for mock worlds.
    fn frame_local_position(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], RuntimeError> {
        if let Ok(view) = self.presentation_owners() {
            let key = crate::actor_world::live_frame_key(view.arena, frame)
                .map_err(|why| RuntimeError::Effect(format!("FRM_GETPOS: {why}")))?;
            return view
                .arena
                .frame_local_position(key)
                .map_err(|why| RuntimeError::Effect(format!("FRM_GETPOS: {why:?}")));
        }
        Ok([0.0; 3])
    }
    /// `CMD_FRM_GETWORLDPOS` (`256`, `C_program.cpp:7324-7334`): reads the
    /// frame's world `[x, y, z]` position. Uses `presentation_owners().arena`
    /// or `LookupWorldBackend::frame_world_position` when available; otherwise
    /// defaults to `[0.0; 3]` for mock worlds.
    fn frame_world_pos(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], RuntimeError> {
        if let Ok(view) = self.presentation_owners() {
            let key = crate::actor_world::live_frame_key(view.arena, frame)
                .map_err(|why| RuntimeError::Effect(format!("FRM_GETWORLDPOS: {why}")))?;
            return view
                .arena
                .frame_world_position(key)
                .map_err(|why| RuntimeError::Effect(format!("FRM_GETWORLDPOS: {why:?}")));
        }
        match self.frame_world_position(frame) {
            Ok(pos) => Ok(pos),
            Err(LookupError::UnsupportedWorldBackend) => Ok([0.0; 3]),
            Err(error) => Err(RuntimeError::Lookup(error)),
        }
    }
    /// `CMD_ISPOINTINAREA` (`323`, `C_program.cpp:7637-7655`): tests whether
    /// `point` lies inside `frame` when `frame` is `FrameKind::Area`. Returns
    /// `Ok(None)` when `frame` is not an area (preserving the destination
    /// register), or `Ok(Some(inside))` when tested.
    fn is_point_in_area(
        &mut self,
        frame: FrameReferenceId,
        point: [f32; 3],
    ) -> Result<Option<bool>, RuntimeError> {
        if let Ok(view) = self.presentation_owners() {
            let key = crate::actor_world::live_frame_key(view.arena, frame)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA: {why}")))?;
            let state = view
                .arena
                .state(key)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA: {why:?}")))?;
            if state.kind != crate::frame_transform::FrameKind::Area {
                return Ok(None);
            }
            view.arena
                .update_frame(key)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA update: {why:?}")))?;
            let area_key = view
                .arena
                .area_key(key)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA key: {why:?}")))?;
            let inside = view
                .arena
                .area(area_key)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA area: {why:?}")))?
                .check_point(view.arena.area_storage(), point)
                .map_err(|why| RuntimeError::Effect(format!("ISPOINTINAREA check: {why:?}")))?;
            return Ok(Some(inside));
        }
        Ok(None)
    }
    /// `CMD_GETACTIVECAMERA` (`324`, `C_program.cpp:7598-7605`): returns the
    /// active camera frame of the current scene, or `None` if unavailable.
    fn active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
        if let Ok(view) = self.presentation_owners() {
            let scene_key = crate::actor_world::live_frame_key(view.arena, view.scene)
                .map_err(|why| RuntimeError::Effect(format!("GETACTIVECAMERA scene: {why}")))?;
            let cam = view
                .arena
                .scene_active_camera(crate::scene_ownership::SceneKey(scene_key))
                .map_err(|why| RuntimeError::Effect(format!("GETACTIVECAMERA: {why:?}")))?;
            return Ok(cam.map(|key| view.arena.lookup_reference(key.frame())));
        }
        Ok(None)
    }
    /// `CMD_ENTITY_GETSTATE` (`0x101d`, `jp_ai_entity.cpp:10957-10982`):
    /// returns the entity's current AI state (normalized `ENTITY_STATE_*`,
    /// defaulting to `0` for mock worlds or non-entities).
    fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
        Ok(self.entity_ai_state(actor).ok().flatten().unwrap_or(0))
    }
    /// `CMD_ENTITY_WATCH` (`0x1035`, `jp_ai_entity.cpp:11411-11581`): tests
    /// whether `observer` has line-of-sight to `target` within `max_dist`
    /// exceeding visibility threshold `fov_cos`. Default returns `Ok(false)`
    /// for mock tests; M59-B wires live Neck + TestLineV visibility.
    fn enemy_can_see(
        &mut self,
        _observer: ActorReferenceId,
        _target: ActorReferenceId,
        _max_dist: f32,
        _fov_cos: f32,
        _collision: Option<&crate::game_collision::GameCollision>,
    ) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_FRM_ISON` (`16`, `C_program.cpp:8602-8612`): reports bit 0
    /// (`FRMFLAGS_ON`) of `frame`. Reads `presentation_owners().arena` when
    /// available; defaults to `Ok(false)` for mock worlds.
    fn frame_is_on(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        if let Ok(view) = self.presentation_owners() {
            let key = crate::actor_world::live_frame_key(view.arena, frame)
                .map_err(|why| RuntimeError::Effect(format!("FRM_ISON: {why}")))?;
            let state = view
                .arena
                .state(key)
                .map_err(|why| RuntimeError::Effect(format!("FRM_ISON: {why:?}")))?;
            return Ok(state.flags & 1 != 0);
        }
        Ok(false)
    }
    /// `CMD_AIRPLANE_ISDESTROYED` (`145`, `C_program.cpp:5383-5390`): returns
    /// `Some(destroyed)` when `actor` is `ACTOR_AIRPLANE`, else `None`.
    fn airplane_is_destroyed(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_WAGON_GETLASTNODE` (`161`, `C_program.cpp:5556-5564`): returns
    /// `Some(last_node)` when `actor` is `ACTOR_WAGON`, else `None`.
    fn wagon_last_node(&mut self, _actor: ActorReferenceId) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_CAR_INWATER` (`203`, `C_program.cpp:6010-6018`): returns
    /// `Some(in_water)` when `actor` is `ACTOR_CAR`, else `None`.
    fn car_in_water(&mut self, _actor: ActorReferenceId) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ACTOR_DUPLICATE` (`219`, `C_program.cpp:6246-6300`): duplicates
    /// `source`'s model frame (`"D"` suffix) into a new temporary actor.
    fn actor_duplicate(
        &mut self,
        _source: ActorReferenceId,
        _plain_actor: bool,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_HAVEBOX` (`222`, `C_program.cpp:6335-6359`): returns `None`
    /// for non-humans, `Some(None)` for a human without a box, or
    /// `Some(Some(box_index))` when carrying a box. Reads `mission_actor_owners()`
    /// directly when available.
    fn human_have_box(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<i32>>, RuntimeError> {
        if let Ok((world, _)) = self.mission_actor_owners() {
            use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
            let error = |e| RuntimeError::Effect(format!("HUMAN_HAVEBOX: {e:?}"));
            if !matches!(
                world.actor_type_word(actor).map_err(error)?,
                ACTOR_PLAYER | ACTOR_ENTITY
            ) {
                return Ok(None);
            }
            let human = world.human(actor).map_err(error)?;
            if human.carried_box().is_present() {
                return Ok(Some(Some(human.runtime.box_index)));
            }
            return Ok(Some(None));
        }
        Ok(None)
    }
    /// `CMD_SET_REMOTE_FLOAT` (`230`), `CMD_SET_REMOTE_FRAME` (`231`), and
    /// `CMD_SET_REMOTE_ACTOR` (`232`) (`C_program.cpp:6457-6517`): writes into
    /// `target`'s script register bank synchronously. Returns `Ok(true)` when
    /// handled directly on the world, or `Ok(false)` to forward
    /// [`RuntimeEffect::RemoteRegisterWrite`] to the effects backend.
    fn set_remote_register(
        &mut self,
        _target: ActorReferenceId,
        _remote_reg: i32,
        _value: super::RemoteRegisterValue,
    ) -> Result<bool, String> {
        Ok(false)
    }
    /// `CMD_CTRL_READ` (`297`, `pressed = false`) and `CMD_CTRL_READEX` (`298`,
    /// `pressed = true`) (`C_program.cpp:7379-7406`).
    fn ctrl_read(&mut self, _control_id: i32, _pressed: bool) -> Result<f32, RuntimeError> {
        Ok(0.0)
    }
    /// `CMD_FRAMEISTELEPHONE` (`314`, `C_program.cpp:7556-7563`).
    fn frame_is_telephone(&mut self, _frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_PUMPER_CANWORK` (`384`, `C_program.cpp:8504-8511`,
    /// `C_pumper::ScriptCanPump`): `1` (can pump), `0` (panic), or `-1` (missing).
    fn pumper_can_work(&mut self, _pumper_id: u32) -> Result<i32, RuntimeError> {
        Ok(-1)
    }
    /// `CMD_POCZKURVENYCHBEDENCAR` (`390`, `C_program.cpp:8552-8564`): returns
    /// `Some(count)` when `car` is `ACTOR_CAR`, else `None`.
    fn car_box_count(
        &mut self,
        _car: ActorReferenceId,
        _group_id: i32,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_GETACTANIMID` (`391`, `C_program.cpp:8580-8593`): reads
    /// `C_human::anim_id` directly from `mission_actor_owners()` when available.
    fn human_act_anim_id(&mut self, actor: ActorReferenceId) -> Result<Option<i32>, RuntimeError> {
        if let Ok((world, _)) = self.mission_actor_owners() {
            use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
            let error = |e| RuntimeError::Effect(format!("HUMAN_GETACTANIMID: {e:?}"));
            if !matches!(
                world.actor_type_word(actor).map_err(error)?,
                ACTOR_PLAYER | ACTOR_ENTITY
            ) {
                return Ok(None);
            }
            let human = world.human(actor).map_err(error)?;
            return Ok(Some(human.anim_id()));
        }
        Ok(None)
    }
    /// `CMD_ISVALIDTAXIPASSENGER` (`394`, `C_program.cpp:8646-8653`).
    fn is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_SOUND_GETVOLUME` (`325`, `C_program.cpp:7656-7664`): returns the
    /// live sound volume when `frame` is `FrameKind::Sound`, else `None`.
    fn sound_volume(&self, _frame: FrameReferenceId) -> Option<f32> {
        None
    }
    /// `CMD_GETCARLINENUMFROMTABLE` (`381`, `C_program.cpp:8386-8398`): returns
    /// the car's `G_CarDatabase` table index when `car` is `ACTOR_CAR`, else `None`.
    fn car_table_line(&self, _car: ActorReferenceId) -> Option<u32> {
        None
    }
    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`): returns
    /// `Some(true)` when `actor` is `ACTOR_ENTITY` whose last root job is
    /// `AIACTION_NORMALFIGHT` in `NORMALFIGHT_STATE_WATCH`, `Some(false)` for
    /// any other `ACTOR_ENTITY`, or `None` for non-entities.
    fn enemy_hostile_state(&self, _actor: ActorReferenceId) -> Option<bool> {
        None
    }
    fn runtime_message_beep(
        &mut self,
        fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        argument: i32,
    ) -> Result<(), LookupError>;
}

impl RuntimeLookupWorld for crate::actor_world::ActorWorldLookup<'_> {
    fn script_register_actors(&mut self) -> Result<&crate::actor_world::ActorWorld, String> {
        Ok(self.world)
    }
    fn runtime_message_beep(
        &mut self,
        _fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        argument: i32,
    ) -> Result<(), LookupError> {
        self.diagnostic.message_beep(self.world, owner, argument)
    }
}

/// This wrapper borrows real owners. It does not make another program or world.
pub struct LookupRuntimeBackend<'a, B, W> {
    effects: &'a mut B,
    world: &'a mut W,
    actor_factory: Option<&'a mut crate::mission_content_loading::ContentMemory>,
}
impl<'a, B, W> LookupRuntimeBackend<'a, B, W> {
    pub fn new(effects: &'a mut B, world: &'a mut W) -> Self {
        Self {
            effects,
            world,
            actor_factory: None,
        }
    }

    pub(crate) fn with_actor_factory(
        mut self,
        factory: Option<&'a mut crate::mission_content_loading::ContentMemory>,
    ) -> Self {
        self.actor_factory = factory;
        self
    }
}
impl<B: RuntimeBackend, W: RuntimeLookupWorld> LookupRuntimeBackend<'_, B, W> {
    fn refresh_weapon_model(&mut self, human: ActorReferenceId, force: bool) -> Result<(), String> {
        let (actors, _) = self.world.mission_actor_owners()?;
        // A non-human stack target and a program run before the rig exists
        // have no model to update. Never create a second model in the VM.
        if actors
            .human(human)
            .is_ok_and(|h| h.runtime.weapon_model.is_some())
        {
            self.effects.execute_scene_object(
                self.world.scene_object_owners()?,
                super::ScriptObjectCommand::ChangeWeaponModel { human, force },
                None,
            )?;
        }
        Ok(())
    }
}
impl<B: RuntimeBackend, W: RuntimeLookupWorld> RuntimeBackend for LookupRuntimeBackend<'_, B, W> {
    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        self.effects.script_player()
    }
    fn script_box_command(
        &mut self,
        command: super::ScriptBoxCommand<'_>,
    ) -> Result<(), RuntimeError> {
        let owners = self
            .world
            .scene_object_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .execute_box_command(owners, command)
            .map_err(RuntimeError::Effect)
    }

    fn drop_script_items(
        &mut self,
        human: ActorReferenceId,
        first: usize,
    ) -> Result<(), RuntimeError> {
        let mut owners = self
            .world
            .scene_object_owners()
            .map_err(RuntimeError::Effect)?;
        owners.factory = self.actor_factory.as_deref_mut();
        self.effects
            .execute_scene_object(
                owners,
                super::ScriptObjectCommand::DropInventoryItems { human, first },
                None,
            )
            .map_err(RuntimeError::Effect)
    }
    fn script_player_controls(&mut self, locked: bool) -> Result<(), RuntimeError> {
        super::player_controls::set(self.effects, self.world, locked)
    }
    fn script_frame_set_on(
        &mut self,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        self.effects.execute_frame_set_on(self.world, frame, on)
    }
    fn script_move_in_progress(&mut self, actor: ActorReferenceId) -> Result<bool, RuntimeError> {
        let (world, _) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        let entity = world
            .entity(actor)
            .map_err(|e| RuntimeError::Effect(format!("{e:?}")))?;
        Ok(entity
            .game_init_state()
            .action_manager
            .script_job
            .is_some_and(|job| matches!(job.action, super::ScriptEntityAction::Move { .. })))
    }
    fn script_car_use(
        &mut self,
        actor: ActorReferenceId,
        pc: u32,
        request: super::ScriptCarUse,
    ) -> Result<super::ScriptCarStep, RuntimeError> {
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .check_script_car_use(world, arena, actor, pc, request)
            .map_err(RuntimeError::Effect)
    }
    fn poll_event_job(
        &mut self,
        actor: ActorReferenceId,
        pc: u32,
    ) -> Result<super::ScriptJobPoll, RuntimeError> {
        let (world, _) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        world
            .entity_mut(actor)
            .map_err(|e| RuntimeError::Effect(format!("{e:?}")))?
            .poll_event_job(pc)
            .map_err(RuntimeError::Domain)
    }
    fn script_human_seat_index(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:7765-7786. A non-human
        // preserves the register. A human with no car or a tram writes -1.
        // The signed seat remains visible during an entry or exit animation.
        use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
        let (world, _) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        let error = |e| RuntimeError::Effect(format!("HUMAN_GETSEATIDX: {e:?}"));
        if !matches!(
            world.actor_type_word(actor).map_err(error)?,
            ACTOR_PLAYER | ACTOR_ENTITY
        ) {
            return Ok(None);
        }
        let human = world.human(actor).map_err(error)?;
        if let Some(car) = human.car() {
            if world.actor_type_word(car).map_err(error)? == ACTOR_CAR {
                return Ok(Some(human.seat()));
            }
        }
        Ok(Some(-1))
    }
    fn script_door_state(&mut self, actor: ActorReferenceId) -> Result<Option<u32>, RuntimeError> {
        let (world, _) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        let error = |e| RuntimeError::Effect(format!("DOOR_GETSTATE: {e:?}"));
        if world.actor_type_word(actor).map_err(error)? != crate::door_actor::ACTOR_DOOR {
            return Ok(None);
        }
        let door = world.door(actor).map_err(error)?;
        Ok(Some(door.state))
    }
    fn script_car_seat_count(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<usize>, RuntimeError> {
        let (world, _) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        let error = |e| RuntimeError::Effect(format!("CAR_GETSEATCOUNT: {e:?}"));
        if world.actor_type_word(actor).map_err(error)? != crate::human_actor::ACTOR_CAR {
            return Ok(None);
        }
        let car = world.car(actor).map_err(error)?;
        Ok(Some(car.num_seats()))
    }
    fn script_control(&mut self, command: super::ScriptControl<'_>) -> Result<(), RuntimeError> {
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .execute_script_control(world, arena, command)
            .map_err(RuntimeError::Effect)
    }
    fn script_officer_arrest(
        &mut self,
        officer: ActorReferenceId,
        active: super::ScriptEventProgram<'_>,
    ) -> Result<(), RuntimeError> {
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .execute_officer_arrest(world, arena, officer, active)
            .map_err(RuntimeError::Effect)
    }
    fn script_drive(
        &mut self,
        owner: ActorReferenceId,
        car: ActorReferenceId,
        order: super::ScriptDriveOrder,
    ) -> Result<super::ScriptDriveStatus, RuntimeError> {
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .execute_script_drive(world, arena, owner, car, order)
            .map_err(RuntimeError::Effect)
    }
    fn script_human_action(
        &mut self,
        actor: ActorReferenceId,
        action: super::ScriptHumanAction<'_>,
    ) -> Result<(), RuntimeError> {
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        self.effects
            .execute_human_action(world, arena, actor, action)
            .map_err(RuntimeError::Effect)
    }
    fn script_gun_shop(
        &mut self,
        call: &super::ScriptGunShopCall,
    ) -> Result<super::GunShopStatus, RuntimeError> {
        self.world.script_gun_shop(call)
    }
    fn script_garage(
        &mut self,
        command: super::ScriptGarageCommand,
    ) -> Result<super::ScriptGarageResult, RuntimeError> {
        self.world.script_garage(command)
    }
    fn poll_mission_race(
        &mut self,
        owner: Option<ActorReferenceId>,
        pc: u32,
        result: Option<u32>,
    ) -> Result<crate::original_program::MissionRacePoll, RuntimeError> {
        self.effects.poll_mission_race(owner, pc, result)
    }

    fn script_indicators_mut(&mut self) -> Option<&mut crate::indicators::IndicatorsState> {
        self.effects.script_indicators_mut()
    }

    fn mission_change_blocked(&self) -> bool {
        self.effects.mission_change_blocked()
    }
    fn supports_scripted_death(&self) -> bool {
        self.effects.supports_scripted_death()
    }
    fn supports_difference_loading(&self) -> bool {
        self.effects.supports_difference_loading()
    }

    fn supports_recording_session(&self) -> bool {
        self.effects.supports_recording_session()
    }
    fn supports_car_explosion_session(&self) -> bool {
        self.effects.supports_car_explosion_session()
    }
    fn ai_police_mut(&mut self) -> Option<&mut crate::ai_manager::AiPoliceNastenka> {
        self.effects.ai_police_mut()
    }
    fn police_manager_mut(&mut self) -> Option<&mut crate::police_state::PoliceGameInitState> {
        self.effects.police_manager_mut()
    }
    fn player_police_query(
        &mut self,
        query: super::PlayerPoliceQuery,
    ) -> Result<bool, RuntimeError> {
        query.read(self.effects, self.world)
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        self.world.freeride_traffic_setup()
    }
    fn set_traffic_sector_sound(&mut self, name: &[u8]) -> Result<(), RuntimeError> {
        self.world.set_traffic_sector_sound(name)
    }
    fn script_find_near_actor(
        &mut self,
        source: ActorReferenceId,
        actor_type: i32,
        exclude: Option<ActorReferenceId>,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        self.world.find_near_actor(source, actor_type, exclude)
    }
    fn script_frame_local_pos(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        self.world.frame_local_position(frame)
    }
    fn script_frame_world_pos(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        self.world.frame_world_pos(frame)
    }
    fn script_is_point_in_area(
        &mut self,
        frame: FrameReferenceId,
        point: [f32; 3],
    ) -> Result<Option<bool>, RuntimeError> {
        self.world.is_point_in_area(frame, point)
    }
    fn script_active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
        self.world.active_camera()
    }
    fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
        self.world.enemy_state(actor)
    }
    fn enemy_can_see(
        &mut self,
        observer: ActorReferenceId,
        target: ActorReferenceId,
        max_dist: f32,
        fov_cos: f32,
    ) -> Result<bool, RuntimeError> {
        let collision = self.effects.game_collision().map(|c| &*c);
        self.world
            .enemy_can_see(observer, target, max_dist, fov_cos, collision)
    }
    fn script_frame_is_on(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        self.world.frame_is_on(frame)
    }
    fn script_airplane_is_destroyed(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        self.world.airplane_is_destroyed(actor)
    }
    fn script_wagon_last_node(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        self.world.wagon_last_node(actor)
    }
    fn script_car_in_water(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        self.world.car_in_water(actor)
    }
    fn script_actor_duplicate(
        &mut self,
        source: ActorReferenceId,
        plain_actor: bool,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        self.world.actor_duplicate(source, plain_actor)
    }
    fn script_human_have_box(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<i32>>, RuntimeError> {
        self.world.human_have_box(actor)
    }
    fn script_ctrl_read(&mut self, control_id: i32, pressed: bool) -> Result<f32, RuntimeError> {
        self.world.ctrl_read(control_id, pressed)
    }
    fn script_frame_is_telephone(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        self.world.frame_is_telephone(frame)
    }
    fn script_pumper_can_work(&mut self, pumper_id: u32) -> Result<i32, RuntimeError> {
        self.world.pumper_can_work(pumper_id)
    }
    fn script_car_box_count(
        &mut self,
        car: ActorReferenceId,
        group_id: i32,
    ) -> Result<Option<i32>, RuntimeError> {
        self.world.car_box_count(car, group_id)
    }
    fn script_human_act_anim_id(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        self.world.human_act_anim_id(actor)
    }
    fn script_is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
        self.world.is_valid_taxi_passenger()
    }
    fn script_sound_volume(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<Option<f32>, RuntimeError> {
        Ok(self.world.sound_volume(frame))
    }
    fn script_car_table_line(
        &mut self,
        car: ActorReferenceId,
    ) -> Result<Option<u32>, RuntimeError> {
        Ok(self.world.car_table_line(car))
    }
    fn script_enemy_hostile_state(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(self.world.enemy_hostile_state(actor))
    }
    fn random_source(&self) -> Option<crate::game_housekeeping::GameRandomSource> {
        self.effects.random_source()
    }
    fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
        self.effects.game_clock()
    }
    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        self.effects.supports_cutscene_and_dialog_effects()
    }
    fn cutscene_is_playing(&self) -> bool {
        self.effects.cutscene_is_playing()
    }
    fn particles_option(&self) -> Option<i32> {
        self.effects.particles_option()
    }
    fn effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        if matches!(
            effect,
            RuntimeEffect::RecClear
                | RuntimeEffect::RecAddActor { .. }
                | RuntimeEffect::RecLoad { .. }
                | RuntimeEffect::RecLoadFull { .. }
                | RuntimeEffect::RecUnload
                | RuntimeEffect::PlayAviIntro
                | RuntimeEffect::DialogBegin { .. }
                | RuntimeEffect::DialogEnd
                | RuntimeEffect::DialogCamSwitch { .. }
        ) && self.effects.supports_recording_session()
        {
            return self.effects.execute_recording(
                self.world.scene_object_owners()?,
                fields,
                effect,
            );
        }
        if matches!(effect, RuntimeEffect::PoliceManagerOn { .. })
            && self
                .effects
                .police_manager()
                .is_some_and(|police| !police.active())
        {
            self.effects.effect(fields, effect, published)?;
            return super::player_police::register_player(self.effects, self.world);
        }
        if let RuntimeEffect::EndOfMission {
            status: 0, text_id, ..
        } = effect
        {
            self.world.show_mission_failure(text_id)?;
        }
        if let RuntimeEffect::MissionStack(command) = effect {
            let (actors, _) = self.world.mission_actor_owners()?;
            self.effects
                .execute_mission_stack(actors, fields, command)?;
            if let super::ScriptStackCommand::PopInventory(actor) = command {
                self.refresh_weapon_model(actor, true)?;
            }
            return Ok(());
        }
        if let RuntimeEffect::InventoryWritten(actor) = effect {
            let (actors, _) = self.world.mission_actor_owners()?;
            actors
                .reset_npc_inventory_reload(actor)
                .map_err(|error| format!("inventory reload: {error:?}"))?;
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:3927-3930,3966-3968.
            // Publish the hand before the next instruction can select a gun.
            self.effects.effect(fields, effect, published)?;
            return self.refresh_weapon_model(actor, true);
        }
        if let RuntimeEffect::ChangeMission { owner } = effect {
            let (mission, entry, speed) = fields.mission_change()?;
            let (actors, arena) = self.world.mission_actor_owners()?;
            return self
                .effects
                .execute_mission_change(actors, arena, owner, mission, entry, speed);
        }
        if let RuntimeEffect::FrameSetPos { frame, pos_bits } = effect {
            return frame_effects::set_position(self.world.presentation_owners()?, frame, pos_bits);
        }
        if let RuntimeEffect::SetCompass {
            target: Some(frame),
            ..
        } = effect
        {
            crate::actor_world::live_frame_key(self.world.presentation_owners()?.arena, frame)
                .map_err(|why| format!("SETCOMPASS: {why}"))?;
        }
        if let RuntimeEffect::DetectorWaitForUse {
            actor,
            action,
            in_sector,
        } = effect
        {
            let (actors, arena) = self.world.mission_actor_owners()?;
            return self
                .effects
                .arm_detector_use(actors, arena, actor, action, in_sector);
        }
        if let RuntimeEffect::EntityAction { actor, action } = effect {
            let (world, arena) = self.world.mission_actor_owners()?;
            self.effects.execute_entity_action(
                world,
                arena,
                actor,
                fields.program_counter(),
                action,
            )?;
            if matches!(action, super::ScriptEntityAction::Fire { .. }) {
                self.refresh_weapon_model(actor, false)?;
            }
            return Ok(());
        }
        if let RuntimeEffect::SceneObject(command) = effect {
            let mut owners = self.world.scene_object_owners()?;
            owners.factory = self.actor_factory.as_deref_mut();
            let registers = super::ProgramActorRegisters(fields.actors.as_deref_mut());
            return self
                .effects
                .execute_scene_object(owners, command, Some(registers));
        }
        if let RuntimeEffect::SetCityTrafficVisible(visible) = effect {
            return self
                .effects
                .execute_traffic_visibility(self.world, visible, fields, published);
        }
        if let RuntimeEffect::UseLightCache = effect {
            return self
                .effects
                .execute_light_cache(self.world, fields, published);
        }
        if let RuntimeEffect::Presentation(command) = effect {
            return self.effects.execute_presentation(
                self.world.presentation_owners()?,
                fields,
                command,
            );
        }
        if let RuntimeEffect::Vehicle(command) = effect {
            let (world, arena) = self.world.mission_actor_owners()?;
            self.effects.execute_vehicle(world, arena, command)?;
            if let super::ScriptVehicleCommand::ForceSeat {
                human: Some(human),
                car: Some(car),
                seat,
            } = command
            {
                if world
                    .human(human)
                    .is_ok_and(|rider| rider.car() == Some(car) && rider.seat() == seat)
                {
                    self.refresh_weapon_model(human, false)?;
                }
            }
            return Ok(());
        }
        if let RuntimeEffect::RemoteRegisterWrite {
            target,
            remote_reg,
            value,
        } = effect
        {
            if self.world.set_remote_register(target, remote_reg, value)? {
                return Ok(());
            }
        }
        self.effects.effect(fields, effect, published)
    }
    fn name_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        published: Option<&NameParameter>,
    ) -> Result<(), String> {
        self.effects
            .name_parameter_effect(fields, effect, published)
    }
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        self.effects.game_act_state_changed()
    }
    fn game_collision(&mut self) -> Option<&mut crate::game_collision::GameCollision> {
        self.effects.game_collision()
    }
    fn script_test_line(
        &mut self,
        origin: [f32; 3],
        delta: [f32; 3],
    ) -> Result<Option<super::ScriptLineHit>, RuntimeError> {
        let collision = self.effects.game_collision().ok_or(RuntimeError::Domain(
            "COLL_TESTLINE collision owner unavailable",
        ))?;
        let (world, arena) = self
            .world
            .mission_actor_owners()
            .map_err(RuntimeError::Effect)?;
        super::vectors::test_line(collision, world, arena, origin, delta)
    }
    fn detector_erase_colls(&mut self, actor: ActorReferenceId) -> Result<(), LookupError> {
        self.world
            .detector_erase_colls(actor, self.effects.game_collision())
    }
    fn detector_create_colls(
        &mut self,
        actor: ActorReferenceId,
        dynamic: bool,
    ) -> Result<(), LookupError> {
        self.world
            .detector_create_colls(actor, dynamic, self.effects.game_collision())
    }
    fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
    ) -> Result<(), LookupError> {
        let game = self.effects.game_act_state_changed();
        self.world.set_actor_act_state(actor, state, game)
    }
    fn set_program_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
    ) -> Result<bool, LookupError> {
        let suspended = self.effects.suspended_session_command(actor);
        let game = self.effects.game_act_state_changed();
        if let Some(call) = suspended {
            let (actors, _) = self
                .world
                .mission_actor_owners()
                .map_err(LookupError::Backend)?;
            return actors
                .program_set_event_with_caller(actor, event_id, game, Some(call))
                .map_err(|error| LookupError::Backend(format!("{error:?}")));
        }
        self.world.set_program_event(actor, event_id, game)
    }
    fn suspended_session_command(&self, actor: ActorReferenceId) -> Option<super::SessionCommand> {
        self.effects.suspended_session_command(actor)
    }
    fn script_register_source(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<super::ScriptRegisterSource<'_>, RuntimeError> {
        let actors = self
            .world
            .script_register_actors()
            .map_err(RuntimeError::Effect)?;
        actors
            .program_register_source(actor)
            .map_err(|error| match error {
                crate::actor_world::ActorWorldError::StaleActor(id) => {
                    RuntimeError::Lookup(LookupError::StaleActor(id))
                }
                other => RuntimeError::Effect(format!("script register owner: {other:?}")),
            })
    }
    fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
        Ok(self.world)
    }
    fn lookup_message_beep(
        &mut self,
        fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        argument: i32,
    ) -> Result<(), LookupError> {
        self.world.runtime_message_beep(fields, owner, argument)
    }
}

/// Inject the actual CProgram actor, not the optional owner field of a reused
/// lookup adapter. No callbacks occur in the search suffix.
struct ProgramOwnerWorld<'a> {
    world: &'a dyn LookupWorldBackend,
    owner: &'a Option<ActorReferenceId>,
}
impl LookupWorldBackend for ProgramOwnerWorld<'_> {
    fn diagnostic_default_c_locale(&self) -> bool {
        self.world.diagnostic_default_c_locale()
    }
    fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
        Ok(*self.owner)
    }
    fn actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, LookupError> {
        self.world.actor_frame(actor)
    }
    fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        self.world.primary()
    }
    fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
        self.world.players()
    }
    fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        self.world.secondary()
    }
    fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
        self.world.frames()
    }
    fn scene(&self) -> Result<crate::frame_lookup::SceneRoots, LookupError> {
        self.world.scene()
    }
    fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
        Err(LookupError::Backend(
            "diagnostic requires live program state".into(),
        ))
    }
}

/// This is a borrowed view of the one authoritative runtime register bank.
struct Registers<'a> {
    actor_count: &'a u32,
    frame_count: &'a u32,
    actors: &'a mut Option<Box<[RuntimeReferenceSlot<ActorReferenceId>]>>,
    frames: &'a mut Option<Box<[RuntimeReferenceSlot<FrameReferenceId>]>>,
}
impl LookupRegisters for Registers<'_> {
    fn actor_register_count(&self) -> usize {
        (*self.actor_count as i32).max(0) as usize
    }
    fn frame_register_count(&self) -> usize {
        (*self.frame_count as i32).max(0) as usize
    }
    fn write_actor_register(
        &mut self,
        index: u32,
        value: Option<ActorReferenceId>,
    ) -> Result<(), LookupError> {
        let slot = self
            .actors
            .as_mut()
            .and_then(|v| v.get_mut(index as usize))
            .ok_or_else(|| LookupError::Backend("actor register backing unavailable".into()))?;
        *slot = value.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
        Ok(())
    }
    fn write_frame_register(
        &mut self,
        index: u32,
        value: Option<FrameReferenceId>,
    ) -> Result<(), LookupError> {
        let slot = self
            .frames
            .as_mut()
            .and_then(|v| v.get_mut(index as usize))
            .ok_or_else(|| LookupError::Backend("frame register backing unavailable".into()))?;
        *slot = value.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
        Ok(())
    }
}
impl<B: RuntimeBackend> Process<'_, B> {
    pub(super) fn dispatch_lookup(
        &mut self,
        state: &mut ResetState,
        actor_lookup: bool,
    ) -> Result<(), RuntimeError> {
        // The original FINDACTOR diagnostic runs before the instruction is read.
        // It may mutate the PC, actor owner, counts and register backing.
        if actor_lookup && self.owner.is_some() {
            let needs_beep = {
                let world = ProgramOwnerWorld {
                    world: self.backend.lookup_world().map_err(RuntimeError::Lookup)?,
                    owner: self.owner,
                };
                script_lookup::actor_lookup_needs_beep(&world).map_err(RuntimeError::Lookup)?
            };
            if needs_beep {
                self.backend
                    .lookup_message_beep(
                        RuntimeView {
                            source: None,
                            parameter: None,
                            flags: self.flags,
                            scheduler: state,
                            last_pc: self.last_pc,
                            elapsed: self.elapsed,
                            command_budget_bits: self.command_budget_bits,
                            actor_count: self.actor_count,
                            frame_count: self.frame_count,
                            actors: self.actors,
                            frames: self.frames,
                            float_count: self.float_count,
                            floats: self.floats,
                            gosub_stack: self.gosub_stack,
                            command_time: self.command_time,
                            event_command_time: self.event_command_time,
                            event_time: self.event_time,
                        },
                        self.owner,
                        -1,
                    )
                    .map_err(RuntimeError::Lookup)?;
            }
        }
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|i| i.parameter.as_ref())
            .and_then(|p| p.name_parameter())
            .ok_or(RuntimeError::Domain("current named parameter unavailable"))?;
        let index = parameter
            .register()
            .ok_or(RuntimeError::Domain("current named register unavailable"))?;
        if index < 0 {
            return Err(RuntimeError::Lookup(LookupError::NegativeIndex(index)));
        }
        let mut registers = Registers {
            actor_count: self.actor_count,
            frame_count: self.frame_count,
            actors: self.actors,
            frames: self.frames,
        };
        let count = if actor_lookup {
            registers.actor_register_count()
        } else {
            registers.frame_register_count()
        };
        if index as usize >= count {
            return Ok(());
        }
        let name = parameter
            .name()
            .ok_or(RuntimeError::Domain("current named string unavailable"))?;
        if name.is_empty() && (actor_lookup || self.owner.is_none()) {
            return if actor_lookup {
                registers.write_actor_register(index as u32, *self.owner)
            } else {
                registers.write_frame_register(index as u32, None)
            }
            .map_err(RuntimeError::Lookup);
        }
        let world = ProgramOwnerWorld {
            world: self.backend.lookup_world().map_err(RuntimeError::Lookup)?,
            owner: self.owner,
        };
        if actor_lookup {
            script_lookup::find_actor_after_diagnostic(&mut registers, &world, index, name)
        } else {
            script_lookup::find_frame_into(&mut registers, &world, index, name)
        }
        .map_err(RuntimeError::Lookup)
    }
}

#[cfg(test)]
#[path = "program_runtime_lookup_tests.rs"]
mod tests;
