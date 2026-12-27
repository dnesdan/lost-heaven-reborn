//! C_program::Process inventory arms, Game.exe RVA 0x6d3b0.
//! mafia-re 2a0d9f5 game/mission/C_program.cpp:3915-4046,4562-4576,
//! 5008-5015,5475-5497,8526-8539,8613-8628. This binds the inventory operations.
//! Weapon-model attachment, animation and entity AI choice have separate owners.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, Process, ResetState, RuntimeBackend, RuntimeEffect, RuntimeError};
use crate::inventory_system::{
    GameItem, InventorySystem, ItemDef, GAMEITEM_SPECIAL_ACTION, ITEMF_WEAPON,
};
use crate::script_lookup::{ScriptHumanInventory, ScriptItemDefinitions};

#[derive(Clone, Copy)]
enum Query {
    CanAdd(u32),
    Has(u32),
    AnyWeapon { hand_only: bool },
    RightHand,
}

#[derive(Clone, Copy)]
enum Command {
    Add(GameItem),
    Remove(u16),
    Activate(u32),
    Throw(u32),
    SetBigSlot(bool),
    Holster,
    Clear,
    Read { register: i32, query: Query },
}

fn target(
    backend: &mut impl RuntimeBackend,
    actor: ActorReferenceId,
) -> Result<Option<ScriptHumanInventory<'_>>, RuntimeError> {
    backend
        .lookup_world()
        .and_then(|world| world.human_inventory(actor))
        .map_err(RuntimeError::Lookup)
}

fn definitions(items: Option<&dyn ScriptItemDefinitions>) -> Result<&[ItemDef], RuntimeError> {
    items
        .and_then(ScriptItemDefinitions::items)
        .ok_or(RuntimeError::Domain(
            "inventory item definitions unavailable",
        ))
}

impl Query {
    fn read(
        self,
        inventory: &InventorySystem,
        items: Option<&dyn ScriptItemDefinitions>,
    ) -> Result<u16, RuntimeError> {
        Ok(match self {
            Self::CanAdd(id) => {
                // HaveSpaceFor rejects ids 0 and 1 before reading the table.
                u16::from(
                    id > u32::from(GAMEITEM_SPECIAL_ACTION)
                        && inventory.have_space_for(id, true, definitions(items)?),
                )
            }
            Self::Has(id) => u16::from(inventory.is_in(id, false)),
            Self::AnyWeapon { hand_only } => {
                u16::from(inventory.have_some_weapon(hand_only, ITEMF_WEAPON, definitions(items)?))
            }
            Self::RightHand => inventory.right_hand().id,
        })
    }
}

impl<B: RuntimeBackend> Process<'_, B> {
    fn inventory_command(
        &self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<(i32, Command), RuntimeError> {
        // ADD, DEL and THROW construct a ushort S_GameItem.id. SelectByID,
        // HaveSpaceFor and IsIn (also before THROW) take the full word.
        Ok(match opcode {
            59 => {
                let [actor, id, loaded, spare] = self.quad_payload(state)?;
                (
                    actor,
                    Command::Add(GameItem::from_weapon_parts(id as u16, loaded, spare)),
                )
            }
            60 | 62 => {
                let words = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.remaining_parameter())
                    .map(|parameter| parameter.values());
                let Some(&[Some(actor), Some(second), Some(third)]) = words else {
                    return Err(RuntimeError::Domain("inventory triple unavailable"));
                };
                let (register, query) = if opcode == 60 {
                    (third, Query::CanAdd(second as u32))
                } else {
                    (second, Query::Has(third as u32))
                };
                (actor, Command::Read { register, query })
            }
            61 | 63..=66 | 99 | 156 => {
                let [actor, value] = self.pair_ints(state)?;
                let command = match opcode {
                    61 => Command::Remove(value as u16),
                    63 => Command::Activate(value as u32),
                    64 | 65 => Command::Read {
                        register: value,
                        query: Query::AnyWeapon {
                            hand_only: opcode == 64,
                        },
                    },
                    66 => Command::Read {
                        register: value,
                        query: Query::RightHand,
                    },
                    99 => Command::SetBigSlot(value != 0),
                    156 => Command::Throw(value as u32),
                    _ => unreachable!(),
                };
                (actor, command)
            }
            118 => (self.value_at(state)?, Command::Holster),
            386 => (self.value_at(state)?, Command::Clear),
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        })
    }

    pub(super) fn dispatch_inventory(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        let (actor_register, command) = self.inventory_command(state, opcode)?;
        let valid_output = |register: i32| register >= 0 && (register as u32) < *self.float_count;

        // ISWEAPON alone clears the destination before attempting actor
        // resolution. The other reads leave it intact on a type/register miss.
        if let Command::Read {
            register,
            query: Query::Has(_),
        } = command
        {
            if !valid_output(register) {
                return Ok(());
            }
            let slot = self
                .floats
                .as_deref_mut()
                .and_then(|bank| bank.get_mut(register as usize))
                .ok_or(RuntimeError::Domain("inventory float register unavailable"))?;
            *slot = 0.0;
        }
        // SET8SLOT's PC guard admits a one-past-end read. Never access a
        // register beyond the actual declared bank or fall back to the owner.
        if actor_register < 0 || actor_register as u32 >= *self.actor_count {
            return Ok(());
        }
        let slot = self
            .actors
            .as_deref()
            .and_then(|bank| bank.get(actor_register as usize))
            .ok_or(RuntimeError::Domain("inventory actor register unavailable"))?;
        let Some(&actor) = slot
            .reference()
            .map_err(|_| RuntimeError::Domain("inventory actor register uninitialized"))?
        else {
            return Ok(());
        };
        // Do_Holster checks carried objects before querying GetPlayer.
        // Reborrow the same scoped actor after that game-owner read.
        let is_player = if matches!(command, Command::Holster) {
            let Some(owner) = target(self.backend, actor)? else {
                return Ok(());
            };
            if owner.holster_requires_carry_drop {
                return Err(RuntimeError::Domain("holster carry drop owner unavailable"));
            }
            self.backend.script_player()? == Some(actor)
        } else {
            false
        };
        let Some(target) = target(self.backend, actor)? else {
            return Ok(());
        };
        let items = target.definitions;
        let (inventory, drops) = target.inventory.script_slots_and_drops();
        let previous_hand = inventory.right_hand().id;
        let initial_drops = drops.len();
        // Each operation can displace at most one item. Secure its storage
        // before mutating slots because the shared drop sink is best effort.
        let may_drop = match command {
            Command::Activate(id) => {
                inventory.right_hand().id != 0 && u32::from(inventory.right_hand().id) != id
            }
            Command::Holster => !is_player && inventory.right_hand().id != 0,
            Command::SetBigSlot(false) => inventory.big_weapon().id != 0,
            Command::Throw(id) => inventory.is_in(id, false),
            _ => false,
        };
        if may_drop {
            drops
                .try_reserve(1)
                .map_err(|_| RuntimeError::Domain("inventory drop storage unavailable"))?;
        }
        match command {
            Command::Read { register, query } => {
                if valid_output(register) {
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(register as usize))
                        .ok_or(RuntimeError::Domain("inventory float register unavailable"))?;
                    *slot = f32::from(query.read(inventory, items)?);
                }
            }
            Command::Add(mut item) => {
                // Insert can return false after transferring part of the
                // ammunition. The script discards the excess either way.
                if item.id != 0 {
                    inventory.insert(&mut item, false, definitions(items)?);
                }
            }
            Command::Remove(id) => {
                inventory.remove(&GameItem::new(id, 0, 0), None);
            }
            Command::Throw(id) => {
                if may_drop {
                    inventory.remove(&GameItem::new(id as u16, 0, 0), Some(drops));
                }
            }
            Command::Activate(id) => {
                // SelectByID never consults flags on a miss or on a draw
                // into an empty hand.
                let already_held = u32::from(inventory.right_hand().id) == id;
                let in_car = inventory.in_car() && u32::from(inventory.car_item().id) == id;
                if !already_held && (inventory.is_in(id, false) || in_car) {
                    let defs = if inventory.right_hand().id == 0 {
                        &[][..]
                    } else {
                        definitions(items)?
                    };
                    inventory.select_by_id(id, Some(drops), defs);
                }
            }
            Command::Holster => {
                // mafia-re 2a0d9f5 game/actors/C_human.cpp:7604-7623.
                if inventory.right_hand().id != 0 {
                    inventory.holster(Some(drops), false, is_player, definitions(items)?);
                }
            }
            Command::SetBigSlot(enabled) => {
                inventory
                    .try_set_can_have_big_weapon(enabled, Some(drops), || definitions(items))?;
            }
            Command::Clear => inventory.clear(),
        }
        // ADD, DEL, ACTIVATE and CLEAR refresh even on an unchanged hand.
        // THROW refreshes only after handing its displaced item to the world.
        // A query or a capacity-only SET8SLOT never takes over player input.
        let displaced = drops.len() != initial_drops;
        let refresh = match command {
            Command::Add(_) | Command::Remove(_) | Command::Activate(_) | Command::Clear => true,
            Command::Holster | Command::SetBigSlot(_) => inventory.right_hand().id != previous_hand,
            Command::Read { .. } | Command::Throw(_) => false,
        };
        if refresh {
            self.effect(state, RuntimeEffect::InventoryWritten(actor))?;
        }
        if displaced {
            // Synchronous with the mutation. Do not retry an earlier
            // interrupted command's drops on a later call for this actor.
            self.backend.drop_script_items(actor, initial_drops)?;
            if matches!(command, Command::Throw(_)) {
                self.effect(state, RuntimeEffect::InventoryWritten(actor))?;
            }
        }
        if let Command::SetBigSlot(enabled) = command {
            self.effect(
                state,
                RuntimeEffect::HumanSet8Slot {
                    human: actor.identity(),
                    enabled,
                },
            )?;
        }
        Ok(())
    }
}
