//! Host FIRE progression. The supplied PC's Game.exe RVA 0x121353
//! selects a weapon, uses its best range for a negative operand and pairs
//! on-foot pursuit with firing. This controller uses the live item table,
//! inventory, world and vehicle cover, and energy owners. The direct torso
//! shot and cycle timing are host choices. Damage uses the same live target
//! and script callbacks as a player attack. Spread remains outside this path.
#![forbid(unsafe_code)]

use super::super::human_damage::{live_energy, MissionHumanDamage, MissionHumanHit};
use super::{
    actor_error, actor_key, live_human, separation, ActorReferenceId, MissionLoadSession,
    MissionScriptTickReport, MissionScriptTickState, Motion,
};
use crate::actor_shot::ShotHitPart;
use crate::actor_world::{ActorVtable, ActorWorld, ActorWorldError};
use crate::entity_actor::game_init::ScriptActionJob;
use crate::game_definition_tables::{GameDefinitionTables, ItemBallistics};
use crate::human_actor::{HumanState, ITEMF_CLOSE_RANGE};
use crate::inventory_system::ItemDef;
use crate::original_program::ScriptDistance;

fn clear_reload(human: &mut HumanState, job: Option<&mut ScriptActionJob>) {
    if let Some(job) = job {
        // The FIRE job uses the same clock for shooting and reloading.
        // An ordinary shot cooldown does not belong to a pending reload.
        if job.reload_weapon.take().is_some() {
            job.cooldown_ms = 0;
        }
    }
    human.set_reloading(false);
    human.set_reload_forced(false);
    human.set_loading_shells(false);
    human.set_reload_effects(false);
}

impl ActorWorld {
    /// ChangeWeaponModel clears reload state even if the script replaced
    /// a gun by the same ID. Cancel the host timer at that boundary, before
    /// the issuing program can continue or another FIRE step can run.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:5811-5827.
    pub(crate) fn reset_npc_inventory_reload(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), ActorWorldError> {
        if self.state(actor)?.vtable == ActorVtable::Entity {
            let (human, entity) = self.human_and_entity_mut(actor)?;
            let manager = &mut entity.game_init_state_mut().action_manager;
            clear_reload(human, manager.script_job.as_mut());
        }
        Ok(())
    }
}

fn torso(mut point: [f32; 3], human: &HumanState) -> [f32; 3] {
    point[1] += if human.car().is_some() {
        0.65
    } else if human.crouching() {
        0.9
    } else {
        1.35
    };
    point
}

/// Admission and subsequent ticks use the same live weapon. An unsupported
/// item or missing ammunition stops the issuing VM before the next command.
pub(super) fn draw_script_firearm(definitions: &GameDefinitionTables, human: &mut HumanState) {
    human.inventory_mut().draw_script_firearm(|item| {
        item.item_id() != 0
            && (item.ammo_loaded() > 0 || item.ammo_spare() > 0)
            && definitions
                .item_ballistics(usize::from(item.item_id()))
                .is_some()
    });
}

pub(super) fn select_script_firearm(
    definitions: &GameDefinitionTables,
    human: &mut HumanState,
) -> Result<ItemBallistics, String> {
    draw_script_firearm(definitions, human);
    let item = human.inventory().right_hand();
    let id = item.item_id();
    let weapon = definitions
        .item_ballistics(usize::from(id))
        .filter(|_| id != 0)
        .ok_or_else(|| format!("FIRE has no supported firearm (item {id})"))?;
    if item.ammo_loaded() < 0 || item.ammo_spare() < 0 {
        return Err("FIRE has invalid ammunition counts".into());
    }
    if item.ammo_loaded() == 0 {
        if item.ammo_spare() <= 0 {
            return Err("FIRE has no ammunition".into());
        }
        if !matches!(weapon.reload_ms, Some(1..)) {
            return Err("FIRE lacks a reload step".into());
        }
    }
    human.set_weapon_kind(weapon.kind);
    Ok(weapon)
}

/// Only project the table at a completed reload. The inventory reads the
/// active slot by its original item index and owns both ammunition counters.
fn reload_script_weapon(
    definitions: &GameDefinitionTables,
    human: &mut HumanState,
    id: u16,
) -> Result<(), String> {
    let items = (0..=usize::from(id))
        .map(|index| definitions.item_def(index).as_ref().map(ItemDef::from))
        .collect::<Option<Vec<_>>>()
        .ok_or("FIRE cannot read the reload definition")?;
    let inventory = human.inventory_mut().system_mut();
    let loaded = if i32::from(id) == crate::human_actor::GAMEITEM_SHOTGUN {
        inventory.nabij_jeden(&items)
    } else {
        inventory.nabij(&items)
    };
    if !loaded || inventory.right_hand().ammo_loaded <= 0 {
        return Err("FIRE could not reload the selected firearm".into());
    }
    Ok(())
}

impl MissionLoadSession {
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:2379-2390,2411-2435,
    /// 2450-2459,13738-13768,13968-13988, game/actors/C_human.cpp:4735-4742
    /// and game/vehicles/C_Vehicle_effects.cpp:817-825. actionTick checked
    /// at Game.exe RVAs 0x10afb0-0x10b253. The car's seat owner determines
    /// which window to close. The live car models the request, not the glass.
    fn finish_dead_fire_target(&mut self, actor: ActorReferenceId) -> Result<bool, String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing FIRE world")?
            .content
            .actors
            .world;
        let Some(car) = world.human(actor).map_err(actor_error)?.car() else {
            return Ok(true);
        };
        if world.actor_type_word(car).map_err(actor_error)? != crate::human_actor::ACTOR_CAR {
            return Ok(true);
        }
        let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
        draw_script_firearm(&self.definition_tables, human);
        let item = human.inventory().right_hand().item_id();
        let armed = item != 0
            && self
                .definition_tables
                .item_ballistics(usize::from(item))
                .is_some_and(|weapon| {
                    weapon.kind > crate::human_actor::WEAPON_KIND_FISTS
                        && weapon.kind <= crate::human_actor::WEAPON_KIND_SMG
                });
        entity.game_init_state_mut().weapon_armed = armed;
        if !armed {
            human.apply_do_aimed(false);
            return Ok(false);
        }
        let vehicle = world.car(car).map_err(actor_error)?;
        if let Some(seat) = (0..vehicle.num_seats()).find(|&n| vehicle.seat_owner(n) == Some(actor))
        {
            let human = world.human_mut(actor).map_err(actor_error)?;
            human.pose_null_rotate();
            human.apply_do_aimed(false);
            world
                .car_mut(car)
                .map_err(actor_error)?
                .open_window(seat as i32, false)?;
        }
        Ok(true)
    }

    /// Advance exactly one gun's clock. A weapon change during reload cannot
    /// credit rounds to the replacement or duplicate the original magazine.
    fn ready_script_weapon(
        &mut self,
        actor: ActorReferenceId,
        dt_ms: u32,
    ) -> Result<(ItemBallistics, bool), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing FIRE world")?
            .content
            .actors
            .world;
        let human = world.human_mut(actor).map_err(actor_error)?;
        human.set_fire_held(false);
        let weapon = select_script_firearm(&self.definition_tables, human)?;
        // FIRE can draw another gun after admission. ChangeWeaponModel
        // resets the latches, so run it before setting up this step.
        self.refresh_human_weapon_model(actor, false)?;
        let definitions = &self.definition_tables;
        let (human, entity) = self
            .loader
            .as_mut()
            .ok_or("missing FIRE world")?
            .content
            .actors
            .world
            .human_and_entity_mut(actor)
            .map_err(actor_error)?;
        let item = *human.inventory().right_hand();
        let id = item.item_id();
        let init = entity.game_init_state_mut();
        init.weapon_armed = true;
        let job = init
            .action_manager
            .script_job
            .as_mut()
            .ok_or("lost FIRE order")?;
        if job.reload_weapon.is_some_and(|loading| loading != id) {
            clear_reload(human, Some(job));
        }
        job.cooldown_ms = job.cooldown_ms.saturating_sub(dt_ms);
        if job.cooldown_ms > 0 || human.changing_weapon() {
            return Ok((weapon, false));
        }
        if job.reload_weapon.take().is_some() {
            human.set_reloading(false);
            if item.ammo_loaded() == 0 && item.ammo_spare() > 0 {
                reload_script_weapon(definitions, human, id)?;
                return Ok((weapon, false));
            }
        }
        if item.ammo_loaded() <= 0 {
            job.cooldown_ms = weapon.reload_ms.ok_or("FIRE lacks a reload step")?;
            job.reload_weapon = Some(id);
            human.set_reloading(true);
            return Ok((weapon, false));
        }
        Ok((weapon, item.clip_out() == 0 && !human.reloading()))
    }

    pub(super) fn fire_script_order(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        actor: ActorReferenceId,
        target: ActorReferenceId,
        range: Option<ScriptDistance>,
        dt_ms: u32,
    ) -> Result<bool, String> {
        let world = self.action_world()?;
        if super::fire_target_ended(world, target)? {
            return self.finish_dead_fire_target(actor);
        }
        live_human(world, target)?;
        let target_key = actor_key(world, &self.arena, target)?;
        let target_frame = self.arena.lookup_reference(target_key);
        let seated = world.human(actor).map_err(actor_error)?.car().is_some();
        let (weapon, ready) = self.ready_script_weapon(actor, dt_ms)?;
        let goal = self.action_position(target)?;
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10543-10569.
        // Game.exe RVAs 0x1213c5-0x12142c (REA ev_de8ea02106). Only
        // NewFollow gets the approach distance. The seated actor receives
        // NewFire directly. The live weapon and unobstructed ray still gate it.
        let reach = if seated {
            weapon.range
        } else {
            range
                .map_or(weapon.best_range, ScriptDistance::metres)
                .min(weapon.range)
        };
        let from = self.action_position(actor)?;
        let (_, distance_sq, _) = separation(from, goal)?;
        let in_reach = distance_sq.sqrt() <= reach + super::ARRIVAL_EPSILON;
        let world = self.action_world_mut()?;
        let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
        human.set_fire_target(Some(target_frame));
        human.apply_do_aimed(in_reach && !human.reloading());
        entity.game_init_state_mut().look_pos = goal;
        if !seated {
            self.walk_script_order(actor, goal, reach, false, true, dt_ms)?;
        } else {
            self.mark_motion(
                actor,
                goal,
                None,
                if in_reach {
                    Motion::Arrived
                } else {
                    Motion::Blocked
                },
                dt_ms,
                false,
            )?;
        }
        if !ready || !in_reach {
            return Ok(false);
        }

        let world = self.action_world()?;
        let shooter = world.human(actor).map_err(actor_error)?;
        if !shooter.aimed() {
            return Ok(false);
        }
        let weapon_id = shooter.inventory().right_hand().item_id();
        let muzzle = torso(from, shooter);
        let torso = torso(goal, world.human(target).map_err(actor_error)?);
        let (_, ray_sq, _) = separation(muzzle, torso)?;
        if ray_sq <= 1e-8 || ray_sq.sqrt() > weapon.range {
            return Ok(false);
        }
        // Use the same cover query as other live gunfire. The host can
        // shoot out of the occupied vehicle. Other bodies, doors and
        // registered cover must clear before this order spends a round.
        let own_car = shooter
            .car()
            .and_then(|car| self.resolve_live_actor_frame(car));
        let mut cover = self.live_vehicle_frames();
        cover.retain(|&frame| Some(frame) != own_car);
        if self
            .checked_shot_obstruction(&cover, muzzle, torso)?
            .is_some()
        {
            return Ok(false);
        }
        let victim = self.action_world()?.human(target).map_err(actor_error)?;
        if live_energy(victim).is_none_or(|(current, _)| current <= 0.0) {
            return Err("FIRE target has invalid live energy".into());
        }

        let close_range = self
            .definition_tables
            .item_def(usize::from(weapon_id))
            .ok_or("FIRE lost its weapon definition")?
            .flags
            & ITEMF_CLOSE_RANGE
            != 0;
        let world = self.action_world_mut()?;
        let (shooter, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
        if !shooter.inventory_mut().system_mut().vystrel() {
            return Err("FIRE lost its loaded round".into());
        }
        let item = shooter.inventory().right_hand();
        let spent = item.ammo_loaded() == 0 && item.ammo_spare() <= 0;
        shooter.set_fire_held(true);
        let job = entity
            .game_init_state_mut()
            .action_manager
            .script_job
            .as_mut()
            .ok_or("lost FIRE order")?;
        job.cooldown_ms = weapon.cycle_ms;
        self.gameplay_tick
            .ballistics_fx
            .spawn_enemy_tracer(muzzle, torso);
        let hit = MissionHumanHit::Shot {
            power: weapon.power,
            part: ShotHitPart::Body,
            close_range,
        };
        let outcome = self.apply_mission_human_hit(state, report, Some(actor), target, hit)?;
        Ok(outcome == MissionHumanDamage::Killed || spent)
    }
}
