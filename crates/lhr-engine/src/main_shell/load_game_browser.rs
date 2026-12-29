//! Main Menu button hit-testing, verified scene selector, Freeride preset
//! cycling, and interactive Load Game slot browser (`Autosave` + `Slot 1..=5`).

use crate::{menu, MenuGameplayLaunch, FREERIDE_PRESETS, VERIFIED_SCENES};
use winit::keyboard::KeyCode;

/// Resolve one button's 800x600 design-space hit rectangle from `mainmenu.mnu`
/// using the exact layout offset used by `lhr_engine::menu::MenuUi`.
pub(crate) fn load_menu_item_rect(
    installation: &lhr_assets::Installation,
    item_id: u32,
) -> Option<[f32; 4]> {
    let bytes = installation.read("tables/menu/mainmenu.mnu").ok()?;
    let definition = lhr_assets::parse_menu_definition(&bytes).ok()?;
    let root = definition.items.first()?.rect;
    let item = definition
        .items
        .iter()
        .find(|item| item.kind == *b"ttub" && item.id == item_id)?;
    Some([
        root[0] + item.rect[0],
        root[1] + 40.0 + item.rect[1],
        item.rect[2],
        item.rect[3],
    ])
}

pub(crate) fn hit_menu_design_rect(
    rect: Option<[f32; 4]>,
    physical_pos: Option<[f32; 2]>,
    viewport: [u32; 2],
) -> bool {
    let (Some(rect), Some(physical)) = (rect, physical_pos) else {
        return false;
    };
    if viewport.contains(&0) || !physical.into_iter().all(f32::is_finite) {
        return false;
    }
    let design = menu::design_position(physical, viewport);
    design[0] >= rect[0]
        && design[0] < rect[0] + rect[2]
        && design[1] >= rect[1]
        && design[1] < rect[1] + rect[3]
}

pub(crate) fn build_scene_selector_overlay(
    selected_index: usize,
) -> lhr_engine::session_hud_overlay::SceneSelectorOverlay {
    let items = VERIFIED_SCENES
        .iter()
        .map(|(_, label)| (*label).to_string())
        .collect();
    lhr_engine::session_hud_overlay::SceneSelectorOverlay {
        title: "Výběr scény / mise".to_string(),
        items,
        selected_index: selected_index.min(VERIFIED_SCENES.len().saturating_sub(1)),
        footer_hint: "Šipky: Výběr  |  Enter: Spustit  |  Esc: Zavřít".to_string(),
    }
}

/// Outcome of feeding a key press into the Main Menu Scene Selector (`3` / `S`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SceneSelectorKeyOutcome {
    /// Key was not handled by the scene selector.
    Ignored,
    /// Selector opened, closed, or moved selection; menu overlay should refresh.
    RefreshOverlay,
    /// User pressed `Enter` on a verified scene; launch it as a live mission.
    Launch(MenuGameplayLaunch),
}

pub(crate) fn handle_scene_selector_key(
    open: &mut bool,
    selected_index: &mut usize,
    code: KeyCode,
) -> SceneSelectorKeyOutcome {
    if !*open {
        if matches!(code, KeyCode::KeyS | KeyCode::Digit3) {
            *open = true;
            *selected_index = (*selected_index).min(VERIFIED_SCENES.len().saturating_sub(1));
            return SceneSelectorKeyOutcome::RefreshOverlay;
        }
        return SceneSelectorKeyOutcome::Ignored;
    }
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *selected_index = (*selected_index + VERIFIED_SCENES.len() - 1) % VERIFIED_SCENES.len();
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *selected_index = (*selected_index + 1) % VERIFIED_SCENES.len();
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            let (scene_id, _) = VERIFIED_SCENES[*selected_index % VERIFIED_SCENES.len()];
            *open = false;
            if scene_id.eq_ignore_ascii_case("championship") {
                SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::RacingChampionship)
            } else {
                SceneSelectorKeyOutcome::Launch(MenuGameplayLaunch::CustomMission(
                    scene_id.to_string(),
                ))
            }
        }
        KeyCode::Escape | KeyCode::Digit3 => {
            *open = false;
            SceneSelectorKeyOutcome::RefreshOverlay
        }
        _ => SceneSelectorKeyOutcome::RefreshOverlay,
    }
}

pub(crate) fn cycle_freeride_preset(index: &mut usize) -> (&'static str, &'static str) {
    *index = (*index + 1) % FREERIDE_PRESETS.len();
    FREERIDE_PRESETS[*index]
}

/// Interactive Czech Main Menu Load Game Slot Browser (`Autosave` + `Slot 1..=5`)
/// backed by live metadata from `save_profile::list_profile_save_slots`.
#[derive(Clone, Debug)]
pub(crate) struct LoadGameBrowserState {
    pub(crate) profile_idx: u32,
    pub(crate) profile_name: String,
    pub(crate) slots: Vec<lhr_engine::save_profile::SaveSlotMetadata>,
    pub(crate) selected_index: usize,
    pub(crate) status_message: Option<String>,
}

impl LoadGameBrowserState {
    pub(crate) fn open(save_dir: &std::path::Path, profile_idx: u32, profile_name: String) -> Self {
        let slots = lhr_engine::save_profile::list_profile_save_slots(save_dir, profile_idx);
        let selected_index = slots.iter().position(|meta| meta.occupied).unwrap_or(0);
        Self {
            profile_idx,
            profile_name,
            slots,
            selected_index,
            status_message: None,
        }
    }

    pub(crate) fn refresh(&mut self, save_dir: &std::path::Path) {
        self.slots = lhr_engine::save_profile::list_profile_save_slots(save_dir, self.profile_idx);
        let total = self.slots.len() + 1;
        if self.selected_index >= total {
            self.selected_index = total.saturating_sub(1);
        }
    }

    pub(crate) fn to_overlay(&self) -> lhr_engine::session_hud_overlay::PauseMenuOverlay {
        let mut items: Vec<String> = self
            .slots
            .iter()
            .map(|meta| {
                if meta.occupied && meta.cash_usd > 0 {
                    format!("{} | ${}", meta.display_label, meta.cash_usd)
                } else {
                    meta.display_label.clone()
                }
            })
            .collect();
        items.push("Zpět".to_string());
        let footer_hint = if let Some(msg) = &self.status_message {
            format!("{msg}  |  Šipky: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět")
        } else {
            "Šipky / WASD: Výběr  |  Enter: Načíst  |  Del: Smazat  |  Esc: Zpět".to_string()
        };
        lhr_engine::session_hud_overlay::PauseMenuOverlay {
            title: format!("NAHRÁT HRU — {}", self.profile_name),
            selected_index: self.selected_index.min(items.len().saturating_sub(1)),
            items,
            footer_hint,
        }
    }
}

/// Outcome of feeding a key press into [`LoadGameBrowserState`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LoadGameBrowserKeyOutcome {
    RefreshOverlay,
    LoadSnapshot {
        slot_index: u32,
        snapshot: Box<lhr_engine::binary_savegame::BinarySaveSnapshot>,
    },
    CloseToMainMenu,
}

pub(crate) fn handle_load_game_browser_key(
    state: &mut LoadGameBrowserState,
    save_dir: &std::path::Path,
    code: KeyCode,
) -> LoadGameBrowserKeyOutcome {
    let total = state.slots.len() + 1;
    match code {
        KeyCode::Escape => LoadGameBrowserKeyOutcome::CloseToMainMenu,
        KeyCode::ArrowUp | KeyCode::KeyW => {
            state.selected_index = (state.selected_index + total - 1) % total;
            state.status_message = None;
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            state.selected_index = (state.selected_index + 1) % total;
            state.status_message = None;
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::Delete | KeyCode::Backspace => {
            if let Some(meta) = state.slots.get(state.selected_index) {
                let slot_index = meta.slot_index;
                match lhr_engine::save_profile::delete_profile_save_slot(
                    save_dir,
                    state.profile_idx,
                    slot_index,
                ) {
                    Ok(true) => {
                        state.refresh(save_dir);
                        state.status_message = Some(
                            if slot_index == lhr_engine::save_profile::AUTOSAVE_SLOT_INDEX {
                                "Autosave smazán".to_string()
                            } else {
                                format!("Slot {slot_index} smazán")
                            },
                        );
                    }
                    Ok(false) => {
                        state.status_message = Some("Pozice je již prázdná".to_string());
                    }
                    Err(err) => {
                        state.status_message = Some(format!("Chyba mazání: {err}"));
                    }
                }
            }
            LoadGameBrowserKeyOutcome::RefreshOverlay
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            let Some(meta) = state.slots.get(state.selected_index) else {
                return LoadGameBrowserKeyOutcome::CloseToMainMenu;
            };
            let slot_index = meta.slot_index;
            if !meta.occupied {
                state.status_message = Some("Vybraná pozice je prázdná".to_string());
                return LoadGameBrowserKeyOutcome::RefreshOverlay;
            }
            match lhr_engine::save_profile::load_binary_slot(
                save_dir,
                state.profile_idx,
                slot_index,
            )
            .and_then(|snapshot| {
                snapshot.validate_gameplay_restore()?;
                Ok(snapshot)
            }) {
                Ok(snapshot) => LoadGameBrowserKeyOutcome::LoadSnapshot {
                    slot_index,
                    snapshot: Box::new(snapshot),
                },
                Err(error) => {
                    eprintln!("Nepodařilo se načíst uloženou hru (slot {slot_index}): {error}");
                    state.status_message = Some("Chyba načtení uložené pozice".to_string());
                    LoadGameBrowserKeyOutcome::RefreshOverlay
                }
            }
        }
        _ => LoadGameBrowserKeyOutcome::RefreshOverlay,
    }
}
