//! Script-facing GM_GunShop. The original inventory stays in ActorWorld.
//! The menu captures a scoped human reference and the offered IDs only.
#![forbid(unsafe_code)]

use super::script_menu::{MenuState, ScriptMenuSession};
use super::MissionLoadSession;
use crate::actor_world::ActorWorld;
use crate::game_mission_particles::GUNSHOP_MAX_WEAPONS;
use crate::inventory_system::{
    GameItem, InventorySystem, GAMEITEM_FIRST, INVENTORY_BIG_WEAPON, INVENTORY_HAND,
    INVENTORY_ITEM, INVENTORY_POCKET, ITEMF_NOT_SOLD,
};
use crate::original_program::{GunShopStatus, RuntimeError, ScriptGunShopCall, ScriptMenuTicket};
use crate::script_lookup::ScriptItemDefinitions;
use crate::script_scheduler::ActorReferenceId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GunShopRequest {
    pub(super) ticket: ScriptMenuTicket,
    pub owner: Option<ActorReferenceId>,
    pub pc: u32,
    /// The human whose inventory was passed to the menu on entry.
    pub player: ActorReferenceId,
    /// Offered game item IDs in table order, independent of occupied slots.
    pub weapons: Vec<u16>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GunShopAction {
    /// An offered item ID, not its row index.
    Take(u16),
    DropHand,
    DropPocket(usize),
    DropCoat,
    DropItem(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GunShopFeedback {
    Updated,
    /// GM_SimpleMessage with text 0x52b. Ammunition may have changed.
    AlreadyHaveWeapon,
    /// GM_SimpleMessage with title 0x528 and text 0x529.
    NoRoom,
}

impl ScriptMenuSession {
    /// mafia-re 2a0d9f5 game/ui/g_m_func.cpp:2041-2066 (GAME RVA 0x1e3610).
    /// Sale depends on ITEMF_NOT_SOLD alone, including nonweapon items.
    pub(crate) fn gun_shop(
        &mut self,
        world: &ActorWorld,
        definitions: Option<&dyn ScriptItemDefinitions>,
        call: &ScriptGunShopCall,
    ) -> Result<GunShopStatus, RuntimeError> {
        let (ticket, player) = match call {
            ScriptGunShopCall::Open { ticket, player } => (ticket, *player),
            ScriptGunShopCall::Resume(ticket) => {
                if self.take_return(ticket)? {
                    return Ok(GunShopStatus::Returned);
                }
                return match &self.state {
                    MenuState::GunShop(request) if request.ticket == *ticket => {
                        Ok(GunShopStatus::Open)
                    }
                    _ => Err(RuntimeError::Domain("gun shop caller unavailable")),
                };
            }
        };
        if !matches!(self.state, MenuState::Idle) {
            return Err(RuntimeError::Domain("another script menu owns the session"));
        }
        world.human(player).map_err(|error| {
            RuntimeError::Effect(format!("gun shop inventory owner: {error:?}"))
        })?;
        let items =
            definitions
                .and_then(ScriptItemDefinitions::items)
                .ok_or(RuntimeError::Domain(
                    "gun shop item definitions unavailable",
                ))?;
        let mut weapons = Vec::new();
        for (index, item) in items.iter().enumerate().skip(usize::from(GAMEITEM_FIRST)) {
            if item.flags & ITEMF_NOT_SOLD != 0 {
                continue;
            }
            if weapons.len() == GUNSHOP_MAX_WEAPONS {
                return Err(RuntimeError::Domain("gun shop offer list exceeds capacity"));
            }
            weapons.push(
                u16::try_from(index).map_err(|_| {
                    RuntimeError::Domain("gun shop item ID exceeds inventory width")
                })?,
            );
        }
        self.state = MenuState::GunShop(GunShopRequest {
            ticket: ticket.clone(),
            owner: ticket.owner(),
            pc: ticket.pc(),
            player,
            weapons,
        });
        Ok(GunShopStatus::Open)
    }
}

impl MissionLoadSession {
    pub fn gun_shop_request(&self) -> Option<&GunShopRequest> {
        match &self.script_menu.state {
            MenuState::GunShop(request) => Some(request),
            _ => None,
        }
    }

    /// Query again after each click, including when a message was opened.
    pub fn gun_shop_inventory(&self) -> Result<&InventorySystem, String> {
        self.open_terminal_guard()?;
        let player = self.gun_shop_request().ok_or("no gun shop request")?.player;
        let world = &self
            .loader
            .as_ref()
            .ok_or("gun shop world unavailable")?
            .content
            .actors
            .world;
        let human = world
            .human(player)
            .map_err(|error| format!("gun shop inventory owner: {error:?}"))?;
        Ok(human.inventory().system())
    }

    /// The inventory-changing branches of GM_GunShop::OnClick (GAME RVA
    /// 0x1e3700), mafia-re 2a0d9f5 game/ui/g_m_func.cpp:2072-2116.
    /// A drop removes the clicked place. It never spawns a world pickup.
    pub fn gun_shop_action(&mut self, action: GunShopAction) -> Result<GunShopFeedback, String> {
        self.open_terminal_guard()?;
        let MenuState::GunShop(request) = &self.script_menu.state else {
            return Err("no gun shop request".into());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("gun shop world unavailable")?
            .content
            .actors
            .world;
        let human = world
            .human_mut(request.player)
            .map_err(|error| format!("gun shop inventory owner: {error:?}"))?;
        let inventory = human.inventory_mut().system_mut();
        let (index, place) = match action {
            GunShopAction::Take(id) => {
                if request.weapons.binary_search(&id).is_err() {
                    return Err("item is not offered by this gun shop".into());
                }
                // The menu retained the ID, not the ammunition limits.
                let items = self
                    .definition_tables
                    .script_inventory_items()
                    .ok_or("gun shop item definitions unavailable")?;
                let definition = items
                    .get(usize::from(id))
                    .ok_or("gun shop item unavailable")?;
                let mut item =
                    GameItem::new(id, definition.ammo_max as i32, definition.spare_max as i32);
                // Insert can transfer ammunition while returning false.
                // IsIn is intentionally queried only after that operation.
                return Ok(if inventory.insert(&mut item, false, &items) {
                    GunShopFeedback::Updated
                } else if inventory.is_in(u32::from(id), false) {
                    GunShopFeedback::AlreadyHaveWeapon
                } else {
                    GunShopFeedback::NoRoom
                });
            }
            GunShopAction::DropHand if inventory.right_hand().id != 0 => (0, INVENTORY_HAND),
            GunShopAction::DropCoat if inventory.big_weapon().id != 0 => (0, INVENTORY_BIG_WEAPON),
            GunShopAction::DropPocket(i)
                if inventory.pocket(i).is_some_and(|item| item.id != 0) =>
            {
                (i as u32, INVENTORY_POCKET)
            }
            GunShopAction::DropItem(i)
                if i < inventory.num_items() as usize
                    && inventory.item(i).is_some_and(|item| item.id != 0) =>
            {
                (i as u32, INVENTORY_ITEM)
            }
            _ => return Err("gun shop inventory place is empty or invalid".into()),
        };
        inventory.remove_by_idx(index, place);
        Ok(GunShopFeedback::Updated)
    }

    pub fn close_gun_shop(&mut self) -> Result<(), String> {
        self.close_gun_shop_with(Self::refresh_gun_shop_weapon_model)
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4556-4560. The post-menu
    /// GetPlayer is a new read, even if the shop's inventory was redirected.
    pub(super) fn close_gun_shop_with(
        &mut self,
        refresh_weapon: impl FnOnce(&mut Self, ActorReferenceId) -> Result<(), String>,
    ) -> Result<(), String> {
        self.open_terminal_guard()?;
        let ticket = self
            .gun_shop_request()
            .ok_or("no gun shop request")?
            .ticket
            .clone();
        self.return_script_menu(ticket, |session| {
            session
                .indicators
                .as_mut()
                .ok_or("gun shop indicators unavailable")?
                .console_clear();
            let player = session
                .game_inline
                .get_player()
                .ok_or("gun shop return player unavailable")?;
            let world = &session
                .loader
                .as_ref()
                .ok_or("gun shop world unavailable")?
                .content
                .actors
                .world;
            world
                .human(player)
                .map_err(|error| format!("gun shop return player: {error:?}"))?;
            refresh_weapon(session, player)
        })
    }
}
