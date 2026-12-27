//! Returning GM_GarageManager and DestroyCar (GAME 0x60da80).
//! mafia-re 2a0d9f5 game/ui/g_m_func.cpp:2362-2456 and
//! game/ui/g_loadsave.cpp:3537-3614.
#![forbid(unsafe_code)]

use super::{GarageManagerCar, GarageManagerRequest, GarageSlot, MenuState, MissionLoadSession};
use crate::actor_frames::ModelActorFrames;
use crate::actor_world::{get_frame_actor, live_frame_key, set_frame_actor, ACTSTATE_NONE};
use crate::indicators::INDF_CAR_DAMAGE;
use crate::script_scheduler::ActorReferenceId;

fn detail(error: impl std::fmt::Debug) -> String {
    format!("DestroyCar: {error:?}")
}

impl GarageManagerRequest {
    pub fn marked(&self, row: usize) -> bool {
        self.destroy.contains(&row)
    }

    /// The PC compares both pointers directly, even for an unbound
    /// descriptor and a null cant_get_out (GAME 0x5e43c4..0x5e43d7).
    pub fn protected(&self, car: &GarageManagerCar) -> bool {
        self.protected_car == car.actor
    }
}

impl MissionLoadSession {
    /// Resolve display variants only when the host opens the menu. The
    /// instruction's immutable database borrow is over at this point.
    pub fn garage_manager_variants(&mut self) -> Result<Vec<u32>, String> {
        let MenuState::Garage(request) = &self.script_menu.state else {
            return Err("no garage manager request".into());
        };
        let installation = &self.installation;
        self.car_database
            .load_details(|path| {
                installation
                    .read_optional_original_path(path)
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| format!("garage car details: {error:?}"))?;
        let variants = request
            .cars
            .iter()
            .map(|item| self.car_database.get_car_second_name(item.car, 0))
            .collect();
        self.car_database.unload_details();
        Ok(variants)
    }

    pub fn garage_manager_occupied(&self, item: &GarageManagerCar) -> Result<bool, String> {
        let Some(actor) = item.actor else {
            return Ok(false);
        };
        let world = &self
            .loader
            .as_ref()
            .ok_or("garage world unavailable")?
            .content
            .actors
            .world;
        let car = world.car(actor).map_err(detail)?;
        Ok(self.gameplay_tick.in_car == Some(actor)
            || (0..car.num_seats()).any(|seat| car.seat_owner(seat).is_some()))
    }

    /// GARAGEMANAGER_AGAIN keeps the same ordered items, selection and
    /// suspended caller. Toggling a second time cancels that row alone.
    pub fn toggle_garage_manager_car(&mut self, row: usize) -> Result<(), String> {
        let request = self
            .garage_manager_request()
            .ok_or("no garage manager request")?;
        let item = request.cars.get(row).ok_or("invalid garage manager row")?;
        let marked = request.destroy.iter().position(|&i| i == row);
        if marked.is_none() && (request.protected(item) || self.garage_manager_occupied(item)?) {
            return Ok(());
        }
        let MenuState::Garage(request) = &mut self.script_menu.state else {
            unreachable!()
        };
        if let Some(index) = marked {
            request.destroy.remove(index);
        } else {
            request.destroy.push(row);
        }
        Ok(())
    }

    /// Both Close and Escape commit the marked rows in click order. Retire
    /// the request before the first callback, even if a later release fails.
    pub fn close_garage_manager(&mut self) -> Result<(), String> {
        let request = self
            .garage_manager_request()
            .ok_or("no garage manager request")?;
        let ticket = request.ticket.clone();
        let cars: Vec<_> = request
            .destroy
            .iter()
            .map(|&i| request.cars[i].clone())
            .collect();
        self.return_script_menu(ticket, |session| {
            if cars.is_empty() {
                return Ok(());
            }
            session.with_garage_precision(|s| {
                if let Some(hud) = &mut s.indicators {
                    hud.fade_in_out(false, 300, 0xffff_ffff);
                }
                for car in cars {
                    s.destroy_garage_car(car)?;
                }
                Ok(())
            })
        })
    }

    fn destroy_garage_car(&mut self, item: GarageManagerCar) -> Result<(), String> {
        if self.garage_session.protected == item.actor || self.garage_manager_occupied(&item)? {
            return Ok(());
        }
        if let Some(index) = item.slot {
            let slot = self.load_save_progress.garage.slots[index];
            let actor = slot
                .actor
                .map(|handle| self.garage_session.actor(handle))
                .transpose()
                .map_err(detail)?;
            if actor != item.actor || (actor.is_none() && item.car != slot.car) {
                return Err("garage slot changed during CarManager".into());
            }
        }
        if let Some(actor) = item.actor {
            self.remove_managed_actor(actor, item.slot.is_some())?;
        }
        if let Some(index) = item.slot {
            self.load_save_progress.garage.slots[index] = GarageSlot {
                car: 0,
                actor: None,
            };
        }
        Ok(())
    }

    fn remove_managed_actor(
        &mut self,
        actor: ActorReferenceId,
        release: bool,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("garage world unavailable")?
            .content
            .actors
            .world;
        let reference = world
            .state(actor)
            .map_err(detail)?
            .frame
            .ok_or("garage car has no frame")?;
        let frame = live_frame_key(&self.arena, reference)?;

        // Release a running host controller before DeactivateCar: ordinary
        // chase retirement can turn the frame and collisions back on.
        self.retire_script_drive(actor)?;
        self.car_deactivate_in_session(actor, 0)?;
        let world = &mut self.loader.as_mut().unwrap().content.actors.world;
        world
            .set_actor_act_state(
                actor,
                ACTSTATE_NONE,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .map_err(detail)?;
        self.arena.set_frame_on(frame, 0).map_err(detail)?;
        self.invalidate_garage_car(actor, frame)?;

        // A mission-only car stays owned by the scene. The next ordinary
        // ChangeActState pass drops ACTSTATE_NONE from the game lists.
        if !release {
            return Ok(());
        }
        self.actor_lists.active_actors.retain(|&id| id != actor);
        self.actor_lists.inactive_actors.retain(|&id| id != actor);
        if let Some(hud) = &mut self.indicators {
            hud.radar_remove_car(actor);
        }
        self.invalidate_garage_car(actor, frame)?;
        self.car_game_done_in_session(actor)?;
        // GameDone restores the saved placement. A scene-owned model can
        // outlive the actor, and a preexisting data slot was not GameInit's.
        self.arena.set_frame_on(frame, 0).map_err(detail)?;
        if let Some(record) = get_frame_actor(&self.arena, frame)? {
            if self.arena.actor_data_record(record).map_err(detail)? == Some(actor) {
                set_frame_actor(&mut self.arena, frame, None)?;
            }
        }
        self.game_lists.diff_actors.retain(|&id| id != actor);
        let (world, memory) = self.loader.as_mut().unwrap().content.script_actor_owners();
        world.unload_actor(Some(actor));
        world
            .release_car(
                actor,
                &mut ModelActorFrames::borrow(&mut self.arena, true),
                memory.ok_or("garage actor storage unavailable")?,
            )
            .map_err(detail)?;
        Ok(())
    }

    // Live subset of C_game::InvalidateActor(false), mafia-re 2a0d9f5
    // game/mission/game.cpp:4380-4445 (REA GAME 0x5afe40..0x5b01d4)
    // and game/actors/C_player.cpp:1739-1748. This return runs outside
    // the VM lease, so every embedded actor register is back in its owner.
    fn invalidate_garage_car(
        &mut self,
        actor: ActorReferenceId,
        frame: crate::frame_transform::FrameKey,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("garage world unavailable")?
            .content
            .actors
            .world;
        world.invalidate_temporary_links(actor, None)?;
        if let Some(player) = self
            .game_inline
            .get_player()
            .and_then(|id| world.player_mut(id).ok())
        {
            if player.watched_car() == Some(actor) {
                player.clear_watched_car();
                if self.gameplay_tick.in_car.is_none() {
                    if let Some(hud) = &mut self.indicators {
                        hud.remove_flags(INDF_CAR_DAMAGE);
                    }
                }
            }
        }
        // FiresState stores borrowed frame identities. Its live entries
        // must not follow the deleted actor into a reused frame slot.
        let root = self.arena.lookup_reference(frame);
        self.fires.remove_for_frame(root);
        self.forget_removed_vehicle(actor, frame);
        self.sledovacka.invalidate_chase_links(actor);
        // Keep the host's opaque last-stolen handle from resurrecting a
        // removed car or resolving a released generation at GarageGameDone.
        if self
            .load_save_progress
            .last_stolen
            .and_then(|id| self.garage_session.actors.get(id as usize))
            == Some(&actor)
        {
            self.load_save_progress.last_stolen = None;
        }
        Ok(())
    }
}
