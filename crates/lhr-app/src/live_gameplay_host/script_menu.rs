//! Keyboard presentation for a VM-owned request. The cursor is local UI state.
//! Offers, slots and ammunition are read from their owners on every use.
#![forbid(unsafe_code)]

use super::{ElementState, HudTextLookup, KeyCode, MissionLoadSession, PauseMenuOverlay};
use lhr_assets::TextDb;
use lhr_engine::{
    game_mission_particles::TEXT_ITEM_NAMES,
    inventory_system::{GameItem, InventorySystem},
    mission_load_session::gun_shop::{GunShopAction, GunShopFeedback},
    player_actor::WEAPON_TEXT_BASE,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Closed,
    Stock,
    Inventory,
    Garage,
    Discard,
    Summary,
}

#[derive(Default)]
pub(super) struct MenuController {
    page: Page,
    row: usize,
    feedback: Option<GunShopFeedback>,
    garage_variants: Option<Result<Vec<u32>, String>>,
}

impl MenuController {
    pub fn is_open(&self) -> bool {
        self.page != Page::Closed
    }

    /// Synchronous in the original loop. Our caller suspends simulation and
    /// scene replacement until the player has answered this particular request.
    pub fn refresh(&mut self, session: &mut MissionLoadSession) {
        let page = if session.gun_shop_request().is_some() {
            if self.page == Page::Inventory {
                Page::Inventory
            } else {
                Page::Stock
            }
        } else if session.garage_manager_request().is_some() {
            Page::Garage
        } else if session.garage_end_request().is_some() {
            Page::Discard
        } else if session.pending_mission_change().is_some() || session.campaign_finished() {
            match session.garage_summary() {
                Some(diff) if diff.needs_menu() => Page::Summary,
                Some(_) => {
                    // A change in the order of the slots still updates shown_cars.
                    session.finish_garage_summary();
                    Page::Closed
                }
                None => Page::Closed,
            }
        } else {
            Page::Closed
        };
        // mafia-re 2a0d9f5 game/ui/g_m_func.cpp:2406-2410. Start
        // on Close, then retain the clicked car across repeated toggles.
        let opening_garage = page == Page::Garage && self.page != page;
        self.select_page(page);
        if opening_garage {
            if let Some(request) = session.garage_manager_request() {
                self.row = request.cars.len();
                self.garage_variants = Some(session.garage_manager_variants());
            }
        }
    }

    fn select_page(&mut self, page: Page) {
        if self.page != page {
            *self = Self {
                page,
                ..Default::default()
            };
        }
    }

    fn scroll(&mut self, up: bool, len: usize) {
        self.feedback = None;
        self.row = match (up, len) {
            (_, 0) => 0,
            (true, n) => self.row.checked_sub(1).unwrap_or(n - 1).min(n - 1),
            (false, n) => (self.row + 1) % n,
        };
    }

    pub fn handle_key(
        &mut self,
        session: &mut MissionLoadSession,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        synthetic: bool,
    ) -> Result<(), String> {
        if !self.is_open() || synthetic || state != ElementState::Pressed {
            return Ok(());
        }
        let confirm = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter);
        let shop = matches!(self.page, Page::Stock | Page::Inventory);
        if matches!(
            code,
            KeyCode::ArrowUp | KeyCode::KeyW | KeyCode::ArrowDown | KeyCode::KeyS
        ) {
            let up = matches!(code, KeyCode::ArrowUp | KeyCode::KeyW);
            self.scroll(up, self.rows(session)?.len());
        } else if repeat {
            // A held confirmation must not remove multiple items or accept
            // the next dialog opened by a continuation.
            return Ok(());
        } else if self.page == Page::Garage
            && (confirm || code == KeyCode::Space)
            && session
                .garage_manager_request()
                .is_some_and(|request| self.row < request.cars.len())
        {
            session.toggle_garage_manager_car(self.row)?;
        } else if self.page == Page::Discard && confirm {
            session.discard_garage_car(self.row)?;
            self.refresh(session);
            if self.page == Page::Discard {
                self.row = self.row.min(self.rows(session)?.len().saturating_sub(1));
            }
        } else if code == KeyCode::Escape || (confirm && !shop) {
            match self.page {
                Page::Stock | Page::Inventory => session.close_gun_shop()?,
                Page::Garage => session.close_garage_manager()?,
                Page::Summary => session.finish_garage_summary(),
                Page::Discard | Page::Closed => return Ok(()),
            }
            self.select_page(Page::Closed);
            self.refresh(session);
        } else if shop
            && matches!(
                code,
                KeyCode::Tab | KeyCode::ArrowLeft | KeyCode::ArrowRight
            )
        {
            self.select_page(if self.page == Page::Stock {
                Page::Inventory
            } else {
                Page::Stock
            });
        } else if confirm {
            if let Some(Row::Item { action, .. }) = self.rows(session)?.get(self.row).copied() {
                self.feedback = Some(session.gun_shop_action(action)?);
                self.row = self.row.min(self.rows(session)?.len().saturating_sub(1));
            }
        }
        Ok(())
    }

    fn rows(&self, session: &MissionLoadSession) -> Result<Vec<Row>, String> {
        Ok(match self.page {
            Page::Stock => session
                .gun_shop_request()
                .ok_or("lost gun shop request")?
                .weapons
                .iter()
                .map(|&id| Row::Item {
                    item: GameItem::new(id, 0, 0),
                    action: GunShopAction::Take(id),
                })
                .collect(),
            Page::Inventory => inventory_rows(session.gun_shop_inventory()?),
            Page::Garage => {
                let request = session
                    .garage_manager_request()
                    .ok_or("lost garage request")?;
                let mut rows = Vec::with_capacity(request.cars.len() + 1);
                for (index, entry) in request.cars.iter().enumerate() {
                    let label = if request.protected(entry) {
                        if entry.actor.is_some() {
                            "Aktuální"
                        } else {
                            "Mimo scénu"
                        }
                    } else if session.garage_manager_occupied(entry)? {
                        "Obsazeno"
                    } else if request.marked(index) {
                        "Vyřadit"
                    } else if entry.slot.is_some() {
                        "Garáž"
                    } else {
                        "Mise"
                    };
                    rows.push(Row::Car {
                        descriptor: entry.car,
                        label,
                    });
                }
                rows.push(Row::CloseGarage);
                rows
            }
            Page::Discard => {
                let request = session
                    .garage_end_request()
                    .ok_or("lost garage discard request")?;
                request
                    .cars
                    .iter()
                    .map(|entry| Row::Car {
                        descriptor: entry.car,
                        label: if request.protected(entry) {
                            "Odjíždíš"
                        } else if entry.slot.is_some() {
                            "Garáž"
                        } else {
                            "Mise"
                        },
                    })
                    .collect()
            }
            Page::Summary => {
                let changes = session.garage_summary().ok_or("lost garage summary")?;
                changes
                    .added
                    .into_iter()
                    .map(|descriptor| Row::Car {
                        descriptor,
                        label: "Přidáno",
                    })
                    .chain(changes.removed.into_iter().map(|descriptor| Row::Car {
                        descriptor,
                        label: "Odebráno",
                    }))
                    .collect()
            }
            Page::Closed => Vec::new(),
        })
    }

    pub fn overlay(
        &self,
        session: &MissionLoadSession,
        texts: Option<&TextDb>,
    ) -> Result<PauseMenuOverlay, String> {
        let (title, help) = match self.page {
            Page::Stock => ("ZBROJÍŘ", "Enter vzít   Tab výbava   Esc odejít"),
            Page::Inventory => ("MOJE VÝBAVA", "Enter vrátit   Tab nabídka   Esc odejít"),
            Page::Garage => ("GARÁŽ", "Enter označit / zrušit   Esc potvrdit a zavřít"),
            Page::Discard => ("PLNÁ GARÁŽ", "Šipky vybrat   Enter vyřadit vůz"),
            Page::Summary => ("ZMĚNY V GARÁŽI", "Enter pokračovat"),
            Page::Closed => return Err("cannot draw a closed script menu".into()),
        };
        let variants = self
            .garage_variants
            .as_ref()
            .map(Result::as_ref)
            .transpose()
            .map_err(Clone::clone)?;
        let mut items: Vec<_> = self
            .rows(session)?
            .into_iter()
            .enumerate()
            .map(|(index, row)| match row {
                Row::Item { item, action } => item_label(item, action, texts),
                Row::CloseGarage => {
                    if index == 0 {
                        "Garáž je prázdná   Zavřít".into()
                    } else if session
                        .garage_manager_request()
                        .is_some_and(|request| (0..index).any(|row| request.marked(row)))
                    {
                        "Vyřadit označené a zavřít".into()
                    } else {
                        "Zavřít".into()
                    }
                }
                Row::Car { descriptor, label } => {
                    let (display, variant) =
                        if let Some(&color) = variants.and_then(|rows| rows.get(index)) {
                            (descriptor, color)
                        } else {
                            session.garage_end_name(index).unwrap_or((descriptor, 0))
                        };
                    let raw = session.car_database().get_car_name(display);
                    let name = lhr_assets::decode_windows1250(raw)
                        .unwrap_or_else(|_| String::from_utf8_lossy(raw).into_owned());
                    match texts.and_then(|db| db.lookup_hud_text(variant)) {
                        Some(color) => format!("{label}  {name} {color}"),
                        _ => format!("{label}  {name}"),
                    }
                }
            })
            .collect();
        if items.is_empty() {
            items.push(
                match self.page {
                    Page::Inventory => "Nic u sebe nemáš",
                    _ => "Nabídka je prázdná",
                }
                .to_owned(),
            );
        }
        let footer_hint = match self.feedback {
            Some(GunShopFeedback::AlreadyHaveWeapon) => {
                localized(texts, 0x52b, "Tuhle zbraň už máš")
            }
            Some(GunShopFeedback::NoRoom) => localized(texts, 0x529, "Nemáš dost místa"),
            Some(GunShopFeedback::Updated) if self.page == Page::Stock => {
                "Převzato   Tab výbava   Esc odejít".into()
            }
            Some(GunShopFeedback::Updated) => "Vráceno   Tab nabídka   Esc odejít".into(),
            None => help.to_owned(),
        };
        Ok(PauseMenuOverlay {
            title: title.into(),
            selected_index: self.row.min(items.len() - 1),
            items,
            footer_hint,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Row {
    CloseGarage,
    Item {
        item: GameItem,
        action: GunShopAction,
    },
    Car {
        descriptor: u32,
        label: &'static str,
    },
}

fn inventory_rows(inventory: &InventorySystem) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |item: &GameItem, action| {
        if item.id != 0 {
            rows.push(Row::Item {
                item: *item,
                action,
            });
        }
    };
    add(inventory.right_hand(), GunShopAction::DropHand);
    add(inventory.big_weapon(), GunShopAction::DropCoat);
    for (slot, item) in inventory.pockets().iter().enumerate() {
        add(item, GunShopAction::DropPocket(slot));
    }
    for (slot, item) in inventory
        .items()
        .iter()
        .take(inventory.num_items() as usize)
        .enumerate()
    {
        add(item, GunShopAction::DropItem(slot));
    }
    rows
}

fn localized(texts: Option<&TextDb>, id: u32, fallback: &str) -> String {
    texts
        .and_then(|db| db.lookup_hud_text(id))
        .unwrap_or_else(|| fallback.to_owned())
}

fn item_label(item: GameItem, action: GunShopAction, texts: Option<&TextDb>) -> String {
    let id = u32::from(item.id);
    let name = texts
        .and_then(|db| {
            db.lookup_hud_text(WEAPON_TEXT_BASE + id)
                .or_else(|| db.lookup_hud_text(TEXT_ITEM_NAMES + id))
        })
        .unwrap_or_else(|| format!("Předmět {id}"));
    let place = match action {
        GunShopAction::Take(_) => return name,
        GunShopAction::DropHand => "V ruce",
        GunShopAction::DropCoat => "Kabát",
        GunShopAction::DropPocket(_) => "Kapsa",
        GunShopAction::DropItem(_) => "Výbava",
    };
    if item.ammo_loaded > 0 || item.ammo_spare > 0 {
        format!(
            "{place}  {name}  {} / {}",
            item.ammo_loaded, item.ammo_spare
        )
    } else {
        format!("{place}  {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_wraps_and_page_changes_clear_old_feedback() {
        let mut ui = MenuController::default();
        ui.select_page(Page::Stock);
        ui.scroll(true, 8);
        assert_eq!(ui.row, 7);
        ui.scroll(false, 8);
        assert_eq!(ui.row, 0);
        ui.scroll(false, 8);
        ui.feedback = Some(GunShopFeedback::NoRoom);
        ui.select_page(Page::Stock);
        assert_eq!(ui.row, 1);
        assert!(ui.feedback.is_some());
        ui.select_page(Page::Inventory);
        assert_eq!(ui.row, 0);
        assert!(ui.feedback.is_none());
        ui.scroll(true, 0);
        assert_eq!(ui.row, 0);
    }

    #[test]
    fn return_action_keeps_the_physical_slot_across_empty_pockets() {
        let mut inventory = InventorySystem::new();
        let hand = GameItem::new(4, 3, 7);
        let pocket = GameItem::new(8, 2, 0);
        *inventory.right_hand_mut() = hand;
        *inventory.pocket_mut(2).unwrap() = pocket;
        assert_eq!(
            inventory_rows(&inventory),
            vec![
                Row::Item {
                    item: hand,
                    action: GunShopAction::DropHand
                },
                Row::Item {
                    item: pocket,
                    action: GunShopAction::DropPocket(2)
                },
            ]
        );
        assert_eq!(
            item_label(hand, GunShopAction::DropHand, None),
            "V ruce  Předmět 4  3 / 7"
        );
    }
}
