//! Mission bindings for C_program's placement, door, world item and physics commands.
//! Borrow the actor, frame, collision, use and sound owners synchronously.
#![forbid(unsafe_code)]

use super::game_tick::script_actions::ActionOwners;
use super::game_tick::script_vehicle::ScriptVehicleOwners;
use super::mission_script_tick::presentation::{self, PresentationOwners};
use super::MissionLoadSession;
use crate::actor_world::{ActorWorld, DoorMotionHost, ACTSTATE_ACTIVE};
use crate::door_actor::{DoorMotionState, ACTOR_DOOR, DOORF_IN_GAMEINIT};
use crate::game_housekeeping::GameInlineState;
use crate::mission_options::{MissionOptions, OPTION_MEDIUM};
use crate::model_loading::ModelArena;
use crate::original_program::{ScriptObjectCommand, ScriptObjectWorld};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

#[path = "session_script_objects/boxes.rs"]
mod boxes;
#[path = "session_script_objects/frame_switch.rs"]
mod frame_switch;
#[path = "session_script_objects/physics.rs"]
mod physics;
pub(super) use physics::TemporaryPhysics;
#[path = "session_script_objects/placement.rs"]
mod placement;
#[path = "session_script_objects/world_items.rs"]
mod world_items;
pub(super) use world_items::WorldItems;

pub(super) struct ObjectOwners<'a> {
    pub(super) initialized: bool,
    pub(super) options: &'a MissionOptions,
    pub(super) physics: &'a mut TemporaryPhysics,
    pub(super) game_lists: &'a mut crate::game_housekeeping::GameInitLists,
    pub(super) projectors: &'a [crate::game_track_resources::TrackProjectorSlot],
    pub(super) world_items: &'a mut WorldItems,
    pub(super) definitions: &'a crate::game_definition_tables::GameDefinitionTables,
    pub(super) car_database: &'a crate::car_database::CarDatabase,
    pub(super) traffic_flags: &'a mut crate::traffic_generator::TrafficGameFlags,
}

macro_rules! borrow_objects {
    ($session:ident) => {
        $crate::mission_load_session::script_objects::ObjectOwners {
            initialized: $session.game_initialized,
            options: &$session.mission_options,
            physics: &mut $session.script_physics,
            game_lists: &mut $session.game_lists,
            projectors: &$session.track_resources.track_projectors,
            world_items: &mut $session.world_items,
            definitions: &$session.definition_tables,
            car_database: &$session.car_database,
            traffic_flags: &mut $session.traffic_flags,
        }
    };
}
pub(super) use borrow_objects;

struct LiveDoor<'a, 'b> {
    arena: &'a mut ModelArena,
    scene: SceneKey,
    game: &'a mut GameInlineState,
    presentation: &'a mut PresentationOwners<'b>,
    sounds_enabled: bool,
}

impl DoorMotionHost for LiveDoor<'_, '_> {
    fn scene(&mut self) -> (&mut ModelArena, SceneKey) {
        (self.arena, self.scene)
    }

    fn act_state_changed(&mut self) -> &mut bool {
        self.game.act_state_changed_mut()
    }

    fn sound(
        &mut self,
        frame: Option<FrameReferenceId>,
        name: &[u8],
        lock_time: Option<&mut u32>,
    ) -> Result<(), String> {
        if !self.sounds_enabled {
            return Ok(());
        }
        // mafia-re 2a0d9f5 game/actors/C_door.cpp:115-122. Unsigned time
        // subtraction also covers crossing the 32-bit game clock boundary.
        if let Some(last) = lock_time {
            let now = self.game.get_game_time() as u32;
            if now.wrapping_sub(*last) <= 1000 {
                return Ok(());
            }
            *last = now;
        }
        self.presentation
            .play_door_sound(self.arena, self.scene, self.game, frame, name)
    }
}

fn scene_key(arena: &ModelArena, reference: FrameReferenceId) -> Result<SceneKey, String> {
    MissionLoadSession::resolve_scene_reference(arena, &Some(reference))
        .map_err(|error| format!("script object scene: {error:?}"))?
        .ok_or_else(|| "script object scene unavailable".into())
}

fn door_request(
    world: &mut ActorWorld,
    host: &mut LiveDoor<'_, '_>,
    door: ActorReferenceId,
    open: bool,
    user: Option<ActorReferenceId>,
) -> Result<(), String> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3632-3644. An in-flight
    // leaf cannot be reversed. Test its state before following the master.
    let leaf = world
        .door(door)
        .map_err(|error| format!("DOOR_OPEN: {error:?}"))?;
    let next = match (leaf.motion_state(), open) {
        (Some(DoorMotionState::Closed), true) => DoorMotionState::Opening,
        (Some(DoorMotionState::Open), false) => DoorMotionState::Closing,
        _ => return Ok(()),
    };
    world.door_set_state_with(host, door, next, user, true)
}

impl ObjectOwners<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute(
        &mut self,
        object: ScriptObjectWorld<'_>,
        game: &mut GameInlineState,
        vehicles: &mut ScriptVehicleOwners<'_>,
        actions: &mut ActionOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        indicators: Option<&mut crate::indicators::IndicatorsState>,
        police: &mut crate::police_state::PoliceGameInitState,
        command: ScriptObjectCommand,
        registers: Option<crate::original_program::ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        use ScriptObjectCommand::*;
        if let ActorPlacement {
            actor,
            operation: crate::original_program::ScriptActorPlacement::SetPlacement(target),
        } = command
        {
            if let Some(exit) = placement::car_exit(object.view.actors, actor, target)? {
                return self.place_from_car(
                    object,
                    game,
                    vehicles,
                    actions,
                    presentation,
                    indicators,
                    police,
                    exit,
                );
            }
        }
        if let HandModel {
            human,
            frame,
            action,
        } = command
        {
            return self.hand_model(object, vehicles, presentation, game, human, frame, action);
        }
        if let DropInventoryItems { human, first } = command {
            return self.drop_inventory_items(
                object,
                vehicles,
                presentation,
                game,
                indicators,
                human,
                first,
            );
        }
        let view = object.view;
        let target = match command {
            ChangeWeaponModel { human, force } => {
                return self.sync_human_weapon_model(view, presentation, game, human, force);
            }
            ActorPlacement { actor, operation } => {
                let shadows = super::car_game_init::PlacedCarShadows {
                    driver: presentation.driver,
                    resources: presentation.resources,
                    lists: self.game_lists,
                    database: self.car_database,
                };
                return placement::apply(view, vehicles, game, shadows, actor, operation);
            }
            CalmCar { car } => return vehicles.calm_car(view, game, car),
            EntityBlock { block } => {
                return super::EntityBlockWorld {
                    actors: view.actors,
                    recording: None,
                    lists: object.lists.ok_or("EntityBlock actor lists unavailable")?,
                    game_lists: self.game_lists,
                    scene: Some(view.scene),
                    driver: presentation.driver,
                    resources: presentation.resources,
                    initialized: self.initialized,
                    collision: vehicles.collision,
                }
                .script(view.arena, block);
            }
            DoorOpen { door, .. } | DoorEnableUse { door, .. } | DoorSetOpenPose { door, .. } => {
                door
            }
            CreateWeaponFromFrame {
                frame,
                item_id,
                loaded,
                spare,
            } => {
                return self.create_weapon_from_frame(
                    view,
                    vehicles.using_objects,
                    presentation,
                    frame,
                    item_id,
                    loaded,
                    spare,
                );
            }
            HandModel { .. } | DropInventoryItems { .. } => unreachable!("dispatched above"),
            CreatePhysicalObject {
                frame,
                impulse,
                vertical_speed_bits,
                weight_bits,
            } => {
                let factory = object
                    .factory
                    .ok_or("CREATE_PHYSICALOBJECT actor factory unavailable")?;
                let lists = object
                    .lists
                    .ok_or("CREATE_PHYSICALOBJECT actor lists unavailable")?;
                let scene = scene_key(view.arena, view.scene)?;
                return self
                    .create_physical_object(
                        view.actors,
                        view.arena,
                        scene,
                        factory,
                        lists,
                        game,
                        vehicles.collision,
                        presentation,
                        frame,
                        impulse,
                        f32::from_bits(vertical_speed_bits),
                        f32::from_bits(weight_bits),
                        registers,
                    )
                    .map(|_| ());
            }
        };
        // Wrong types skip the native arm. A stale actor is a binding error.
        if view
            .actors
            .actor_type_word(target)
            .map_err(|e| format!("door actor: {e:?}"))?
            != ACTOR_DOOR
        {
            return Ok(());
        }
        match command {
            ActorPlacement { .. } | CalmCar { .. } | EntityBlock { .. } => {
                unreachable!("dispatched above")
            }
            DoorOpen { door, open, user } => {
                let scene = scene_key(view.arena, view.scene)?;
                let mut host = LiveDoor {
                    arena: view.arena,
                    scene,
                    game,
                    presentation,
                    sounds_enabled: self.initialized
                        && self.options.get_game_sounds() >= OPTION_MEDIUM,
                };
                door_request(view.actors, &mut host, door, open, user)
            }
            DoorEnableUse { door, enabled } => {
                view.actors
                    .door_enable_using(door, enabled, vehicles.using_objects)
            }
            DoorSetOpenPose { door, percent_bits } => view.actors.door_set_open_pose(
                view.arena,
                vehicles.collision,
                door,
                f32::from_bits(percent_bits),
            ),
            CreatePhysicalObject { .. }
            | ChangeWeaponModel { .. }
            | HandModel { .. }
            | CreateWeaponFromFrame { .. }
            | DropInventoryItems { .. } => {
                unreachable!("dispatched above")
            }
        }
    }
}

impl MissionLoadSession {
    /// Host pass within the session's PC24 scope. Keep script-driven and
    /// player-driven initialized leaves on the same actor-owned angle.
    pub(super) fn tick_mission_objects(&mut self, dt_ms: u32) -> Result<(), String> {
        let Some(loader) = &mut self.loader else {
            return Ok(());
        };
        let world = &mut loader.content.actors.world;
        // The script harness can run without C_game's actor lists. The
        // authoritative active state is the actor word in both entry paths.
        for actor in world.moving_doors() {
            world.tick_door_motion(
                &mut self.arena,
                &mut self.collision,
                actor,
                dt_ms,
                self.game_inline.act_state_changed_mut(),
            )?;
        }
        self.tick_script_physics(dt_ms)
    }

    /// The host still selects a nearby use target. Once GameInit has bound
    /// the door, both user input and scripts use SetState and the same AI.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:6729-6741.
    pub(super) fn use_initialized_door(
        &mut self,
        door: ActorReferenceId,
        user: Option<ActorReferenceId>,
    ) -> Result<bool, String> {
        let scene = self
            .scene()
            .map_err(|e| format!("door scene: {e:?}"))?
            .ok_or("door scene unavailable")?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("door actor world unavailable")?
            .content
            .actors
            .world;
        let leaf = world.door(door).map_err(|e| format!("door: {e:?}"))?;
        if leaf.flags & DOORF_IN_GAMEINIT == 0 {
            return Ok(false);
        }
        let open = match leaf.motion_state() {
            Some(DoorMotionState::Closed) => true,
            Some(DoorMotionState::Open) => false,
            _ => return Ok(true),
        };
        if open && leaf.is_locked() && (user.is_none() || user == self.game_inline.get_player()) {
            self.gameplay_tick
                .combat
                .set_toast("Dveře jsou zamčené", 2000);
        }
        let mut presentation = presentation::borrow_presentation!(self);
        let mut host = LiveDoor {
            arena: &mut self.arena,
            scene,
            game: &mut self.game_inline,
            presentation: &mut presentation,
            sounds_enabled: self.game_initialized
                && self.mission_options.get_game_sounds() >= OPTION_MEDIUM,
        };
        door_request(world, &mut host, door, open, user)?;
        Ok(true)
    }
}
