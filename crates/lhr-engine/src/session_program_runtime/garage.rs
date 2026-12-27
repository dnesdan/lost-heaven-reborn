//! The session's script-facing G_LoadSaveClass operations. The garage and
//! steal word remain in LoadSaveProgress. The race word belongs to the same
//! profile that FREERIDE_SETUP reads.
#![forbid(unsafe_code)]

use super::script_menu::{MenuState, ScriptMenuSession};
use super::MissionLoadSession;
use crate::actor_world::ActorWorld;
use crate::car_actor::CarActorState;
use crate::car_database::{CarDatabase, IndexIntake};
use crate::game_loadsave_lifecycle::{
    enable_steal, garage_add_car_by_actor, garage_add_car_by_idx, garage_add_last_stolen,
    garage_remove_car, garage_results_diff, garage_show_results, FreerideProfile,
    GarageResultFlags, GarageResultsDiff, GarageSlot, LoadSaveCarDatabase, LoadSaveProgress,
    MAX_GARAGE_CARS,
};
use crate::human_actor::ACTOR_CAR;
use crate::model_loading::ModelArena;
use crate::original_program::{
    GarageManagerTicket, RuntimeError, ScriptGarageCommand, ScriptGarageResult,
};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

#[path = "garage_destroy.rs"]
mod destroy;
#[path = "garage_game_done.rs"]
mod done;
#[path = "garage_game_init.rs"]
mod init;
#[path = "garage_manager.rs"]
mod manager;
pub use done::GarageEndOfMission;
pub use manager::{GarageManagerCar, GarageManagerRequest};

/// Portable campaign values. A descriptor retains its slot, including holes
/// and duplicates. No mission actor or UI request travels to another world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GarageRoster {
    pub cars: [u32; MAX_GARAGE_CARS],
    pub shown_cars: [u32; MAX_GARAGE_CARS],
    pub steal_cars: u32,
    pub race_cars: u32,
    pub freeride_enabled: u32,
    pub freeride_cars: u32,
}

impl GarageRoster {
    pub fn profile(&self) -> FreerideProfile {
        FreerideProfile {
            race_cars: self.race_cars,
            freeride_enabled: self.freeride_enabled,
            freeride_cars: self.freeride_cars,
        }
    }

    pub fn set_profile(&mut self, profile: FreerideProfile) {
        self.race_cars = profile.race_cars;
        self.freeride_enabled = profile.freeride_enabled;
        self.freeride_cars = profile.freeride_cars;
    }
}

#[derive(Default)]
pub(crate) struct GarageSession {
    /// The existing garage helper's opaque GarageActor is an index into
    /// these scoped references, never a raw actor ID from a previous world.
    actors: Vec<ActorReferenceId>,
    flags: GarageResultFlags,
    init_interrupted: bool,
    end: done::GarageEnd,
    /// Menu-only (display descriptor, localized variant text ID) in row order.
    end_names: Vec<(u32, u32)>,
    protected: Option<ActorReferenceId>,
    arrival: Option<GarageRoster>,
    /// Profile adoption can follow the import. Hand over the unlock
    /// words once, before the next scene dispatches its first program.
    pub(super) incoming_profile: Option<FreerideProfile>,
}

impl GarageSession {
    fn bind(&mut self, car: ActorReferenceId) -> Result<u32, String> {
        let actors = &mut self.actors;
        let index = actors
            .iter()
            .position(|&id| id == car)
            .unwrap_or(actors.len());
        let handle = u32::try_from(index).map_err(|_| "garage actor table exhausted")?;
        if index == actors.len() {
            actors
                .try_reserve(1)
                .map_err(|_| "garage actor table unavailable")?;
            actors.push(car);
        }
        Ok(handle)
    }

    fn actor(&self, handle: u32) -> Result<ActorReferenceId, RuntimeError> {
        self.actors
            .get(handle as usize)
            .copied()
            .ok_or(RuntimeError::Domain("garage actor binding unavailable"))
    }
}

impl MissionLoadSession {
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:6818-6829 and
    /// game/ui/g_loadsave.cpp:3670-3673. Only a player-initiated entry
    /// records the vehicle. Keep the handle local to this garage session.
    pub(crate) fn remember_entered_car(&mut self, car: ActorReferenceId) -> Result<(), String> {
        self.load_save_progress.last_stolen = Some(self.garage_session.bind(car)?);
        Ok(())
    }

    pub fn garage_roster(&self) -> GarageRoster {
        let progress = &self.load_save_progress;
        let profile = self
            .freeride_profile
            .or(self.garage_session.incoming_profile);
        GarageRoster {
            cars: progress.garage.slots.map(|slot| slot.car),
            shown_cars: progress.garage.shown_cars,
            steal_cars: progress.steal_cars,
            race_cars: profile.map_or(0, |p| p.race_cars),
            freeride_enabled: profile.map_or(0, |p| p.freeride_enabled),
            freeride_cars: profile.map_or(0, |p| p.freeride_cars),
        }
    }

    /// The host calls this before starting the destination scene. A second
    /// staging request cannot silently replace the first transfer.
    pub fn stage_garage_roster(&mut self, roster: GarageRoster) -> Result<(), String> {
        self.open_terminal_guard()?;
        if self.entered || self.game_init_programs.entered {
            return Err("garage transfer requires a fresh session".into());
        }
        if self.garage_session.arrival.is_some() {
            return Err("a garage transfer is already staged".into());
        }
        self.garage_session.arrival = Some(roster);
        Ok(())
    }

    /// Host boundary immediately after SaveGameNewGame. The next fresh
    /// campaign still executes the ordinary clear when no transfer exists.
    pub(super) fn apply_staged_garage_roster(&mut self) -> Result<(), String> {
        if let Some(roster) = self.garage_session.arrival.take() {
            self.restore_garage_roster(roster);
            // GarageGameInit keeps already bound cars. Rebind only the one
            // created locally by attach_incoming_actors, even for equal IDs.
            // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2987-3015.
            if let Some((index, car, actor)) = self
                .incoming_change
                .as_ref()
                .and_then(|arrival| arrival.garage_binding())
            {
                self.bind_incoming_garage_car(index, car, actor)?;
            }
        } else {
            self.garage_session = GarageSession::default();
        }
        Ok(())
    }

    pub(super) fn bind_incoming_garage_car(
        &mut self,
        index: usize,
        car: u32,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing incoming car world")?
            .content
            .actors
            .world;
        world
            .car(actor)
            .map_err(|e| format!("incoming garage actor: {e:?}"))?;
        let slot = self
            .load_save_progress
            .garage
            .slots
            .get_mut(index)
            .filter(|slot| slot.car == car && slot.actor.is_none())
            .ok_or("incoming car does not match the transferred garage slot")?;
        slot.actor = Some(self.garage_session.bind(actor)?);
        Ok(())
    }

    pub fn restore_garage_roster(&mut self, roster: GarageRoster) {
        self.garage_session = GarageSession::default();
        let progress = &mut self.load_save_progress;
        progress.garage.slots = roster.cars.map(|car| GarageSlot { car, actor: None });
        progress.garage.shown_cars = roster.shown_cars;
        progress.steal_cars = roster.steal_cars;
        progress.last_stolen = None;
        let incoming = roster.profile();
        if let Some(profile) = &mut self.freeride_profile {
            *profile = incoming;
        } else {
            self.garage_session.incoming_profile = Some(incoming);
        }
    }

    pub fn garage_result_flags(&self) -> GarageResultFlags {
        self.garage_session.flags
    }

    /// Query at mission end, after the host has assembled the final roster.
    /// An empty diff still needs finish_garage_summary to sync slot order.
    pub fn garage_summary(&self) -> Option<GarageResultsDiff> {
        self.garage_summary_available()
            .then(|| garage_results_diff(&self.load_save_progress.garage))
    }

    /// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3659-3666. Commit only
    /// after the summary menu returns (or its diff did not need a menu).
    pub fn finish_garage_summary(&mut self) {
        if self.garage_summary_available() {
            let garage = &mut self.load_save_progress.garage;
            garage.shown_cars = garage.slots.map(|slot| slot.car);
            self.clear_garage_result_flags();
        }
    }

    pub fn garage_manager_request(&self) -> Option<&GarageManagerRequest> {
        match &self.script_menu.state {
            MenuState::Garage(request) => Some(request),
            _ => None,
        }
    }

    pub fn garage_slot_actor(&self, slot: usize) -> Option<ActorReferenceId> {
        let handle = self.load_save_progress.garage.slots.get(slot)?.actor?;
        let actor = *self.garage_session.actors.get(handle as usize)?;
        let world = &self.loader.as_ref()?.content.actors.world;
        (world.actor_type_word(actor).ok()? == ACTOR_CAR).then_some(actor)
    }
}

/// One short borrow of the actual campaign owners for a script pass.
pub(crate) struct GarageOwners<'a> {
    pub(crate) lists: &'a mut crate::game_actor_lists::GameActorLists,
    pub(crate) profile: Option<&'a mut FreerideProfile>,
    pub(crate) progress: &'a mut LoadSaveProgress,
    pub(crate) database: &'a CarDatabase,
    pub(crate) session: &'a mut GarageSession,
    pub(crate) menus: &'a mut ScriptMenuSession,
}

macro_rules! borrow_garage {
    ($session:ident) => {
        $crate::mission_load_session::garage::GarageOwners {
            lists: &mut $session.actor_lists,
            profile: $session.freeride_profile.as_mut(),
            progress: &mut $session.load_save_progress,
            database: &$session.car_database,
            session: &mut $session.garage_session,
            menus: &mut $session.script_menu,
        }
    };
}
pub(super) use borrow_garage;

impl GarageOwners<'_> {
    pub(crate) fn reborrow(&mut self) -> GarageOwners<'_> {
        GarageOwners {
            lists: &mut *self.lists,
            profile: self.profile.as_deref_mut(),
            progress: self.progress,
            database: self.database,
            session: self.session,
            menus: self.menus,
        }
    }

    pub(crate) fn execute(
        &mut self,
        world: &ActorWorld,
        arena: &mut ModelArena,
        scene: FrameReferenceId,
        command: ScriptGarageCommand,
    ) -> Result<ScriptGarageResult, RuntimeError> {
        use ScriptGarageCommand::*;
        match command {
            // G_LoadSaveClass::FreerideEnable overwrites the level, including
            // lower values. mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3907-3910.
            SetFreeride(level) => {
                self.profile
                    .as_deref_mut()
                    .ok_or(RuntimeError::Domain("Freeride profile unavailable"))?
                    .freeride_enabled = level;
            }
            EnableSteal(letter) => enable_steal(&mut self.progress.steal_cars, letter),
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8385-8388.
            FreerideEnableCar(letter) => {
                self.profile
                    .as_deref_mut()
                    .ok_or(RuntimeError::Domain("Freeride profile unavailable"))?
                    .freeride_cars |= crate::game_loadsave_lifecycle::car_permission_bit(letter);
            }
            AddLastStolen => garage_add_last_stolen(&mut self.session.flags),
            ShowResults => garage_show_results(&mut self.session.flags),
            Manager { ticket, owner, pc } => {
                return self.manager(world, arena, scene, ticket, owner, pc);
            }
            AddByIndex {
                index,
                color,
                level,
            } => {
                self.require_database()?;
                let profile = self
                    .profile
                    .as_deref_mut()
                    .ok_or(RuntimeError::Domain("garage race profile unavailable"))?;
                garage_add_car_by_idx(
                    &mut self.progress.garage,
                    &mut profile.race_cars,
                    self.database,
                    index,
                    color,
                    level,
                );
            }
            CanSteal {
                actor,
                destination_in_range,
            } => {
                // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3694-3697. The
                // database's row zero also handles a missing model match.
                if world.actor_type_word(actor).map_err(actor_error)? != ACTOR_CAR
                    || !destination_in_range
                {
                    return Ok(ScriptGarageResult::CanSteal(None));
                }
                let car = world.car(actor).map_err(actor_error)?;
                let model = car
                    .model_name()
                    .ok_or(RuntimeError::Domain("garage car model unavailable"))?;
                let allowed = can_steal_model(self.database, self.progress, model)?;
                return Ok(ScriptGarageResult::CanSteal(Some(allowed)));
            }
            ProtectCar(actor) => {
                // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3676-3679.
                if world.actor_type_word(actor).map_err(actor_error)? == ACTOR_CAR {
                    self.session.protected = Some(actor);
                }
            }
            AddCar(actor) | RemoveCar(actor) => {
                if world.actor_type_word(actor).map_err(actor_error)? != ACTOR_CAR {
                    return Ok(ScriptGarageResult::Complete);
                }
                let car = world.car(actor).map_err(actor_error)?;
                let model = car
                    .model_name()
                    .ok_or(RuntimeError::Domain("garage car model unavailable"))?;
                let model = std::str::from_utf8(model)
                    .map_err(|_| RuntimeError::Domain("unsupported garage car model encoding"))?;
                let level = live_car::actual_level(car)?;
                self.require_database()?;
                if matches!(command, RemoveCar(_)) {
                    garage_remove_car(&mut self.progress.garage, self.database, model, level);
                } else {
                    let color = live_car::color(car)?;
                    let profile = self
                        .profile
                        .as_deref_mut()
                        .ok_or(RuntimeError::Domain("garage race profile unavailable"))?;
                    let actors = &mut self.session.actors;
                    let handle = actors
                        .iter()
                        .position(|&id| id == actor)
                        .unwrap_or(actors.len());
                    let handle = u32::try_from(handle)
                        .map_err(|_| RuntimeError::Domain("garage actor table exhausted"))?;
                    garage_add_car_by_actor(
                        &mut self.progress.garage,
                        &mut profile.race_cars,
                        self.database,
                        Some(handle),
                        model,
                        level as u32,
                        color,
                    );
                    if handle as usize == actors.len()
                        && self
                            .progress
                            .garage
                            .slots
                            .iter()
                            .any(|slot| slot.actor == Some(handle))
                    {
                        actors.push(actor);
                    }
                }
            }
        }
        Ok(ScriptGarageResult::Complete)
    }

    fn require_database(&self) -> Result<(), RuntimeError> {
        if self.database.intake() != IndexIntake::Complete {
            return Err(RuntimeError::Domain("garage car database unavailable"));
        }
        Ok(())
    }
}

/// Shared by GARAGE_CANSTEAL and the front-door interaction. A cheat only
/// affects the latter. mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2308-2318,3693-3697.
pub(crate) fn can_steal_model(
    database: &CarDatabase,
    progress: &LoadSaveProgress,
    model: &[u8],
) -> Result<bool, RuntimeError> {
    if database.intake() != IndexIntake::Complete {
        return Err(RuntimeError::Domain("garage car database unavailable"));
    }
    let row = database.get_car(database.get_idx_by_model(model));
    Ok(progress.steal_cars & row.steal_mask != 0)
}

fn actor_error(error: crate::actor_world::ActorWorldError) -> RuntimeError {
    RuntimeError::Effect(format!("garage actor: {error:?}"))
}

// Bind the existing garage helpers to the session's actual c-index.def.
// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2158-2165,2296-2318,2914-2970.
impl LoadSaveCarDatabase for CarDatabase {
    fn race_cars_of(&self, index: u32) -> u32 {
        self.get_car(index).race_cars
    }
    fn id_by_params(&self, car: u32, level: u32, color: u32) -> u32 {
        self.get_id_by_params(car, level, color)
    }
    fn id_by_actor_car(&self, model: &str, level: u32, color: u32) -> u32 {
        self.get_id_by_model(model.as_bytes(), level, color)
    }
    fn index_by_model(&self, model: &str) -> u32 {
        self.get_idx_by_model(model.as_bytes())
    }
}

/// Narrow adapter for the established C_Vehicle storage. Read only the
/// known live words for this instruction. GetModelName already has its
/// typed accessor on CarActorState.
mod live_car {
    use super::{CarActorState, RuntimeError};

    // mafia-re 2a0d9f5 game/vehicles/C_car.h:743-745,888-890.
    // IsPoliceModel reads C_car + 0x20b2 (GAME 0x60c95b, 0x60cb77, 0x60cc8b).
    pub(super) fn police_model(car: &CarActorState) -> Result<bool, RuntimeError> {
        let bytes = car
            .known_vehicle_range(0x2042, 1)
            .ok_or(RuntimeError::Domain("garage police model flag unavailable"))?;
        Ok(bytes[0] != 0)
    }

    // mafia-re 2a0d9f5 game/vehicles/C_car.h:659,806 and
    // game/vehicles/C_car.cpp:921-924, game/vehicles/C_car.h:843.
    // C_Vehicle begins at car + 0x70 in the PC storage adapter.
    pub(super) fn color(car: &CarActorState) -> Result<u32, RuntimeError> {
        let bytes = car
            .known_vehicle_range(0x20ac, 4)
            .ok_or(RuntimeError::Domain("garage car color unavailable"))?;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    }

    pub(super) fn actual_level(car: &CarActorState) -> Result<i32, RuntimeError> {
        let bytes = car
            .known_vehicle_range(0x213c, 4)
            .ok_or(RuntimeError::Domain("garage car level unavailable"))?;
        Ok(i32::from_le_bytes(bytes.try_into().unwrap()))
    }
}
