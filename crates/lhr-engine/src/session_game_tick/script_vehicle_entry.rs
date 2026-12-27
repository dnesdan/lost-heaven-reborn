//! Host input and proximity select a driver's door. Admission and theft read
//! the live C_car, profile, human action, and police owners.
#![forbid(unsafe_code)]

use super::*;
use crate::game_mission_core::GAMEF_STEAL_ALL;
use crate::human_actor::HUMAN_ACTION_STEAL;
use crate::mission_load_session::garage::can_steal_model;
use crate::mission_load_session::{mission_script_tick::presentation, script_objects};
use crate::native_precision::{div, sub};
use crate::original_program::{ScriptObjectCommand, ScriptObjectWorld, ScriptPresentationWorld};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Enter,
    Steal(i32),
    Denied,
}

impl LockpickState {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:4927-4928. The PC rounds the
    // quotient before subtracting it from one, unlike elapsed / duration.
    pub(in crate::mission_load_session::game_tick) fn progress(&self) -> f32 {
        let remaining = self.duration_ms.saturating_sub(self.elapsed_ms);
        sub(1.0, div(remaining as f32, self.duration_ms as f32))
    }

    pub(super) fn clear_action(
        &self,
        world: &mut ActorWorld,
        police: &mut crate::police_state::PoliceGameInitState,
    ) {
        let Ok(player) = world.human_mut(self.player_actor) else {
            return;
        };
        if player.runtime.stealing_car == Some(self.car_actor) {
            // mafia-re 2a0d9f5 game/actors/C_player.cpp:1152-1164.
            // A forced seat may already own the next action's timer.
            if player.action_state() == HUMAN_ACTION_STEAL {
                player.runtime.action_time = -1;
            }
            player.end_car_theft(self.car_actor);
            police.set_car_steal(self.player_actor.identity(), false, false);
        }
    }
}

impl ScriptVehicleOwners<'_> {
    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1847-1859. The human
    // owns the action even without a host timer. Retire only his matching
    // presentation, without unlocking the door or withdrawing an arrest.
    pub(in crate::mission_load_session) fn interrupt_player_theft(
        &mut self,
        player: ActorReferenceId,
        human: &mut HumanState,
        arena: &mut ModelArena,
        police: &mut crate::police_state::PoliceGameInitState,
    ) -> Result<(), String> {
        if self.gameplay.lockpick.is_some_and(|pick| {
            pick.player_actor == player && Some(pick.car_actor) == human.runtime.stealing_car
        }) {
            self.gameplay.lockpick = None;
        }
        human.runtime.stealing_car = None;
        human.runtime.action_time = -1;
        for model in [human.runtime.weapon_model, human.runtime.weapon_model2]
            .into_iter()
            .flatten()
        {
            arena
                .model(model)
                .map_err(|e| format!("theft weapon: {e:?}"))?;
            arena
                .set_frame_on(model.root(), 1)
                .map_err(|e| format!("show theft weapon: {e:?}"))?;
        }
        // The live entry path has no looping steal_sound to stop.
        police.set_car_steal(player.identity(), false, false);
        self.camera
            .enable_free_look(arena, false, false)
            .map_err(|e| format!("end theft free look: {e:?}"))?;
        Ok(())
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:5694-5737,6861-6875
    // and game/ui/g_loadsave.cpp:1624-1636,1847-1855. The car slot is
    // reinserted before leaving in-car mode (GAME 0x609b68-0x609ba0).
    // The non-merge displacement branch was checked at 0x608e2d-0x608ebe.
    // Only this call's new drops go to the world owner.
    pub(in crate::mission_load_session) fn restore_car_inventory(
        rider: &mut HumanState,
        tables: &crate::game_definition_tables::GameDefinitionTables,
    ) -> Result<Option<usize>, String> {
        let (inventory, drops) = rider.inventory_mut().script_slots_and_drops();
        if !inventory.in_car() {
            return Ok(None);
        }
        let id = usize::from(inventory.car_item().id);
        if id == 0 {
            inventory.set_in_car(false, None, &[]);
            return Ok(None);
        }
        let definitions = tables
            .script_inventory_items()
            .ok_or("car inventory item table unavailable")?;
        if id >= definitions.len() {
            return Err(format!("car inventory item {id} unavailable"));
        }
        let first = drops.len();
        drops
            .try_reserve(1)
            .map_err(|_| "car inventory drop storage unavailable")?;
        inventory.set_in_car(false, Some(drops), &definitions);
        Ok((drops.len() != first).then_some(first))
    }

    pub(super) fn leave_car_inventory(&mut self, human: ActorReferenceId) -> Result<(), String> {
        let content = &mut self.loader.as_mut().ok_or("car world unavailable")?.content;
        let rider = content.actors.world.human_mut(human).map_err(actor_error)?;
        let Some(first) = Self::restore_car_inventory(rider, &self.definition_tables)? else {
            return Ok(());
        };
        self.drop_player_inventory_items(human, first)
    }

    pub(in crate::mission_load_session::game_tick) fn drop_player_inventory_items(
        &mut self,
        human: ActorReferenceId,
        first: usize,
    ) -> Result<(), String> {
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("inventory world unavailable")?
            .content;
        let (actors, factory) = content.script_actor_owners();
        let object = ScriptObjectWorld {
            view: ScriptPresentationWorld {
                actors,
                arena: &mut self.arena,
                scene: self.scene.ok_or("inventory drop scene unavailable")?,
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
            ScriptObjectCommand::DropInventoryItems { human, first },
            None,
        )
    }

    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1366-1399,1650-1667,1692-1702
    // and game/mission/game.h:80. Script and physical locks are checked by
    // the candidate selector before this point. Only theft uses the profile.
    fn driver_entry(&self, actor: ActorReferenceId) -> Result<Entry, String> {
        if !self.script_allows_boarding(actor) {
            return Ok(Entry::Denied);
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("car world unavailable")?
            .content
            .actors
            .world;
        let car = world.car(actor).map_err(actor_error)?;
        if !car.must_steal().ok_or("car theft flag unavailable")? {
            return Ok(Entry::Enter);
        }
        let model = car.model_name().ok_or("car model unavailable for theft")?;
        if !can_steal_model(&self.car_database, &self.load_save_progress, model)
            .map_err(|error| format!("CanSteal: {error:?}"))?
            && self.game_inline.cheat_input().cheats & GAMEF_STEAL_ALL == 0
        {
            return Ok(Entry::Denied);
        }
        // GetSeatProperty rejects a missing or unusable seat even with cheats.
        // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:715-735.
        if car.v_seat_occupied(0) != Some(true) {
            return Ok(Entry::Denied);
        }
        // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2509-2519. The PC clamps
        // the database word as a signed action time (GAME 0x595ab2-0x595af5).
        let duration = self.car_database.get_steal_time(model) as i32;
        Ok(Entry::Steal(duration.clamp(2_000, 30_000)))
    }

    pub(in crate::mission_load_session::game_tick) fn car_entry_prompt(
        &self,
        car: ActorReferenceId,
    ) -> Option<&'static str> {
        match self.driver_entry(car).ok()? {
            Entry::Enter => Some("[E] Nastoupit do vozu"),
            Entry::Steal(_) => Some("[E] Vypáčit zámek auta"),
            Entry::Denied => None,
        }
    }

    pub(in crate::mission_load_session::game_tick) fn interact_with_car(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        player: Option<ActorReferenceId>,
        player_frame: FrameKey,
    ) -> Result<bool, String> {
        if self.resolve_live_actor_frame(car_actor) != Some(car_frame)
            || self.gameplay_tick.vehicle_disabled(car_frame)
            || !self.gameplay_tick.race_allows_car(car_actor)
            || !self.arena.graph.frame_is_on(car_frame).unwrap_or(false)
        {
            return Ok(false);
        }
        if self.gameplay_tick.lockpick.is_some_and(|pick| {
            pick.car_actor == car_actor
                && pick.car_frame == car_frame
                && Some(pick.player_actor) == player
        }) {
            return Ok(false);
        }
        self.cancel_lockpick();
        match self.driver_entry(car_actor)? {
            Entry::Denied => Ok(false),
            Entry::Enter => {
                self.board_car_immediately(car_actor, car_frame, player, player_frame)?;
                let entered = self.gameplay_tick.in_car == Some(car_actor);
                if entered && player.is_some() && player == self.game_inline.get_player() {
                    self.remember_entered_car(car_actor)?;
                }
                Ok(entered)
            }
            Entry::Steal(duration) => {
                let player_actor = player.ok_or("car theft player unavailable")?;
                let world = &mut self
                    .loader
                    .as_mut()
                    .ok_or("car world unavailable")?
                    .content
                    .actors
                    .world;
                let human = world.human_mut(player_actor).map_err(actor_error)?;
                human.begin_car_theft(car_actor, duration);
                self.gameplay_tick.lockpick = Some(LockpickState {
                    player_actor,
                    car_actor,
                    car_frame,
                    elapsed_ms: 0,
                    duration_ms: duration as u32,
                });
                self.gameplay_tick.crouching = false;
                if let Some(hud) = self.indicators.as_mut() {
                    hud.add_flags(INDF_THIEF);
                    hud.thief_indicator_set_value(0.0);
                }
                // mafia-re 2a0d9f5 game/actors/C_player.cpp:1722.
                self.police_init
                    .set_car_steal(player_actor.identity(), true, false);
                Ok(false)
            }
        }
    }

    pub(in crate::mission_load_session::game_tick) fn cancel_lockpick(&mut self) {
        if let Some(pick) = self.gameplay_tick.lockpick.take() {
            if let Some(loader) = &mut self.loader {
                pick.clear_action(&mut loader.content.actors.world, &mut self.police_init);
            }
            if let Some(hud) = self.indicators.as_mut() {
                hud.remove_flags(INDF_THIEF);
                hud.thief_indicator_set_value(0.0);
            }
        }
    }

    fn theft_still_in_range(&mut self, pick: LockpickState, player: FrameKey) -> Option<[f32; 3]> {
        if self.resolve_live_actor_frame(pick.car_actor) != Some(pick.car_frame)
            || self.resolve_live_actor_frame(pick.player_actor) != Some(player)
            || self.gameplay_tick.vehicle_disabled(pick.car_frame)
            || !self.gameplay_tick.race_allows_car(pick.car_actor)
            || !self.script_allows_boarding(pick.car_actor)
            || !self.arena.graph.frame_is_on(pick.car_frame).ok()?
        {
            return None;
        }
        let world = &self.loader.as_ref()?.content.actors.world;
        let target = world.car(pick.car_actor).ok()?;
        let human = world.human(pick.player_actor).ok()?;
        if target.must_steal() != Some(true)
            || target.v_seat_occupied(0) != Some(true)
            || human.action_state() != HUMAN_ACTION_STEAL
            || human.runtime.stealing_car != Some(pick.car_actor)
        {
            return None;
        }
        let [x, y, z] = self.arena.frame_world_position(player).ok()?;
        let [cx, cy, cz] = self.arena.frame_world_position(pick.car_frame).ok()?;
        let [dx, dy, dz] = [cx - x, cy - y, cz - z];
        (dx * dx + dy * dy + dz * dz <= CAR_BOARD_MAX_DIST_SQ)
            .then(|| sanitize_direction([dx, 0.0, dz]))
    }

    pub(in crate::mission_load_session::game_tick) fn tick_lockpick(
        &mut self,
        dt_ms: u32,
        input: &GameplayInputState,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        health_before_tick: i32,
    ) -> Result<(), String> {
        let Some(mut pick) = self.gameplay_tick.lockpick else {
            return Ok(());
        };
        // Host input is edge-triggered. Keep its explicit interruption rules.
        if player_actor != Some(pick.player_actor)
            || input.forward > 0.1
            || input.backward > 0.1
            || input.left > 0.1
            || input.right > 0.1
            || input.jump_pressed
            || input.fire_weapon
            || self.gameplay_tick.combat.player_health < health_before_tick
            || self.gameplay_tick.combat.game_over
            || self.gameplay_tick.in_car.is_some()
            || self.gameplay_tick.in_tram.is_some()
        {
            self.cancel_lockpick();
            return Ok(());
        }
        let Some((frame, dir)) = player_frame.and_then(|frame| {
            self.theft_still_in_range(pick, frame)
                .map(|dir| (frame, dir))
        }) else {
            self.cancel_lockpick();
            return Ok(());
        };
        self.gameplay_tick.player_yaw = yaw_from_direction(dir);
        let _ = self.arena.set_frame_direction(frame, dir, 0.0);
        let _ = self.arena.update_frame(frame);

        // mafia-re 2a0d9f5 game/actors/C_human.cpp:4905-4929. Movement's
        // steal branch checked at GAME 0x57ad2f-0x57ae5e. Finishing the
        // action unlocks the car. A separate interaction takes the seat.
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("car world unavailable")?
            .content
            .actors
            .world;
        let human = world.human_mut(pick.player_actor).map_err(actor_error)?;
        human.runtime.action_time = human.runtime.action_time.wrapping_sub(dt_ms as i32);
        let remaining = human.runtime.action_time;
        if remaining <= 0 {
            human.end_car_theft(pick.car_actor);
            self.gameplay_tick.lockpick = None;
            if let Some(hud) = self.indicators.as_mut() {
                hud.remove_flags(INDF_THIEF);
                hud.thief_indicator_set_value(0.0);
            }
            world
                .car_mut(pick.car_actor)
                .map_err(actor_error)?
                .set_must_steal(false)?;
            self.police_init
                .set_car_steal(pick.player_actor.identity(), false, false);
            if !self.gameplay_tick.unlocked_cars.contains(&pick.car_actor) {
                self.gameplay_tick.unlocked_cars.push(pick.car_actor);
            }
            self.gameplay_tick.combat.set_toast("Zámek vypáčen!", 1600);
        } else {
            // Only the presentation snapshot retains elapsed time.
            pick.elapsed_ms = pick.duration_ms.saturating_sub(remaining as u32);
            self.gameplay_tick.lockpick = Some(pick);
            if let Some(hud) = self.indicators.as_mut() {
                hud.thief_indicator_set_value(pick.progress());
            }
        }
        Ok(())
    }
}
