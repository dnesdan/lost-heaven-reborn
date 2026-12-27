//! Energy changes which can call back into the script scheduler. The program
//! lease and effect collectors must be back on their owners before entry.
#![forbid(unsafe_code)]

use super::{
    actor_error, truncate_inventory, ActorReferenceId, ActorWorld, MissionHumanHit,
    MissionLoadSession, MissionScriptTickReport, MissionScriptTickState, ACTOR_CAR,
    HUMAN_PROPERTY_ENERGY,
};
use crate::animation_blending::{SetAnimBackend, I3DANIMOP_ONCE};
use crate::game_housekeeping::rnd_mod;
use crate::human_actor::{pose_validate, WeaponDropCarry};
use crate::mission_load_session::actors_game_init::SessionSetAnimBackend;
use crate::mission_load_session::human_player_game_init::SessionHumanPoseValidateBackend;
use crate::mission_options::OPTION_MEDIUM;
use crate::model_loading::ModelKey;
use crate::original_program::{ScriptEnergyChange, ScriptEnergyCommand};

impl MissionScriptTickState {
    fn note_missing_death_effect(&mut self, reason: &'static str) {
        if !self.scripted_death_limits.contains(&reason) {
            self.scripted_death_limits.push(reason);
        }
    }
}

impl MissionLoadSession {
    fn energy_world(&mut self) -> Result<&mut ActorWorld, String> {
        Ok(&mut self
            .loader
            .as_mut()
            .ok_or("missing energy command world")?
            .content
            .actors
            .world)
    }

    pub(in crate::mission_load_session) fn script_energy_command(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        command: ScriptEnergyCommand,
    ) -> Result<(), String> {
        let target = command.target;
        match command.change {
            ScriptEnergyChange::SetEnergy { stored_bits } => {
                self.script_energy_hit(state, report, target, f32::from_bits(stored_bits))?;
            }
            ScriptEnergyChange::PopCharacter => {
                let world = &mut self
                    .loader
                    .as_mut()
                    .ok_or("missing character stack world")?
                    .content
                    .actors
                    .world;
                let Some(energy) = self
                    .gameplay_tick
                    .restore_character_energies(world, target)?
                else {
                    return Ok(());
                };
                if energy < 0.01 {
                    self.force_character_death(state, report, target)?;
                }
            }
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing character HUD world")?
            .content
            .actors
            .world;
        self.gameplay_tick.show_character_lives(
            world,
            target,
            self.game_inline.get_player() == Some(target),
            self.indicators.as_mut(),
            matches!(command.change, ScriptEnergyChange::PopCharacter),
        )
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4639-4653,
    // game/actors/C_human.cpp:3757-3788,3815-3816,3977-3982,4390-4401.
    // No attacker means no kill credit, ATTACKED or HIT_FROM_PLAYER.
    // REA ev_e3167a3c18, Game.exe RVA 0x107ed0, confirms the null-attacker
    // exit after C_human::Hit in game/ai/jp_ai_entity.cpp:1057-1064.
    fn script_energy_hit(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        target: ActorReferenceId,
        stored: f32,
    ) -> Result<(), String> {
        self.energy_world()?
            .set_human_property(target, HUMAN_PROPERTY_ENERGY, stored)
            .map_err(actor_error)?;
        let frame = self
            .resolve_live_actor_frame(target)
            .ok_or("HUMAN_SETPROPERTY target frame unavailable")?;
        // The live hit backend does not render directional impact effects.
        // Keep both world-transform reads before the temporary energy store.
        self.arena
            .frame_world_position(frame)
            .map_err(|e| format!("HUMAN_SETPROPERTY position: {e:?}"))?;
        self.arena
            .frame_world_direction(frame)
            .map_err(|e| format!("HUMAN_SETPROPERTY direction: {e:?}"))?;
        let world = self.energy_world()?;
        world
            .set_human_property(target, HUMAN_PROPERTY_ENERGY, 1.0)
            .map_err(actor_error)?;
        let car = world.human(target).map_err(actor_error)?.car();
        let hit = match car {
            Some(id) if world.actor_type_word(id).map_err(actor_error)? == ACTOR_CAR => {
                MissionHumanHit::InCar { power: 10.0 }
            }
            _ => MissionHumanHit::Landing { power: 10.0 },
        };
        self.apply_mission_human_hit(state, report, None, target, hit)?;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:4983-5010,
    // game/actors/C_human.cpp:8107-8150. Bypass the hit gates, keep the
    // killer and truncate the inventory after the virtual Death callback.
    fn force_character_death(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        target: ActorReferenceId,
    ) -> Result<(), String> {
        let mut random = self.game_inline.random_source();
        let draw = rnd_mod(random.next_raw().ok_or("missing forced death RNG")?, 9);
        let chosen = self
            .energy_world()?
            .human_mut(target)
            .map_err(actor_error)?
            .select_forced_death_animation(draw as u32);
        self.release_actor_script_animation(target)?;
        self.pose_forced_death(target, chosen)?;
        let world = self.energy_world()?;
        world
            .human_mut(target)
            .map_err(actor_error)?
            .begin_forced_death();
        world
            .state_mut_inner(target)
            .map_err(actor_error)?
            .set_alive(false);
        if self.game_inline.get_player() == Some(target) {
            let combat = &mut self.gameplay_tick.combat;
            combat.apply_player_damage(combat.player_health);
        }
        self.finish_human_death(state, report, target)?;
        let frame = self.resolve_live_actor_frame(target);
        pose_validate(
            frame,
            false,
            &mut SessionHumanPoseValidateBackend {
                arena: &mut self.arena,
            },
        )?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing death inventory world")?
            .content
            .actors
            .world;
        let human = world.human_mut(target).map_err(actor_error)?;
        human.runtime.act_state = crate::human_actor::ACTSTATE_NONE;
        truncate_inventory(human, &self.definition_tables);
        self.drop_scripted_death_weapon(state, target, false)?;
        let frame = self
            .resolve_live_actor_frame(target)
            .ok_or("CHARACTER_POP target frame unavailable")?;
        self.arena
            .frame_world_position(frame)
            .map_err(|e| format!("death blood position: {e:?}"))?;
        // The direction draws precede the quality gate. Keep the CRT
        // stream even when the session has no live blood renderer.
        let count = rnd_mod(random.next_raw().ok_or("missing forced death RNG")?, 3) + 1;
        for _ in 0..count {
            for _ in 0..3 {
                random.next_raw().ok_or("missing forced death RNG")?;
            }
            if self.mission_options.get_game_effects() >= OPTION_MEDIUM {
                state.note_missing_death_effect("CHARACTER_POP AddBlood unavailable");
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8109-8133. The cached set
    // has one caller reference. The model retains its own stopped slot.
    fn pose_forced_death(&mut self, target: ActorReferenceId, chosen: i32) -> Result<(), String> {
        let Some((_, name)) = self.anim_index.anim_name(chosen as u32) else {
            return Ok(());
        };
        let Some(frame) = self.resolve_live_actor_frame(target) else {
            return Err("CHARACTER_POP animation frame unavailable".into());
        };
        let model = ModelKey(frame);
        if self.arena.model(model).is_err() {
            // Unrigged actors have no model controller.
            return Ok(());
        }
        let mut backend = SessionSetAnimBackend {
            model,
            script_slots: None,
            arena: &mut self.arena,
            caches: &mut self.caches,
            cache_memory: &mut self.cache_memory,
            installation: &self.installation,
            ls3df_loading_anim: &mut self.ls3df_loading_anim,
            host_message_pump: &mut self.host_message_pump,
        };
        let Some(set) = backend.create_anim_set(name)? else {
            return Ok(());
        };
        let result = (|| {
            backend.set_anim_options(set, I3DANIMOP_ONCE)?;
            for slot in 0..3 {
                backend.model_stop_animation(slot)?;
            }
            let hr = backend
                .arena
                .set_model_animation_set_host(model, Some(set), 0, 1.0, 0)
                .map_err(|e| format!("death SetAnimation: {e:?}"))?;
            if hr != 0 {
                return Err(format!("death SetAnimation failed ({hr:#x})"));
            }
            for (slot, blend) in [(0, 1.0), (1, 0.0), (2, 0.0)] {
                backend.model_set_anim_blend(slot, blend)?;
            }
            let time = backend.anim_set_end_time(set)?.wrapping_sub(1);
            backend.model_set_anim_time(0, time)?;
            backend.model_tick(0)?;
            backend
                .arena
                .update_frame(frame)
                .map_err(|e| format!("death model Update: {e:?}"))?;
            backend.model_stop_animation(0)
        })();
        result.and(backend.release_anim_set(set))
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:4013-4015,7627-7652,8140-8141,
    // game/actors/g_inventory.h:189-194 and game/ui/g_loadsave.cpp:1800-1807.
    // Ordinary hits arrive before Death, CHARACTER_POP after it. Remove
    // sees the right-hand slot even when empty. No other slot with the
    // same ID or pending drop from another command may be consumed here.
    pub(super) fn drop_scripted_death_weapon(
        &mut self,
        state: &mut MissionScriptTickState,
        target: ActorReferenceId,
        free_hand: bool,
    ) -> Result<(), String> {
        let human = self
            .energy_world()?
            .human_mut(target)
            .map_err(actor_error)?;
        match human.weapon_drop_carry_action() {
            WeaponDropCarry::CarryBoxDrop => return self.drop_carried_box(target),
            WeaponDropCarry::CarryDeadBodyDrop => {
                return Err("death requires carried body drop".into())
            }
            WeaponDropCarry::Inventory => {}
        }
        let rigged = human.runtime.right_hand.is_some() && human.runtime.left_hand.is_some();
        let (slots, drops) = human.inventory_mut().script_slots_and_drops();
        let item = *slots.right_hand();
        let first = drops.len();
        drops
            .try_reserve(1)
            .map_err(|_| "death inventory drop allocation")?;
        if !slots.remove(&item, Some(drops)) {
            return Err("death inventory hand no longer present".into());
        }
        // DropOutItems owns the hands, cache, physics and registration.
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:6191-6299, Game.exe
        // RVA 0x17faa0 (REA ev_664c0dc8a44a064e).
        self.drop_player_inventory_items(target, first)?;
        if self.game_inline.get_player() == Some(target) {
            self.gameplay_tick.bind_player_inventory(target);
            self.refresh_player_inventory()?;
        } else if rigged && item.id != 0 {
            self.refresh_human_weapon_model(target, false)?;
        }
        if rigged && item.id != 0 {
            state.note_missing_death_effect("death throw-away weapon animation unavailable");
        }
        if free_hand {
            // FreeHand's Do_Holster sees the empty slot left by Remove.
            // The remaining hand models are separate props, never pickups.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:9680-9708.
            self.free_death_hand_props(target)?;
        }
        Ok(())
    }
}
