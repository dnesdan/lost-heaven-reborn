//! Live GarageGameDone (GAME RVA 0x20c640). The PC blocks inside its menu.
//! Preserve the candidate list across the window host's input events so a
//! repeated tick cannot collect the same actors or undo a discard.
//! mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3115-3428, checked against the
//! original PC instructions at 0x60c640..0x60d47f.
#![forbid(unsafe_code)]

use super::manager::{frame_error, frame_key, GarageArea};
use super::{
    actor_error, borrow_garage, live_car, ActorReferenceId, ActorWorld, CarDatabase,
    FrameReferenceId, FreerideProfile, GarageManagerCar, GarageOwners, GarageSlot, MenuState,
    MissionLoadSession, ModelArena, RuntimeError, ACTOR_CAR, MAX_GARAGE_CARS,
};
use crate::car_database::{CAR_INDEX_MASK, CAR_LEVEL_MASK};
use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
use crate::load_save_ui::{
    CAR_RACING_BUGATTI, CAR_TRUCK, CAR_TRUCK_COVERED, CAR_TRUCK_FLATBED, GARAGE_ROOM,
};
use crate::mission_load_session::{
    game_tick::{script_actions::borrow_actions, script_vehicle::borrow_vehicles},
    mission_script_tick::presentation,
    script_objects,
};
use crate::native_precision::{current_precision, Pc24PrecisionState};
use crate::original_program::{
    ScriptActorPlacement, ScriptObjectCommand, ScriptObjectWorld, ScriptPresentationWorld,
};

#[derive(Default)]
pub(super) enum GarageEnd {
    #[default]
    Playing,
    /// Set before the first unlock or actor callback. On error the caller
    /// must dispose of the scene without replaying partial effects.
    Interrupted,
    Choosing(GarageEndOfMission),
    Published,
}

/// The remaining choices in GM_GarageEndOfMission. A slot identifies an
/// existing entry. Equal descriptors alone never identify the same car.
pub struct GarageEndOfMission {
    pub cars: Vec<GarageManagerCar>,
    pub carried: Option<ActorReferenceId>,
    limit: usize,
    discarded: [bool; MAX_GARAGE_CARS],
}

impl GarageEndOfMission {
    pub fn protected(&self, car: &GarageManagerCar) -> bool {
        car.actor.is_some() && car.actor == self.carried
    }

    fn contains(&self, actor: ActorReferenceId) -> bool {
        self.cars.iter().any(|item| item.actor == Some(actor))
    }

    fn keep(
        &mut self,
        slot: Option<usize>,
        actor: Option<ActorReferenceId>,
        car: u32,
        database: &CarDatabase,
        profile: Option<&mut FreerideProfile>,
    ) -> Result<(), RuntimeError> {
        self.cars.push(GarageManagerCar {
            actor,
            slot,
            car: car & !CAR_LEVEL_MASK,
        });
        // RaceCarsEnable precedes the discard menu. A stored descriptor
        // without a live car does not grant another unlock.
        if actor.is_some() {
            let bits = database.get_car(car & CAR_INDEX_MASK).race_cars;
            profile
                .ok_or(RuntimeError::Domain("garage race profile unavailable"))?
                .race_cars |= bits;
        }
        Ok(())
    }
}

fn truck(car: u32) -> bool {
    matches!(
        car & CAR_INDEX_MASK,
        CAR_TRUCK_FLATBED | CAR_TRUCK_COVERED | CAR_TRUCK
    )
}

// IsCarUsable(1) checks the powertrain, driver and detached wheels without
// the road-contact checks. mafia-re 2a0d9f5 game/vehicles/C_car.cpp:4133-4153.
fn usable(world: &mut ActorWorld, actor: ActorReferenceId) -> Result<bool, RuntimeError> {
    let dead = world.state(actor).map_err(actor_error)?.get_dead();
    let (car, services) = world.car_and_services_mut(actor).map_err(actor_error)?;
    car.script_car_order_usable(services, || dead)
        .map_err(RuntimeError::Effect)
}

impl GarageOwners<'_> {
    fn collect_end_cars(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        scene: FrameReferenceId,
        carried: Option<ActorReferenceId>,
    ) -> Result<GarageEndOfMission, RuntimeError> {
        // Unlike CarManager, missing markers leave a zero-sized box at the
        // origin. GetPos uses the actor, even if its model moved this tick.
        let area = GarageArea::lookup(arena, scene)?.unwrap_or_default();
        let mut end = GarageEndOfMission {
            cars: Vec::new(),
            carried,
            limit: GARAGE_ROOM - usize::from(self.session.flags.show_results),
            discarded: [false; MAX_GARAGE_CARS],
        };
        for (index, slot) in self.progress.garage.slots.iter().enumerate() {
            let actor = match slot.actor {
                Some(handle) => {
                    let actor = self.session.actor(handle)?;
                    if Some(actor) != carried && !usable(world, actor)? {
                        continue;
                    }
                    self.require_database()?;
                    Some(actor)
                }
                None if slot.car != 0 => None,
                None => continue,
            };
            end.keep(
                Some(index),
                actor,
                slot.car,
                self.database,
                self.profile.as_deref_mut(),
            )?;
        }

        for &actor in self
            .lists
            .active_actors()
            .iter()
            .chain(self.lists.inactive_actors())
        {
            let state = world.state(actor).map_err(actor_error)?;
            if state.actor_type() != ACTOR_CAR || area.excludes(state.pos()) {
                continue;
            }
            let frame = frame_key(
                arena,
                state
                    .frame
                    .ok_or(RuntimeError::Domain("garage mission car has no frame"))?,
            )?;
            if !arena.graph.frame_is_on(frame).map_err(frame_error)?
                || live_car::police_model(world.car(actor).map_err(actor_error)?)?
            {
                continue;
            }
            let name = arena.frame_name_or_empty(frame).map_err(frame_error)?;
            if name.windows(b"nesahat".len()).any(|s| s == b"nesahat")
                || !usable(world, actor)?
                || end.contains(actor)
            {
                continue;
            }
            let car = self.actor_descriptor(world, arena, actor)?;
            if !truck(car) {
                end.keep(
                    None,
                    Some(actor),
                    car,
                    self.database,
                    self.profile.as_deref_mut(),
                )?;
            }
        }

        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3245-3267. The last
        // stolen car has no location, visibility, name or list requirement.
        if self.session.flags.show_results || self.session.flags.add_last_stolen {
            if let Some(handle) = self.progress.last_stolen {
                let actor = self.session.actor(handle)?;
                if !live_car::police_model(world.car(actor).map_err(actor_error)?)?
                    && usable(world, actor)?
                {
                    let car = self.actor_descriptor(world, arena, actor)?;
                    if !truck(car)
                        && car & CAR_INDEX_MASK != CAR_RACING_BUGATTI
                        && !end.contains(actor)
                    {
                        end.keep(
                            None,
                            Some(actor),
                            car,
                            self.database,
                            self.profile.as_deref_mut(),
                        )?;
                    }
                }
            }
        }
        Ok(end)
    }
}

impl MissionLoadSession {
    pub(in crate::mission_load_session) fn update_mission_garage(&mut self) -> Result<(), String> {
        if !self.game_inline.mission_passed()
            || self.gameplay_tick.combat.game_over
            || self.gameplay_tick.championship.active
        {
            return Ok(());
        }
        self.garage_game_done(true)
    }

    /// The failure dialog is still part of the old game. Only run Done
    /// when it closes, before host release repairs the vehicles. A retry
    /// stages the original arrival, never this outgoing session's roster.
    pub(in crate::mission_load_session) fn finish_failed_mission_garage(
        &mut self,
    ) -> Result<(), String> {
        if self.game_initialized
            && self.game_inline.mission_end() != 0
            && !self.game_inline.mission_passed()
        {
            self.garage_game_done(false)?;
        }
        Ok(())
    }

    pub(super) fn with_garage_precision(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if current_precision().is_some() {
            run(self)
        } else {
            Pc24PrecisionState::run_owner(self, |s| &mut s.precision, run)
        }
    }

    fn garage_game_done(&mut self, passed: bool) -> Result<(), String> {
        match self.garage_session.end {
            GarageEnd::Playing => {}
            GarageEnd::Interrupted => return Err("interrupted GarageGameDone".into()),
            GarageEnd::Choosing(_) | GarageEnd::Published => return Ok(()),
        }
        if passed && self.pending_mission_change().is_none() && !self.campaign_finished() {
            return Ok(());
        }
        self.garage_session.end = GarageEnd::Interrupted;
        self.with_garage_precision(|s| {
            let carried = if passed {
                s.outgoing_garage_actor()
            } else {
                None
            };
            let scene = s.scene.ok_or("GarageGameDone needs a scene")?;
            let world = &mut s
                .loader
                .as_mut()
                .ok_or("GarageGameDone needs a world")?
                .content
                .actors
                .world;
            let carried = match carried {
                Some(id)
                    if world
                        .actor_type_word(id)
                        .map_err(|e| format!("outgoing car: {e:?}"))?
                        == ACTOR_CAR =>
                {
                    Some(id)
                }
                _ => None,
            };
            let end = borrow_garage!(s)
                .collect_end_cars(world, &mut s.arena, scene, carried)
                .map_err(|e| format!("GarageGameDone: {e:?}"))?;
            s.resolve_garage_choices(end, passed)
        })
    }

    fn resolve_garage_choices(
        &mut self,
        end: GarageEndOfMission,
        passed: bool,
    ) -> Result<(), String> {
        if passed && end.cars.len() > end.limit {
            self.prepare_garage_names(end.cars.iter().map(|item| (item.car, item.actor)))?;
            self.garage_session.end = GarageEnd::Choosing(end);
            return Ok(());
        }
        self.publish_garage(end, passed)
    }

    // Both menus resolve the color while details are loaded and release
    // that table before waiting for input. A zero descriptor can still
    // have a model name in the discard menu. It stays zero in the roster.
    // mafia-re 2a0d9f5 game/ui/g_m_func.cpp:2287-2334,2464-2503.
    fn prepare_garage_names(
        &mut self,
        cars: impl Iterator<Item = (u32, Option<ActorReferenceId>)>,
    ) -> Result<(), String> {
        let installation = &self.installation;
        self.car_database
            .load_details(|path| {
                installation
                    .read_optional_original_path(path)
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| format!("garage car details: {error:?}"))?;
        let names = cars
            .map(|(car, actor)| {
                let display = match (car, actor) {
                    (0, Some(id)) => {
                        let world = &self
                            .loader
                            .as_ref()
                            .ok_or("garage world unavailable")?
                            .content
                            .actors
                            .world;
                        let car = world
                            .car(id)
                            .map_err(|e| format!("garage display car: {e:?}"))?;
                        let model = car.model_name().ok_or("garage display model unavailable")?;
                        self.car_database.get_idx_by_model(model)
                    }
                    _ => car,
                };
                Ok((display, self.car_database.get_car_second_name(display, 0)))
            })
            .collect::<Result<Vec<_>, String>>();
        self.car_database.unload_details();
        self.garage_session.end_names = names?;
        Ok(())
    }

    /// Display descriptor and variant text ID of a discard or summary row.
    pub fn garage_end_name(&self, row: usize) -> Option<(u32, u32)> {
        match self.garage_session.end {
            GarageEnd::Choosing(_) | GarageEnd::Published => {
                self.garage_session.end_names.get(row).copied()
            }
            _ => None,
        }
    }

    pub fn garage_end_request(&self) -> Option<&GarageEndOfMission> {
        match &self.garage_session.end {
            GarageEnd::Choosing(end) => Some(end),
            _ => None,
        }
    }

    // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3269-3327 and
    // game/ui/g_m_func.cpp:2287-2354. Each menu return removes one row.
    pub fn discard_garage_car(&mut self, row: usize) -> Result<(), String> {
        let GarageEnd::Choosing(end) = &mut self.garage_session.end else {
            return Err("no garage discard request".into());
        };
        if end.protected(end.cars.get(row).ok_or("invalid garage choice")?) {
            return Ok(());
        }
        if let Some(index) = end.cars.remove(row).slot {
            end.discarded[index] = true;
        }
        let GarageEnd::Choosing(end) =
            std::mem::replace(&mut self.garage_session.end, GarageEnd::Interrupted)
        else {
            unreachable!()
        };
        self.with_garage_precision(|s| s.resolve_garage_choices(end, true))
    }

    fn publish_garage(&mut self, end: GarageEndOfMission, passed: bool) -> Result<(), String> {
        // Only a player discard erases an old descriptor. An unusable car
        // loses its binding and reservation, so a new car may overwrite it.
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3311-3315,3329-3419.
        for (index, discarded) in end.discarded.into_iter().enumerate() {
            if discarded {
                self.load_save_progress.garage.slots[index].car = 0;
            }
        }
        for index in 0..MAX_GARAGE_CARS {
            let slot = self.load_save_progress.garage.slots[index];
            if let Some(handle) = slot.actor {
                let actor = self
                    .garage_session
                    .actor(handle)
                    .map_err(|e| format!("{e:?}"))?;
                if Some(actor) == end.carried {
                    self.carry_garage_slot(index, slot.car);
                } else {
                    self.release_garage_actor(actor)?;
                    self.load_save_progress.garage.slots[index].actor = None;
                }
            }
        }
        let mut reserved = [false; MAX_GARAGE_CARS];
        for index in end.cars.iter().filter_map(|car| car.slot) {
            reserved[index] = true;
        }
        let free = (0..MAX_GARAGE_CARS).filter(|&i| !reserved[i]);
        for (index, item) in free.zip(end.cars.iter().filter(|car| car.slot.is_none())) {
            let actor = if let Some(id) = item.actor.filter(|&id| Some(id) == end.carried) {
                self.carry_garage_slot(index, item.car);
                Some(self.garage_session.bind(id)?)
            } else {
                None
            };
            self.load_save_progress.garage.slots[index] = GarageSlot {
                car: item.car,
                actor,
            };
        }
        self.garage_session.end_names.clear();
        if passed && self.garage_session.flags.show_results {
            let diff = super::garage_results_diff(&self.load_save_progress.garage);
            if diff.needs_menu() {
                let cars = diff.added.into_iter().chain(diff.removed);
                self.prepare_garage_names(cars.map(|car| (car, None)))?;
            }
        } else {
            self.clear_garage_result_flags();
        }
        self.garage_session.end = GarageEnd::Published;
        Ok(())
    }

    /// A suspended script caller must first consume its return. While
    /// choosing excess cars a transfer would contain the previous roster.
    pub(in crate::mission_load_session) fn garage_allows_transition(&self) -> bool {
        matches!(self.script_menu.state, MenuState::Idle)
            && matches!(
                self.garage_session.end,
                GarageEnd::Playing | GarageEnd::Published
            )
    }

    pub(super) fn garage_summary_available(&self) -> bool {
        self.garage_session.flags.show_results
            && self.garage_allows_transition()
            && !self.campaign_failed()
            && (self.game_inline.mission_end() == 0 || self.game_inline.mission_passed())
    }

    pub(super) fn clear_garage_result_flags(&mut self) {
        self.garage_session.end_names.clear();
        self.garage_session.flags = Default::default();
        self.load_save_progress.last_stolen = None;
    }

    // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3329-3383. Detach riders
    // through the existing Intern_FromCar path. This host owns the world
    // until terminal disposal, including the final release of its models.
    fn release_garage_actor(&mut self, car: ActorReferenceId) -> Result<(), String> {
        let mut seat = 0;
        loop {
            let content = &mut self
                .loader
                .as_mut()
                .ok_or("garage world unavailable")?
                .content;
            let (actors, factory) = content.script_actor_owners();
            let vehicle = actors.car(car).map_err(|e| format!("garage car: {e:?}"))?;
            if seat >= vehicle.num_seats() {
                break;
            }
            let owner = vehicle.seat_owner(seat);
            seat += 1;
            let Some(actor) = owner else { continue };
            let state = actors
                .state(actor)
                .map_err(|e| format!("garage rider: {e:?}"))?;
            if !matches!(state.actor_type(), ACTOR_ENTITY | ACTOR_PLAYER) {
                continue;
            }
            if actors
                .human(actor)
                .map_err(|e| format!("garage rider: {e:?}"))?
                .car()
                != Some(car)
            {
                return Err("garage rider has a different car".into());
            }
            let target = actors
                .state(car)
                .map_err(|e| format!("garage car: {e:?}"))?
                .frame
                .ok_or("garage car missing rider exit frame")?;
            let object = ScriptObjectWorld {
                view: ScriptPresentationWorld {
                    actors,
                    arena: &mut self.arena,
                    scene: self.scene.ok_or("garage scene unavailable")?,
                },
                lists: Some(&mut self.actor_lists),
                factory,
            };
            script_objects::borrow_objects!(self).execute(
                object,
                &mut self.game_inline,
                &mut borrow_vehicles!(self),
                &mut borrow_actions!(self),
                &mut presentation::borrow_presentation!(self),
                self.indicators.as_mut(),
                &mut self.police_init,
                ScriptObjectCommand::ActorPlacement {
                    actor,
                    operation: ScriptActorPlacement::SetPlacement(target),
                },
                None,
            )?;
        }
        self.actor_lists.active_actors.retain(|&id| id != car);
        self.actor_lists.inactive_actors.retain(|&id| id != car);
        if let Some(hud) = &mut self.indicators {
            hud.radar_remove_car(car);
        }
        Ok(())
    }
}
