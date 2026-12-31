#![forbid(unsafe_code)]
//! Day 4 VC6 Parity Port — Racing Menu (`game/ui/g_m_race.cpp` + `game/ui/g_m_race.h`, `Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 56 missing VC6-matched functions across:
//! - `game/ui/g_m_race.h` (17 `OnBeforeCreate` methods):
//!   - `GM_Racing::OnBeforeCreate` (`0x549ce0`, RVA `0x149ce0`)
//!   - `GM_SingleRace::OnBeforeCreate` (`0x5e4a20`, RVA `0x1e4a20`)
//!   - `GM_SelectCircuit::OnBeforeCreate` (`0x5e5030`, RVA `0x1e5030`)
//!   - `GM_SelectCarManufacturer::OnBeforeCreate` (`0x5e1db0`, RVA `0x1e1db0`)
//!   - `GM_SelectCarModel::OnBeforeCreate` (`0x5e5610`, RVA `0x1e5610`)
//!   - `GM_SelectCarModification::OnBeforeCreate` (`0x5e5a10`, RVA `0x1e5a10`)
//!   - `GM_SelectOpponents::OnBeforeCreate` (`0x5e5050`, RVA `0x1e5050`)
//!   - `GM_SingleRaceSecond::OnBeforeCreate` (`0x5e4b80`, RVA `0x1e4b80`)
//!   - `GM_SingleRaceResults::OnBeforeCreate` (`0x556f30`, RVA `0x156f30`)
//!   - `GM_DamageDifficulty::OnBeforeCreate` (`0x5564d0`, RVA `0x1564d0`)
//!   - `GM_Championship::OnBeforeCreate` (`0x5e4a40`, RVA `0x1e4a40`)
//!   - `GM_SelectInRound::OnBeforeCreate` (`0x5e4d20`, RVA `0x1e4d20`)
//!   - `GM_ChampionshipRace::OnBeforeCreate` (`0x5e4d30`, RVA `0x1e4d30`)
//!   - `GM_GameMenuRacing::OnBeforeCreate` (`0x549910`, RVA `0x149910`)
//!   - `GM_ChampionshipResults::OnBeforeCreate` (`0x556f40`, RVA `0x156f40`)
//!   - `GM_SelectChampCarManufacturer::OnBeforeCreate` (`0x5e7870`, RVA `0x1e7870`)
//!   - `GM_BonusCar::OnBeforeCreate` (`0x556f50`, RVA `0x156f50`)
//! - `game/ui/g_m_race.cpp` (39 menu lifecycle/event methods):
//!   - `GM_Racing::OnClick` (`0x5e4920`, RVA `0x1e4920`)
//!   - `GM_SingleRace::{OnCreate, OnClick, OnTick, OnCloseChild}`
//!   - `GM_SelectCircuit::{OnCreate, OnClick, OnChange}`
//!   - `GM_SelectCarManufacturer::OnClick`
//!   - `GM_SelectChampCarManufacturer::OnCloseChild` (folded with `GM_SelectCarManufacturer::OnCloseChild`)
//!   - `GM_SelectCarModel::{OnClose, OnCloseChild, OnClick, OnChange}`
//!   - `GM_SelectCarModification::OnCreate`
//!   - `GM_SelectOpponents::{OnCreate, OnCloseChild, OnClick}`
//!   - `GM_SingleRaceSecond::{OnCreate, OnClick}`
//!   - `GM_SingleRaceResults::{OnCreate, OnClick, OnTick}`
//!   - `GM_ChampionshipResults::{OnCreate, OnClick, OnKey}` (OnKey folded with `GM_SingleRaceResults::OnKey`)
//!   - `GM_DamageDifficulty::{OnCreate, OnClick}`
//!   - `GM_Championship::{OnCreate, OnClick}`
//!   - `GM_SelectInRound::{OnCreate, OnClick, OnTick}` (OnTick folded with `GM_Championship::OnTick`)
//!   - `GM_ChampionshipRace::{OnCreate, OnClick, OnCloseChild}`
//!   - `GM_GameMenuRacing::OnClick`
//!   - `GM_BonusCar::{OnCreate, OnClick}`

use std::collections::BTreeMap;

// ============================================================================
// Constants (exact Game.exe / mafia-re VC6 values from g_m_race.h/.cpp, g_menu.h, racing.h)
// ============================================================================

/// Menu flag: draw parent menu underneath (`g_menu.h`).
pub const MENUF_DRAW_PARENT: u32 = 0x10000;

/// Component flags (`g_m_comps.h`).
pub const COMPF_VISIBLE: u32 = 0x10;
pub const COMPF_ENABLED: u32 = 0x20;
pub const COMPF_ALTERNATE_COLOR: u32 = 0x100;
pub const COMPF_ALTERNATE_STYLE: u32 = 0x200;

/// DirectInput key code `DIK_F2` (`dinput.h`).
pub const DIK_F2: u8 = 0x3c;

/// Racing main menu item IDs (`g_menu.h`).
pub const RACING_SINGLE_RACE: u32 = 0x000f_1ccb;
pub const RACING_CHAMPIONSHIP: u32 = 0x000f_1ccc;
pub const RACING_UNUSED: u32 = 0x000f_1ccd;
pub const RACING_EXIT: u32 = 0x000f_1cd0;

/// Racing menu return codes (`g_m_race.h`).
pub const RACEMENU_RESULT_EXIT: u32 = 0x27;
pub const RACEMENU_RESULT_PRACTICE: u32 = 0x2a;
pub const RACEMENU_RESULT_QUALIFY: u32 = 0x2b;
pub const RACEMENU_RESULT_RACE: u32 = 0x2c;
pub const RACEMENU_RESULT_REPLAY: u32 = 0x2d;
pub const RACEMENU_RESULT_UNUSED: u32 = 0x2e;
pub const RACEMENU_RESULT_CONTINUE: u32 = 0x2f;
pub const RACEMENU_RESULT_30: u32 = 0x30;
pub const RACEMENU_RESULT_31: u32 = 0x31;
pub const RACEMENU_RESULT_RETRY: u32 = 0x32;
pub const RACEMENU_RESULT_CHAMP_CONTINUE: u32 = 0x33;
pub const RACEMENU_RESULT_BONUS_CAR: u32 = 0x34;
pub const RACEMENU_RESULT_39: u32 = 0x39;
pub const RACEMENU_RESULT_3A: u32 = 0x3a;
pub const RACEMENU_RESULT_NONE: u32 = 0x0010_0001;

/// In-race pause menu return codes (`g_m_race.h`, `g_m_func.h`).
pub const GAMEMENURACING_RESULT_SKIP: u32 = 0x23;
pub const GAMEMENU_RESULT_RESUME: u32 = 0x24;

/// Race types (`racing.h`).
pub const RACE_TYPE_CHAMPIONSHIP: i32 = 1;
pub const RACE_TYPE_SINGLE: i32 = 2;
pub const RACE_TYPE_REPLAY: i32 = 3;

/// Race modes (`racing.h`).
pub const RACE_MODE_PRACTICE: i32 = 1;
pub const RACE_MODE_QUALIFYING: i32 = 2;
pub const RACE_MODE_RACE: i32 = 3;

/// Circuit / championship lock states (`racing.h`).
pub const ER_LOCK_PASSED: i32 = 0;
pub const ER_LOCK_OPEN: i32 = 1;
pub const ER_LOCK_LOCKED: i32 = 2;

/// Car descriptor bit masks and shifts (`g_loadsave.h`).
pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const CAR_LEVEL_SHIFT: u32 = 16;
pub const CAR_VARIANT_SHIFT: u32 = 24;

/// First championship round item ID ("ROUND 1") (`g_m_race.h`).
pub const CHAMPIONSHIP_ROUND: u32 = 0x1b8;

/// Single race menu item IDs (`g_m_race.cpp`).
pub const SINGLERACE_CIRCUIT: u32 = 0x1d7;
pub const SINGLERACE_CAR: u32 = 0x1d8;
pub const SINGLERACE_OPPONENTS: u32 = 0x1da;
pub const SINGLERACE_TRACK_MODE: u32 = 0x1db;
pub const SINGLERACE_DAMAGE: u32 = 0x1dc;
pub const SINGLERACE_LAPS: u32 = 0x1dd;
pub const SINGLERACE_RACE: u32 = 0x1de;
pub const SINGLERACE_DISABLED: u32 = 0x1df;
pub const SINGLERACE_EXIT: u32 = 0x1e0;
pub const SINGLERACE_CIRCUIT_NAME: u32 = 0xc;
pub const SINGLERACE_PICTURE: u32 = 0x64;
pub const SINGLERACE_CAR_NAME: u32 = 0xc8;

/// Select circuit menu item IDs (`g_m_race.cpp`).
pub const SELECTCIRCUIT_ITEM: u32 = 0x64;
pub const SELECTCIRCUIT_ITEM_END: u32 = 0x96;
pub const SELECTCIRCUIT_BACK: u32 = 0x1f4;
pub const SELECTCIRCUIT_LINE: u32 = 0x1f5;
pub const SELECTCIRCUIT_PICTURE: u32 = 0x3e8;

/// Select car manufacturer menu item IDs (`g_m_race.cpp`).
pub const SELECTCARMANUFACTURER_ITEM: u32 = 0x64;
pub const SELECTCARMANUFACTURER_ITEM_END: u32 = 0x96;
pub const SELECTCARMANUFACTURER_BACK: u32 = 0x1f4;

/// Select car model menu item IDs (`g_m_race.cpp`).
pub const SELECTCARMODEL_NAME: u32 = 6;
pub const SELECTCARMODEL_PICTURE: u32 = 8;
pub const SELECTCARMODEL_DESCRIPTION: u32 = 0xa;
pub const SELECTCARMODEL_ITEM: u32 = 0x64;
pub const SELECTCARMODEL_ITEM_END: u32 = 0x96;
pub const SELECTCARMODEL_BACK: u32 = 0x1f4;
pub const SELECTCARMODEL_LINE: u32 = 0x1f5;

/// Select car modification menu item IDs (`g_m_race.cpp`).
pub const SELECTCARMODIFICATION_ITEM: u32 = 0x64;
pub const SELECTCARMODIFICATION_ITEM_END: u32 = 0x96;
pub const SELECTCARMODIFICATION_LINE: u32 = 0xa;
pub const SELECTCARMODIFICATION_OK: u32 = 0x1f4;
pub const SELECTCARMODIFICATION_BACK: u32 = 0x1f5;

/// Select opponents menu item IDs (`g_m_race.cpp`).
pub const SELECTOPPONENTS_ITEM: u32 = 0x64;
pub const SELECTOPPONENTS_ITEM_END: u32 = 0x96;
pub const SELECTOPPONENTS_OK: u32 = 0x1f4;
pub const SELECTOPPONENTS_CANCEL: u32 = 0x1f5;

/// Single race second page item IDs (`g_m_race.cpp`).
pub const SINGLERACESECOND_PICTURE: u32 = 0x64;
pub const SINGLERACESECOND_CIRCUIT: u32 = 0xc;
pub const SINGLERACESECOND_CAR: u32 = 0xc8;
pub const SINGLERACESECOND_PRACTICE: u32 = 0x1c3;
pub const SINGLERACESECOND_QUALIFY: u32 = 0x1c4;
pub const SINGLERACESECOND_RACE: u32 = 0x1c5;
pub const SINGLERACESECOND_UNKNOWN_1C6: u32 = 0x1c6;
pub const SINGLERACESECOND_DAMAGE: u32 = 0x1c8;
pub const SINGLERACESECOND_BACK: u32 = 0x1c9;
pub const SINGLERACESECOND_TIMES: u32 = 0x44c;
pub const SINGLERACESECOND_TIME_NAMES: u32 = 0x4b0;
pub const SINGLERACESECOND_TIME_VALUES: u32 = 0x514;
pub const SINGLERACESECOND_COMPETITORS: u32 = 0x5dc;
pub const SINGLERACESECOND_COMPETITOR_NAMES: u32 = 0x640;

/// Text database IDs for damage setting (`g_m_race.cpp`).
pub const TEXT_DAMAGE_ON: u32 = 0x1ca;
pub const TEXT_DAMAGE_OFF: u32 = 0x1cb;

/// Single race results item IDs (`g_m_race.cpp`).
pub const SINGLERACERESULTS_WINDOW: u32 = 1;
pub const SINGLERACERESULTS_FINISHED: u32 = 0x65;
pub const SINGLERACERESULTS_BEST_LAP: u32 = 0x69;
pub const SINGLERACERESULTS_RACE_TIME: u32 = 0x6a;
pub const SINGLERACERESULTS_RECORD: u32 = 0x6e;
pub const SINGLERACERESULTS_RECORD_LAP: u32 = 0x6f;
pub const SINGLERACERESULTS_RECORD_TIME: u32 = 0x70;
pub const SINGLERACERESULTS_CONTINUE: u32 = 0x1f5;
pub const SINGLERACERESULTS_UNKNOWN_1F6: u32 = 0x1f6;
pub const SINGLERACERESULTS_UNKNOWN_1F7: u32 = 0x1f7;
pub const SINGLERACERESULTS_RETRY: u32 = 0x1f8;
pub const SINGLERACERESULTS_UNKNOWN_2C6: u32 = 0x2c6;
pub const SINGLERACERESULTS_UNKNOWN_2C7: u32 = 0x2c7;
pub const SINGLERACERESULTS_TIMES: u32 = 0x44c;
pub const SINGLERACERESULTS_TIME_NAMES: u32 = 0x4b0;
pub const SINGLERACERESULTS_TIME_VALUES: u32 = 0x514;
pub const SINGLERACERESULTS_COMPETITORS: u32 = 0x5dc;
pub const SINGLERACERESULTS_COMPETITOR_NAMES: u32 = 0x640;
pub const SINGLERACERESULTS_POINTS: u32 = 0x6a4;
pub const SINGLERACERESULTS_TOTAL_TIMES: u32 = 0x708;

/// Text database IDs for results screens (`g_m_race.cpp`).
pub const TEXT_RESULTS_PRACTICE: u32 = 0x20f;
pub const TEXT_RESULTS_QUALIFYING: u32 = 0x210;
pub const TEXT_RESULTS_RACE: u32 = 0x211;
pub const TEXT_YOU_FINISHED: u32 = 0x212;
pub const TEXT_ORDINALS: u32 = 0x213;
pub const TEXT_NEW_RECORD: u32 = 0x216;
pub const TEXT_DNF: u32 = 0x21b;
pub const TEXT_YOU_ARE: u32 = 0x224;
pub const TEXT_PLACES: u32 = 0x225;
pub const TEXT_YOU_DID_NOT_FINISH: u32 = 0x231;

/// Damage and difficulty menu item IDs and texts (`g_m_race.cpp`).
pub const DAMAGEDIFFICULTY_DIFFICULTY: u32 = 0xa;
pub const DAMAGEDIFFICULTY_OPPONENT_CARS: u32 = 0xb;
pub const DAMAGEDIFFICULTY_OK: u32 = 0x1f4;
pub const DAMAGEDIFFICULTY_CANCEL: u32 = 0x1f5;
pub const DIFFICULTY_TEXT_FIRST: u32 = 0x1ef;
pub const DIFFICULTY_COUNT: u32 = 5;
pub const TEXT_OPPONENT_CARS_FIRST: u32 = 0x327;
pub const TEXT_OPPONENT_CARS_LAST: u32 = 0x328;

/// Championship menu item IDs (`g_m_race.cpp`).
pub const CHAMPIONSHIP_WINDOW: u32 = 1;
pub const CHAMPIONSHIP_CLASS: u32 = 0x64;
pub const CHAMPIONSHIP_CLASS_TEXT: u32 = 0x1b1;
pub const CHAMPIONSHIP_UNKNOWN_1A6: u32 = 0x1a6;
pub const CHAMPIONSHIP_EXIT: u32 = 0x1a7;
pub const CHAMPIONSHIP_MAX: u32 = 20;

/// Select in round menu item IDs (`g_m_race.cpp`).
pub const SELECTINROUND_WINDOW: u32 = 1;
pub const SELECTINROUND_CIRCUIT: u32 = 0x64;
pub const SELECTINROUND_BACK: u32 = 0x1f4;
pub const SELECTINROUND_MAX: u32 = 50;

/// Championship race menu item IDs (`g_m_race.cpp`).
pub const CHAMPIONSHIPRACE_WINDOW: u32 = 1;
pub const CHAMPIONSHIPRACE_CIRCUIT: u32 = 0xc;
pub const CHAMPIONSHIPRACE_PICTURE: u32 = 0x64;
pub const CHAMPIONSHIPRACE_CAR: u32 = 0xc8;
pub const CHAMPIONSHIPRACE_PRACTICE: u32 = 0x1c3;
pub const CHAMPIONSHIPRACE_QUALIFY: u32 = 0x1c4;
pub const CHAMPIONSHIPRACE_RACE: u32 = 0x1c5;
pub const CHAMPIONSHIPRACE_REPLAY: u32 = 0x1c6;
pub const CHAMPIONSHIPRACE_GARAGE: u32 = 0x1c7;
pub const CHAMPIONSHIPRACE_DAMAGE: u32 = 0x1c8;
pub const CHAMPIONSHIPRACE_BACK: u32 = 0x1c9;
pub const CHAMPIONSHIPRACE_TIMES: u32 = 0x44c;
pub const CHAMPIONSHIPRACE_TIME_NAMES: u32 = 0x4b0;
pub const CHAMPIONSHIPRACE_TIME_VALUES: u32 = 0x514;
pub const CHAMPIONSHIPRACE_COMPETITORS: u32 = 0x5dc;
pub const CHAMPIONSHIPRACE_COMPETITOR_NAMES: u32 = 0x640;
pub const CHAMPIONSHIPRACE_COMPETITOR_POINTS: u32 = 0x6a4;

/// In-race pause menu item IDs (`g_m_race.cpp`).
pub const GAMEMENURACING_EXIT: u32 = 0x3e9;
pub const GAMEMENURACING_OPTIONS: u32 = 0x3ea;
pub const GAMEMENURACING_SKIP: u32 = 0x3eb;
pub const GAMEMENURACING_RESUME: u32 = 0x3ec;

/// Championship results item IDs (`g_m_race.cpp`).
pub const CHAMPRESULTS_WINDOW: u32 = 1;
pub const CHAMPRESULTS_PLACE: u32 = 0x65;
pub const CHAMPRESULTS_BEST_LAP: u32 = 0x69;
pub const CHAMPRESULTS_TOTAL_TIME: u32 = 0x6a;
pub const CHAMPRESULTS_RECORD_LABEL: u32 = 0x6e;
pub const CHAMPRESULTS_RECORD_TEXT: u32 = 0x6f;
pub const CHAMPRESULTS_RECORD_TIME: u32 = 0x70;
pub const CHAMPRESULTS_CONTINUE: u32 = 0x1f5;
pub const CHAMPRESULTS_RETRY: u32 = 0x1f8;
pub const CHAMPRESULTS_UNKNOWN_2C6: u32 = 0x2c6;
pub const CHAMPRESULTS_UNKNOWN_2C7: u32 = 0x2c7;
pub const CHAMPRESULTS_TIME_PLACE: u32 = 0x44c;
pub const CHAMPRESULTS_TIME_NAME: u32 = 0x4b0;
pub const CHAMPRESULTS_TIME: u32 = 0x514;
pub const CHAMPRESULTS_STANDING_PLACE: u32 = 0x5dc;
pub const CHAMPRESULTS_STANDING_NAME: u32 = 0x640;
pub const CHAMPRESULTS_STANDING_POINTS: u32 = 0x6a4;

/// Select championship car manufacturer item IDs (`g_m_race.cpp`).
pub const SELECTCHAMPCAR_WINDOW: u32 = 1;
pub const SELECTCHAMPCAR_FIRST: u32 = 0x64;
pub const SELECTCHAMPCAR_END: u32 = 0x96;
pub const SELECTCHAMPCAR_BACK: u32 = 0x1f4;
pub const SELECTCHAMPCAR_LINE: u32 = 0x1f5;
pub const TEXT_MANUFACTURER: u32 = 0x244;

/// Bonus car menu item IDs and level suffix text IDs (`g_m_race.cpp`).
pub const BONUSCAR_NAME: u32 = 0xa;
pub const BONUSCAR_PICTURE: u32 = 0xb;
pub const TEXT_CAR_LEVEL_1: u32 = 0x45d;
pub const TEXT_CAR_LEVEL_2: u32 = 0x45e;

/// Fixed 32-byte name comparison limit matching `sizeof(C_opponent::name)` / `sizeof(C_best_time::name)`.
const RACER_NAME_BYTES: usize = 0x20;

// ============================================================================
// Supporting Menu Component, Action, Database & Racing Domain Models
// ============================================================================

/// Layout adjustment arguments for `PridejComponent` / `PridejComponentPod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutAdjust {
    pub grow_id: u32,
    pub move_ids: [u32; 3],
}

impl LayoutAdjust {
    #[inline]
    pub const fn new(grow_id: u32, move_id1: u32, move_id2: u32, move_id3: u32) -> Self {
        Self {
            grow_id,
            move_ids: [move_id1, move_id2, move_id3],
        }
    }

    #[inline]
    pub const fn none() -> Self {
        Self {
            grow_id: 0,
            move_ids: [0, 0, 0],
        }
    }
}

/// Child menu descriptor recorded when a racing menu calls `MenuOpen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenedMenu {
    SingleRace,
    Championship,
    SelectCircuit,
    SelectCarManufacturer {
        target_slot: Option<usize>,
        race_cars: u32,
    },
    SelectCarModel {
        manufacturer: u32,
    },
    SelectCarModification {
        car: u32,
    },
    SelectOpponents,
    DamageDifficulty,
    SingleRaceSecond,
    SelectInRound {
        champ_index: usize,
        text_id: u32,
    },
    ChampionshipRace,
    SelectChampCarManufacturer {
        race_cars: u32,
    },
    GameMenuExit,
    Options,
}

/// Observable side effect recorded on a `MenuState`.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    Open {
        menu: OpenedMenu,
        open_id: u32,
    },
    Close {
        code: u32,
    },
    CloseAll {
        code: u32,
        result: u32,
    },
    Exchange,
    DeleteComponent {
        id: u32,
    },
    AddComponentBelow {
        source_id: u32,
        new_id: u32,
        adjust: LayoutAdjust,
    },
    AddComponentAt {
        y: f32,
        source_id: u32,
        new_id: u32,
        adjust: LayoutAdjust,
    },
    SetCameraTarget {
        target_id: u32,
    },
}

/// Behavioral representation of a `GM_Component`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuComponent {
    pub id: u32,
    pub flags: u32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub text_id: u32,
    pub text: String,
    pub string_value: String,
    pub dword_value: u32,
    pub bool_value: bool,
    pub range_min: u32,
    pub range_max: u32,
}

impl MenuComponent {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
            x: 0.0,
            y: 0.0,
            sx: 0.0,
            sy: 0.0,
            text_id: 0,
            text: String::new(),
            string_value: String::new(),
            dword_value: 0,
            bool_value: false,
            range_min: 0,
            range_max: 0,
        }
    }

    pub fn with_geometry(id: u32, y: f32, sy: f32) -> Self {
        let mut comp = Self::new(id);
        comp.y = y;
        comp.sy = sy;
        comp
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        (self.flags & COMPF_VISIBLE) != 0
    }

    #[inline]
    pub fn is_enabled(&self) -> bool {
        (self.flags & COMPF_ENABLED) != 0
    }

    #[inline]
    pub fn has_alternate_color(&self) -> bool {
        (self.flags & COMPF_ALTERNATE_COLOR) != 0
    }

    #[inline]
    pub fn has_alternate_style(&self) -> bool {
        (self.flags & COMPF_ALTERNATE_STYLE) != 0
    }
}

/// Shared `GM_Menu` base state embedded by each racing menu class.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuState {
    pub flags: u32,
    pub components: BTreeMap<u32, MenuComponent>,
    pub actions: Vec<MenuAction>,
    pub closed_code: Option<u32>,
    pub closed_all: Option<(u32, u32)>,
    pub exchange_count: u32,
}

impl Default for MenuState {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuState {
    pub fn new() -> Self {
        Self {
            flags: MENUF_DRAW_PARENT,
            components: BTreeMap::new(),
            actions: Vec::new(),
            closed_code: None,
            closed_all: None,
            exchange_count: 0,
        }
    }

    pub fn insert_component(&mut self, comp: MenuComponent) {
        self.components.insert(comp.id, comp);
    }

    pub fn component(&self, id: u32) -> Option<&MenuComponent> {
        self.components.get(&id)
    }

    fn component_mut_or_create(&mut self, id: u32) -> &mut MenuComponent {
        self.components
            .entry(id)
            .or_insert_with(|| MenuComponent::new(id))
    }

    /// Sets or clears `COMPF_ENABLED` (`true` = enabled, `false` = disabled, matching `GM_Menu::SetDisabled`).
    pub fn set_disabled(&mut self, id: u32, enabled: bool) {
        let comp = self.component_mut_or_create(id);
        if enabled {
            comp.flags |= COMPF_ENABLED;
        } else {
            comp.flags &= !COMPF_ENABLED;
        }
    }

    /// Sets or clears `COMPF_VISIBLE` (`true` = visible, `false` = hidden, matching `GM_Menu::SetHidden`).
    pub fn set_hidden(&mut self, id: u32, visible: bool) {
        let comp = self.component_mut_or_create(id);
        if visible {
            comp.flags |= COMPF_VISIBLE;
        } else {
            comp.flags &= !COMPF_VISIBLE;
        }
    }

    pub fn set_alternate_color(&mut self, id: u32, color: bool) {
        let comp = self.component_mut_or_create(id);
        if color {
            comp.flags |= COMPF_ALTERNATE_COLOR;
        } else {
            comp.flags &= !COMPF_ALTERNATE_COLOR;
        }
    }

    pub fn set_alternate_style(&mut self, id: u32, style: bool) {
        let comp = self.component_mut_or_create(id);
        if style {
            comp.flags |= COMPF_ALTERNATE_STYLE;
        } else {
            comp.flags &= !COMPF_ALTERNATE_STYLE;
        }
    }

    pub fn set_text_id(&mut self, id: u32, text_id: u32) {
        self.component_mut_or_create(id).text_id = text_id;
    }

    pub fn set_text(&mut self, id: u32, text: &str) {
        self.component_mut_or_create(id).text = text.to_owned();
    }

    pub fn set_string(&mut self, id: u32, value: &str) {
        self.component_mut_or_create(id).string_value = value.to_owned();
    }

    pub fn set_dword(&mut self, id: u32, value: u32) {
        self.component_mut_or_create(id).dword_value = value;
    }

    pub fn get_dword(&self, id: u32) -> u32 {
        self.components.get(&id).map_or(0, |c| c.dword_value)
    }

    pub fn set_bool(&mut self, id: u32, value: bool) {
        self.component_mut_or_create(id).bool_value = value;
    }

    pub fn get_bool(&self, id: u32) -> bool {
        self.components.get(&id).is_some_and(|c| c.bool_value)
    }

    pub fn set_range_dword(&mut self, id: u32, min: u32, max: u32) {
        let comp = self.component_mut_or_create(id);
        comp.range_min = min;
        comp.range_max = max;
    }

    pub fn delete_component(&mut self, id: u32) {
        self.components.remove(&id);
        self.actions.push(MenuAction::DeleteComponent { id });
    }

    pub fn menu_open(&mut self, menu: OpenedMenu, open_id: u32) {
        self.actions.push(MenuAction::Open { menu, open_id });
    }

    pub fn menu_close(&mut self, code: u32) {
        self.closed_code = Some(code);
        self.actions.push(MenuAction::Close { code });
    }

    pub fn menu_close_all(&mut self, code: u32, result: u32) {
        self.closed_all = Some((code, result));
        self.actions.push(MenuAction::CloseAll { code, result });
    }

    pub fn menu_exchange(&mut self) {
        self.exchange_count = self.exchange_count.saturating_add(1);
        self.actions.push(MenuAction::Exchange);
    }

    fn apply_layout_adjust(&mut self, delta_y: f32, adjust: LayoutAdjust) {
        if adjust.grow_id != 0 {
            let entry = self.components.get_mut(&adjust.grow_id);
            if let Some(grow) = entry {
                grow.sy += delta_y;
            }
        }
        for move_id in adjust.move_ids {
            if move_id != 0 {
                let entry = self.components.get_mut(&move_id);
                if let Some(moved) = entry {
                    moved.y += delta_y;
                }
            }
        }
    }

    /// Behavioral port of `GM_Menu::PridejComponentPod`.
    pub fn add_component_below(&mut self, source_id: u32, new_id: u32, adjust: LayoutAdjust) {
        let mut copy = self
            .components
            .get(&source_id)
            .cloned()
            .unwrap_or_else(|| MenuComponent::new(source_id));
        let delta_y = copy.sy;
        copy.id = new_id;
        copy.y += delta_y;
        self.components.insert(new_id, copy);
        self.apply_layout_adjust(delta_y, adjust);
        self.actions.push(MenuAction::AddComponentBelow {
            source_id,
            new_id,
            adjust,
        });
    }

    /// Behavioral port of `GM_Menu::PridejComponent`.
    pub fn add_component_at(&mut self, y: f32, source_id: u32, new_id: u32, adjust: LayoutAdjust) -> f32 {
        let next_y = if let Some(src) = self.components.get(&source_id).cloned() {
            let delta_y = src.sy;
            let mut copy = src;
            copy.id = new_id;
            copy.y = y;
            self.components.insert(new_id, copy);
            self.apply_layout_adjust(delta_y, adjust);
            y + delta_y
        } else {
            let mut copy = MenuComponent::new(new_id);
            copy.y = y;
            self.components.insert(new_id, copy);
            y
        };
        self.actions.push(MenuAction::AddComponentAt {
            y,
            source_id,
            new_id,
            adjust,
        });
        next_y
    }
}

/// Menu camera state (`GM_Menu::lastKameraTargetID` + `SetCameraTargetID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuCameraState {
    pub last_camera_target_id: u32,
}

impl MenuCameraState {
    pub fn set_camera_target_id(&mut self, target_id: u32, menu: &mut MenuState) {
        self.last_camera_target_id = target_id;
        menu.actions.push(MenuAction::SetCameraTarget { target_id });
    }
}

/// Text database (`G_TextDatabase`).
#[derive(Debug, Clone, Default)]
pub struct TextDatabase {
    texts: BTreeMap<u32, String>,
}

impl TextDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: u32, text: impl Into<String>) {
        self.texts.insert(id, text.into());
    }

    /// Matches `G_TextDatabase::GetText`: returns `" "` if the id is absent.
    pub fn get_text(&self, id: u32) -> &str {
        self.texts.get(&id).map_or(" ", String::as_str)
    }
}

/// Car entry in `tables\carindex.def` (`S_car_index`).
#[derive(Debug, Clone, Default)]
pub struct CarIndexEntry {
    pub name: String,
}

/// Car detail entry in `tables\carcyclopedia.def` (`S_car_details`).
#[derive(Debug, Clone, Default)]
pub struct CarDetailsEntry {
    pub num_colors: u32,
    pub color_names: [u32; 5],
    pub text_id: u32,
}

/// Behavioral port of `G_CarDatabase` (`mafiaCarDatabase`).
#[derive(Debug, Clone, Default)]
pub struct CarDatabase {
    pub cars: Vec<CarIndexEntry>,
    pub details: Vec<CarDetailsEntry>,
    pub details_ref: i32,
    pub details_loaded: bool,
    pub load_details_calls: u32,
    pub unload_details_calls: u32,
}

impl CarDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_car(&mut self, name: impl Into<String>, details: CarDetailsEntry) -> u32 {
        let idx = self.cars.len() as u32;
        self.cars.push(CarIndexEntry { name: name.into() });
        self.details.push(details);
        idx
    }

    pub fn load_details(&mut self) {
        self.load_details_calls = self.load_details_calls.saturating_add(1);
        self.details_ref += 1;
        self.details_loaded = true;
    }

    pub fn unload_details(&mut self) {
        self.unload_details_calls = self.unload_details_calls.saturating_add(1);
        self.details_ref = 0;
        self.details_loaded = false;
    }

    pub fn get_car_params(&self, car: u32) -> (bool, u32, u32, u32) {
        let index = car & CAR_INDEX_MASK;
        if (index as usize) >= self.cars.len() {
            return (false, 0, 0, 0);
        }
        let level = (car >> CAR_LEVEL_SHIFT) & 0xff;
        let variant = (car >> CAR_VARIANT_SHIFT) & 0xff;
        (true, index, level, variant)
    }

    pub fn get_car_name(&self, car: u32) -> &str {
        let index = (car & CAR_INDEX_MASK) as usize;
        if let Some(entry) = self.cars.get(index) {
            entry.name.as_str()
        } else if let Some(first) = self.cars.first() {
            first.name.as_str()
        } else {
            ""
        }
    }

    pub fn get_car_details(&self, car: u32) -> Option<&CarDetailsEntry> {
        if !self.details_loaded {
            return None;
        }
        let index = (car & CAR_INDEX_MASK) as usize;
        self.details.get(index)
    }

    pub fn get_car_max_color(&self, car: u32) -> u32 {
        self.get_car_details(car).map_or(0, |d| d.num_colors)
    }

    pub fn get_car_second_name(&self, car: u32, color: u32) -> u32 {
        let Some(details) = self.get_car_details(car) else {
            return 0;
        };
        let variant = if color == 0 {
            (car >> CAR_VARIANT_SHIFT) & 0xff
        } else {
            color
        };
        let slot = if variant < 5 { variant as usize } else { 0 };
        details.color_names[slot]
    }
}

/// Best time entry (`C_best_time`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestTime {
    pub record_id: u32,
    pub name: String,
    pub time: u32,
    pub name_index: u32,
}

/// Circuit descriptor (`C_circuit`).
#[derive(Debug, Clone, Default)]
pub struct Circuit {
    pub name: String,
    pub lock_state: i32,
    pub best_times: Vec<BestTime>,
    pub racer_count: u32,
}

/// Circuit entry inside a championship (`C_champ_circuit`).
#[derive(Debug, Clone, Default)]
pub struct ChampCircuit {
    pub circuit_index: Option<usize>,
    pub lock_state: i32,
    pub best_times: Vec<BestTime>,
}

/// Identifies an opponent either as the human driver or an AI opponent slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentRef {
    Human,
    Ai(usize),
}

/// Racer state (`C_opponent`).
#[derive(Debug, Clone)]
pub struct Opponent {
    pub name: String,
    pub car_id: u32,
    pub id: i32,
    pub qtime: i32,
    pub best_lap_time: u32,
    pub race_time: i32,
    pub best_lap_record_id: Option<u32>,
    pub best_race_record_id: Option<u32>,
    pub finished: bool,
    pub dead: bool,
}

impl Default for Opponent {
    fn default() -> Self {
        Self {
            name: String::new(),
            car_id: u32::MAX,
            id: 0,
            qtime: 0,
            best_lap_time: 0,
            race_time: 0,
            best_lap_record_id: None,
            best_race_record_id: None,
            finished: false,
            dead: false,
        }
    }
}

impl Opponent {
    /// Matches `C_opponent::GetRacePoints()` (`0x551670`).
    pub fn get_race_points(&self) -> u32 {
        if self.dead {
            return 0;
        }
        match self.id {
            1 => 10,
            2 => 8,
            3 => 7,
            4 => 5,
            5 => 4,
            6 => 3,
            7 => 2,
            8 => 1,
            _ => 0,
        }
    }
}

/// Championship standing row (`S_champ_result`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChampResult {
    pub opponent: OpponentRef,
    pub points: u32,
}

/// Championship descriptor (`C_championship`).
#[derive(Debug, Clone, Default)]
pub struct Championship {
    pub lock_state: i32,
    pub opponent_count: u32,
    pub circuits: Vec<ChampCircuit>,
    pub results: Vec<ChampResult>,
}

impl Championship {
    /// Matches `C_championship::GetResults(opponent)`.
    pub fn get_results(&self, opponent: OpponentRef) -> u32 {
        self.results
            .iter()
            .find(|r| r.opponent == opponent)
            .map_or(0, |r| r.points)
    }

    /// Matches `C_championship::GetChampionshipPos(opponent)` (1-based standing).
    pub fn get_championship_pos(&self, opponent: OpponentRef) -> u32 {
        self.results
            .iter()
            .position(|r| r.opponent == opponent)
            .map_or(0, |idx| (idx + 1) as u32)
    }
}

/// Racing subsystem state (`C_racing`).
#[derive(Debug, Clone)]
pub struct RacingState {
    pub results_visible: bool,
    pub mission_race: bool,
    pub race_type: i32,
    pub race_mode: i32,
    pub difficulty: i32,
    pub laps: i32,
    pub mirror: bool,
    pub damage: bool,
    pub circuits: Vec<Circuit>,
    pub champs: Vec<Championship>,
    pub current_circuit_index: Option<usize>,
    pub current_champ_index: Option<usize>,
    pub current_champ_circuit_index: Option<usize>,
    pub human_opponent: Opponent,
    pub champ_opponents: Vec<Opponent>,
    pub race_opponents: Vec<OpponentRef>,
    pub generated_opponents_calls: Vec<u32>,
    pub cleared_opponents_count: u32,
    pub added_opponent_batches: Vec<Vec<u32>>,
    pub single_race_picture: String,
    pub championship_race_picture: String,
}

impl Default for RacingState {
    fn default() -> Self {
        Self {
            results_visible: true,
            mission_race: false,
            race_type: RACE_TYPE_SINGLE,
            race_mode: RACE_MODE_RACE,
            difficulty: 2,
            laps: 3,
            mirror: true,
            damage: false,
            circuits: Vec::new(),
            champs: Vec::new(),
            current_circuit_index: None,
            current_champ_index: None,
            current_champ_circuit_index: None,
            human_opponent: Opponent::default(),
            champ_opponents: Vec::new(),
            race_opponents: Vec::new(),
            generated_opponents_calls: Vec::new(),
            cleared_opponents_count: 0,
            added_opponent_batches: Vec::new(),
            single_race_picture: String::new(),
            championship_race_picture: String::new(),
        }
    }
}

impl RacingState {
    pub fn current_circuit(&self) -> Option<&Circuit> {
        self.current_circuit_index
            .and_then(|idx| self.circuits.get(idx))
    }

    pub fn current_circuit_id(&self) -> i32 {
        self.current_circuit_index.map_or(-1, |idx| idx as i32)
    }

    pub fn current_champ(&self) -> Option<&Championship> {
        self.current_champ_index.and_then(|idx| self.champs.get(idx))
    }

    pub fn current_champ_id(&self) -> i32 {
        self.current_champ_index.map_or(-1, |idx| idx as i32)
    }

    pub fn current_champ_circuit(&self) -> Option<&ChampCircuit> {
        let champ = self.current_champ()?;
        self.current_champ_circuit_index
            .and_then(|idx| champ.circuits.get(idx))
    }

    pub fn set_current_circuit(&mut self, index: usize) {
        if index < self.circuits.len() {
            self.current_circuit_index = Some(index);
        }
    }

    pub fn set_current_champ(&mut self, index: usize) {
        if index < self.champs.len() {
            self.current_champ_index = Some(index);
        }
    }

    pub fn set_current_champ_circuit(&mut self, champ_index: usize, circuit_index: usize) {
        let target_circuit = self
            .champs
            .get(champ_index)
            .and_then(|champ| champ.circuits.get(circuit_index))
            .map(|cc| cc.circuit_index);
        if let Some(circuit_opt) = target_circuit {
            self.current_champ_index = Some(champ_index);
            self.current_champ_circuit_index = Some(circuit_index);
            if let Some(cid) = circuit_opt {
                self.current_circuit_index = Some(cid);
            }
        }
    }

    pub fn opponent_by_ref(&self, r: OpponentRef) -> Option<&Opponent> {
        match r {
            OpponentRef::Human => Some(&self.human_opponent),
            OpponentRef::Ai(idx) => self.champ_opponents.get(idx),
        }
    }

    pub fn can_run_race(&self) -> bool {
        let car_valid =
            self.human_opponent.car_id != 0 && self.human_opponent.car_id < u32::MAX;
        if !car_valid {
            return false;
        }
        match self.race_type {
            RACE_TYPE_CHAMPIONSHIP => {
                self.current_champ().is_some()
                    && self.current_champ_circuit().is_some()
                    && self.current_circuit().is_some()
            }
            _ => self.current_circuit().is_some(),
        }
    }

    pub fn generate_opponents(&mut self, count: u32) {
        self.generated_opponents_calls.push(count);
    }

    pub fn clear_opponents(&mut self) {
        self.cleared_opponents_count = self.cleared_opponents_count.saturating_add(1);
        self.champ_opponents.clear();
    }

    pub fn add_opponents(&mut self, cars: &[u32], count: u32) {
        let limit = (count as usize).min(cars.len());
        let batch = cars[..limit].to_vec();
        for &car_id in &batch {
            self.champ_opponents.push(Opponent {
                car_id,
                name: "***".to_owned(),
                ..Opponent::default()
            });
        }
        self.added_opponent_batches.push(batch);
    }

    pub fn toggle_results_visibility(&mut self) {
        self.results_visible = !self.results_visible;
    }

    pub fn get_results_visibility(&self) -> bool {
        self.results_visible
    }
}

/// Combined runtime environment passed to racing menu callbacks.
#[derive(Debug, Clone, Default)]
pub struct RacingMenuEnv {
    pub racing: RacingState,
    pub car_db: CarDatabase,
    pub text_db: TextDatabase,
    pub camera: MenuCameraState,
}

// ============================================================================
// Internal Pure Helpers
// ============================================================================

#[inline]
fn names_equal_n(a: &str, b: &str, max_bytes: usize) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let a_len = ab.len().min(max_bytes);
    let b_len = bb.len().min(max_bytes);
    ab[..a_len] == bb[..b_len]
}

/// Extracts the `place`-th (1-based) semicolon-delimited token matching the C++ `strchr` walk in
/// `GM_SingleRaceResults::OnCreate` (`trim_last_byte = false`) and
/// `GM_ChampionshipResults::OnCreate` (`trim_last_byte = true`, matching `end - places - 1`).
fn extract_semicolon_token(input: &str, place: u32, trim_last_byte: bool) -> Option<&str> {
    let bytes = input.as_bytes();
    let mut pos: usize = 0;
    for _ in 1..place {
        if pos >= bytes.len() {
            return None;
        }
        let next_start = pos + 1;
        let rel = bytes.get(next_start..)?.iter().position(|&b| b == b';')?;
        pos = next_start + rel;
    }
    if bytes.get(pos) == Some(&b';') {
        pos += 1;
    }
    let rest = input.get(pos..)?;
    let end_rel = rest
        .as_bytes()
        .iter()
        .position(|&b| b == b';')
        .unwrap_or(rest.len());
    let len = if trim_last_byte {
        end_rel.saturating_sub(1)
    } else {
        end_rel
    };
    let mut safe_len = len;
    while safe_len > 0 && !rest.is_char_boundary(safe_len) {
        safe_len -= 1;
    }
    rest.get(..safe_len)
}

fn mark_human_row_style(menu: &mut MenuState, ids: &[u32], is_human: bool) {
    let alt_color = !is_human;
    let alt_style = is_human;
    for &id in ids {
        menu.set_alternate_color(id, alt_color);
    }
    for &id in ids {
        menu.set_alternate_style(id, alt_style);
    }
}

// ============================================================================
// 1. GM_Racing (`g_m_race.h:41`, `g_m_race.cpp:228`)
// ============================================================================

/// Racing main menu (`"racing"`).
#[derive(Debug, Clone, Default)]
pub struct GmRacing {
    pub menu: MenuState,
}

impl GmRacing {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_Racing::OnBeforeCreate` (`0x549ce0`, RVA `0x149ce0`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "racing"
    }

    /// Port of `GM_Racing::OnClick` (`0x5e4920`, RVA `0x1e4920`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        match id {
            RACING_SINGLE_RACE => {
                env.racing.race_type = RACE_TYPE_SINGLE;
                self.menu.menu_open(OpenedMenu::SingleRace, id);
            }
            RACING_CHAMPIONSHIP => {
                env.racing.race_type = RACE_TYPE_CHAMPIONSHIP;
                self.menu.menu_open(OpenedMenu::Championship, id);
            }
            RACING_UNUSED => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_UNUSED);
            }
            RACING_EXIT => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_EXIT);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// 2. GM_SingleRace (`g_m_race.h:64`, `g_m_race.cpp:314,335,368,376`)
// ============================================================================

/// Single race configuration menu (`"singlerace"`).
#[derive(Debug, Clone)]
pub struct GmSingleRace {
    pub menu: MenuState,
    pub car: u32,
    pub picture: String,
}

impl Default for GmSingleRace {
    fn default() -> Self {
        Self::new()
    }
}

impl GmSingleRace {
    pub fn new() -> Self {
        Self {
            menu: MenuState::new(),
            car: u32::MAX,
            picture: String::new(),
        }
    }

    /// Port of `GM_SingleRace::OnBeforeCreate` (`0x5e4a20`, RVA `0x1e4a20`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "singlerace"
    }

    /// Port of `GM_SingleRace::OnCreate` (`0x5e4d60`, RVA `0x1e4d60`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        self.car = u32::MAX;
        self.menu.set_range_dword(SINGLERACE_LAPS, 1, 99);
        self.menu
            .set_dword(SINGLERACE_LAPS, env.racing.laps as u32);
        self.menu.set_range_dword(
            SINGLERACE_TRACK_MODE,
            SINGLERACE_TRACK_MODE,
            SINGLERACE_DAMAGE,
        );
        self.menu.set_bool(SINGLERACE_TRACK_MODE, env.racing.mirror);
        self.car = env.racing.human_opponent.car_id;
        self.menu
            .set_disabled(SINGLERACE_RACE, env.racing.can_run_race());
        self.menu.set_disabled(SINGLERACE_DISABLED, false);
        self.picture = format!("circuit{}.bmp", env.racing.current_circuit_id());
        self.menu.set_string(SINGLERACE_PICTURE, &self.picture);
        if let Some(circuit) = env.racing.current_circuit() {
            self.menu.set_text(SINGLERACE_CIRCUIT_NAME, &circuit.name);
        }
        self.car = env.racing.human_opponent.car_id;
        if self.car != 0 && self.car < u32::MAX {
            self.menu
                .set_text(SINGLERACE_CAR_NAME, env.car_db.get_car_name(self.car));
        }
        0
    }

    /// Port of `GM_SingleRace::OnClick` (`0x5e4e60`, RVA `0x1e4e60`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        match id {
            SINGLERACE_CIRCUIT => {
                self.menu.menu_open(OpenedMenu::SelectCircuit, id);
            }
            SINGLERACE_CAR => {
                self.menu.menu_open(
                    OpenedMenu::SelectCarManufacturer {
                        target_slot: None,
                        race_cars: u32::MAX,
                    },
                    id,
                );
            }
            SINGLERACE_OPPONENTS => {
                self.menu.menu_open(OpenedMenu::SelectOpponents, 0);
            }
            SINGLERACE_TRACK_MODE => {
                env.racing.mirror = self.menu.get_bool(id);
            }
            SINGLERACE_DAMAGE => {
                self.menu.menu_open(OpenedMenu::DamageDifficulty, id);
            }
            SINGLERACE_LAPS => {
                env.racing.laps = self.menu.get_dword(id) as i32;
            }
            SINGLERACE_RACE => {
                self.menu.menu_open(OpenedMenu::SingleRaceSecond, id);
            }
            SINGLERACE_EXIT => {
                self.menu.menu_close(u32::MAX);
            }
            _ => {}
        }
        0
    }

    /// Port of `GM_SingleRace::OnTick` (`0x5e5060`, RVA `0x1e5060`).
    pub fn on_tick(&mut self, _time: u32, env: &mut RacingMenuEnv) -> i32 {
        if env.camera.last_camera_target_id != RACING_SINGLE_RACE {
            env.camera
                .set_camera_target_id(RACING_SINGLE_RACE, &mut self.menu);
        }
        0
    }

    /// Port of `GM_SingleRace::OnCloseChild` (`0x5e5080`, RVA `0x1e5080`).
    pub fn on_close_child(&mut self, id: u32, code: u32, env: &mut RacingMenuEnv) -> i32 {
        if id == SINGLERACE_CIRCUIT {
            self.picture = format!("circuit{}.bmp", env.racing.current_circuit_id());
            self.menu.set_string(SINGLERACE_PICTURE, &self.picture);
            if let Some(circuit) = env.racing.current_circuit() {
                self.menu.set_text(SINGLERACE_CIRCUIT_NAME, &circuit.name);
            }
        }
        if code == 1 && id == SINGLERACE_CAR {
            env.racing.human_opponent.car_id = self.car;
            env.racing.generate_opponents(u32::MAX);
            self.menu
                .set_disabled(SINGLERACE_RACE, env.racing.can_run_race());
            if self.car != 0 && self.car < u32::MAX {
                self.menu
                    .set_text(SINGLERACE_CAR_NAME, env.car_db.get_car_name(self.car));
            }
        }
        self.menu
            .set_disabled(SINGLERACE_RACE, env.racing.can_run_race());
        0
    }
}

// ============================================================================
// 3. GM_SelectCircuit (`g_m_race.h:86`, `g_m_race.cpp:398,421,435`)
// ============================================================================

/// Circuit selection menu (`"selectcircuit"`).
#[derive(Debug, Clone, Default)]
pub struct GmSelectCircuit {
    pub menu: MenuState,
    pub picture: String,
}

impl GmSelectCircuit {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_SelectCircuit::OnBeforeCreate` (`0x5e5030`, RVA `0x1e5030`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "selectcircuit"
    }

    /// Port of `GM_SelectCircuit::OnCreate` (`0x5e5160`, RVA `0x1e5160`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        let mut id = SELECTCIRCUIT_ITEM;
        let mut iter = env.racing.circuits.iter();
        if let Some(first) = iter.next() {
            self.menu.set_text(id, &first.name);
            self.menu
                .set_disabled(id, first.lock_state != ER_LOCK_LOCKED);
            for circuit in iter {
                self.menu.add_component_below(
                    id,
                    id + 1,
                    LayoutAdjust::new(1, SELECTCIRCUIT_BACK, SELECTCIRCUIT_LINE, 0),
                );
                id += 1;
                self.menu.set_text(id, &circuit.name);
                self.menu
                    .set_disabled(id, circuit.lock_state != ER_LOCK_LOCKED);
            }
        }
        self.picture = "circuit0.bmp".to_owned();
        self.menu.set_string(SELECTCIRCUIT_PICTURE, &self.picture);
        0
    }

    /// Port of `GM_SelectCircuit::OnClick` (`0x5e5230`, RVA `0x1e5230`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        if id == SELECTCIRCUIT_BACK {
            self.menu.menu_close(u32::MAX);
        } else if (SELECTCIRCUIT_ITEM..SELECTCIRCUIT_ITEM_END).contains(&id)
            && !env.racing.circuits.is_empty()
        {
            let idx = (id - SELECTCIRCUIT_ITEM) as usize;
            if idx < env.racing.circuits.len() {
                env.racing.set_current_circuit(idx);
            }
            self.menu.menu_close(u32::MAX);
        }
        0
    }

    /// Port of `GM_SelectCircuit::OnChange` (`0x5e5290`, RVA `0x1e5290`).
    pub fn on_change(
        &mut self,
        active_id: Option<u32>,
        previous_id: Option<u32>,
        env: &RacingMenuEnv,
    ) -> i32 {
        let Some(id) = active_id else {
            return 0;
        };
        if active_id != previous_id
            && (SELECTCIRCUIT_ITEM..SELECTCIRCUIT_ITEM_END).contains(&id)
            && !env.racing.circuits.is_empty()
        {
            self.picture = format!("circuit{}.bmp", id - SELECTCIRCUIT_ITEM);
            self.menu.set_string(SELECTCIRCUIT_PICTURE, &self.picture);
        }
        0
    }
}

// ============================================================================
// 4. GM_SelectCarManufacturer (`g_m_race.h:126`, `g_m_race.cpp:503`)
// ============================================================================

/// Car manufacturer selection menu (`"selectcarmanufacturer"`).
#[derive(Debug, Clone)]
pub struct GmSelectCarManufacturer {
    pub menu: MenuState,
    pub chosen: u32,
    pub race_cars: u32,
}

impl Default for GmSelectCarManufacturer {
    fn default() -> Self {
        Self::new(u32::MAX)
    }
}

impl GmSelectCarManufacturer {
    pub fn new(race_cars: u32) -> Self {
        Self {
            menu: MenuState::new(),
            chosen: u32::MAX,
            race_cars,
        }
    }

    /// Port of `GM_SelectCarManufacturer::OnBeforeCreate` (`0x5e1db0`, RVA `0x1e1db0`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "selectcarmanufacturer"
    }

    /// Port of `GM_SelectCarManufacturer::OnClick` (`0x5e5560`, RVA `0x1e5560`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            SELECTCARMANUFACTURER_BACK => {
                self.menu.menu_close(u32::MAX);
            }
            id if (SELECTCARMANUFACTURER_ITEM..SELECTCARMANUFACTURER_ITEM_END).contains(&id) => {
                self.menu.menu_open(
                    OpenedMenu::SelectCarModel {
                        manufacturer: id - SELECTCARMANUFACTURER_ITEM,
                    },
                    id,
                );
            }
            _ => {}
        }
        0
    }

    /// Folded sibling of `GM_SelectChampCarManufacturer::OnCloseChild` (`0x5e8340`).
    pub fn on_close_child(&mut self, id: u32, code: u32, target_car: &mut u32) -> i32 {
        if code == 1 && (SELECTCARMANUFACTURER_ITEM..SELECTCARMANUFACTURER_ITEM_END).contains(&id) {
            *target_car = self.chosen;
            self.menu.menu_close(1);
        }
        0
    }
}

// ============================================================================
// 5. GM_SelectCarModel (`g_m_race.h:141`, `g_m_race.cpp:591,599,611,630`)
// ============================================================================

/// Car model selection menu (`"selectcarmodel"`).
#[derive(Debug, Clone)]
pub struct GmSelectCarModel {
    pub menu: MenuState,
    pub manufacturer: u32,
    pub cars: Vec<u32>,
    pub car: u32,
}

impl Default for GmSelectCarModel {
    fn default() -> Self {
        Self::new(0)
    }
}

impl GmSelectCarModel {
    pub fn new(manufacturer: u32) -> Self {
        Self {
            menu: MenuState::new(),
            manufacturer,
            cars: Vec::new(),
            car: 0,
        }
    }

    /// Port of `GM_SelectCarModel::OnBeforeCreate` (`0x5e5610`, RVA `0x1e5610`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "selectcarmodel"
    }

    /// Port of `GM_SelectCarModel::OnClose` (`0x5e58c0`, RVA `0x1e58c0`).
    pub fn on_close(&mut self, env: &mut RacingMenuEnv) -> i32 {
        env.car_db.unload_details();
        0
    }

    /// Port of `GM_SelectCarModel::OnCloseChild` (`0x5e58d0`, RVA `0x1e58d0`).
    pub fn on_close_child(&mut self, id: u32, code: u32, target_chosen: &mut u32) -> i32 {
        if code == 1 && (SELECTCARMODEL_ITEM..SELECTCARMODEL_ITEM_END).contains(&id) {
            *target_chosen = self.car;
            self.menu.menu_close(1);
        }
        0
    }

    /// Port of `GM_SelectCarModel::OnClick` (`0x5e5900`, RVA `0x1e5900`).
    pub fn on_click(
        &mut self,
        id: u32,
        target_chosen: &mut u32,
        env: &RacingMenuEnv,
    ) -> i32 {
        if (SELECTCARMODEL_BACK..=SELECTCARMODEL_LINE).contains(&id) {
            self.menu.menu_close(u32::MAX);
        } else if (SELECTCARMODEL_ITEM..SELECTCARMODEL_ITEM_END).contains(&id) {
            let idx = (id - SELECTCARMODEL_ITEM) as usize;
            if let Some(&car_id) = self.cars.get(idx) {
                if env.car_db.get_car_max_color(car_id) > 1 {
                    self.menu
                        .menu_open(OpenedMenu::SelectCarModification { car: car_id }, id);
                } else {
                    *target_chosen = car_id;
                    self.menu.menu_close(1);
                }
            }
        }
        0
    }

    /// Port of `GM_SelectCarModel::OnChange` (`0x5e5a20`, RVA `0x1e5a20`).
    pub fn on_change(
        &mut self,
        active_id: Option<u32>,
        previous_id: Option<u32>,
        env: &RacingMenuEnv,
    ) -> i32 {
        let Some(id) = active_id else {
            return 0;
        };
        if active_id != previous_id
            && (SELECTCARMODEL_ITEM..SELECTCARMODEL_ITEM_END).contains(&id)
            && !self.cars.is_empty()
        {
            let idx = (id - SELECTCARMODEL_ITEM) as usize;
            if let Some(&car_id) = self.cars.get(idx) {
                self.menu
                    .set_text(SELECTCARMODEL_NAME, env.car_db.get_car_name(car_id));
                if let Some(details) = env.car_db.get_car_details(car_id) {
                    self.menu
                        .set_text_id(SELECTCARMODEL_DESCRIPTION, details.text_id);
                } else {
                    self.menu.set_text(SELECTCARMODEL_DESCRIPTION, "CHYBA");
                }
                let (_, index, _, _) = env.car_db.get_car_params(car_id);
                let picture = format!("car{index:02}.bmp");
                self.menu.set_string(SELECTCARMODEL_PICTURE, &picture);
            }
        }
        0
    }
}

// ============================================================================
// 6. GM_SelectCarModification (`g_m_race.h:168`, `g_m_race.cpp:654`)
// ============================================================================

/// Car color/modification selection menu (`"selectcarmodification"`).
#[derive(Debug, Clone, Default)]
pub struct GmSelectCarModification {
    pub menu: MenuState,
    pub car: u32,
}

impl GmSelectCarModification {
    pub fn new(car: u32) -> Self {
        Self {
            menu: MenuState::new(),
            car,
        }
    }

    /// Port of `GM_SelectCarModification::OnBeforeCreate` (`0x5e5a10`, RVA `0x1e5a10`).
    pub fn on_before_create(&mut self) -> &'static str {
        "selectcarmodification"
    }

    /// Port of `GM_SelectCarModification::OnCreate` (`0x5e5b40`, RVA `0x1e5b40`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        let max_color = env.car_db.get_car_max_color(self.car);
        for i in 1..max_color {
            self.menu.add_component_below(
                SELECTCARMODIFICATION_ITEM + i - 1,
                SELECTCARMODIFICATION_ITEM + i,
                LayoutAdjust::new(1, SELECTCARMODIFICATION_LINE, SELECTCARMODIFICATION_BACK, 0),
            );
        }
        for color in 0..max_color {
            self.menu.set_text_id(
                SELECTCARMODIFICATION_ITEM + color,
                env.car_db.get_car_second_name(self.car, color),
            );
        }
        0
    }
}

// ============================================================================
// 7. GM_SelectOpponents (`g_m_race.h:188`, `g_m_race.cpp:690,711,720`)
// ============================================================================

/// Opponents selection menu (`"selectopponents"`).
#[derive(Debug, Clone, Default)]
pub struct GmSelectOpponents {
    pub menu: MenuState,
    pub cars: [u32; 10],
}

impl GmSelectOpponents {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_SelectOpponents::OnBeforeCreate` (`0x5e5050`, RVA `0x1e5050`).
    pub fn on_before_create(&mut self) -> &'static str {
        "selectopponents"
    }

    /// Port of `GM_SelectOpponents::OnCreate` (`0x5e5c50`, RVA `0x1e5c50`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        let racers = env
            .racing
            .current_circuit()
            .map_or(0, |c| c.racer_count);
        for offset in 0..racers.saturating_sub(1) {
            let id = SELECTOPPONENTS_ITEM + offset;
            self.menu.add_component_below(
                id,
                id + 1,
                LayoutAdjust::new(1, SELECTOPPONENTS_OK, SELECTOPPONENTS_CANCEL, 0),
            );
        }
        self.cars = [0; 10];
        let limit = (racers as usize).min(self.cars.len());
        for (i, slot) in self.cars.iter_mut().enumerate().take(limit) {
            if let Some(opp) = env.racing.champ_opponents.get(i) {
                *slot = opp.car_id;
            }
            if *slot != 0 {
                self.menu
                    .set_text(SELECTOPPONENTS_ITEM + i as u32, env.car_db.get_car_name(*slot));
            }
        }
        0
    }

    /// Port of `GM_SelectOpponents::OnCloseChild` (`0x5e5d10`, RVA `0x1e5d10`).
    pub fn on_close_child(&mut self, id: u32, code: u32, env: &RacingMenuEnv) -> i32 {
        if code != 0 && (SELECTOPPONENTS_ITEM..SELECTOPPONENTS_ITEM_END).contains(&id) {
            let slot = (id - SELECTOPPONENTS_ITEM) as usize;
            if let Some(&car_id) = self.cars.get(slot) {
                self.menu.set_text(id, env.car_db.get_car_name(car_id));
            }
        }
        0
    }

    /// Port of `GM_SelectOpponents::OnClick` (`0x5e5d50`, RVA `0x1e5d50`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        match id {
            SELECTOPPONENTS_OK => {
                let racers = env
                    .racing
                    .current_circuit()
                    .map_or(0, |c| c.racer_count);
                env.racing.clear_opponents();
                env.racing.add_opponents(&self.cars, racers);
                self.menu.menu_close(u32::MAX);
            }
            SELECTOPPONENTS_CANCEL => {
                self.menu.menu_close(u32::MAX);
            }
            id if (SELECTOPPONENTS_ITEM..SELECTOPPONENTS_ITEM_END).contains(&id) => {
                self.menu.menu_open(
                    OpenedMenu::SelectCarManufacturer {
                        target_slot: Some((id - SELECTOPPONENTS_ITEM) as usize),
                        race_cars: u32::MAX,
                    },
                    id,
                );
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// 8. GM_SingleRaceSecond (`g_m_race.h:208`, `g_m_race.cpp:746,856`)
// ============================================================================

/// Single race second page (`"singleracesecond"`).
#[derive(Debug, Clone, Default)]
pub struct GmSingleRaceSecond {
    pub menu: MenuState,
    pub car: u32,
}

impl GmSingleRaceSecond {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_SingleRaceSecond::OnBeforeCreate` (`0x5e4b80`, RVA `0x1e4b80`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "singleracesecond"
    }

    /// Port of `GM_SingleRaceSecond::OnCreate` (`0x5e5e30`, RVA `0x1e5e30`).
    pub fn on_create(&mut self, env: &mut RacingMenuEnv) -> i32 {
        self.car = env.racing.human_opponent.car_id;
        let human_name = env.racing.human_opponent.name.clone();
        let best_times = env
            .racing
            .current_circuit()
            .map(|c| c.best_times.clone())
            .unwrap_or_default();

        if let Some((first, rest)) = best_times.split_first() {
            self.menu.set_dword(SINGLERACESECOND_TIMES, 1);
            self.menu.set_dword(SINGLERACESECOND_TIME_VALUES, first.time);
            let label = format!(
                "{}/{}",
                first.name,
                env.car_db.get_car_name(first.name_index)
            );
            self.menu.set_text(SINGLERACESECOND_TIME_NAMES, &label);
            let is_human = names_equal_n(&first.name, &human_name, RACER_NAME_BYTES);
            mark_human_row_style(
                &mut self.menu,
                &[
                    SINGLERACESECOND_TIMES,
                    SINGLERACESECOND_TIME_NAMES,
                    SINGLERACESECOND_TIME_VALUES,
                ],
                is_human,
            );

            for (i, bt) in rest.iter().enumerate() {
                let offset = i as u32;
                let id_number = SINGLERACESECOND_TIMES + offset + 1;
                let id_name = SINGLERACESECOND_TIME_NAMES + offset + 1;
                let id_time = SINGLERACESECOND_TIME_VALUES + offset + 1;
                self.menu.add_component_below(
                    SINGLERACESECOND_TIMES + offset,
                    id_number,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    SINGLERACESECOND_TIME_NAMES + offset,
                    id_name,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    SINGLERACESECOND_TIME_VALUES + offset,
                    id_time,
                    LayoutAdjust::none(),
                );
                self.menu.set_dword(id_number, offset + 2);
                self.menu.set_dword(id_time, bt.time);
                let row_label = format!("{}/{}", bt.name, env.car_db.get_car_name(bt.name_index));
                self.menu.set_text(id_name, &row_label);
                let row_is_human = names_equal_n(&bt.name, &human_name, RACER_NAME_BYTES);
                mark_human_row_style(&mut self.menu, &[id_number, id_name, id_time], row_is_human);
            }
        } else {
            self.menu.set_hidden(SINGLERACESECOND_TIMES, false);
            self.menu.set_hidden(SINGLERACESECOND_TIME_NAMES, false);
            self.menu.set_hidden(SINGLERACESECOND_TIME_VALUES, false);
        }

        self.menu.set_dword(SINGLERACESECOND_COMPETITORS, 1);
        let human_label = format!(
            "{}/{}",
            env.racing.human_opponent.name,
            env.car_db.get_car_name(env.racing.human_opponent.car_id)
        );
        self.menu
            .set_text(SINGLERACESECOND_COMPETITOR_NAMES, &human_label);

        let opp_count = env.racing.champ_opponents.len();
        for i in 0..opp_count {
            let offset = i as u32;
            self.menu.add_component_below(
                SINGLERACESECOND_COMPETITORS + offset,
                SINGLERACESECOND_COMPETITORS + offset + 1,
                LayoutAdjust::none(),
            );
            self.menu.add_component_below(
                SINGLERACESECOND_COMPETITOR_NAMES + offset,
                SINGLERACESECOND_COMPETITOR_NAMES + offset + 1,
                LayoutAdjust::none(),
            );
            self.menu
                .set_dword(SINGLERACESECOND_COMPETITORS + offset + 1, offset + 2);
        }
        for (i, opponent) in env.racing.champ_opponents.iter().enumerate() {
            let opp_label = format!(
                "{}/{}",
                opponent.name,
                env.car_db.get_car_name(opponent.car_id)
            );
            self.menu
                .set_text(SINGLERACESECOND_COMPETITOR_NAMES + 1 + i as u32, &opp_label);
        }

        env.racing.single_race_picture = format!("circuit{}.bmp", env.racing.current_circuit_id());
        self.menu
            .set_string(SINGLERACESECOND_PICTURE, &env.racing.single_race_picture);
        if let Some(circuit) = env.racing.current_circuit() {
            self.menu.set_text(SINGLERACESECOND_CIRCUIT, &circuit.name);
        }
        self.menu
            .set_text(SINGLERACESECOND_CAR, env.car_db.get_car_name(self.car));
        if env.racing.damage {
            self.menu
                .set_text_id(SINGLERACESECOND_DAMAGE, TEXT_DAMAGE_ON);
        } else {
            self.menu
                .set_text_id(SINGLERACESECOND_DAMAGE, TEXT_DAMAGE_OFF);
        }
        0
    }

    /// Port of `GM_SingleRaceSecond::OnClick` (`0x5e62e0`, RVA `0x1e62e0`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            SINGLERACESECOND_PRACTICE => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_PRACTICE);
            }
            SINGLERACESECOND_QUALIFY => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_QUALIFY);
            }
            SINGLERACESECOND_RACE => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_RACE);
            }
            SINGLERACESECOND_UNKNOWN_1C6 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_REPLAY);
            }
            SINGLERACESECOND_BACK => {
                self.menu.menu_close(u32::MAX);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// 9. GM_SingleRaceResults (`g_m_race.h:229`, `g_m_race.cpp:882,1078,1118`)
// ============================================================================

/// Single race results menu (`"singleraceresults"`).
#[derive(Debug, Clone)]
pub struct GmSingleRaceResults {
    pub menu: MenuState,
    pub unknown_30: i32,
    pub unknown_34: i32,
    pub refresh_time: u32,
}

impl Default for GmSingleRaceResults {
    fn default() -> Self {
        Self::new()
    }
}

impl GmSingleRaceResults {
    pub fn new() -> Self {
        Self {
            menu: MenuState::new(),
            unknown_30: 0,
            unknown_34: 200,
            refresh_time: 0,
        }
    }

    /// Port of `GM_SingleRaceResults::OnBeforeCreate` (`0x556f30`, RVA `0x156f30`).
    pub fn on_before_create(&mut self) -> &'static str {
        "singleraceresults"
    }

    /// Port of `GM_SingleRaceResults::OnCreate` (`0x5e6360`, RVA `0x1e6360`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        self.refresh_time = 0;
        if env.racing.mission_race {
            self.menu.set_hidden(SINGLERACERESULTS_RETRY, false);
        }
        let Some(circuit) = env.racing.current_circuit() else {
            return -1;
        };

        let times = &circuit.best_times;
        let record_id = env.racing.human_opponent.best_lap_record_id;
        let record_entry = record_id.and_then(|rid| times.iter().find(|bt| bt.record_id == rid));
        let place = env.racing.human_opponent.id as u32;
        let mut record_number = 0u32;
        let mut record_name = 0u32;
        let mut record_time = 0u32;

        match env.racing.race_mode {
            RACE_MODE_PRACTICE => {
                self.menu
                    .set_text_id(SINGLERACERESULTS_WINDOW, TEXT_RESULTS_PRACTICE);
            }
            RACE_MODE_QUALIFYING => {
                self.menu
                    .set_text_id(SINGLERACERESULTS_WINDOW, TEXT_RESULTS_QUALIFYING);
            }
            RACE_MODE_RACE => {
                self.menu
                    .set_text_id(SINGLERACERESULTS_WINDOW, TEXT_RESULTS_RACE);
            }
            _ => {}
        }

        let ordinals = env.text_db.get_text(TEXT_ORDINALS);
        if let Some(ordinal) = extract_semicolon_token(ordinals, place, false) {
            let finished = if env.racing.human_opponent.dead {
                env.text_db.get_text(TEXT_YOU_DID_NOT_FINISH).to_owned()
            } else {
                format!("{}{ordinal}", env.text_db.get_text(TEXT_YOU_FINISHED))
            };
            self.menu.set_text(SINGLERACERESULTS_FINISHED, &finished);
        }

        if let Some(record) = record_entry {
            self.menu
                .set_dword(SINGLERACERESULTS_RECORD_TIME, record.time);
            self.menu
                .set_text(SINGLERACERESULTS_RECORD, env.text_db.get_text(TEXT_NEW_RECORD));
        } else {
            self.menu.set_hidden(SINGLERACERESULTS_RECORD, false);
            self.menu.set_hidden(SINGLERACERESULTS_RECORD_LAP, false);
            self.menu.set_hidden(SINGLERACERESULTS_RECORD_TIME, false);
        }

        let num_opponents = env.racing.race_opponents.len();
        if let Some((first, rest)) = times.split_first() {
            let mut standing = 1u32;
            self.menu.set_dword(SINGLERACERESULTS_TIMES, standing);
            standing += 1;
            self.menu
                .set_dword(SINGLERACERESULTS_TIME_VALUES, first.time);
            let display_name = if env.racing.mission_race
                && names_equal_n(&first.name, "Martin Lichtenberg", RACER_NAME_BYTES)
            {
                "Georgio Popino"
            } else {
                first.name.as_str()
            };
            self.menu
                .set_text(SINGLERACERESULTS_TIME_NAMES, display_name);
            if record_id == Some(first.record_id) {
                record_number = SINGLERACERESULTS_TIMES;
                record_name = SINGLERACERESULTS_TIME_NAMES;
                record_time = SINGLERACERESULTS_TIME_VALUES;
            }

            let mut row = 0u32;
            for (idx, bt) in rest.iter().enumerate() {
                if idx + 1 >= num_opponents {
                    break;
                }
                let id_number = SINGLERACERESULTS_TIMES + row;
                let id_time = SINGLERACERESULTS_TIME_VALUES + row;
                self.menu
                    .add_component_below(id_number, id_number + 1, LayoutAdjust::none());
                self.menu.add_component_below(
                    SINGLERACERESULTS_TIME_NAMES + row,
                    SINGLERACERESULTS_TIME_NAMES + row + 1,
                    LayoutAdjust::none(),
                );
                self.menu
                    .add_component_below(id_time, id_time + 1, LayoutAdjust::none());
                row += 1;
                self.menu.set_dword(SINGLERACERESULTS_TIMES + row, standing);
                standing += 1;
                self.menu
                    .set_dword(SINGLERACERESULTS_TIME_VALUES + row, bt.time);
                let row_name = if env.racing.mission_race
                    && names_equal_n(&bt.name, "Martin Lichtenberg", RACER_NAME_BYTES)
                {
                    "Georgio Popino"
                } else {
                    bt.name.as_str()
                };
                self.menu
                    .set_text(SINGLERACERESULTS_TIME_NAMES + row, row_name);
                if record_id == Some(bt.record_id) {
                    record_number = SINGLERACERESULTS_TIMES + row;
                    record_name = SINGLERACERESULTS_TIME_NAMES + row;
                    record_time = SINGLERACERESULTS_TIME_VALUES + row;
                }
            }
        } else {
            self.menu.set_hidden(SINGLERACERESULTS_TIMES, false);
            self.menu.set_hidden(SINGLERACERESULTS_TIME_NAMES, false);
            self.menu.set_hidden(SINGLERACERESULTS_TIME_VALUES, false);
        }

        if record_number != 0 {
            mark_human_row_style(
                &mut self.menu,
                &[record_number, record_name, record_time],
                true,
            );
        }

        let show_points = env.racing.race_mode != RACE_MODE_QUALIFYING
            && env.racing.race_type == RACE_TYPE_CHAMPIONSHIP;
        if show_points {
            self.menu.set_hidden(SINGLERACERESULTS_TOTAL_TIMES, false);
        } else {
            self.menu.set_hidden(SINGLERACERESULTS_POINTS, false);
        }

        let mut grid_row = 0u32;
        let mut standing = 1u32;
        if num_opponents > 0 {
            self.menu.set_dword(SINGLERACERESULTS_COMPETITORS, standing);
            standing += 1;
            for _ in 1..num_opponents {
                self.menu.add_component_below(
                    SINGLERACERESULTS_COMPETITORS + grid_row,
                    SINGLERACERESULTS_COMPETITORS + grid_row + 1,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    SINGLERACERESULTS_COMPETITOR_NAMES + grid_row,
                    SINGLERACERESULTS_COMPETITOR_NAMES + grid_row + 1,
                    LayoutAdjust::none(),
                );
                if show_points {
                    self.menu.add_component_below(
                        SINGLERACERESULTS_POINTS + grid_row,
                        SINGLERACERESULTS_POINTS + grid_row + 1,
                        LayoutAdjust::none(),
                    );
                } else {
                    self.menu.add_component_below(
                        SINGLERACERESULTS_TOTAL_TIMES + grid_row,
                        SINGLERACERESULTS_TOTAL_TIMES + grid_row + 1,
                        LayoutAdjust::none(),
                    );
                }
                grid_row += 1;
                self.menu
                    .set_dword(SINGLERACERESULTS_COMPETITORS + grid_row, standing);
                standing += 1;
            }
        } else {
            self.menu.set_hidden(SINGLERACERESULTS_COMPETITORS, false);
            self.menu
                .set_hidden(SINGLERACERESULTS_COMPETITOR_NAMES, false);
            self.menu.set_hidden(SINGLERACERESULTS_POINTS, false);
            self.menu.set_hidden(SINGLERACERESULTS_TOTAL_TIMES, false);
        }

        for (i, &opp_ref) in env.racing.race_opponents.iter().enumerate() {
            let Some(opponent) = env.racing.opponent_by_ref(opp_ref) else {
                continue;
            };
            let opp_standing = opponent.id as u32;
            if opp_standing != 0 {
                let offset = opp_standing - 1;
                let comp_id = SINGLERACERESULTS_COMPETITORS + offset;
                let name_id = SINGLERACERESULTS_COMPETITOR_NAMES + offset;
                let points_id = SINGLERACERESULTS_POINTS + offset;
                let time_id = SINGLERACERESULTS_TOTAL_TIMES + offset;
                if opponent.dead {
                    self.menu.set_text_id(points_id, TEXT_DNF);
                    self.menu.set_dword(points_id, 0);
                    self.menu.set_text_id(time_id, TEXT_DNF);
                    self.menu.set_dword(time_id, 0);
                } else {
                    self.menu.set_dword(points_id, opponent.get_race_points());
                    if env.racing.race_mode == RACE_MODE_QUALIFYING {
                        self.menu.set_dword(time_id, opponent.qtime as u32);
                    } else {
                        self.menu.set_dword(time_id, opponent.race_time as u32);
                    }
                }
                let opp_label = format!(
                    "{}/{}",
                    opponent.name,
                    env.car_db.get_car_name(opponent.car_id)
                );
                self.menu.set_text(name_id, &opp_label);
                if opp_ref == OpponentRef::Human {
                    mark_human_row_style(
                        &mut self.menu,
                        &[comp_id, name_id, points_id, time_id],
                        true,
                    );
                }
            } else {
                let idx = i as u32;
                self.menu
                    .set_hidden(SINGLERACERESULTS_COMPETITORS + idx, false);
                self.menu
                    .set_hidden(SINGLERACERESULTS_COMPETITOR_NAMES + idx, false);
                self.menu.set_hidden(SINGLERACERESULTS_POINTS + idx, false);
            }
        }

        self.menu.set_dword(
            SINGLERACERESULTS_BEST_LAP,
            env.racing.human_opponent.best_lap_time,
        );
        self.menu.set_dword(
            SINGLERACERESULTS_RACE_TIME,
            env.racing.human_opponent.race_time as u32,
        );
        0
    }

    /// Port of `GM_SingleRaceResults::OnClick` (`0x5e6aa0`, RVA `0x1e6aa0`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            SINGLERACERESULTS_CONTINUE => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_CONTINUE);
            }
            SINGLERACERESULTS_UNKNOWN_1F6 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_30);
            }
            SINGLERACERESULTS_UNKNOWN_1F7 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_31);
            }
            SINGLERACERESULTS_RETRY => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_RETRY);
            }
            SINGLERACERESULTS_UNKNOWN_2C6 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_39);
            }
            SINGLERACERESULTS_UNKNOWN_2C7 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_3A);
            }
            _ => {}
        }
        0
    }

    /// Folded sibling of `GM_ChampionshipResults::OnKey` (`0x5e6c10`).
    pub fn on_key(&mut self, key: u8, _shift: u32, env: &mut RacingMenuEnv) -> i32 {
        if key == DIK_F2 {
            env.racing.toggle_results_visibility();
            self.menu.set_hidden(
                SINGLERACERESULTS_WINDOW,
                env.racing.get_results_visibility(),
            );
        }
        0
    }

    /// Port of `GM_SingleRaceResults::OnTick` (`0x5e6c50`, RVA `0x1e6c50`).
    pub fn on_tick(&mut self, time: u32, env: &RacingMenuEnv) -> i32 {
        self.refresh_time = self.refresh_time.wrapping_add(time);
        if self.refresh_time > 1000 {
            self.refresh_time = 0;
            self.menu.menu_exchange();
            self.menu.set_hidden(
                SINGLERACERESULTS_WINDOW,
                env.racing.get_results_visibility(),
            );
        }
        0
    }
}

// ============================================================================
// 10. GM_DamageDifficulty (`g_m_race.h:254`, `g_m_race.cpp:1132,1143`)
// ============================================================================

/// Damage and difficulty configuration menu (`"damageanddifficulty"`).
#[derive(Debug, Clone, Default)]
pub struct GmDamageDifficulty {
    pub menu: MenuState,
    pub difficulty: u32,
}

impl GmDamageDifficulty {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_DamageDifficulty::OnBeforeCreate` (`0x5564d0`, RVA `0x1564d0`).
    pub fn on_before_create(&mut self) -> &'static str {
        "damageanddifficulty"
    }

    /// Port of `GM_DamageDifficulty::OnCreate` (`0x5e6ca0`, RVA `0x1e6ca0`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        self.difficulty = env.racing.difficulty as u32;
        self.menu.set_text_id(
            DAMAGEDIFFICULTY_DIFFICULTY,
            self.difficulty.wrapping_add(DIFFICULTY_TEXT_FIRST),
        );
        self.menu.set_range_dword(
            DAMAGEDIFFICULTY_OPPONENT_CARS,
            TEXT_OPPONENT_CARS_FIRST,
            TEXT_OPPONENT_CARS_LAST,
        );
        self.menu
            .set_bool(DAMAGEDIFFICULTY_OPPONENT_CARS, env.racing.damage);
        0
    }

    /// Port of `GM_DamageDifficulty::OnClick` (`0x5e6cf0`, RVA `0x1e6cf0`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        match id {
            DAMAGEDIFFICULTY_CANCEL => {
                self.menu.menu_close(u32::MAX);
                0
            }
            DAMAGEDIFFICULTY_OK => {
                env.racing.difficulty = self.difficulty as i32;
                env.racing.damage = self.menu.get_bool(DAMAGEDIFFICULTY_OPPONENT_CARS);
                self.menu.menu_close(u32::MAX);
                0
            }
            DAMAGEDIFFICULTY_DIFFICULTY => {
                self.difficulty += 1;
                if self.difficulty >= DIFFICULTY_COUNT {
                    self.difficulty = 0;
                }
                self.menu.set_text_id(
                    DAMAGEDIFFICULTY_DIFFICULTY,
                    self.difficulty + DIFFICULTY_TEXT_FIRST,
                );
                0
            }
            _ => 0,
        }
    }
}

// ============================================================================
// 11. GM_Championship (`g_m_race.h:274`, `g_m_race.cpp:1167,1221`)
// ============================================================================

/// Championship selection menu (`"championship"`).
#[derive(Debug, Clone, Default)]
pub struct GmChampionship {
    pub menu: MenuState,
}

impl GmChampionship {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_Championship::OnBeforeCreate` (`0x5e4a40`, RVA `0x1e4a40`).
    pub fn on_before_create(&mut self) -> &'static str {
        "championship"
    }

    /// Port of `GM_Championship::OnCreate` (`0x5e6d80`, RVA `0x1e6d80`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        let mut id = CHAMPIONSHIP_ROUND;
        let mut iter = env.racing.champs.iter();
        if let Some(first) = iter.next() {
            self.menu
                .set_text_id(CHAMPIONSHIP_CLASS, CHAMPIONSHIP_CLASS_TEXT);
            self.menu.set_text_id(id, id);
            match first.lock_state {
                ER_LOCK_PASSED => self.menu.set_bool(id, true),
                ER_LOCK_OPEN => self.menu.set_bool(id, false),
                _ => self.menu.set_disabled(id, false),
            }
            let mut y = self.menu.component(id).map_or(0.0, |c| c.sy + c.y);
            let class_offset = CHAMPIONSHIP_ROUND - CHAMPIONSHIP_CLASS;
            let class_text_offset = CHAMPIONSHIP_ROUND - CHAMPIONSHIP_CLASS_TEXT;
            let adjust = LayoutAdjust::new(
                CHAMPIONSHIP_WINDOW,
                CHAMPIONSHIP_UNKNOWN_1A6,
                CHAMPIONSHIP_EXIT,
                0,
            );
            for champ in iter {
                y = self.menu.add_component_at(
                    y,
                    id - class_offset,
                    id - class_offset + 1,
                    adjust,
                );
                let next_id = id + 1;
                y = self.menu.add_component_at(y, id, next_id, adjust);
                id = next_id;
                self.menu
                    .set_text_id(id - class_offset, id - class_text_offset);
                self.menu.set_text_id(id, id);
                match champ.lock_state {
                    ER_LOCK_PASSED => {
                        self.menu.set_bool(id, true);
                        self.menu.set_disabled(id, true);
                    }
                    ER_LOCK_OPEN => {
                        self.menu.set_bool(id, false);
                        self.menu.set_disabled(id, true);
                    }
                    _ => {
                        self.menu.set_disabled(id, false);
                    }
                }
            }
        }
        0
    }

    /// Port of `GM_Championship::OnClick` (`0x5e6ed0`, RVA `0x1e6ed0`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        if id == CHAMPIONSHIP_EXIT {
            self.menu.menu_close(u32::MAX);
        } else if (CHAMPIONSHIP_ROUND..CHAMPIONSHIP_ROUND + CHAMPIONSHIP_MAX).contains(&id)
            && !env.racing.champs.is_empty()
        {
            let idx = (id - CHAMPIONSHIP_ROUND) as usize;
            if idx < env.racing.champs.len() {
                env.racing.set_current_champ(idx);
                self.menu.menu_open(
                    OpenedMenu::SelectInRound {
                        champ_index: idx,
                        text_id: id,
                    },
                    id,
                );
            }
        }
        0
    }

    /// Folded sibling of `GM_SelectInRound::OnTick` (`0x5e6fc0`).
    pub fn on_tick(&mut self, _time: u32, env: &mut RacingMenuEnv) -> i32 {
        if env.camera.last_camera_target_id != RACING_CHAMPIONSHIP {
            env.camera
                .set_camera_target_id(RACING_CHAMPIONSHIP, &mut self.menu);
        }
        0
    }
}

// ============================================================================
// 12. GM_SelectInRound (`g_m_race.h:290`, `g_m_race.cpp:1251,1303,1323`)
// ============================================================================

/// Championship round circuit selection menu (`"selectinround"`).
#[derive(Debug, Clone, Default)]
pub struct GmSelectInRound {
    pub menu: MenuState,
    pub champ_index: usize,
    pub text_id: u32,
}

impl GmSelectInRound {
    pub fn new(champ_index: usize, text_id: u32) -> Self {
        Self {
            menu: MenuState::new(),
            champ_index,
            text_id,
        }
    }

    /// Port of `GM_SelectInRound::OnBeforeCreate` (`0x5e4d20`, RVA `0x1e4d20`).
    pub fn on_before_create(&mut self) -> &'static str {
        "selectinround"
    }

    /// Port of `GM_SelectInRound::OnCreate` (`0x5e6fe0`, RVA `0x1e6fe0`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        if self.text_id != 0 {
            self.menu.set_text_id(SELECTINROUND_WINDOW, self.text_id);
        }
        let mut id = SELECTINROUND_CIRCUIT;
        let Some(champ) = env.racing.champs.get(self.champ_index) else {
            return 0;
        };
        let mut iter = champ.circuits.iter();
        if let Some(first) = iter.next() {
            if let Some(c) = first
                .circuit_index
                .and_then(|ci| env.racing.circuits.get(ci))
            {
                self.menu.set_text(id, &c.name);
            }
            match first.lock_state {
                ER_LOCK_PASSED => self.menu.set_bool(id, true),
                ER_LOCK_OPEN => self.menu.set_bool(id, false),
                _ => self.menu.set_disabled(id, false),
            }
            let mut y = self.menu.component(id).map_or(0.0, |c| c.sy + c.y);
            let adjust = LayoutAdjust::new(SELECTINROUND_WINDOW, SELECTINROUND_BACK, 0, 0);
            for cc in iter {
                y = self.menu.add_component_at(y, id, id + 1, adjust);
                id += 1;
                if let Some(c) = cc
                    .circuit_index
                    .and_then(|ci| env.racing.circuits.get(ci))
                {
                    self.menu.set_text(id, &c.name);
                }
                match cc.lock_state {
                    ER_LOCK_PASSED => {
                        self.menu.set_bool(id, true);
                        self.menu.set_disabled(id, true);
                    }
                    ER_LOCK_OPEN => {
                        self.menu.set_bool(id, false);
                        self.menu.set_disabled(id, true);
                    }
                    _ => {
                        self.menu.set_disabled(id, false);
                    }
                }
            }
        }
        0
    }

    /// Port of `GM_SelectInRound::OnClick` (`0x5e70f0`, RVA `0x1e70f0`).
    pub fn on_click(&mut self, id: u32, env: &mut RacingMenuEnv) -> i32 {
        if id == SELECTINROUND_BACK {
            self.menu.menu_close(u32::MAX);
        } else if (SELECTINROUND_CIRCUIT..SELECTINROUND_CIRCUIT + SELECTINROUND_MAX).contains(&id) {
            let circuit_count = env
                .racing
                .champs
                .get(self.champ_index)
                .map_or(0, |ch| ch.circuits.len());
            let idx = (id - SELECTINROUND_CIRCUIT) as usize;
            if idx < circuit_count {
                env.racing.set_current_champ_circuit(self.champ_index, idx);
                self.menu.menu_open(OpenedMenu::ChampionshipRace, 0);
            }
        }
        0
    }

    /// Port of `GM_SelectInRound::OnTick` (`0x5e6fc0`, RVA `0x1e6fc0`, folded with `GM_Championship::OnTick`).
    pub fn on_tick(&mut self, _time: u32, env: &mut RacingMenuEnv) -> i32 {
        if env.camera.last_camera_target_id != RACING_CHAMPIONSHIP {
            env.camera
                .set_camera_target_id(RACING_CHAMPIONSHIP, &mut self.menu);
        }
        0
    }
}

// ============================================================================
// 13. GM_ChampionshipRace (`g_m_race.h:317`, `g_m_race.cpp:1336,1473,1504`)
// ============================================================================

/// Championship race preparation menu (`"championshiprace"`).
#[derive(Debug, Clone, Default)]
pub struct GmChampionshipRace {
    pub menu: MenuState,
    pub car: u32,
}

impl GmChampionshipRace {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_ChampionshipRace::OnBeforeCreate` (`0x5e4d30`, RVA `0x1e4d30`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "championshiprace"
    }

    /// Port of `GM_ChampionshipRace::OnCreate` (`0x5e71b0`, RVA `0x1e71b0`).
    pub fn on_create(&mut self, env: &mut RacingMenuEnv) -> i32 {
        self.car = env.racing.human_opponent.car_id;
        let can_run = env.racing.can_run_race();
        self.menu.set_disabled(CHAMPIONSHIPRACE_PRACTICE, can_run);
        self.menu.set_disabled(CHAMPIONSHIPRACE_QUALIFY, can_run);
        self.menu.set_disabled(CHAMPIONSHIPRACE_RACE, can_run);
        self.menu.set_disabled(CHAMPIONSHIPRACE_REPLAY, false);

        let human_name = env.racing.human_opponent.name.clone();
        let best_times = env
            .racing
            .current_champ_circuit()
            .map(|cc| cc.best_times.clone())
            .unwrap_or_default();

        if let Some((first, rest)) = best_times.split_first() {
            self.menu.set_dword(CHAMPIONSHIPRACE_TIMES, 1);
            self.menu.set_dword(CHAMPIONSHIPRACE_TIME_VALUES, first.time);
            let label = format!(
                "{}/{}",
                first.name,
                env.car_db.get_car_name(first.name_index)
            );
            self.menu.set_text(CHAMPIONSHIPRACE_TIME_NAMES, &label);
            let is_human = names_equal_n(&first.name, &human_name, RACER_NAME_BYTES);
            mark_human_row_style(
                &mut self.menu,
                &[
                    CHAMPIONSHIPRACE_TIMES,
                    CHAMPIONSHIPRACE_TIME_NAMES,
                    CHAMPIONSHIPRACE_TIME_VALUES,
                ],
                is_human,
            );

            for (i, bt) in rest.iter().enumerate() {
                let offset = i as u32;
                let id = CHAMPIONSHIPRACE_TIMES + offset + 1;
                let id_name = CHAMPIONSHIPRACE_TIME_NAMES + offset + 1;
                let id_time = CHAMPIONSHIPRACE_TIME_VALUES + offset + 1;
                self.menu.add_component_below(
                    CHAMPIONSHIPRACE_TIMES + offset,
                    id,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    CHAMPIONSHIPRACE_TIME_NAMES + offset,
                    id_name,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    CHAMPIONSHIPRACE_TIME_VALUES + offset,
                    id_time,
                    LayoutAdjust::none(),
                );
                self.menu.set_dword(id, offset + 2);
                self.menu.set_dword(id_time, bt.time);
                let row_label = format!("{}/{}", bt.name, env.car_db.get_car_name(bt.name_index));
                self.menu.set_text(id_name, &row_label);
                let row_is_human = names_equal_n(&bt.name, &human_name, RACER_NAME_BYTES);
                mark_human_row_style(&mut self.menu, &[id, id_name, id_time], row_is_human);
            }
        } else {
            self.menu.delete_component(CHAMPIONSHIPRACE_TIMES);
            self.menu.delete_component(CHAMPIONSHIPRACE_TIME_NAMES);
            self.menu.delete_component(CHAMPIONSHIPRACE_TIME_VALUES);
        }

        let champ_snapshot = env
            .racing
            .current_champ()
            .map(|ch| (ch.opponent_count, ch.results.clone()));

        match champ_snapshot {
            Some((opponent_count, results)) if opponent_count > 0 => {
                self.menu.set_dword(CHAMPIONSHIPRACE_COMPETITORS, 1);
                for i in 0..opponent_count {
                    self.menu.add_component_below(
                        CHAMPIONSHIPRACE_COMPETITORS + i,
                        CHAMPIONSHIPRACE_COMPETITORS + i + 1,
                        LayoutAdjust::none(),
                    );
                    self.menu.add_component_below(
                        CHAMPIONSHIPRACE_COMPETITOR_NAMES + i,
                        CHAMPIONSHIPRACE_COMPETITOR_NAMES + i + 1,
                        LayoutAdjust::none(),
                    );
                    self.menu.add_component_below(
                        CHAMPIONSHIPRACE_COMPETITOR_POINTS + i,
                        CHAMPIONSHIPRACE_COMPETITOR_POINTS + i + 1,
                        LayoutAdjust::none(),
                    );
                    self.menu
                        .set_dword(CHAMPIONSHIPRACE_COMPETITORS + i + 1, i + 2);
                }
                for j in 0..=opponent_count {
                    let Some(res) = results.get(j as usize) else {
                        break;
                    };
                    if let Some(opponent) = env.racing.opponent_by_ref(res.opponent) {
                        let opp_label = format!(
                            "{}/{}",
                            opponent.name,
                            env.car_db.get_car_name(opponent.car_id)
                        );
                        self.menu
                            .set_text(CHAMPIONSHIPRACE_COMPETITOR_NAMES + j, &opp_label);
                    }
                    if res.opponent == OpponentRef::Human {
                        mark_human_row_style(
                            &mut self.menu,
                            &[
                                CHAMPIONSHIPRACE_COMPETITOR_NAMES + j,
                                CHAMPIONSHIPRACE_COMPETITOR_POINTS + j,
                                CHAMPIONSHIPRACE_COMPETITORS + j,
                            ],
                            true,
                        );
                    }
                    if res.points != 0 {
                        self.menu
                            .set_dword(CHAMPIONSHIPRACE_COMPETITOR_POINTS + j, res.points);
                    } else {
                        self.menu
                            .delete_component(CHAMPIONSHIPRACE_COMPETITOR_POINTS + j);
                    }
                }
            }
            _ => {
                self.menu.delete_component(CHAMPIONSHIPRACE_COMPETITORS);
                self.menu
                    .delete_component(CHAMPIONSHIPRACE_COMPETITOR_NAMES);
                self.menu
                    .delete_component(CHAMPIONSHIPRACE_COMPETITOR_POINTS);
            }
        }

        env.racing.championship_race_picture =
            format!("circuit{}.bmp", env.racing.current_circuit_id());
        self.menu.set_string(
            CHAMPIONSHIPRACE_PICTURE,
            &env.racing.championship_race_picture,
        );
        if let Some(circuit) = env.racing.current_circuit() {
            self.menu.set_text(CHAMPIONSHIPRACE_CIRCUIT, &circuit.name);
        }
        if self.car != 0 && self.car < u32::MAX {
            self.menu
                .set_text(CHAMPIONSHIPRACE_CAR, env.car_db.get_car_name(self.car));
        }
        self.menu.set_text_id(
            CHAMPIONSHIPRACE_WINDOW,
            (env.racing.current_champ_id() as u32).wrapping_add(CHAMPIONSHIP_ROUND),
        );
        0
    }

    /// Port of `GM_ChampionshipRace::OnClick` (`0x5e7740`, RVA `0x1e7740`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            CHAMPIONSHIPRACE_PRACTICE => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_PRACTICE);
            }
            CHAMPIONSHIPRACE_QUALIFY => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_QUALIFY);
            }
            CHAMPIONSHIPRACE_RACE => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_RACE);
            }
            CHAMPIONSHIPRACE_REPLAY => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_REPLAY);
            }
            CHAMPIONSHIPRACE_GARAGE => {
                self.menu.menu_open(
                    OpenedMenu::SelectChampCarManufacturer {
                        race_cars: u32::MAX,
                    },
                    id,
                );
            }
            CHAMPIONSHIPRACE_DAMAGE => {
                self.menu.menu_open(OpenedMenu::DamageDifficulty, id);
            }
            CHAMPIONSHIPRACE_BACK => {
                self.menu.menu_close(u32::MAX);
            }
            _ => {}
        }
        0
    }

    /// Port of `GM_ChampionshipRace::OnCloseChild` (`0x5e7890`, RVA `0x1e7890`).
    pub fn on_close_child(&mut self, id: u32, code: u32, env: &mut RacingMenuEnv) -> i32 {
        if id == CHAMPIONSHIPRACE_GARAGE && code == 1 {
            env.racing.human_opponent.car_id = self.car;
            self.menu.menu_exchange();
        }
        0
    }
}

// ============================================================================
// 14. GM_GameMenuRacing (`g_m_race.h:342`, `g_m_race.cpp:1515`)
// ============================================================================

/// In-race pause menu (`"gamemenuracing"`).
#[derive(Debug, Clone, Default)]
pub struct GmGameMenuRacing {
    pub menu: MenuState,
}

impl GmGameMenuRacing {
    pub fn new() -> Self {
        Self::default()
    }

    /// Port of `GM_GameMenuRacing::OnBeforeCreate` (`0x549910`, RVA `0x149910`).
    pub fn on_before_create(&mut self) -> &'static str {
        "gamemenuracing"
    }

    /// Port of `GM_GameMenuRacing::OnClick` (`0x5e78c0`, RVA `0x1e78c0`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            GAMEMENURACING_EXIT => {
                self.menu.menu_open(OpenedMenu::GameMenuExit, id);
            }
            GAMEMENURACING_OPTIONS => {
                self.menu.menu_open(OpenedMenu::Options, id);
            }
            GAMEMENURACING_RESUME => {
                self.menu.menu_close_all(u32::MAX, GAMEMENU_RESULT_RESUME);
            }
            GAMEMENURACING_SKIP => {
                self.menu
                    .menu_close_all(u32::MAX, GAMEMENURACING_RESULT_SKIP);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// 15. GM_ChampionshipResults (`g_m_race.h:358`, `g_m_race.cpp:1538,1711,1733`)
// ============================================================================

/// Championship race results menu (`"championshipresults"`).
#[derive(Debug, Clone)]
pub struct GmChampionshipResults {
    pub menu: MenuState,
    pub unknown_30: i32,
    pub unknown_34: i32,
    pub exchange_timer: u32,
}

impl Default for GmChampionshipResults {
    fn default() -> Self {
        Self::new()
    }
}

impl GmChampionshipResults {
    pub fn new() -> Self {
        Self {
            menu: MenuState::new(),
            unknown_30: 0,
            unknown_34: 200,
            exchange_timer: 0,
        }
    }

    /// Port of `GM_ChampionshipResults::OnBeforeCreate` (`0x556f40`, RVA `0x156f40`).
    pub fn on_before_create(&mut self) -> &'static str {
        "championshipresults"
    }

    /// Port of `GM_ChampionshipResults::OnCreate` (`0x5e79a0`, RVA `0x1e79a0`).
    pub fn on_create(&mut self, env: &RacingMenuEnv) -> i32 {
        self.exchange_timer = 500;
        if env.racing.current_circuit().is_none() {
            return -1;
        }
        let Some(champ) = env.racing.current_champ() else {
            return -1;
        };
        let times = env
            .racing
            .current_champ_circuit()
            .map_or(&[][..], |cc| cc.best_times.as_slice());
        let record_id = env.racing.human_opponent.best_race_record_id;
        let record_entry = record_id.and_then(|rid| times.iter().find(|bt| bt.record_id == rid));
        let mut time_place = 0u32;
        let mut time_name = 0u32;
        let mut time_time = 0u32;
        let place = champ.get_championship_pos(OpponentRef::Human);

        match env.racing.race_mode {
            RACE_MODE_PRACTICE => {
                self.menu
                    .set_text_id(CHAMPRESULTS_WINDOW, TEXT_RESULTS_PRACTICE);
            }
            RACE_MODE_QUALIFYING => {
                self.menu
                    .set_text_id(CHAMPRESULTS_WINDOW, TEXT_RESULTS_QUALIFYING);
            }
            RACE_MODE_RACE => {
                self.menu
                    .set_text_id(CHAMPRESULTS_WINDOW, TEXT_RESULTS_RACE);
            }
            _ => {}
        }

        let places_text = env.text_db.get_text(TEXT_PLACES);
        if let Some(place_token) = extract_semicolon_token(places_text, place, true) {
            let title = format!("{}{place_token}", env.text_db.get_text(TEXT_YOU_ARE));
            self.menu.set_text(CHAMPRESULTS_PLACE, &title);
        }

        if let Some(record) = record_entry {
            self.menu
                .set_dword(CHAMPRESULTS_RECORD_TIME, record.time);
        } else {
            self.menu.delete_component(CHAMPRESULTS_RECORD_LABEL);
            self.menu.delete_component(CHAMPRESULTS_RECORD_TEXT);
            self.menu.delete_component(CHAMPRESULTS_RECORD_TIME);
        }

        let num_opponents = env.racing.race_opponents.len();
        if let Some((first, rest)) = times.split_first() {
            let mut row = 0u32;
            let mut time_rank = 1u32;
            self.menu
                .set_dword(CHAMPRESULTS_TIME_PLACE + row, time_rank);
            time_rank += 1;
            self.menu.set_dword(CHAMPRESULTS_TIME + row, first.time);
            self.menu
                .set_text(CHAMPRESULTS_TIME_NAME + row, &first.name);
            if record_id == Some(first.record_id) {
                time_place = CHAMPRESULTS_TIME_PLACE + row;
                time_name = CHAMPRESULTS_TIME_NAME + row;
                time_time = CHAMPRESULTS_TIME + row;
            }
            for (idx, bt) in rest.iter().enumerate() {
                if idx + 1 >= num_opponents {
                    break;
                }
                let place_id = CHAMPRESULTS_TIME_PLACE + row;
                let time_id = CHAMPRESULTS_TIME + row;
                self.menu
                    .add_component_below(place_id, place_id + 1, LayoutAdjust::none());
                self.menu.add_component_below(
                    CHAMPRESULTS_TIME_NAME + row,
                    CHAMPRESULTS_TIME_NAME + row + 1,
                    LayoutAdjust::none(),
                );
                self.menu
                    .add_component_below(time_id, time_id + 1, LayoutAdjust::none());
                row += 1;
                self.menu
                    .set_dword(CHAMPRESULTS_TIME_PLACE + row, time_rank);
                time_rank += 1;
                self.menu.set_dword(CHAMPRESULTS_TIME + row, bt.time);
                self.menu.set_text(CHAMPRESULTS_TIME_NAME + row, &bt.name);
                if record_id == Some(bt.record_id) {
                    time_place = CHAMPRESULTS_TIME_PLACE + row;
                    time_name = CHAMPRESULTS_TIME_NAME + row;
                    time_time = CHAMPRESULTS_TIME + row;
                }
            }
        } else {
            self.menu.delete_component(CHAMPRESULTS_TIME_PLACE);
            self.menu.delete_component(CHAMPRESULTS_TIME_NAME);
            self.menu.delete_component(CHAMPRESULTS_TIME);
        }

        if time_place != 0 {
            self.menu.set_alternate_style(time_place, true);
            self.menu.set_alternate_style(time_name, true);
            self.menu.set_alternate_style(time_time, true);
            self.menu.set_alternate_color(time_place, false);
            self.menu.set_alternate_color(time_name, false);
            self.menu.set_alternate_color(time_time, false);
        }

        if num_opponents > 0 {
            let mut row = 0u32;
            let mut standing_rank = 1u32;
            self.menu
                .set_dword(CHAMPRESULTS_STANDING_PLACE, standing_rank);
            standing_rank += 1;
            for _ in 1..num_opponents {
                self.menu.add_component_below(
                    CHAMPRESULTS_STANDING_PLACE + row,
                    CHAMPRESULTS_STANDING_PLACE + row + 1,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    CHAMPRESULTS_STANDING_NAME + row,
                    CHAMPRESULTS_STANDING_NAME + row + 1,
                    LayoutAdjust::none(),
                );
                self.menu.add_component_below(
                    CHAMPRESULTS_STANDING_POINTS + row,
                    CHAMPRESULTS_STANDING_POINTS + row + 1,
                    LayoutAdjust::none(),
                );
                row += 1;
                self.menu
                    .set_dword(CHAMPRESULTS_STANDING_PLACE + row, standing_rank);
                standing_rank += 1;
            }
        } else {
            self.menu.delete_component(CHAMPRESULTS_STANDING_PLACE);
            self.menu.delete_component(CHAMPRESULTS_STANDING_NAME);
            self.menu.delete_component(CHAMPRESULTS_STANDING_POINTS);
        }

        for &opp_ref in &env.racing.race_opponents {
            let Some(opponent) = env.racing.opponent_by_ref(opp_ref) else {
                continue;
            };
            let standing = champ.get_championship_pos(opp_ref);
            let offset = standing.saturating_sub(1);
            let place_id = CHAMPRESULTS_STANDING_PLACE + offset;
            let name_id = CHAMPRESULTS_STANDING_NAME + offset;
            let points_id = CHAMPRESULTS_STANDING_POINTS + offset;
            if opponent.finished {
                self.menu
                    .set_dword(points_id, champ.get_results(opp_ref));
                let opp_label = format!(
                    "{}/{}",
                    opponent.name,
                    env.car_db.get_car_name(opponent.car_id)
                );
                self.menu.set_text(name_id, &opp_label);
                if opp_ref == OpponentRef::Human {
                    mark_human_row_style(&mut self.menu, &[place_id, name_id, points_id], true);
                }
            } else {
                self.menu.set_hidden(place_id, false);
                self.menu.set_hidden(name_id, false);
                self.menu.set_hidden(points_id, false);
            }
        }

        self.menu.set_dword(
            CHAMPRESULTS_BEST_LAP,
            env.racing.human_opponent.best_lap_time,
        );
        self.menu.set_dword(
            CHAMPRESULTS_TOTAL_TIME,
            env.racing.human_opponent.race_time as u32,
        );
        0
    }

    /// Port of `GM_ChampionshipResults::OnClick` (`0x5e7f70`, RVA `0x1e7f70`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            CHAMPRESULTS_CONTINUE => {
                self.menu
                    .menu_close_all(u32::MAX, RACEMENU_RESULT_CHAMP_CONTINUE);
            }
            CHAMPRESULTS_RETRY => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_RETRY);
            }
            CHAMPRESULTS_UNKNOWN_2C6 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_39);
            }
            CHAMPRESULTS_UNKNOWN_2C7 => {
                self.menu.menu_close_all(u32::MAX, RACEMENU_RESULT_3A);
            }
            _ => {}
        }
        0
    }

    /// Port of `GM_ChampionshipResults::OnKey` (`0x5e6c10`, RVA `0x1e6c10`, folded with `GM_SingleRaceResults::OnKey`).
    pub fn on_key(&mut self, key: u8, _shift: u32, env: &mut RacingMenuEnv) -> i32 {
        if key == DIK_F2 {
            env.racing.toggle_results_visibility();
            self.menu
                .set_hidden(CHAMPRESULTS_WINDOW, env.racing.get_results_visibility());
        }
        0
    }
}

// ============================================================================
// 16. GM_SelectChampCarManufacturer (`g_m_race.h:388`, `g_m_race.cpp:1811`)
// ============================================================================

/// Championship car manufacturer selection menu (`"selectchampcarmanufacturer"`).
#[derive(Debug, Clone)]
pub struct GmSelectChampCarManufacturer {
    pub menu: MenuState,
    pub chosen: u32,
    pub race_cars: u32,
}

impl Default for GmSelectChampCarManufacturer {
    fn default() -> Self {
        Self::new()
    }
}

impl GmSelectChampCarManufacturer {
    pub fn new() -> Self {
        Self {
            menu: MenuState::new(),
            chosen: u32::MAX,
            race_cars: u32::MAX,
        }
    }

    /// Port of `GM_SelectChampCarManufacturer::OnBeforeCreate` (`0x5e7870`, RVA `0x1e7870`).
    pub fn on_before_create(&mut self) -> &'static str {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        "selectchampcarmanufacturer"
    }

    /// Port of `GM_SelectChampCarManufacturer::OnCloseChild` (`0x5e8340`, RVA `0x1e8340`,
    /// folded with `GM_SelectCarManufacturer::OnCloseChild`).
    pub fn on_close_child(&mut self, id: u32, code: u32, target_car: &mut u32) -> i32 {
        if code == 1 && (SELECTCHAMPCAR_FIRST..SELECTCHAMPCAR_END).contains(&id) {
            *target_car = self.chosen;
            self.menu.menu_close(1);
        }
        0
    }
}

// ============================================================================
// 17. GM_BonusCar (`g_m_race.h:415`, `g_m_race.cpp:1823,1856`)
// ============================================================================

/// Championship bonus car reward menu (`"bonus_car"`).
#[derive(Debug, Clone, Default)]
pub struct GmBonusCar {
    pub menu: MenuState,
    pub car: u32,
}

impl GmBonusCar {
    pub fn new(car_id: u32) -> Self {
        Self {
            menu: MenuState::new(),
            car: car_id,
        }
    }

    /// Port of `GM_BonusCar::OnBeforeCreate` (`0x556f50`, RVA `0x156f50`).
    pub fn on_before_create(&mut self) -> &'static str {
        "bonus_car"
    }

    /// Port of `GM_BonusCar::OnCreate` (`0x5e8370`, RVA `0x1e8370`).
    pub fn on_create(&mut self, env: &mut RacingMenuEnv) -> i32 {
        env.car_db.load_details();
        let (_, _, level, _) = env.car_db.get_car_params(self.car);
        let car_name = env.car_db.get_car_name(self.car);
        let variant_text_id = env.car_db.get_car_second_name(self.car, 0);
        let variant_name = env.text_db.get_text(variant_text_id);
        let text = match level {
            1 => format!(
                "{car_name} {variant_name}{}",
                env.text_db.get_text(TEXT_CAR_LEVEL_1)
            ),
            2 => format!(
                "{car_name} {variant_name}{}",
                env.text_db.get_text(TEXT_CAR_LEVEL_2)
            ),
            _ => format!("{car_name} {variant_name}"),
        };
        self.menu.set_text(BONUSCAR_NAME, &text);
        let picture = format!("car{:02}.bmp", self.car);
        self.menu.set_string(BONUSCAR_PICTURE, &picture);
        env.car_db.unload_details();
        0
    }

    /// Port of `GM_BonusCar::OnClick` (`0x5e8480`, RVA `0x1e8480`).
    ///
    /// Note: The PC binary intentionally reverses `MenuCloseAll`'s arguments
    /// (`code = RACEMENU_RESULT_BONUS_CAR`, `result = -1`) relative to the other racing menus.
    pub fn on_click(&mut self, _id: u32) -> i32 {
        self.menu
            .menu_close_all(RACEMENU_RESULT_BONUS_CAR, u32::MAX);
        0
    }
}

// ============================================================================
// Unit Tests — covering all 56 VC6-matched functions
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_env() -> RacingMenuEnv {
        let mut env = RacingMenuEnv::default();

        // Car 0: dummy / fallback
        env.car_db.add_car(
            "Fallback Car",
            CarDetailsEntry {
                num_colors: 1,
                color_names: [100, 0, 0, 0, 0],
                text_id: 200,
            },
        );
        // Car 1: single-color car
        env.car_db.add_car(
            "Bolt Ace Tudor",
            CarDetailsEntry {
                num_colors: 1,
                color_names: [101, 0, 0, 0, 0],
                text_id: 201,
            },
        );
        // Car 2: multi-color racing car
        env.car_db.add_car(
            "Carrozella C-Otto 4WD",
            CarDetailsEntry {
                num_colors: 3,
                color_names: [102, 103, 104, 0, 0],
                text_id: 202,
            },
        );
        // Car 3: opponent car
        env.car_db.add_car(
            "Brubaker 4WD",
            CarDetailsEntry {
                num_colors: 2,
                color_names: [105, 106, 0, 0, 0],
                text_id: 203,
            },
        );

        env.text_db.insert(102, "Red");
        env.text_db.insert(103, "Blue");
        env.text_db.insert(104, "Green");
        env.text_db.insert(TEXT_CAR_LEVEL_1, " (Sport)");
        env.text_db.insert(TEXT_CAR_LEVEL_2, " (Turbo)");
        env.text_db.insert(TEXT_YOU_FINISHED, "You finished ");
        env.text_db.insert(TEXT_ORDINALS, "1st!;2nd!;3rd!;4th");
        env.text_db.insert(TEXT_NEW_RECORD, "New Record:");
        env.text_db
            .insert(TEXT_YOU_DID_NOT_FINISH, "You did not finish");
        env.text_db.insert(TEXT_YOU_ARE, "You are ");
        env.text_db.insert(TEXT_PLACES, "1st!;2nd!;3rd!;4th ");

        env.racing.circuits = vec![
            Circuit {
                name: "Autodrom".to_owned(),
                lock_state: ER_LOCK_PASSED,
                best_times: vec![
                    BestTime {
                        record_id: 10,
                        name: "Tommy".to_owned(),
                        time: 95_000,
                        name_index: 2,
                    },
                    BestTime {
                        record_id: 11,
                        name: "Martin Lichtenberg".to_owned(),
                        time: 98_500,
                        name_index: 3,
                    },
                ],
                racer_count: 3,
            },
            Circuit {
                name: "Countryside".to_owned(),
                lock_state: ER_LOCK_OPEN,
                best_times: Vec::new(),
                racer_count: 4,
            },
            Circuit {
                name: "Harbor Loop".to_owned(),
                lock_state: ER_LOCK_LOCKED,
                best_times: Vec::new(),
                racer_count: 5,
            },
        ];
        env.racing.current_circuit_index = Some(0);
        env.racing.human_opponent = Opponent {
            name: "Tommy".to_owned(),
            car_id: 2,
            id: 2,
            qtime: 96_000,
            best_lap_time: 45_200,
            race_time: 185_000,
            best_lap_record_id: Some(10),
            best_race_record_id: Some(20),
            finished: true,
            dead: false,
        };
        env.racing.champ_opponents = vec![
            Opponent {
                name: "Paulie".to_owned(),
                car_id: 3,
                id: 1,
                qtime: 94_000,
                best_lap_time: 44_000,
                race_time: 180_000,
                finished: true,
                dead: false,
                ..Opponent::default()
            },
            Opponent {
                name: "Sam".to_owned(),
                car_id: 1,
                id: 3,
                qtime: 99_000,
                best_lap_time: 47_000,
                race_time: 192_000,
                finished: false,
                dead: true,
                ..Opponent::default()
            },
        ];
        env.racing.race_opponents = vec![
            OpponentRef::Human,
            OpponentRef::Ai(0),
            OpponentRef::Ai(1),
        ];

        env.racing.champs = vec![
            Championship {
                lock_state: ER_LOCK_PASSED,
                opponent_count: 2,
                circuits: vec![
                    ChampCircuit {
                        circuit_index: Some(0),
                        lock_state: ER_LOCK_PASSED,
                        best_times: vec![
                            BestTime {
                                record_id: 20,
                                name: "Tommy".to_owned(),
                                time: 185_000,
                                name_index: 2,
                            },
                            BestTime {
                                record_id: 21,
                                name: "Paulie".to_owned(),
                                time: 189_000,
                                name_index: 3,
                            },
                        ],
                    },
                    ChampCircuit {
                        circuit_index: Some(1),
                        lock_state: ER_LOCK_OPEN,
                        best_times: Vec::new(),
                    },
                    ChampCircuit {
                        circuit_index: Some(2),
                        lock_state: ER_LOCK_LOCKED,
                        best_times: Vec::new(),
                    },
                ],
                results: vec![
                    ChampResult {
                        opponent: OpponentRef::Ai(0),
                        points: 10,
                    },
                    ChampResult {
                        opponent: OpponentRef::Human,
                        points: 8,
                    },
                    ChampResult {
                        opponent: OpponentRef::Ai(1),
                        points: 0,
                    },
                ],
            },
            Championship {
                lock_state: ER_LOCK_OPEN,
                opponent_count: 0,
                circuits: Vec::new(),
                results: Vec::new(),
            },
            Championship {
                lock_state: ER_LOCK_LOCKED,
                opponent_count: 0,
                circuits: Vec::new(),
                results: Vec::new(),
            },
        ];
        env.racing.current_champ_index = Some(0);
        env.racing.current_champ_circuit_index = Some(0);
        env
    }

    // ------------------------------------------------------------------------
    // All 17 g_m_race.h OnBeforeCreate methods (flag clearing + exact names)
    // ------------------------------------------------------------------------

    #[test]
    fn test_all_17_on_before_create_names_and_flags() {
        let mut racing = GmRacing::new();
        assert_eq!(racing.on_before_create(), "racing");
        assert_eq!(racing.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut single_race = GmSingleRace::new();
        assert_eq!(single_race.on_before_create(), "singlerace");
        assert_eq!(single_race.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_circuit = GmSelectCircuit::new();
        assert_eq!(select_circuit.on_before_create(), "selectcircuit");
        assert_eq!(select_circuit.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_mfg = GmSelectCarManufacturer::new(u32::MAX);
        assert_eq!(select_mfg.on_before_create(), "selectcarmanufacturer");
        assert_eq!(select_mfg.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_model = GmSelectCarModel::new(0);
        assert_eq!(select_model.on_before_create(), "selectcarmodel");
        assert_eq!(select_model.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_mod = GmSelectCarModification::new(2);
        assert_eq!(select_mod.on_before_create(), "selectcarmodification");
        assert_ne!(select_mod.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_opps = GmSelectOpponents::new();
        assert_eq!(select_opps.on_before_create(), "selectopponents");
        assert_ne!(select_opps.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut single_second = GmSingleRaceSecond::new();
        assert_eq!(single_second.on_before_create(), "singleracesecond");
        assert_eq!(single_second.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut single_results = GmSingleRaceResults::new();
        assert_eq!(single_results.on_before_create(), "singleraceresults");
        assert_ne!(single_results.menu.flags & MENUF_DRAW_PARENT, 0);
        assert_eq!(single_results.unknown_30, 0);
        assert_eq!(single_results.unknown_34, 200);

        let mut dmg_diff = GmDamageDifficulty::new();
        assert_eq!(dmg_diff.on_before_create(), "damageanddifficulty");
        assert_ne!(dmg_diff.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut champ = GmChampionship::new();
        assert_eq!(champ.on_before_create(), "championship");
        assert_ne!(champ.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut select_round = GmSelectInRound::new(0, CHAMPIONSHIP_ROUND);
        assert_eq!(select_round.on_before_create(), "selectinround");
        assert_ne!(select_round.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut champ_race = GmChampionshipRace::new();
        assert_eq!(champ_race.on_before_create(), "championshiprace");
        assert_eq!(champ_race.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut game_menu = GmGameMenuRacing::new();
        assert_eq!(game_menu.on_before_create(), "gamemenuracing");
        assert_ne!(game_menu.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut champ_results = GmChampionshipResults::new();
        assert_eq!(champ_results.on_before_create(), "championshipresults");
        assert_ne!(champ_results.menu.flags & MENUF_DRAW_PARENT, 0);
        assert_eq!(champ_results.unknown_30, 0);
        assert_eq!(champ_results.unknown_34, 200);

        let mut champ_mfg = GmSelectChampCarManufacturer::new();
        assert_eq!(champ_mfg.on_before_create(), "selectchampcarmanufacturer");
        assert_eq!(champ_mfg.menu.flags & MENUF_DRAW_PARENT, 0);

        let mut bonus_car = GmBonusCar::new(2);
        assert_eq!(bonus_car.on_before_create(), "bonus_car");
        assert_ne!(bonus_car.menu.flags & MENUF_DRAW_PARENT, 0);
    }

    // ------------------------------------------------------------------------
    // GM_Racing::OnClick
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_racing_on_click() {
        let mut env = sample_env();
        let mut menu = GmRacing::new();

        assert_eq!(menu.on_click(RACING_SINGLE_RACE, &mut env), 0);
        assert_eq!(env.racing.race_type, RACE_TYPE_SINGLE);
        assert_eq!(
            menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::SingleRace,
                open_id: RACING_SINGLE_RACE,
            })
        );

        assert_eq!(menu.on_click(RACING_CHAMPIONSHIP, &mut env), 0);
        assert_eq!(env.racing.race_type, RACE_TYPE_CHAMPIONSHIP);
        assert_eq!(
            menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::Championship,
                open_id: RACING_CHAMPIONSHIP,
            })
        );

        assert_eq!(menu.on_click(RACING_UNUSED, &mut env), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_UNUSED)));

        assert_eq!(menu.on_click(RACING_EXIT, &mut env), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_EXIT)));
    }

    // ------------------------------------------------------------------------
    // GM_SingleRace::{OnCreate, OnClick, OnTick, OnCloseChild}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_single_race_lifecycle() {
        let mut env = sample_env();
        env.racing.laps = 5;
        env.racing.mirror = true;
        let mut menu = GmSingleRace::new();

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(menu.car, 2);
        assert_eq!(menu.picture, "circuit0.bmp");
        assert_eq!(
            menu.menu
                .component(SINGLERACE_LAPS)
                .map(|c| (c.range_min, c.range_max, c.dword_value)),
            Some((1, 99, 5))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACE_TRACK_MODE)
                .map(|c| (c.range_min, c.range_max, c.bool_value)),
            Some((SINGLERACE_TRACK_MODE, SINGLERACE_DAMAGE, true))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACE_RACE)
                .map(MenuComponent::is_enabled),
            Some(true)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACE_DISABLED)
                .map(MenuComponent::is_enabled),
            Some(false)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACE_CIRCUIT_NAME)
                .map(|c| c.text.as_str()),
            Some("Autodrom")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACE_CAR_NAME)
                .map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD")
        );

        // OnClick variants
        menu.menu.set_bool(SINGLERACE_TRACK_MODE, false);
        assert_eq!(menu.on_click(SINGLERACE_TRACK_MODE, &mut env), 0);
        assert!(!env.racing.mirror);

        menu.menu.set_dword(SINGLERACE_LAPS, 12);
        assert_eq!(menu.on_click(SINGLERACE_LAPS, &mut env), 0);
        assert_eq!(env.racing.laps, 12);

        assert_eq!(menu.on_click(SINGLERACE_CIRCUIT, &mut env), 0);
        assert_eq!(menu.on_click(SINGLERACE_CAR, &mut env), 0);
        assert_eq!(menu.on_click(SINGLERACE_OPPONENTS, &mut env), 0);
        assert_eq!(menu.on_click(SINGLERACE_DAMAGE, &mut env), 0);
        assert_eq!(menu.on_click(SINGLERACE_RACE, &mut env), 0);
        assert_eq!(menu.on_click(SINGLERACE_EXIT, &mut env), 0);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));
        assert!(menu.menu.actions.contains(&MenuAction::Open {
            menu: OpenedMenu::SelectOpponents,
            open_id: 0,
        }));

        // OnTick sets camera target once
        assert_eq!(menu.on_tick(16, &mut env), 0);
        assert_eq!(env.camera.last_camera_target_id, RACING_SINGLE_RACE);
        let action_count = menu.menu.actions.len();
        assert_eq!(menu.on_tick(16, &mut env), 0);
        assert_eq!(menu.menu.actions.len(), action_count);

        // OnCloseChild for circuit change and car selection
        env.racing.set_current_circuit(1);
        assert_eq!(menu.on_close_child(SINGLERACE_CIRCUIT, 0, &mut env), 0);
        assert_eq!(menu.picture, "circuit1.bmp");
        assert_eq!(
            menu.menu
                .component(SINGLERACE_CIRCUIT_NAME)
                .map(|c| c.text.as_str()),
            Some("Countryside")
        );

        menu.car = 1;
        assert_eq!(menu.on_close_child(SINGLERACE_CAR, 1, &mut env), 0);
        assert_eq!(env.racing.human_opponent.car_id, 1);
        assert_eq!(env.racing.generated_opponents_calls, vec![u32::MAX]);
        assert_eq!(
            menu.menu
                .component(SINGLERACE_CAR_NAME)
                .map(|c| c.text.as_str()),
            Some("Bolt Ace Tudor")
        );
    }

    // ------------------------------------------------------------------------
    // GM_SelectCircuit::{OnCreate, OnClick, OnChange}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_select_circuit() {
        let mut env = sample_env();
        let mut menu = GmSelectCircuit::new();
        menu.menu
            .insert_component(MenuComponent::with_geometry(SELECTCIRCUIT_ITEM, 100.0, 20.0));

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(menu.picture, "circuit0.bmp");
        assert_eq!(
            menu.menu
                .component(SELECTCIRCUIT_ITEM)
                .map(|c| (c.text.as_str(), c.is_enabled())),
            Some(("Autodrom", true))
        );
        assert_eq!(
            menu.menu
                .component(SELECTCIRCUIT_ITEM + 1)
                .map(|c| (c.text.as_str(), c.is_enabled())),
            Some(("Countryside", true))
        );
        assert_eq!(
            menu.menu
                .component(SELECTCIRCUIT_ITEM + 2)
                .map(|c| (c.text.as_str(), c.is_enabled())),
            Some(("Harbor Loop", false))
        );

        assert_eq!(
            menu.on_change(Some(SELECTCIRCUIT_ITEM + 1), Some(SELECTCIRCUIT_ITEM), &env),
            0
        );
        assert_eq!(menu.picture, "circuit1.bmp");
        assert_eq!(
            menu.menu
                .component(SELECTCIRCUIT_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("circuit1.bmp")
        );

        // Same active/previous does nothing
        assert_eq!(
            menu.on_change(
                Some(SELECTCIRCUIT_ITEM + 2),
                Some(SELECTCIRCUIT_ITEM + 2),
                &env
            ),
            0
        );
        assert_eq!(menu.picture, "circuit1.bmp");

        assert_eq!(menu.on_click(SELECTCIRCUIT_ITEM + 1, &mut env), 0);
        assert_eq!(env.racing.current_circuit_index, Some(1));
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));

        menu.menu.closed_code = None;
        assert_eq!(menu.on_click(SELECTCIRCUIT_BACK, &mut env), 0);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));
    }

    // ------------------------------------------------------------------------
    // GM_SelectCarManufacturer::OnClick + GM_SelectChampCarManufacturer::OnCloseChild
    // ------------------------------------------------------------------------

    #[test]
    fn test_manufacturer_click_and_close_child() {
        let mut mfg = GmSelectCarManufacturer::new(0x55);
        assert_eq!(mfg.on_click(SELECTCARMANUFACTURER_ITEM + 3), 0);
        assert_eq!(
            mfg.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::SelectCarModel { manufacturer: 3 },
                open_id: SELECTCARMANUFACTURER_ITEM + 3,
            })
        );
        assert_eq!(mfg.on_click(SELECTCARMANUFACTURER_BACK), 0);
        assert_eq!(mfg.menu.closed_code, Some(u32::MAX));

        let mut target_car = 0u32;
        mfg.chosen = 2;
        assert_eq!(
            mfg.on_close_child(SELECTCARMANUFACTURER_ITEM + 1, 1, &mut target_car),
            0
        );
        assert_eq!(target_car, 2);
        assert_eq!(mfg.menu.closed_code, Some(1));

        let mut champ_mfg = GmSelectChampCarManufacturer::new();
        champ_mfg.chosen = 3;
        let mut champ_target = 0u32;
        assert_eq!(
            champ_mfg.on_close_child(SELECTCHAMPCAR_FIRST, 0, &mut champ_target),
            0
        );
        assert_eq!(champ_target, 0);
        assert_eq!(champ_mfg.menu.closed_code, None);
        assert_eq!(
            champ_mfg.on_close_child(SELECTCHAMPCAR_FIRST + 2, 1, &mut champ_target),
            0
        );
        assert_eq!(champ_target, 3);
        assert_eq!(champ_mfg.menu.closed_code, Some(1));
    }

    // ------------------------------------------------------------------------
    // GM_SelectCarModel::{OnClose, OnCloseChild, OnClick, OnChange}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_select_car_model() {
        let mut env = sample_env();
        env.car_db.load_details();
        let mut model = GmSelectCarModel::new(1);
        model.cars = vec![1, 2];

        assert_eq!(model.on_change(Some(SELECTCARMODEL_ITEM + 1), None, &env), 0);
        assert_eq!(
            model
                .menu
                .component(SELECTCARMODEL_NAME)
                .map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD")
        );
        assert_eq!(
            model
                .menu
                .component(SELECTCARMODEL_DESCRIPTION)
                .map(|c| c.text_id),
            Some(202)
        );
        assert_eq!(
            model
                .menu
                .component(SELECTCARMODEL_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("car02.bmp")
        );

        let mut chosen = 0u32;
        assert_eq!(model.on_click(SELECTCARMODEL_ITEM + 1, &mut chosen, &env), 0);
        assert_eq!(
            model.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::SelectCarModification { car: 2 },
                open_id: SELECTCARMODEL_ITEM + 1,
            })
        );

        model.car = (2u32 << CAR_VARIANT_SHIFT) | 2;
        assert_eq!(model.on_close_child(SELECTCARMODEL_ITEM + 1, 1, &mut chosen), 0);
        assert_eq!(chosen, (2u32 << CAR_VARIANT_SHIFT) | 2);
        assert_eq!(model.menu.closed_code, Some(1));

        model.menu.closed_code = None;
        assert_eq!(model.on_click(SELECTCARMODEL_ITEM, &mut chosen, &env), 0);
        assert_eq!(chosen, 1);
        assert_eq!(model.menu.closed_code, Some(1));

        model.menu.closed_code = None;
        assert_eq!(model.on_click(SELECTCARMODEL_LINE, &mut chosen, &env), 0);
        assert_eq!(model.menu.closed_code, Some(u32::MAX));

        assert_eq!(model.on_close(&mut env), 0);
        assert!(!env.car_db.details_loaded);
        assert_eq!(
            model.on_change(Some(SELECTCARMODEL_ITEM), Some(SELECTCARMODEL_ITEM + 1), &env),
            0
        );
        assert_eq!(
            model
                .menu
                .component(SELECTCARMODEL_DESCRIPTION)
                .map(|c| c.text.as_str()),
            Some("CHYBA")
        );
    }

    // ------------------------------------------------------------------------
    // GM_SelectCarModification::OnCreate
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_select_car_modification_on_create() {
        let mut env = sample_env();
        env.car_db.load_details();
        let mut menu = GmSelectCarModification::new(2);
        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(
            menu.menu
                .component(SELECTCARMODIFICATION_ITEM)
                .map(|c| c.text_id),
            Some(102)
        );
        assert_eq!(
            menu.menu
                .component(SELECTCARMODIFICATION_ITEM + 1)
                .map(|c| c.text_id),
            Some(103)
        );
        assert_eq!(
            menu.menu
                .component(SELECTCARMODIFICATION_ITEM + 2)
                .map(|c| c.text_id),
            Some(104)
        );
        let added_count = menu
            .menu
            .actions
            .iter()
            .filter(|a| matches!(a, MenuAction::AddComponentBelow { .. }))
            .count();
        assert_eq!(added_count, 2);
    }

    // ------------------------------------------------------------------------
    // GM_SelectOpponents::{OnCreate, OnCloseChild, OnClick}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_select_opponents() {
        let mut env = sample_env();
        let mut menu = GmSelectOpponents::new();

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(menu.cars[0], 3);
        assert_eq!(menu.cars[1], 1);
        assert_eq!(menu.cars[2], 0);
        assert_eq!(
            menu.menu
                .component(SELECTOPPONENTS_ITEM)
                .map(|c| c.text.as_str()),
            Some("Brubaker 4WD")
        );
        assert_eq!(
            menu.menu
                .component(SELECTOPPONENTS_ITEM + 1)
                .map(|c| c.text.as_str()),
            Some("Bolt Ace Tudor")
        );

        assert_eq!(menu.on_click(SELECTOPPONENTS_ITEM + 2, &mut env), 0);
        assert_eq!(
            menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::SelectCarManufacturer {
                    target_slot: Some(2),
                    race_cars: u32::MAX,
                },
                open_id: SELECTOPPONENTS_ITEM + 2,
            })
        );

        menu.cars[2] = 2;
        assert_eq!(menu.on_close_child(SELECTOPPONENTS_ITEM + 2, 1, &env), 0);
        assert_eq!(
            menu.menu
                .component(SELECTOPPONENTS_ITEM + 2)
                .map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD")
        );

        assert_eq!(menu.on_click(SELECTOPPONENTS_OK, &mut env), 0);
        assert_eq!(env.racing.cleared_opponents_count, 1);
        assert_eq!(env.racing.added_opponent_batches, vec![vec![3, 1, 2]]);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));

        menu.menu.closed_code = None;
        assert_eq!(menu.on_click(SELECTOPPONENTS_CANCEL, &mut env), 0);
        assert_eq!(env.racing.cleared_opponents_count, 1);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));
    }

    // ------------------------------------------------------------------------
    // GM_SingleRaceSecond::{OnCreate, OnClick}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_single_race_second() {
        let mut env = sample_env();
        env.racing.damage = true;
        let mut menu = GmSingleRaceSecond::new();

        assert_eq!(menu.on_create(&mut env), 0);
        assert_eq!(menu.car, 2);
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_TIME_NAMES)
                .map(|c| c.text.as_str()),
            Some("Tommy/Carrozella C-Otto 4WD")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_TIMES)
                .map(|c| (c.has_alternate_color(), c.has_alternate_style())),
            Some((false, true))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_TIMES + 1)
                .map(|c| (c.has_alternate_color(), c.has_alternate_style())),
            Some((true, false))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_COMPETITOR_NAMES)
                .map(|c| c.text.as_str()),
            Some("Tommy/Carrozella C-Otto 4WD")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_COMPETITOR_NAMES + 1)
                .map(|c| c.text.as_str()),
            Some("Paulie/Brubaker 4WD")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACESECOND_DAMAGE)
                .map(|c| c.text_id),
            Some(TEXT_DAMAGE_ON)
        );
        assert_eq!(env.racing.single_race_picture, "circuit0.bmp");

        env.racing.set_current_circuit(1);
        env.racing.damage = false;
        let mut empty_menu = GmSingleRaceSecond::new();
        assert_eq!(empty_menu.on_create(&mut env), 0);
        assert_eq!(
            empty_menu
                .menu
                .component(SINGLERACESECOND_TIMES)
                .map(MenuComponent::is_visible),
            Some(false)
        );
        assert_eq!(
            empty_menu
                .menu
                .component(SINGLERACESECOND_DAMAGE)
                .map(|c| c.text_id),
            Some(TEXT_DAMAGE_OFF)
        );

        assert_eq!(menu.on_click(SINGLERACESECOND_PRACTICE), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_PRACTICE)));
        assert_eq!(menu.on_click(SINGLERACESECOND_QUALIFY), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_QUALIFY)));
        assert_eq!(menu.on_click(SINGLERACESECOND_RACE), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_RACE)));
        assert_eq!(menu.on_click(SINGLERACESECOND_UNKNOWN_1C6), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_REPLAY)));
        assert_eq!(menu.on_click(SINGLERACESECOND_BACK), 0);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));
    }

    // ------------------------------------------------------------------------
    // GM_SingleRaceResults::{OnCreate, OnClick, OnTick, OnKey}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_single_race_results() {
        let mut env = sample_env();
        env.racing.mission_race = true;
        env.racing.race_mode = RACE_MODE_RACE;
        env.racing.race_type = RACE_TYPE_SINGLE;
        let mut menu = GmSingleRaceResults::new();

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_RETRY)
                .map(MenuComponent::is_visible),
            Some(false)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_WINDOW)
                .map(|c| c.text_id),
            Some(TEXT_RESULTS_RACE)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_FINISHED)
                .map(|c| c.text.as_str()),
            Some("You finished 2nd!")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_RECORD_TIME)
                .map(|c| c.dword_value),
            Some(95_000)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_TIME_NAMES + 1)
                .map(|c| c.text.as_str()),
            Some("Georgio Popino")
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_TIMES)
                .map(|c| (c.has_alternate_color(), c.has_alternate_style())),
            Some((false, true))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_TOTAL_TIMES + 2)
                .map(|c| (c.text_id, c.dword_value)),
            Some((TEXT_DNF, 0))
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_BEST_LAP)
                .map(|c| c.dword_value),
            Some(45_200)
        );
        assert_eq!(
            menu.menu
                .component(SINGLERACERESULTS_RACE_TIME)
                .map(|c| c.dword_value),
            Some(185_000)
        );

        assert_eq!(menu.on_tick(600, &env), 0);
        assert_eq!(menu.refresh_time, 600);
        assert_eq!(menu.menu.exchange_count, 0);
        assert_eq!(menu.on_tick(401, &env), 0);
        assert_eq!(menu.refresh_time, 0);
        assert_eq!(menu.menu.exchange_count, 1);

        assert_eq!(menu.on_key(DIK_F2, 0, &mut env), 0);
        assert!(!env.racing.get_results_visibility());

        for &(item_id, expected_result) in &[
            (SINGLERACERESULTS_CONTINUE, RACEMENU_RESULT_CONTINUE),
            (SINGLERACERESULTS_UNKNOWN_1F6, RACEMENU_RESULT_30),
            (SINGLERACERESULTS_UNKNOWN_1F7, RACEMENU_RESULT_31),
            (SINGLERACERESULTS_RETRY, RACEMENU_RESULT_RETRY),
            (SINGLERACERESULTS_UNKNOWN_2C6, RACEMENU_RESULT_39),
            (SINGLERACERESULTS_UNKNOWN_2C7, RACEMENU_RESULT_3A),
        ] {
            assert_eq!(menu.on_click(item_id), 0);
            assert_eq!(menu.menu.closed_all, Some((u32::MAX, expected_result)));
        }

        env.racing.current_circuit_index = None;
        assert_eq!(menu.on_create(&env), -1);
    }

    // ------------------------------------------------------------------------
    // GM_DamageDifficulty::{OnCreate, OnClick}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_damage_difficulty() {
        let mut env = sample_env();
        env.racing.difficulty = 3;
        env.racing.damage = true;
        let mut menu = GmDamageDifficulty::new();

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(menu.difficulty, 3);
        assert_eq!(
            menu.menu
                .component(DAMAGEDIFFICULTY_DIFFICULTY)
                .map(|c| c.text_id),
            Some(DIFFICULTY_TEXT_FIRST + 3)
        );
        assert_eq!(
            menu.menu
                .component(DAMAGEDIFFICULTY_OPPONENT_CARS)
                .map(|c| (c.range_min, c.range_max, c.bool_value)),
            Some((TEXT_OPPONENT_CARS_FIRST, TEXT_OPPONENT_CARS_LAST, true))
        );

        assert_eq!(menu.on_click(DAMAGEDIFFICULTY_DIFFICULTY, &mut env), 0);
        assert_eq!(menu.difficulty, 4);
        assert_eq!(menu.on_click(DAMAGEDIFFICULTY_DIFFICULTY, &mut env), 0);
        assert_eq!(menu.difficulty, 0);
        assert_eq!(
            menu.menu
                .component(DAMAGEDIFFICULTY_DIFFICULTY)
                .map(|c| c.text_id),
            Some(DIFFICULTY_TEXT_FIRST)
        );

        assert_eq!(menu.on_click(DAMAGEDIFFICULTY_CANCEL, &mut env), 0);
        assert_eq!(env.racing.difficulty, 3);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));

        menu.menu.set_bool(DAMAGEDIFFICULTY_OPPONENT_CARS, false);
        assert_eq!(menu.on_click(DAMAGEDIFFICULTY_OK, &mut env), 0);
        assert_eq!(env.racing.difficulty, 0);
        assert!(!env.racing.damage);
    }

    // ------------------------------------------------------------------------
    // GM_Championship::{OnCreate, OnClick, OnTick} & GM_SelectInRound::{OnCreate, OnClick, OnTick}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_championship_and_select_in_round() {
        let mut env = sample_env();
        let mut champ_menu = GmChampionship::new();
        champ_menu
            .menu
            .insert_component(MenuComponent::with_geometry(CHAMPIONSHIP_CLASS, 40.0, 20.0));
        champ_menu
            .menu
            .insert_component(MenuComponent::with_geometry(CHAMPIONSHIP_ROUND, 60.0, 25.0));

        assert_eq!(champ_menu.on_create(&env), 0);
        assert_eq!(
            champ_menu
                .menu
                .component(CHAMPIONSHIP_ROUND)
                .map(|c| c.bool_value),
            Some(true)
        );
        assert_eq!(
            champ_menu
                .menu
                .component(CHAMPIONSHIP_ROUND + 1)
                .map(|c| (c.bool_value, c.is_enabled())),
            Some((false, true))
        );
        assert_eq!(
            champ_menu
                .menu
                .component(CHAMPIONSHIP_ROUND + 2)
                .map(MenuComponent::is_enabled),
            Some(false)
        );

        assert_eq!(champ_menu.on_tick(16, &mut env), 0);
        assert_eq!(env.camera.last_camera_target_id, RACING_CHAMPIONSHIP);

        assert_eq!(champ_menu.on_click(CHAMPIONSHIP_ROUND, &mut env), 0);
        assert_eq!(env.racing.current_champ_index, Some(0));
        assert_eq!(
            champ_menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::SelectInRound {
                    champ_index: 0,
                    text_id: CHAMPIONSHIP_ROUND,
                },
                open_id: CHAMPIONSHIP_ROUND,
            })
        );
        assert_eq!(champ_menu.on_click(CHAMPIONSHIP_EXIT, &mut env), 0);
        assert_eq!(champ_menu.menu.closed_code, Some(u32::MAX));

        env.camera.last_camera_target_id = 0;
        let mut round_menu = GmSelectInRound::new(0, CHAMPIONSHIP_ROUND);
        round_menu.menu.insert_component(MenuComponent::with_geometry(
            SELECTINROUND_CIRCUIT,
            80.0,
            22.0,
        ));
        assert_eq!(round_menu.on_create(&env), 0);
        assert_eq!(
            round_menu
                .menu
                .component(SELECTINROUND_WINDOW)
                .map(|c| c.text_id),
            Some(CHAMPIONSHIP_ROUND)
        );
        assert_eq!(
            round_menu
                .menu
                .component(SELECTINROUND_CIRCUIT)
                .map(|c| (c.text.as_str(), c.bool_value)),
            Some(("Autodrom", true))
        );
        assert_eq!(
            round_menu
                .menu
                .component(SELECTINROUND_CIRCUIT + 1)
                .map(|c| (c.text.as_str(), c.bool_value, c.is_enabled())),
            Some(("Countryside", false, true))
        );
        assert_eq!(
            round_menu
                .menu
                .component(SELECTINROUND_CIRCUIT + 2)
                .map(|c| (c.text.as_str(), c.is_enabled())),
            Some(("Harbor Loop", false))
        );

        assert_eq!(round_menu.on_tick(16, &mut env), 0);
        assert_eq!(env.camera.last_camera_target_id, RACING_CHAMPIONSHIP);

        assert_eq!(round_menu.on_click(SELECTINROUND_CIRCUIT + 1, &mut env), 0);
        assert_eq!(env.racing.current_champ_circuit_index, Some(1));
        assert_eq!(env.racing.current_circuit_index, Some(1));
        assert_eq!(
            round_menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::ChampionshipRace,
                open_id: 0,
            })
        );

        assert_eq!(round_menu.on_click(SELECTINROUND_BACK, &mut env), 0);
        assert_eq!(round_menu.menu.closed_code, Some(u32::MAX));
    }

    // ------------------------------------------------------------------------
    // GM_ChampionshipRace::{OnCreate, OnClick, OnCloseChild}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_championship_race() {
        let mut env = sample_env();
        env.racing.race_type = RACE_TYPE_CHAMPIONSHIP;
        let mut menu = GmChampionshipRace::new();

        assert_eq!(menu.on_create(&mut env), 0);
        assert_eq!(
            menu.menu
                .component(CHAMPIONSHIPRACE_PRACTICE)
                .map(MenuComponent::is_enabled),
            Some(true)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPIONSHIPRACE_REPLAY)
                .map(MenuComponent::is_enabled),
            Some(false)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPIONSHIPRACE_COMPETITOR_POINTS)
                .map(|c| c.dword_value),
            Some(10)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPIONSHIPRACE_COMPETITOR_POINTS + 1)
                .map(|c| c.dword_value),
            Some(8)
        );
        assert!(menu
            .menu
            .component(CHAMPIONSHIPRACE_COMPETITOR_POINTS + 2)
            .is_none());
        assert!(menu.menu.actions.contains(&MenuAction::DeleteComponent {
            id: CHAMPIONSHIPRACE_COMPETITOR_POINTS + 2,
        }));
        assert_eq!(
            menu.menu
                .component(CHAMPIONSHIPRACE_WINDOW)
                .map(|c| c.text_id),
            Some(CHAMPIONSHIP_ROUND)
        );
        assert_eq!(env.racing.championship_race_picture, "circuit0.bmp");

        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_PRACTICE), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_PRACTICE)));
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_QUALIFY), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_QUALIFY)));
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_RACE), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_RACE)));
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_REPLAY), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, RACEMENU_RESULT_REPLAY)));
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_GARAGE), 0);
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_DAMAGE), 0);
        assert_eq!(menu.on_click(CHAMPIONSHIPRACE_BACK), 0);
        assert_eq!(menu.menu.closed_code, Some(u32::MAX));

        menu.car = 3;
        assert_eq!(menu.on_close_child(CHAMPIONSHIPRACE_GARAGE, 1, &mut env), 0);
        assert_eq!(env.racing.human_opponent.car_id, 3);
        assert_eq!(menu.menu.exchange_count, 1);
    }

    // ------------------------------------------------------------------------
    // GM_GameMenuRacing::OnClick
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_game_menu_racing_on_click() {
        let mut menu = GmGameMenuRacing::new();

        assert_eq!(menu.on_click(GAMEMENURACING_EXIT), 0);
        assert_eq!(
            menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::GameMenuExit,
                open_id: GAMEMENURACING_EXIT,
            })
        );
        assert_eq!(menu.on_click(GAMEMENURACING_OPTIONS), 0);
        assert_eq!(
            menu.menu.actions.last(),
            Some(&MenuAction::Open {
                menu: OpenedMenu::Options,
                open_id: GAMEMENURACING_OPTIONS,
            })
        );
        assert_eq!(menu.on_click(GAMEMENURACING_RESUME), 0);
        assert_eq!(menu.menu.closed_all, Some((u32::MAX, GAMEMENU_RESULT_RESUME)));
        assert_eq!(menu.on_click(GAMEMENURACING_SKIP), 0);
        assert_eq!(
            menu.menu.closed_all,
            Some((u32::MAX, GAMEMENURACING_RESULT_SKIP))
        );
    }

    // ------------------------------------------------------------------------
    // GM_ChampionshipResults::{OnCreate, OnClick, OnKey}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_championship_results() {
        let mut env = sample_env();
        env.racing.race_mode = RACE_MODE_QUALIFYING;
        let mut menu = GmChampionshipResults::new();

        assert_eq!(menu.on_create(&env), 0);
        assert_eq!(menu.exchange_timer, 500);
        assert_eq!(
            menu.menu.component(CHAMPRESULTS_WINDOW).map(|c| c.text_id),
            Some(TEXT_RESULTS_QUALIFYING)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_PLACE)
                .map(|c| c.text.as_str()),
            Some("You are 2nd")
        );
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_RECORD_TIME)
                .map(|c| c.dword_value),
            Some(185_000)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_STANDING_PLACE + 2)
                .map(MenuComponent::is_visible),
            Some(false)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_STANDING_POINTS + 1)
                .map(|c| c.dword_value),
            Some(8)
        );
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_STANDING_NAME + 1)
                .map(|c| (c.has_alternate_color(), c.has_alternate_style())),
            Some((false, true))
        );

        assert!(env.racing.get_results_visibility());
        assert_eq!(menu.on_key(DIK_F2, 0, &mut env), 0);
        assert!(!env.racing.get_results_visibility());
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_WINDOW)
                .map(MenuComponent::is_visible),
            Some(false)
        );
        assert_eq!(menu.on_key(DIK_F2, 0, &mut env), 0);
        assert!(env.racing.get_results_visibility());
        assert_eq!(
            menu.menu
                .component(CHAMPRESULTS_WINDOW)
                .map(MenuComponent::is_visible),
            Some(true)
        );

        for &(item_id, expected_result) in &[
            (CHAMPRESULTS_CONTINUE, RACEMENU_RESULT_CHAMP_CONTINUE),
            (CHAMPRESULTS_RETRY, RACEMENU_RESULT_RETRY),
            (CHAMPRESULTS_UNKNOWN_2C6, RACEMENU_RESULT_39),
            (CHAMPRESULTS_UNKNOWN_2C7, RACEMENU_RESULT_3A),
        ] {
            assert_eq!(menu.on_click(item_id), 0);
            assert_eq!(menu.menu.closed_all, Some((u32::MAX, expected_result)));
        }

        env.racing.current_circuit_index = None;
        assert_eq!(menu.on_create(&env), -1);
    }

    // ------------------------------------------------------------------------
    // GM_BonusCar::{OnCreate, OnClick}
    // ------------------------------------------------------------------------

    #[test]
    fn test_gm_bonus_car() {
        let mut env = sample_env();

        let mut menu0 = GmBonusCar::new(2);
        assert_eq!(menu0.on_create(&mut env), 0);
        assert_eq!(
            menu0.menu.component(BONUSCAR_NAME).map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD Red")
        );
        assert_eq!(
            menu0
                .menu
                .component(BONUSCAR_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("car02.bmp")
        );
        assert!(!env.car_db.details_loaded);
        assert_eq!(env.car_db.load_details_calls, 1);
        assert_eq!(env.car_db.unload_details_calls, 1);

        let car_lvl1 = (1u32 << CAR_VARIANT_SHIFT) | (1u32 << CAR_LEVEL_SHIFT) | 2;
        let expected_pic1 = format!("car{car_lvl1:02}.bmp");
        let mut menu1 = GmBonusCar::new(car_lvl1);
        assert_eq!(menu1.on_create(&mut env), 0);
        assert_eq!(
            menu1.menu.component(BONUSCAR_NAME).map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD Blue (Sport)")
        );
        assert_eq!(
            menu1
                .menu
                .component(BONUSCAR_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some(expected_pic1.as_str())
        );

        let car_lvl2 = (2u32 << CAR_VARIANT_SHIFT) | (2u32 << CAR_LEVEL_SHIFT) | 2;
        let expected_pic2 = format!("car{car_lvl2:02}.bmp");
        let mut menu2 = GmBonusCar::new(car_lvl2);
        assert_eq!(menu2.on_create(&mut env), 0);
        assert_eq!(
            menu2.menu.component(BONUSCAR_NAME).map(|c| c.text.as_str()),
            Some("Carrozella C-Otto 4WD Green (Turbo)")
        );
        assert_eq!(
            menu2
                .menu
                .component(BONUSCAR_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some(expected_pic2.as_str())
        );

        assert_eq!(menu0.on_click(0), 0);
        assert_eq!(
            menu0.menu.closed_all,
            Some((RACEMENU_RESULT_BONUS_CAR, u32::MAX))
        );
    }
}
