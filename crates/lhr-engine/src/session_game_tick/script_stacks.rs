//! VM stacks survive a scene change, even without a carried player.
//! Their contents are values. No source-scene handles enter the next world.
#![forbid(unsafe_code)]

use super::GameplaySessionState;
use crate::actor_world::{ActorVtable, ActorWorld, ActorWorldError};
use crate::game_definition_tables::GameDefinitionTables;
use crate::game_housekeeping::{
    float_stack_pop, float_stack_push, GameInlineState, InterMissionStacks,
    CHARACTER_STACK_PROPERTY_ORDER, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R,
    NUM_HUMAN_PROPERTIES,
};
use crate::indicators::IndicatorsState;
use crate::inventory_system::InventorySystem;
use crate::original_program::{RuntimeView, ScriptStackCommand};
use crate::script_scheduler::ActorReferenceId;

pub(super) type ScriptStacks = InterMissionStacks<InventorySystem>;

#[cfg(test)]
impl GameplaySessionState {
    pub(in crate::mission_load_session) fn inventory_stack_depth(&self) -> usize {
        self.script_stacks.inventory_stack.len()
    }
}

impl ScriptStacks {
    pub(super) fn for_scene(&self) -> Self {
        Self {
            stacks_clear: false, // The target's own Init arms its first push.
            inventory_stack: self
                .inventory_stack
                .iter()
                .map(InventorySystem::clone_for_scene)
                .collect(),
            float_stack: self.float_stack.clone(),
            character_stack: self.character_stack.clone(),
        }
    }
}

fn actor_error(error: ActorWorldError) -> String {
    format!("mission stack actor: {error:?}")
}

impl GameplaySessionState {
    pub(in crate::mission_load_session) fn execute_mission_stack(
        &mut self,
        world: &mut ActorWorld,
        game: &mut GameInlineState,
        hud: Option<&mut IndicatorsState>,
        definitions: &GameDefinitionTables,
        fields: RuntimeView<'_>,
        command: ScriptStackCommand,
    ) -> Result<(), String> {
        use ScriptStackCommand::*;

        let actor = match command {
            PushFloat(reg) | PopFloat(reg) => {
                let value = fields
                    .floats
                    .as_mut()
                    .and_then(|bank| bank.get_mut(reg))
                    .ok_or("stack register outside the admitted float bank")?;
                if matches!(command, PushFloat(_)) {
                    self.script_stacks.prepare_live_push(game);
                    float_stack_push(&mut self.script_stacks, *value);
                } else {
                    float_stack_pop(&mut self.script_stacks, value);
                }
                return Ok(());
            }
            PushInventory(id) | PopInventory(id) | PushCharacter(id) | PopCharacter(id) => id,
        };
        let kind = world.state(actor).map_err(actor_error)?.vtable;
        if !matches!(kind, ActorVtable::Entity | ActorVtable::Player) {
            return Ok(());
        }
        let player = Some(actor) == game.get_player();
        match command {
            // mafia-re 2a0d9f5 game/mission/game.cpp:4876-4911. The cycle
            // and unconsumed console messages belong to the current session.
            PushInventory(_) => {
                let human = world.human(actor).map_err(actor_error)?;
                self.script_stacks.prepare_live_push(game);
                self.script_stacks
                    .inventory_stack
                    .push(human.inventory().system().clone_items());
            }
            PopInventory(_) => {
                // The native copy and removal precede SetInCar. A stale
                // vehicle or a failed definition read must leave the copied
                // inventory in the human, not in an uncommitted local.
                // mafia-re 2a0d9f5 game/mission/game.cpp:4891-4911.
                let stack = &mut self.script_stacks.inventory_stack;
                if let Some(saved) = stack.last_mut() {
                    let human = world.human_mut(actor).map_err(actor_error)?;
                    *human.inventory_mut().system_mut() = std::mem::take(saved);
                    stack.pop();
                    if player {
                        let seated = match human.car() {
                            Some(car) if human.seat() != -1 => {
                                world.state(car).map_err(actor_error)?.vtable == ActorVtable::Car
                            }
                            _ => false,
                        };
                        let current = world
                            .human_mut(actor)
                            .map_err(actor_error)?
                            .inventory_mut()
                            .system_mut();
                        if seated != current.in_car() {
                            // Only leaving the car with an occupied seat slot
                            // can require reading an item definition.
                            let items = if !seated && current.car_item().id != 0 {
                                definitions
                                    .script_inventory_items()
                                    .ok_or("stack item table unavailable")?
                            } else {
                                Vec::new()
                            };
                            // The native pop discards its local displacement list.
                            current.set_in_car(
                                seated,
                                (!seated).then_some(&mut Vec::new()),
                                &items,
                            );
                        }
                    }
                }
                // POP refreshes the hand even for an empty stack.
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5445-5453.
                world
                    .reset_npc_inventory_reload(actor)
                    .map_err(actor_error)?;
                if player {
                    self.bind_player_inventory(actor);
                }
            }
            PushCharacter(_) => {
                let human = world.human(actor).map_err(actor_error)?;
                self.script_stacks.prepare_live_push(game);
                self.script_stacks.character_stack.extend(
                    CHARACTER_STACK_PROPERTY_ORDER
                        .map(|property| human.current_properties.float_component(property)),
                );
            }
            PopCharacter(_) => {
                // The non-gameplay VM has no session death dispatcher. Keep
                // the consumed stack and restored banks on an interruption.
                if let Some(energy) = self.restore_character_energies(world, actor)? {
                    if energy < 0.01 {
                        return Err("character stack requires a live death dispatcher".into());
                    }
                    self.show_character_lives(world, actor, player, hud, true)?;
                }
            }
            PushFloat(_) | PopFloat(_) => {
                unreachable!("float command returned before actor resolution")
            }
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/mission/game.cpp:4951-5025. Only the five
    /// energy fields are restored. Changes to strength, driving etc. survive.
    pub(super) fn restore_character_energies(
        &mut self,
        world: &mut ActorWorld,
        actor: ActorReferenceId,
    ) -> Result<Option<f32>, String> {
        if !matches!(
            world.state(actor).map_err(actor_error)?.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Ok(None);
        }
        let stack = &mut self.script_stacks.character_stack;
        let Some(start) = stack.len().checked_sub(NUM_HUMAN_PROPERTIES) else {
            return Ok(None);
        };
        let human = world.human_mut(actor).map_err(actor_error)?;
        for (&value, property) in stack[start..]
            .iter()
            .zip(CHARACTER_STACK_PROPERTY_ORDER)
            .rev()
        {
            if (HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R).contains(&property) {
                human
                    .current_properties
                    .set_component_bits(property, value.to_bits());
            }
        }
        stack.truncate(start);
        Ok(Some(
            human
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY),
        ))
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:5010-5025 and
    // game/mission/C_program.cpp:4654-4669. A pop updates both indicators,
    // a property write prefers the player. Read the banks after Death.
    pub(super) fn show_character_lives(
        &mut self,
        world: &ActorWorld,
        actor: ActorReferenceId,
        player: bool,
        hud: Option<&mut IndicatorsState>,
        from_stack: bool,
    ) -> Result<(), String> {
        let human = world.human(actor).map_err(actor_error)?;
        let wingman = human.wingman();
        if player || wingman >= 0 {
            let energy = human
                .current_properties
                .float_component(HUMAN_PROPERTY_ENERGY);
            let maximum = human.properties.float_component(HUMAN_PROPERTY_ENERGY);
            let alive = !world.actor_dead(actor).map_err(actor_error)?;
            let value = crate::native_transform::ftol_low_word(energy / maximum * 100.0);
            let lives = if alive { value.max(1) } else { value } as u32;
            let panel = hud.ok_or("character indicators unavailable")?;
            if player {
                let lives = if from_stack {
                    (value as u32).max(u32::from(alive))
                } else {
                    lives
                };
                panel.player_set_lives(lives);
                if alive {
                    self.combat.player_health = lives.min(i32::MAX as u32) as i32;
                    self.combat.low_hp_danger = self.combat.player_health
                        <= crate::combat_gameplay::LOW_HP_DANGER_THRESHOLD;
                }
            }
            if wingman >= 0 && (from_stack || !player) {
                panel.player_set_wingman_lives(wingman as u32, lives);
            }
        }
        Ok(())
    }
}
