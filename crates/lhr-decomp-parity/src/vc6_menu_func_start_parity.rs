#![forbid(unsafe_code)]
//! Day 5 VC6 Parity Port — Menu Func & Start Screens (`game/ui/g_m_func.cpp` + `game/ui/g_m_func.h`
//! + `game/ui/g_m_start.cpp` + `game/ui/g_m_start.h`, `Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 58 missing VC6-matched functions across:
//! - `game/ui/g_m_func.h` (4 functions):
//!   - `GM_GameMenu::OnBeforeCreate` (`0x5beaf0`, RVA `0x1beaf0`)
//!   - `GM_ItemPickUp::OnBeforeCreate` (`0x594f90`, RVA `0x194f90`)
//!   - `GM_MessageBox::OnKey` (`0x5e22d0`, RVA `0x1e22d0`, folded with `GM_SimpleMessage::OnKey`)
//!   - `GM_MessageBox::OnClick` (`0x5e22f0`, RVA `0x1e22f0`, folded with `GM_SimpleMessage::OnClick`)
//! - `game/ui/g_m_func.cpp` (42 functions):
//!   - `GM_GameMenuExit::{OnCreate, OnClick}`
//!   - `GM_GameMenu::{OnKey, OnClick}`
//!   - `GM_OptionsAudioVideo::OnClick`
//!   - `GM_OptionsControls::{OnCreate, OnClick}`
//!   - `GM_FreeRide::OnCloseChild`
//!   - `GM_FreeRideTrack::{OnBeforeCreate, OnCreate, OnChange, OnClick}`
//!   - `GM_FreeRideStart::{OnBeforeCreate, OnClick}`
//!   - `GM_SimpleMessage::{OnBeforeCreate, OnCreate}`
//!   - `GM_MessageBox::OnCreate`
//!   - `GM_LoadGame::{OnCreate, OnTick, OnKey, OnMouse, OnChange, OnClick}`
//!   - `GM_GameFailed::OnCreate`
//!   - `GM_Inventory::{OnBeforeCreate, OnCreate, OnCloseChild, OnKey, OnClick}`
//!   - `GM_ItemPickUp::{OnCreate, OnKey, OnClick}`
//!   - `GM_GunShop::OnClick`
//!   - `GM_LoadProgress::OnKey`
//!   - `GM_GarageEndOfMission::{OnCreate, OnKey, OnClick}`
//!   - `GM_GarageManager::{OnCreate, OnKey, OnClick}`
//!   - `GM_GarageSummary::{OnCreate, OnKey}`
//! - `game/ui/g_m_start.h` (3 functions):
//!   - `GM_ProfileSelect::OnBeforeCreate` (`0x605010`, RVA `0x205010`)
//!   - `GM_ProfileCreate::OnBeforeCreate` (`0x5e88b0`, RVA `0x1e88b0`)
//!   - `GM_ProfileDelete::OnBeforeCreate` (`0x5e88c0`, RVA `0x1e88c0`)
//! - `game/ui/g_m_start.cpp` (9 functions):
//!   - `GM_ProfileSelect::{OnCreate, OnCloseChild, OnClick}`
//!   - `GM_ProfileCreate::{OnCreate, OnClose, OnClick}`
//!   - `GM_ProfileDelete::{OnCreate, OnCloseChild, OnClick}`

use std::collections::BTreeMap;

// ============================================================================
// Constants (exact Game.exe / mafia-re VC6 values)
// ============================================================================

/// Menu flags (`g_menu.h`).
pub const MENUF_DRAW_PARENT: u32 = 0x10000;
pub const MENUF_UNKNOWN_80000: u32 = 0x80000;
pub const MENUF_INVENTORY_CLOSES: u32 = 0x10_0000;

/// Menu camera target ID for `"camera_start"` (`g_menu.h`).
pub const MENUCAM_START: u32 = u32::MAX;

/// Component flags (`g_m_comps.h`).
pub const COMPF_FONT: u32 = 0xf;
pub const COMPF_VISIBLE: u32 = 0x10;
pub const COMPF_ENABLED: u32 = 0x20;
pub const COMPF_ACTIVATABLE: u32 = 0x8000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

/// DirectInput key codes (`dinput.h`).
pub const DIK_ESCAPE: u8 = 0x01;
pub const DIK_1: u8 = 0x02;
pub const DIK_2: u8 = 0x03;
pub const DIK_3: u8 = 0x04;
pub const DIK_4: u8 = 0x05;
pub const DIK_5: u8 = 0x06;
pub const DIK_6: u8 = 0x07;
pub const DIK_7: u8 = 0x08;
pub const DIK_8: u8 = 0x09;
pub const DIK_9: u8 = 0x0a;
pub const DIK_0: u8 = 0x0b;
pub const DIK_BACK: u8 = 0x0e;
pub const DIK_I: u8 = 0x17;
pub const DIK_RETURN: u8 = 0x1c;
pub const DIK_A: u8 = 0x1e;
pub const DIK_S: u8 = 0x1f;
pub const DIK_X: u8 = 0x2d;
pub const DIK_PRIOR: u8 = 0xc9;
pub const DIK_NEXT: u8 = 0xd1;

/// Keyboard initialization flags (`IGraph.h`).
pub const KBINIT_EXCLUSIVE: u32 = 0x1;
pub const KBINIT_WINMESSAGES: u32 = 0x2;

/// Main menu result codes (`g_m_func.h`).
pub const MAINMENU_LOAD_GAME: u32 = 0x13;
pub const MAINMENU_FREEITALY: u32 = 0x1c;
pub const MAINMENU_FREERIDE: u32 = 0x1d;
pub const MAINMENU_FREERIDENOC: u32 = 0x1e;
pub const MAINMENU_FREEKRAJINA: u32 = 0x1f;
pub const MAINMENU_FREEKRAJINANOC: u32 = 0x20;

/// Game menu item IDs and results (`g_m_func.cpp`, `g_m_func.h`).
pub const GAMEMENU_WINDOW: u32 = 1;
pub const GAMEMENU_EXIT: u32 = 0x66;
pub const GAMEMENU_LOAD_GAME: u32 = 0x67;
pub const GAMEMENU_OPTIONS: u32 = 0x6c;
pub const GAMEMENU_RESUME: u32 = 0x6f;
pub const GAMEMENU_RESULT_EXIT: u32 = 0x21;
pub const GAMEMENU_RESULT_CONTROLS: u32 = 0x22;
pub const GAMEMENU_RESULT_RESUME: u32 = 0x24;

/// Quit / exit confirmation dialog item IDs and texts (`g_m_func.cpp`).
pub const EXITYESNO_WINDOW: u32 = 0x82;
pub const EXITYESNO_YES: u32 = 0x8a;
pub const EXITYESNO_NO: u32 = 0x8b;
pub const TEXT_QUIT_GAME: u32 = 0x77;
pub const TEXT_EXIT_GAME: u32 = 0x95;

/// Audio & Video options item IDs (`g_m_func.cpp`).
pub const OPTIONSA_GAMMA: u32 = 0x50;
pub const OPTIONSA_SOUNDS: u32 = 0x51;
pub const OPTIONSA_MUSIC: u32 = 0x52;
pub const OPTIONSA_CARS: u32 = 0x53;
pub const OPTIONSA_SPEECH: u32 = 0x54;
pub const OPTIONSA_RESET: u32 = 0x5a;
pub const OPTIONSA_BACK: u32 = 0x5b;
pub const OPTIONSA_LOW: u32 = 0x65;
pub const OPTIONSA_MEDIUM: u32 = 0x66;
pub const OPTIONSA_HIGH: u32 = 0x67;
pub const OPTIONSA_LEVEL_OF_DETAIL: u32 = 0x6e;
pub const OPTIONSA_DRAW_DISTANCE: u32 = 0x6f;
pub const OPTIONSA_BLOOD: u32 = 0x70;
pub const OPTIONSA_GAME_EFFECTS: u32 = 0x71;
pub const OPTIONSA_GAME_SOUNDS: u32 = 0x72;
pub const OPTIONSA_SHADOWS: u32 = 0x73;
pub const OPTIONSA_PARTICLES: u32 = 0x74;

/// Audio & Video quality / shadow text IDs and option levels (`g_m_func.cpp`, `settings.h`, `Mission.h`).
pub const TEXT_QUALITY_LOW: u32 = 0x105;
pub const TEXT_QUALITY_HIGH: u32 = 0x107;
pub const TEXT_SHADOWS_VERY_LOW: u32 = 0x119;
pub const TEXT_SHADOWS_HIGHEST: u32 = 0x11e;
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;
pub const SHADOWS_VERY_LOW: i32 = 0;
pub const SHADOWS_LOW: i32 = 1;
pub const SHADOWS_MEDIUM: i32 = 2;
pub const SHADOWS_HIGH: i32 = 3;
pub const SHADOWS_VERY_HIGH: i32 = 4;
pub const SHADOWS_HIGHEST: i32 = 5;
pub const LOD_MIN: f32 = 0.4;
pub const LOD_MAX: f32 = 2.0;
pub const LOD_RANGE: f32 = 1.6;
pub const DRAW_DISTANCE_MIN: f32 = 0.3;
pub const DRAW_DISTANCE_MAX: f32 = 1.0;
pub const DRAW_DISTANCE_RANGE: f32 = 0.7;

/// Refresh & defaults bitmasks (`g_loadsave.h`).
pub const REFRESH_SOUND: u32 = 0x1;
pub const REFRESH_MUSIC: u32 = 0x2;
pub const REFRESH_GAMMA: u32 = 0x4;
pub const REFRESH_FORCE_FEEDBACK: u32 = 0x8;
pub const REFRESH_FF_PLAYER: u32 = 0x10;
pub const REFRESH_CARS: u32 = 0x20;
pub const REFRESH_SPEECH: u32 = 0x40;
pub const REFRESH_ALL: u32 = 0xffff_ffff;
pub const DEFAULTS_PLAYER: u32 = 0x1;
pub const DEFAULTS_CAR: u32 = 0x2;
pub const DEFAULTS_OTHER: u32 = 0x4;
pub const DEFAULTS_AUDIO_VIDEO: u32 = 0x8;

/// Controls options pages, items and texts (`g_m_func.cpp`, `g_loadsave.h`).
pub const OPTIONSC_PAGE_PLAYER: i32 = 1;
pub const OPTIONSC_PAGE_CAR: i32 = 2;
pub const OPTIONSC_PAGE_OTHER: i32 = 3;
pub const OPTIONSC_PLAYER: u32 = 0x32;
pub const OPTIONSC_CAR: u32 = 0x33;
pub const OPTIONSC_OTHER: u32 = 0x34;
pub const OPTIONSC_RESET: u32 = 0x35;
pub const OPTIONSC_BACK: u32 = 0x36;
pub const OPTIONSC_AIMING_SENSITIVITY_X: u32 = 0x41;
pub const OPTIONSC_AIMING_SENSITIVITY_Y: u32 = 0x42;
pub const OPTIONSC_AIMING_SPEED_X: u32 = 0x43;
pub const OPTIONSC_STEERING_LINEARITY: u32 = 0x44;
pub const OPTIONSC_CURSOR: u32 = 0x45;
pub const OPTIONSC_SIDE_ROLL: u32 = 0x47;
pub const OPTIONSC_MOUSE_INVERTED: u32 = 0x49;
pub const OPTIONSC_SPEEDOMETER: u32 = 0x4b;
pub const OPTIONSC_SUBTITLES: u32 = 0x4d;
pub const OPTIONSC_FF_VOLUME: u32 = 0xbb9;
pub const OPTIONSC_FF_SUSPENSION: u32 = 0xbba;
pub const OPTIONSC_FF_COLLISIONS: u32 = 0xbbb;
pub const OPTIONSC_FF_REVS: u32 = 0xbbc;
pub const OPTIONSC_FF_TIRE_GRIP: u32 = 0xbbd;
pub const OPTIONSC_FF_PLAYER_MOVEMENT: u32 = 0xbbe;
pub const CURSOR_CROSSHAIR: u32 = 0;
pub const CURSOR_CENTER_POINT: u32 = 1;
pub const CURSOR_BOTH: u32 = 2;
pub const TEXT_CURSOR: u32 = 0xea;
pub const TEXT_ENABLED: u32 = 0xe4;
pub const TEXT_DISABLED: u32 = 0xe5;
pub const TEXT_YES: u32 = 0xf8;
pub const TEXT_NO: u32 = 0xf9;
pub const TEXT_NORMAL: u32 = 0xff;
pub const TEXT_INVERTED: u32 = 0x100;
pub const TEXT_KILOMETERS_PER_HOUR: u32 = 0x15c;
pub const TEXT_MILES_PER_HOUR: u32 = 0x15d;

/// Free ride menu, track selector, and start location constants (`g_m_func.cpp`, `g_loadsave.h`).
pub const FREERIDE_PICTURE: u32 = 0xa;
pub const FREERIDE_TRACK: u32 = 0x64;
pub const FREERIDE_CAR: u32 = 0x65;
pub const FREERIDE_BACK: u32 = 0xc8;
pub const FREERIDE_SMALL_CITY: u32 = 0;
pub const FREERIDE_CITY: u32 = 1;
pub const FREERIDE_COUNTRYSIDE: u32 = 2;
pub const FREERIDE_EXTREME: u32 = 3;
pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const TEXT_CITY_SMALL: u32 = 0x41a;
pub const TEXT_CITY_DAYTIME: u32 = 0x41b;
pub const TEXT_CITY_NIGHT: u32 = 0x41c;
pub const TEXT_COUNTRYSIDE_DAYTIME: u32 = 0x41d;
pub const TEXT_COUNTRYSIDE_NIGHT: u32 = 0x41e;
pub const TEXT_NOT_SELECTED: u32 = 0x2bf;
pub const FREERIDETRACK_PICTURE: u32 = 0xa;
pub const FREERIDETRACK_BACK: u32 = 0x64;
pub const FREERIDETRACK_CITY_SMALL: u32 = 0x191;
pub const FREERIDETRACK_CITY_NIGHT: u32 = 0x192;
pub const FREERIDETRACK_COUNTRYSIDE_NIGHT: u32 = 0x193;
pub const FREERIDETRACK_CITY_DAYTIME: u32 = 0x194;
pub const FREERIDETRACK_COUNTRYSIDE_DAYTIME: u32 = 0x195;
pub const FREERIDESTART_LOCATIONS: u32 = 0x64;
pub const FREERIDESTART_BACK: u32 = 0x64;

/// Simple message and message box item IDs (`g_m_func.cpp`).
pub const SIMPLEMESSAGE_WINDOW: u32 = 1;
pub const SIMPLEMESSAGE_TEXT: u32 = 0x82;
pub const SIMPLEMESSAGE_TEXT2: u32 = 0x83;
pub const MESSAGEBOX_WINDOW: u32 = 1;
pub const MESSAGEBOX_TEXT: u32 = 0x82;
pub const MESSAGEBOX_OK: u32 = 0x83;

/// Load game menu item IDs and constants (`g_m_func.cpp`).
pub const LOADGAME_TOTAL: u32 = 0xa;
pub const LOADGAME_LIST: u32 = 4;
pub const LOADGAME_ITEM: u32 = 0x64;
pub const LOADGAME_PICTURE: u32 = 0x3ea;
pub const LOADGAME_INFO: u32 = 0x3f2;
pub const LOADGAME_PAGE: u32 = 18;
pub const LOADGAME_ITEM_END: u32 = 1000;
pub const LOADGAME_ITEM_HEAD_END: u32 = 500;
pub const TEXT_TOTAL_SAVED_GAMES: u32 = 0xac;
pub const TEXT_SAVED_GAME_INFO: u32 = 0xaf;

/// Mission failure menu item IDs and results (`g_m_func.cpp`, `g_m_func.h`).
pub const GAMEFAILED_WINDOW: u32 = 0xa;
pub const GAMEFAILED_TEXT: u32 = 0x64;
pub const GAMEFAILED_RETRY: u32 = 0x3e8;
pub const GAMEFAILED_EXIT: u32 = 0x3ea;
pub const GAMEFAILED_RESULT_EXIT: u32 = 0x4fb;
pub const GAMEFAILED_RESULT_RETRY: u32 = 0x4fd;

/// Inventory, item pick-up, and gun shop constants (`g_m_func.cpp`, `g_m_func.h`, `g_inventory.h`, `g_material.h`, `game.h`).
pub const INVENTORYMENU_WINDOW: u32 = 1;
pub const INVENTORYMENU_HELP: u32 = 4;
pub const INVENTORYMENU_HAND: u32 = 0x100;
pub const INVENTORYMENU_POCKET: u32 = 0x102;
pub const INVENTORYMENU_COAT: u32 = 0x107;
pub const INVENTORYMENU_CAR: u32 = 0x108;
pub const INVENTORYMENU_PLACES_END: u32 = 0x1ff;
pub const INVENTORYMENU_ITEM: u32 = 0x200;
pub const INVENTORYMENU_ITEMS_END: u32 = 0x2ff;
pub const INVENTORYMENU_ITEMS_MASK: u32 = 0xf00;
pub const INVENTORY_HAND: u32 = 0;
pub const INVENTORY_POCKET: u32 = 1;
pub const INVENTORY_BIG_WEAPON: u32 = 2;
pub const INVENTORY_ITEM: u32 = 3;
pub const INVENTORY_CAR: u32 = 4;
pub const INVENTORY_POCKETS: usize = 5;
pub const INVENTORY_ITEMS: usize = 4;
pub const ITEMF_MELEE: u32 = 0x4;
pub const ITEMF_WEAPON: u32 = 0x20;
pub const ITEMF_NOT_IN_HAND: u32 = 0x100;
pub const ITEMF_NO_MERGE: u32 = 0x2000;
pub const ITEMF_BIG: u32 = 0x20_0000;
pub const ITEMF_NOT_SOLD: u32 = 0x80_0000;
pub const GAMEITEM_NONE: u16 = 0;
pub const GAMEITEM_FIRST: u32 = 2;
pub const GAMEF_NO_AUTO_PICKUP: u32 = 0x2;
pub const ITEMPICKUP_WINDOW: u32 = 1;
pub const ITEMPICKUP_LIST: u32 = 0x100;
pub const ITEMPICKUP_LIST_END: u32 = 0x200;
pub const ITEMPICKUP_EXIT: u32 = 0x3e9;
pub const ITEMPICKUP_MAX_ITEMS: usize = 63;
pub const ITEMPICKUP_KEYS: usize = 9;
pub const PICKUP_ITEM_FIRST: u32 = 0xa9;
pub const PICKUP_TEXT: u16 = 1;
pub const PICKUP_TAKE: u32 = 0xa8;
pub const PICKUP_EXIT: u32 = 0xa7;
pub const TEXT_EMPTY: u32 = 0x99;
pub const TEXT_EXIT: u32 = 0x9e;
pub const TEXT_ITEM_COLLECTED: u32 = 0xd48;
pub const TEXT_ITEM_NAMES: u32 = 0xdac;
pub const TEXT_NOT_ENOUGH_ROOM: u32 = 0x528;
pub const TEXT_MUST_DROP_ITEM: u32 = 0x529;
pub const TEXT_ALREADY_HAVE_WEAPON: u32 = 0x52b;
pub const GUNSHOP_WINDOW: u32 = 1;
pub const GUNSHOP_HAND: u32 = 0x100;
pub const GUNSHOP_POCKET: u32 = 0x102;
pub const GUNSHOP_COAT: u32 = 0x107;
pub const GUNSHOP_PLACES_END: u32 = 0x200;
pub const GUNSHOP_ITEM: u32 = 0x200;
pub const GUNSHOP_ITEMS_END: u32 = 0x258;
pub const GUNSHOP_WEAPON: u32 = 0x3e8;
pub const GUNSHOP_EXIT: u32 = 0x44c;

/// Loading progress abort code (`g_m_func.h`).
pub const LOADPROGRESS_RESULT_ABORT: u32 = 0x3a;

/// Garage menu constants (`g_m_func.cpp`, `g_m_func.h`).
pub const GARAGEENDOFMISSION_WINDOW: u32 = 1;
pub const GARAGEENDOFMISSION_ITEM: u32 = 2000;
pub const GARAGEENDOFMISSION_CAR: u32 = 1000;
pub const GARAGEENDOFMISSION_CAR_END: u32 = 1100;
pub const GARAGEENDOFMISSION_DONE: u32 = 0x4f8;
pub const GARAGEMANAGER_WINDOW: u32 = 1;
pub const GARAGEMANAGER_CAR: u32 = 2000;
pub const GARAGEMANAGER_CAR_END: u32 = 2100;
pub const GARAGEMANAGER_CLOSE: u32 = 5000;
pub const GARAGEMANAGER_AGAIN: u32 = 0x4f9;
pub const GARAGEMANAGER_DONE: u32 = 0x4fa;
pub const GARAGESUMMARY_WINDOW: u32 = 1;
pub const GARAGESUMMARY_UNKNOWN_2: u32 = 2;
pub const GARAGESUMMARY_UNKNOWN_3: u32 = 3;
pub const GARAGESUMMARY_CLOSE: u32 = 0x64;
pub const GARAGESUMMARY_ADDED: u32 = 1000;
pub const GARAGESUMMARY_REMOVED: u32 = 2000;
pub const TEXT_GARAGE_ADDED: u32 = 0x44d;
pub const TEXT_GARAGE_REMOVED: u32 = 0x452;
pub const TEXT_GARAGE_DESTROY: u32 = 0x45f;
pub const TEXT_GARAGE_NO_CAR: u32 = 0x477;

/// Profile start screen constants (`g_m_start.h`).
pub const PROFILESELECT_QUIT: u32 = 0xf;
pub const PROFILESELECT_CHOSEN: u32 = 0x10;
pub const PROFILESELECT_WINDOW: u32 = 3;
pub const PROFILESELECT_LIST: u32 = 0xa;
pub const PROFILESELECT_PROFILE: u32 = 0x64;
pub const PROFILESELECT_PROFILE_END: u32 = 0xc8;
pub const PROFILESELECT_CREATE: u32 = 0xc9;
pub const PROFILESELECT_DELETE: u32 = 0xca;
pub const PROFILESELECT_QUIT_GAME: u32 = 0xcb;
pub const PROFILESELECT_MAX_PROFILES: usize = 12;
pub const PROFILESELECT_NAME_SIZE: usize = 0x20;
pub const PROFILECREATE_NAME: u32 = 0xb;
pub const PROFILECREATE_OK: u32 = 0x65;
pub const PROFILECREATE_CANCEL: u32 = 0x66;
pub const PROFILECREATE_NAME_LENGTH: u32 = 10;
pub const PROFILECREATE_CODE_CANCEL: u32 = 0;
pub const PROFILECREATE_CODE_OK: u32 = 1;
pub const PROFILECREATE_CREATED: u32 = 0xd;
pub const PROFILECREATE_CANCELLED: u32 = 0xe;
pub const PROFILEDELETE_WINDOW: u32 = 3;
pub const PROFILEDELETE_LIST: u32 = 0xa;
pub const PROFILEDELETE_PROFILE: u32 = 0x64;
pub const PROFILEDELETE_PROFILE_END: u32 = 0xc8;
pub const PROFILEDELETE_CANCEL: u32 = 0xc9;
pub const PROFILEDELETE_CODE_DELETED: u32 = 1;
pub const TEXT_DEFAULT: u32 = 0x84;
pub const TEXT_PROFILE_EXISTS: u32 = 0x83;
pub const TEXT_DELETE: u32 = 0x82;
pub const PROFILEDIALOG_NONE: i32 = 0;
pub const PROFILEDIALOG_CREATE: i32 = 1;
pub const PROFILEDIALOG_DELETE: i32 = 2;
pub const PROFILEDIALOG_EXISTS: i32 = 3;

// ============================================================================
// Supporting Menu Component, Action, Database & Game Environment Models
// ============================================================================

/// Layout adjustment arguments for `GM_Menu::PridejComponentPod`.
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

/// Child menu opened via `GM_Menu::MenuOpen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenedMenu {
    GameMenuExit,
    LoadGame,
    Options,
    SimpleMessage {
        text: String,
        text2: Option<String>,
    },
    SimpleMessageById {
        text_id: u32,
        text2_id: u32,
    },
    ProfileCreate {
        initial_name: String,
    },
    ProfileDelete,
    QuestionBox {
        title: String,
        text: String,
    },
}

/// Observable menu side effect recorded on `MenuState`.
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
    ForceUpdate,
    CenterV {
        id: u32,
    },
    AddComponentBelow {
        source_id: u32,
        new_id: u32,
        adjust: LayoutAdjust,
    },
    SetCameraTarget {
        target_id: u32,
    },
}

/// Mouse event passed to `GM_LoadGame::OnMouse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseEvent {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub buttons: u32,
    pub time: u32,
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
    pub rel_x: f32,
    pub rel_y: f32,
    pub text_id: u32,
    pub text: String,
    pub string_value: String,
    pub float_value: f32,
    pub float_min: f32,
    pub float_max: f32,
    pub dword_value: u32,
    pub bool_value: bool,
    pub range_min: u32,
    pub range_max: u32,
}

impl MenuComponent {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            flags: COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            x: 0.0,
            y: 0.0,
            sx: 0.0,
            sy: 0.0,
            rel_x: 0.0,
            rel_y: 0.0,
            text_id: 0,
            text: String::new(),
            string_value: String::new(),
            float_value: 0.0,
            float_min: 0.0,
            float_max: 0.0,
            dword_value: 0,
            bool_value: false,
            range_min: 0,
            range_max: 0,
        }
    }

    pub fn new_window(id: u32, x: f32, y: f32, sx: f32, sy: f32) -> Self {
        let mut comp = Self::new(id);
        comp.flags = COMPF_VISIBLE | COMPF_ENABLED;
        comp.x = x;
        comp.y = y;
        comp.sx = sx;
        comp.sy = sy;
        comp.rel_x = x;
        comp.rel_y = y;
        comp
    }

    pub fn with_rect(id: u32, x: f32, y: f32, sx: f32, sy: f32) -> Self {
        let mut comp = Self::new(id);
        comp.x = x;
        comp.y = y;
        comp.sx = sx;
        comp.sy = sy;
        comp.rel_x = x;
        comp.rel_y = y;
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
    pub fn can_activate(&self) -> bool {
        (self.flags & (COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE))
            == (COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE)
    }

    /// `GM_Component::IsOverClientArea(float x, float y)`.
    #[inline]
    pub fn is_over_client_area(&self, px: f32, py: f32) -> bool {
        let dx = px - self.x;
        let dy = py - self.y;
        !(dx < 0.0 || dx > self.sx || dy < 0.0 || dy > self.sy)
    }
}

/// Shared `GM_Menu` base state embedded by each menu class.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuState {
    pub flags: u32,
    pub open_id: u32,
    pub active_id: Option<u32>,
    pub components: BTreeMap<u32, MenuComponent>,
    pub actions: Vec<MenuAction>,
    pub closed_code: Option<u32>,
    pub closed_all: Option<(u32, u32)>,
    pub exchange_count: u32,
    pub force_update_count: u32,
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
            open_id: 0,
            active_id: None,
            components: BTreeMap::new(),
            actions: Vec::new(),
            closed_code: None,
            closed_all: None,
            exchange_count: 0,
            force_update_count: 0,
        }
    }

    pub fn insert_component(&mut self, comp: MenuComponent) {
        self.components.insert(comp.id, comp);
    }

    pub fn component(&self, id: u32) -> Option<&MenuComponent> {
        self.components.get(&id)
    }

    pub fn component_mut(&mut self, id: u32) -> Option<&mut MenuComponent> {
        self.components.get_mut(&id)
    }

    fn component_mut_or_create(&mut self, id: u32) -> &mut MenuComponent {
        self.components
            .entry(id)
            .or_insert_with(|| MenuComponent::new(id))
    }

    /// Renames a component ID in place (`component->SetId(new_id)`).
    pub fn rename_component(&mut self, old_id: u32, new_id: u32) {
        if let Some(mut comp) = self.components.remove(&old_id) {
            comp.id = new_id;
            self.components.insert(new_id, comp);
            if self.active_id == Some(old_id) {
                self.active_id = Some(new_id);
            }
        }
    }

    /// `GM_Menu::SetDisabled(id, enabled)` — `true` sets `COMPF_ENABLED`, `false` clears it.
    pub fn set_disabled(&mut self, id: u32, enabled: bool) {
        let comp = self.component_mut_or_create(id);
        if enabled {
            comp.flags |= COMPF_ENABLED;
        } else {
            comp.flags &= !COMPF_ENABLED;
        }
    }

    /// `GM_Menu::GetDisabled(id)` — returns whether `COMPF_ENABLED` is set.
    pub fn get_disabled(&self, id: u32) -> bool {
        self.components
            .get(&id)
            .is_some_and(MenuComponent::is_enabled)
    }

    /// `GM_Menu::SetHidden(id, visible)` — `true` sets `COMPF_VISIBLE`, `false` clears it.
    pub fn set_hidden(&mut self, id: u32, visible: bool) {
        let comp = self.component_mut_or_create(id);
        if visible {
            comp.flags |= COMPF_VISIBLE;
        } else {
            comp.flags &= !COMPF_VISIBLE;
        }
    }

    pub fn set_text_id(&mut self, id: u32, text_id: u32) {
        let comp = self.component_mut_or_create(id);
        comp.text_id = text_id;
    }

    pub fn get_text_id(&self, id: u32) -> u32 {
        self.components.get(&id).map_or(0, |c| c.text_id)
    }

    pub fn set_text(&mut self, id: u32, text: &str) {
        let comp = self.component_mut_or_create(id);
        comp.text.clear();
        comp.text.push_str(text);
    }

    pub fn get_text(&self, id: u32) -> &str {
        self.components.get(&id).map_or("", |c| c.text.as_str())
    }

    pub fn set_string(&mut self, id: u32, value: &str) {
        let comp = self.component_mut_or_create(id);
        comp.string_value.clear();
        comp.string_value.push_str(value);
    }

    pub fn set_float(&mut self, id: u32, value: f32) {
        let comp = self.component_mut_or_create(id);
        comp.float_value = value;
    }

    pub fn get_float(&self, id: u32) -> f32 {
        self.components.get(&id).map_or(0.0, |c| c.float_value)
    }

    pub fn set_range_float(&mut self, id: u32, min: f32, max: f32) {
        let comp = self.component_mut_or_create(id);
        comp.float_min = min;
        comp.float_max = max;
    }

    pub fn set_dword(&mut self, id: u32, value: u32) {
        let comp = self.component_mut_or_create(id);
        comp.dword_value = value;
    }

    pub fn set_bool(&mut self, id: u32, value: bool) {
        let comp = self.component_mut_or_create(id);
        comp.bool_value = value;
    }

    pub fn get_bool(&self, id: u32) -> bool {
        self.components.get(&id).is_some_and(|c| c.bool_value)
    }

    pub fn set_range_dword(&mut self, id: u32, min: u32, max: u32) {
        let comp = self.component_mut_or_create(id);
        comp.range_min = min;
        comp.range_max = max;
    }

    /// `GM_Menu::ActivateByID(id)`.
    pub fn activate_by_id(&mut self, id: u32) {
        if let Some(prev_id) = self.active_id {
            if let Some(prev) = self.components.get_mut(&prev_id) {
                prev.flags &= !COMPF_ACTIVE;
            }
        }
        if self
            .components
            .get(&id)
            .is_some_and(MenuComponent::can_activate)
        {
            if let Some(comp) = self.components.get_mut(&id) {
                comp.flags |= COMPF_ACTIVE;
            }
            self.active_id = Some(id);
        } else {
            self.active_id = None;
        }
    }

    /// `GM_Menu::ActivateByIDOrNext(id)`.
    pub fn activate_by_id_or_next(&mut self, id: u32) {
        if self
            .components
            .get(&id)
            .is_some_and(MenuComponent::can_activate)
        {
            self.activate_by_id(id);
            return;
        }
        let next = self
            .components
            .range((id.saturating_add(1))..)
            .find(|(_, c)| c.can_activate())
            .or_else(|| self.components.iter().find(|(_, c)| c.can_activate()))
            .map(|(&cid, _)| cid);
        if let Some(cid) = next {
            self.activate_by_id(cid);
        } else {
            self.active_id = None;
        }
    }

    /// `GM_Menu::ActivateByIDOrPrev(id)`.
    pub fn activate_by_id_or_prev(&mut self, id: u32) {
        if self
            .components
            .get(&id)
            .is_some_and(MenuComponent::can_activate)
        {
            self.activate_by_id(id);
            return;
        }
        let prev = self
            .components
            .range(..id)
            .rev()
            .find(|(_, c)| c.can_activate())
            .or_else(|| self.components.iter().rev().find(|(_, c)| c.can_activate()))
            .map(|(&cid, _)| cid);
        if let Some(cid) = prev {
            self.activate_by_id(cid);
        } else {
            self.active_id = None;
        }
    }

    /// `GM_Menu::PridejComponentPod(source_id, new_id, grow_id, move_id1, move_id2, move_id3)`.
    pub fn pridej_component_pod(&mut self, source_id: u32, new_id: u32, adjust: LayoutAdjust) {
        self.actions.push(MenuAction::AddComponentBelow {
            source_id,
            new_id,
            adjust,
        });
        let copied = self.components.get(&source_id).cloned().map(|mut src| {
            let dy = src.sy;
            src.id = new_id;
            src.rel_y += dy;
            src.y += dy;
            (src, dy)
        });
        if let Some((comp, dy)) = copied {
            self.components.insert(new_id, comp);
            if adjust.grow_id != 0 {
                if let Some(grow) = self.components.get_mut(&adjust.grow_id) {
                    grow.sy += dy;
                }
            }
            for move_id in adjust.move_ids {
                if move_id != 0 {
                    if let Some(moved) = self.components.get_mut(&move_id) {
                        moved.rel_y += dy;
                        moved.y += dy;
                    }
                }
            }
        }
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
        self.exchange_count += 1;
        self.actions.push(MenuAction::Exchange);
    }

    pub fn force_update(&mut self) {
        self.force_update_count += 1;
        self.actions.push(MenuAction::ForceUpdate);
    }

    pub fn util_center_v(&mut self, id: u32) {
        self.actions.push(MenuAction::CenterV { id });
    }

    pub fn set_camera_target_id(&mut self, target_id: u32) {
        self.actions.push(MenuAction::SetCameraTarget { target_id });
    }
}

/// Text database (`G_TextDatabase`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextDatabase {
    entries: BTreeMap<u32, String>,
}

impl TextDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: u32, text: impl Into<String>) {
        self.entries.insert(id, text.into());
    }

    /// `textDatabase.GetText(id)` — returns the entry or `""` if absent.
    pub fn get_text(&self, id: u32) -> &str {
        self.entries.get(&id).map_or("", String::as_str)
    }

    /// `textDatabase.GetTextOrNULL(id)`.
    pub fn get_text_or_none(&self, id: u32) -> Option<&str> {
        self.entries.get(&id).map(String::as_str)
    }
}

/// Mission video options (`S_mission_options`).
#[derive(Debug, Clone, PartialEq)]
pub struct MissionOptions {
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub game_effects: i32,
    pub game_sounds: i32,
    pub shadows_index: i32,
    pub particles: i32,
}

impl Default for MissionOptions {
    fn default() -> Self {
        Self {
            level_of_detail: 1.0,
            draw_distance: 1.0,
            game_effects: OPTION_HIGH,
            game_sounds: OPTION_HIGH,
            shadows_index: SHADOWS_MEDIUM,
            particles: OPTION_HIGH,
        }
    }
}

impl MissionOptions {
    pub fn set_level_of_detail(&mut self, level: f32) {
        self.level_of_detail = level.clamp(LOD_MIN, LOD_MAX);
    }

    pub fn set_draw_distance(&mut self, distance: f32) {
        self.draw_distance = distance.clamp(DRAW_DISTANCE_MIN, DRAW_DISTANCE_MAX);
    }

    pub fn set_game_effects(&mut self, level: i32) {
        self.game_effects = level.clamp(OPTION_LOW, OPTION_HIGH);
    }

    pub fn set_game_sounds(&mut self, level: i32) {
        self.game_sounds = level.clamp(OPTION_LOW, OPTION_HIGH);
    }

    pub fn set_shadows(&mut self, index: i32) {
        self.shadows_index = index.clamp(SHADOWS_VERY_LOW, SHADOWS_HIGHEST);
    }

    pub fn set_particles(&mut self, level: i32) {
        self.particles = level.clamp(OPTION_LOW, OPTION_HIGH);
    }
}

/// Profile settings (`S_profile_settings`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSettings {
    pub steering_linearity: f32,
    pub blood_level: f32,
    pub aiming_sensitivity_x: f32,
    pub aiming_sensitivity_y: f32,
    pub aiming_speed_x: f32,
    pub sound_volume: f32,
    pub music_volume: f32,
    pub car_volume: f32,
    pub speech_volume: f32,
    pub gamma: f32,
    pub ff_volume: f32,
    pub ff_suspension: f32,
    pub ff_collisions: f32,
    pub ff_revs: f32,
    pub ff_tire_grip: f32,
    pub ff_player_movement: f32,
    pub cursor: u32,
    pub speedometer_mph: bool,
    pub side_roll: bool,
    pub mouse_inverted: bool,
    pub subtitles: bool,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            steering_linearity: 0.5,
            blood_level: 1.0,
            aiming_sensitivity_x: 0.5,
            aiming_sensitivity_y: 0.5,
            aiming_speed_x: 0.5,
            sound_volume: 0.8,
            music_volume: 0.7,
            car_volume: 0.8,
            speech_volume: 0.9,
            gamma: 0.5,
            ff_volume: 0.75,
            ff_suspension: 0.5,
            ff_collisions: 0.5,
            ff_revs: 0.5,
            ff_tire_grip: 0.5,
            ff_player_movement: 0.5,
            cursor: CURSOR_CROSSHAIR,
            speedometer_mph: false,
            side_roll: true,
            mouse_inverted: false,
            subtitles: true,
        }
    }
}

/// Saved game file header (`G_SaveGame_FileHead`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SaveGameFileHead {
    pub number: u32,
    pub mission_name_id: u32,
}

/// Saved game info record (`G_SaveGame_Info`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SaveGameInfo {
    pub number: u32,
    pub time: u32,
    pub date: u32,
    pub health: u32,
    pub play_time: u32,
}

/// Profile file header (`G_Profile_FileHead`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileFileHead {
    pub number: u32,
    pub name: String,
}

/// Car database entry (`S_car_index` + `S_car_details`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CarEntry {
    pub model_id: String,
    pub name: String,
    pub second_name_id: u32,
    pub level: u32,
}

/// Behavioral car database (`G_CarDatabase`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarDatabase {
    pub cars: Vec<CarEntry>,
    pub actor_descriptors: BTreeMap<u32, u32>,
    pub actor_models: BTreeMap<u32, String>,
    pub load_details_calls: u32,
    pub unload_details_calls: u32,
}

impl CarDatabase {
    pub fn num_cars(&self) -> u32 {
        self.cars.len() as u32
    }

    pub fn get_car_name(&self, car: u32) -> &str {
        let idx = (car & CAR_INDEX_MASK) as usize;
        self.cars.get(idx).map_or("", |c| c.name.as_str())
    }

    pub fn get_car_second_name(&self, car: u32, _color: u32) -> u32 {
        let idx = (car & CAR_INDEX_MASK) as usize;
        self.cars.get(idx).map_or(0, |c| c.second_name_id)
    }

    pub fn get_car_params(&self, car: u32) -> Option<(u32, u32, u32)> {
        let idx = car & CAR_INDEX_MASK;
        let entry = self.cars.get(idx as usize)?;
        Some((idx, entry.level, (car >> 24) & 0xff))
    }

    pub fn get_idx_by_model(&self, model: &str) -> u32 {
        for (i, car) in self.cars.iter().enumerate().skip(1) {
            if car.model_id.eq_ignore_ascii_case(model) {
                return i as u32;
            }
        }
        0
    }

    pub fn get_id_by_actor(&self, actor_id: u32) -> u32 {
        self.actor_descriptors.get(&actor_id).copied().unwrap_or(0)
    }

    pub fn get_actor_model(&self, actor_id: u32) -> &str {
        self.actor_models
            .get(&actor_id)
            .map_or("", String::as_str)
    }

    pub fn load_details(&mut self) {
        self.load_details_calls += 1;
    }

    pub fn unload_details(&mut self) {
        self.unload_details_calls += 1;
    }
}

/// Item table definition (`S_item_def`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemDef {
    pub flags: u32,
    pub ammo_max: u32,
    pub spare_max: u32,
}

/// Carried item (`S_GameItem`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameItem {
    pub id: u16,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
}

impl GameItem {
    pub const fn new(id: u16, ammo_loaded: i32, ammo_spare: i32) -> Self {
        Self {
            id,
            clip_out: 0,
            ammo_loaded,
            ammo_spare,
        }
    }
}

/// Behavioral inventory (`G_Inventory`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub can_have_big_weapon: bool,
    pub in_car: i32,
    pub right_hand: GameItem,
    pub pockets: [GameItem; INVENTORY_POCKETS],
    pub big_weapon: GameItem,
    pub items: [GameItem; INVENTORY_ITEMS],
    pub num_items: usize,
    pub car_item: GameItem,
    pub reject_inserts: bool,
    pub selected_log: Vec<(u32, u32)>,
    pub removed_by_idx_log: Vec<(u32, u32)>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            can_have_big_weapon: true,
            in_car: 0,
            right_hand: GameItem::default(),
            pockets: [GameItem::default(); INVENTORY_POCKETS],
            big_weapon: GameItem::default(),
            items: [GameItem::default(); INVENTORY_ITEMS],
            num_items: 0,
            car_item: GameItem::default(),
            reject_inserts: false,
            selected_log: Vec::new(),
            removed_by_idx_log: Vec::new(),
        }
    }
}

impl Inventory {
    pub fn is_in(&self, id: u32, in_hand_only: bool) -> bool {
        let target = id as u16;
        if self.right_hand.id == target {
            return true;
        }
        if in_hand_only {
            return false;
        }
        if self.big_weapon.id == target || self.car_item.id == target {
            return true;
        }
        if self.pockets.iter().any(|p| p.id == target) {
            return true;
        }
        self.items[..self.num_items.min(INVENTORY_ITEMS)]
            .iter()
            .any(|it| it.id == target)
    }

    pub fn insert(&mut self, item: &GameItem, _no_merge: bool, table: &[ItemDef]) -> bool {
        if self.reject_inserts || item.id == GAMEITEM_NONE {
            return false;
        }
        let flags = table.get(usize::from(item.id)).map_or(0, |d| d.flags);
        if (flags & ITEMF_BIG) != 0 {
            if self.can_have_big_weapon && self.big_weapon.id == GAMEITEM_NONE {
                self.big_weapon = *item;
                return true;
            }
            return false;
        }
        if (flags & (ITEMF_WEAPON | ITEMF_MELEE)) != 0 {
            if self.is_in(u32::from(item.id), false) && (flags & ITEMF_NO_MERGE) == 0 {
                return false;
            }
            for slot in &mut self.pockets {
                if slot.id == GAMEITEM_NONE {
                    *slot = *item;
                    return true;
                }
            }
            return false;
        }
        if self.num_items < INVENTORY_ITEMS {
            self.items[self.num_items] = *item;
            self.num_items += 1;
            return true;
        }
        false
    }

    pub fn insert_new(
        &mut self,
        item: &GameItem,
        _dropped: &mut Vec<GameItem>,
        table: &[ItemDef],
    ) -> bool {
        self.insert(item, false, table)
    }

    pub fn remove_slot(&mut self, slot: InventorySlot, dropped: &mut Vec<GameItem>) {
        match slot {
            InventorySlot::Hand => {
                if self.right_hand.id != GAMEITEM_NONE {
                    dropped.push(self.right_hand);
                    self.right_hand = GameItem::default();
                }
            }
            InventorySlot::Coat => {
                if self.big_weapon.id != GAMEITEM_NONE {
                    dropped.push(self.big_weapon);
                    self.big_weapon = GameItem::default();
                }
            }
            InventorySlot::Pocket(idx) => {
                if let Some(p) = self.pockets.get_mut(idx) {
                    if p.id != GAMEITEM_NONE {
                        dropped.push(*p);
                        *p = GameItem::default();
                    }
                }
            }
            InventorySlot::Item(idx) => {
                if idx < self.num_items && idx < INVENTORY_ITEMS {
                    dropped.push(self.items[idx]);
                    for k in idx..self.num_items - 1 {
                        self.items[k] = self.items[k + 1];
                    }
                    self.num_items -= 1;
                    self.items[self.num_items] = GameItem::default();
                }
            }
        }
    }

    pub fn remove_by_idx(&mut self, idx: u32, where_kind: u32) {
        self.removed_by_idx_log.push((idx, where_kind));
        match where_kind {
            INVENTORY_HAND => self.right_hand = GameItem::default(),
            INVENTORY_BIG_WEAPON => self.big_weapon = GameItem::default(),
            INVENTORY_POCKET => {
                if let Some(p) = self.pockets.get_mut(idx as usize) {
                    *p = GameItem::default();
                }
            }
            INVENTORY_ITEM => {
                let i = idx as usize;
                if i < self.num_items && i < INVENTORY_ITEMS {
                    for k in i..self.num_items - 1 {
                        self.items[k] = self.items[k + 1];
                    }
                    self.num_items -= 1;
                    self.items[self.num_items] = GameItem::default();
                }
            }
            INVENTORY_CAR => self.car_item = GameItem::default(),
            _ => {}
        }
    }

    pub fn select(&mut self, idx: u32, kind: u32, _dropped: &mut Vec<GameItem>) -> bool {
        self.selected_log.push((idx, kind));
        match kind {
            INVENTORY_HAND => true,
            INVENTORY_POCKET => {
                if let Some(slot) = self.pockets.get_mut(idx as usize) {
                    std::mem::swap(&mut self.right_hand, slot);
                    true
                } else {
                    false
                }
            }
            INVENTORY_BIG_WEAPON => {
                std::mem::swap(&mut self.right_hand, &mut self.big_weapon);
                true
            }
            INVENTORY_CAR => {
                std::mem::swap(&mut self.right_hand, &mut self.car_item);
                true
            }
            INVENTORY_ITEM => {
                let i = idx as usize;
                if i < self.num_items && i < INVENTORY_ITEMS {
                    std::mem::swap(&mut self.right_hand, &mut self.items[i]);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Returns active lootable items on a fallen enemy (`G_Inventory::EnemyToList`).
    pub fn enemy_to_list(&self) -> Vec<(InventorySlot, GameItem)> {
        let mut out = Vec::new();
        if self.right_hand.id != GAMEITEM_NONE {
            out.push((InventorySlot::Hand, self.right_hand));
        }
        if self.big_weapon.id != GAMEITEM_NONE {
            out.push((InventorySlot::Coat, self.big_weapon));
        }
        for (i, p) in self.pockets.iter().enumerate() {
            if p.id != GAMEITEM_NONE {
                out.push((InventorySlot::Pocket(i), *p));
            }
        }
        for i in 0..self.num_items.min(INVENTORY_ITEMS) {
            if self.items[i].id != GAMEITEM_NONE {
                out.push((InventorySlot::Item(i), self.items[i]));
            }
        }
        out
    }

    /// Removes a specific slot without dropping (`G_Inventory::RemoveByPtr`).
    pub fn clear_slot(&mut self, slot: InventorySlot) {
        match slot {
            InventorySlot::Hand => self.right_hand = GameItem::default(),
            InventorySlot::Coat => self.big_weapon = GameItem::default(),
            InventorySlot::Pocket(idx) => {
                if let Some(p) = self.pockets.get_mut(idx) {
                    *p = GameItem::default();
                }
            }
            InventorySlot::Item(idx) => {
                if idx < self.num_items && idx < INVENTORY_ITEMS {
                    for k in idx..self.num_items - 1 {
                        self.items[k] = self.items[k + 1];
                    }
                    self.num_items -= 1;
                    self.items[self.num_items] = GameItem::default();
                }
            }
        }
    }
}

/// Slot identifier inside `Inventory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventorySlot {
    Hand,
    Coat,
    Pocket(usize),
    Item(usize),
}

/// Garage item descriptor (`S_garage_item`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GarageItem {
    pub car: u32,
    pub actor_id: Option<u32>,
    pub slot: i32,
}

/// Behavioral `G_LoadSaveClass` state backing menu screens.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadSaveState {
    pub settings: ProfileSettings,
    pub freeride_enabled: u32,
    pub freeride_location: u32,
    pub savegames: Vec<(SaveGameFileHead, SaveGameInfo)>,
    pub selected_savegame: Option<u32>,
    pub profiles: Vec<ProfileFileHead>,
    pub selected_profile: Option<u32>,
    pub refresh_log: Vec<u32>,
    pub default_controls_log: Vec<u32>,
    pub default_settings_log: Vec<u32>,
    pub apply_controls_calls: u32,
}

impl Default for LoadSaveState {
    fn default() -> Self {
        Self {
            settings: ProfileSettings::default(),
            freeride_enabled: FREERIDE_SMALL_CITY,
            freeride_location: 0,
            savegames: Vec::new(),
            selected_savegame: None,
            profiles: Vec::new(),
            selected_profile: None,
            refresh_log: Vec::new(),
            default_controls_log: Vec::new(),
            default_settings_log: Vec::new(),
            apply_controls_calls: 0,
        }
    }
}

impl LoadSaveState {
    pub fn refresh(&mut self, flags: u32) {
        self.refresh_log.push(flags);
    }

    pub fn default_controls(&mut self, flags: u32) {
        self.default_controls_log.push(flags);
    }

    pub fn default_settings(&mut self, flags: u32) {
        self.default_settings_log.push(flags);
        if (flags & DEFAULTS_AUDIO_VIDEO) != 0 {
            let d = ProfileSettings::default();
            self.settings.sound_volume = d.sound_volume;
            self.settings.music_volume = d.music_volume;
            self.settings.car_volume = d.car_volume;
            self.settings.speech_volume = d.speech_volume;
            self.settings.gamma = d.gamma;
            self.settings.blood_level = d.blood_level;
        }
        if (flags & DEFAULTS_OTHER) != 0 {
            let d = ProfileSettings::default();
            self.settings.steering_linearity = d.steering_linearity;
            self.settings.aiming_sensitivity_x = d.aiming_sensitivity_x;
            self.settings.aiming_sensitivity_y = d.aiming_sensitivity_y;
            self.settings.aiming_speed_x = d.aiming_speed_x;
            self.settings.cursor = d.cursor;
            self.settings.side_roll = d.side_roll;
            self.settings.mouse_inverted = d.mouse_inverted;
            self.settings.speedometer_mph = d.speedometer_mph;
            self.settings.subtitles = d.subtitles;
            self.settings.ff_volume = d.ff_volume;
            self.settings.ff_suspension = d.ff_suspension;
            self.settings.ff_collisions = d.ff_collisions;
            self.settings.ff_revs = d.ff_revs;
            self.settings.ff_tire_grip = d.ff_tire_grip;
            self.settings.ff_player_movement = d.ff_player_movement;
        }
    }

    pub fn apply_controls(&mut self) {
        self.apply_controls_calls += 1;
    }

    pub fn freeride_store_b(&mut self, location: u32) {
        self.freeride_location = location;
    }

    pub fn freeride_get_state(&self) -> u32 {
        self.freeride_location
    }

    pub fn savegame_select(&mut self, index: u32) {
        self.selected_savegame = Some(index);
    }

    pub fn savegame_load_header(
        &self,
        index: u32,
        head: &mut SaveGameFileHead,
        info: &mut SaveGameInfo,
    ) {
        if let Some((h, i)) = self.savegames.get(index as usize) {
            *head = *h;
            *info = *i;
        }
    }

    pub fn get_screenshot_idx(&self, index: u32) -> u32 {
        index
    }

    /// `G_LoadSaveClass::ProfileCreate` — fails with `false` if name already exists (case-insensitive).
    pub fn profile_create(&mut self, name: &str) -> bool {
        if self
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(name))
        {
            return false;
        }
        let number = self.profiles.len() as u32;
        self.profiles.push(ProfileFileHead {
            number,
            name: name.to_owned(),
        });
        true
    }

    pub fn profile_select(&mut self, index: u32) {
        if (index as usize) < self.profiles.len() {
            self.selected_profile = Some(index);
        }
    }

    pub fn profile_delete(&mut self, index: u32) {
        let i = index as usize;
        if i < self.profiles.len() {
            self.profiles.remove(i);
        }
    }
}

/// Shared host environment (`mafiaLoadSave`, `act_mission`, `mafiaIndicators`, `mafiaCarDatabase`,
/// `textDatabase`, `gameItemTable`, `igraph`).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuEnv {
    pub load_save: LoadSaveState,
    pub mission_options: MissionOptions,
    pub car_db: CarDatabase,
    pub text_db: TextDatabase,
    pub item_table: Vec<ItemDef>,
    pub cheats: u32,
    pub mouse_in_use: bool,
    pub menu_screen_scale_y: f32,
    pub char_width_ratio: f32,
    pub update_settings_calls: u32,
    pub update_controls_calls: u32,
    pub console_messages: Vec<(u32, u32)>,
    pub keyboard_init_log: Vec<u32>,
}

impl Default for MenuEnv {
    fn default() -> Self {
        Self {
            load_save: LoadSaveState::default(),
            mission_options: MissionOptions::default(),
            car_db: CarDatabase::default(),
            text_db: TextDatabase::new(),
            item_table: Vec::new(),
            cheats: 0,
            mouse_in_use: true,
            menu_screen_scale_y: 1.0,
            char_width_ratio: 0.6,
            update_settings_calls: 0,
            update_controls_calls: 0,
            console_messages: Vec::new(),
            keyboard_init_log: Vec::new(),
        }
    }
}

impl MenuEnv {
    pub fn update_settings(&mut self) {
        self.update_settings_calls += 1;
    }

    pub fn update_controls(&mut self) {
        self.update_controls_calls += 1;
    }

    pub fn console_add_text_by_id(&mut self, text_id: u32, color: u32) {
        self.console_messages.push((text_id, color));
    }

    pub fn keyboard_init(&mut self, flags: u32) {
        self.keyboard_init_log.push(flags);
    }

    /// Behavioral model of `mafiaIndicators.TextSize(text, sy, font, NULL)`.
    pub fn text_size(&self, text: &str, sy: f32, _font: u32) -> f32 {
        (text.chars().count() as f32) * sy * self.char_width_ratio
    }
}

// ============================================================================
// Internal Item Helpers (matching g_m_func.cpp static inlines)
// ============================================================================

#[inline]
fn get_item_flags(item: &GameItem, mask: u32, table: &[ItemDef]) -> u32 {
    table
        .get(usize::from(item.id))
        .map_or(0, |def| def.flags & mask)
}

#[inline]
fn is_no_merge(item: &GameItem, table: &[ItemDef]) -> bool {
    get_item_flags(item, ITEMF_NO_MERGE, table) != 0
}

#[inline]
fn is_not_weapon(item: &GameItem, table: &[ItemDef]) -> bool {
    table
        .get(usize::from(item.id))
        .is_some_and(|def| (def.flags & ITEMF_WEAPON) == 0)
}

/// Truncates a string to at most `max_bytes` UTF-8-safe bytes (matching `strncpy` buffer cap).
fn truncate_name(src: &str, max_bytes: usize) -> String {
    let mut end = src.len().min(max_bytes);
    while end > 0 && !src.is_char_boundary(end) {
        end -= 1;
    }
    src[..end].to_owned()
}

// ============================================================================
// 1. GM_GameMenu & GM_GameMenuExit (`g_m_func.h`, `g_m_func.cpp`)
// ============================================================================

/// In-game pause menu (`GM_GameMenu`, `"gamemenu"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGameMenu {
    pub menu: MenuState,
}

impl GmGameMenu {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_GameMenu::OnBeforeCreate` (`0x5beaf0`, `g_m_func.h:105`).
    pub fn on_before_create(&self) -> &'static str {
        "gamemenu"
    }

    /// `GM_GameMenu::OnKey` (`0x5e0960`, `g_m_func.cpp:633`).
    pub fn on_key(&mut self, key: u8, _shift: u32) -> i32 {
        if key == DIK_ESCAPE {
            self.menu.menu_close_all(u32::MAX, GAMEMENU_RESULT_RESUME);
        }
        0
    }

    /// `GM_GameMenu::OnClick` (`0x5e0980`, `g_m_func.cpp:641`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            GAMEMENU_EXIT => self.menu.menu_open(OpenedMenu::GameMenuExit, id),
            GAMEMENU_LOAD_GAME => self.menu.menu_open(OpenedMenu::LoadGame, id),
            GAMEMENU_OPTIONS => self.menu.menu_open(OpenedMenu::Options, id),
            GAMEMENU_RESUME => self.menu.menu_close_all(u32::MAX, GAMEMENU_RESULT_RESUME),
            _ => {}
        }
        0
    }
}

/// In-game quit confirmation (`GM_GameMenuExit`, `"exityesno"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGameMenuExit {
    pub menu: MenuState,
}

impl GmGameMenuExit {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_GameMenuExit::OnCreate` (`0x5e0ab0`, `g_m_func.cpp:667`).
    pub fn on_create(&mut self) -> i32 {
        self.menu.set_text_id(EXITYESNO_WINDOW, TEXT_EXIT_GAME);
        0
    }

    /// `GM_GameMenuExit::OnClick` (`0x5e0930`, `g_m_func.cpp:618`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            EXITYESNO_NO => self.menu.menu_close(u32::MAX),
            EXITYESNO_YES => self.menu.menu_close_all(u32::MAX, GAMEMENU_RESULT_EXIT),
            _ => {}
        }
        0
    }
}

// ============================================================================
// 2. GM_OptionsAudioVideo & GM_OptionsControls (`g_m_func.cpp`)
// ============================================================================

/// Audio & Video options menu (`GM_OptionsAudioVideo`, `"optionsa"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmOptionsAudioVideo {
    pub menu: MenuState,
}

impl Default for GmOptionsAudioVideo {
    fn default() -> Self {
        Self::new()
    }
}

impl GmOptionsAudioVideo {
    pub fn new() -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self { menu }
    }

    fn apply_video_preset(
        &mut self,
        env: &mut MenuEnv,
        quality: i32,
        shadows: i32,
        slider_value: f32,
    ) {
        env.mission_options.set_game_effects(quality);
        self.menu
            .set_text_id(OPTIONSA_GAME_EFFECTS, TEXT_QUALITY_LOW + quality as u32);
        env.mission_options.set_game_sounds(quality);
        self.menu
            .set_text_id(OPTIONSA_GAME_SOUNDS, TEXT_QUALITY_LOW + quality as u32);
        env.mission_options.set_shadows(shadows);
        self.menu
            .set_text_id(OPTIONSA_SHADOWS, TEXT_SHADOWS_VERY_LOW + shadows as u32);
        env.mission_options.set_particles(quality);
        self.menu
            .set_text_id(OPTIONSA_PARTICLES, TEXT_QUALITY_LOW + quality as u32);
        self.menu.set_float(OPTIONSA_LEVEL_OF_DETAIL, slider_value);
        let lod = self.menu.get_float(OPTIONSA_LEVEL_OF_DETAIL) * LOD_RANGE + LOD_MIN;
        env.mission_options.set_level_of_detail(lod);
        self.menu.set_float(OPTIONSA_DRAW_DISTANCE, slider_value);
        let dd = self.menu.get_float(OPTIONSA_DRAW_DISTANCE) * DRAW_DISTANCE_RANGE
            + DRAW_DISTANCE_MIN;
        env.mission_options.set_draw_distance(dd);
    }

    /// `GM_OptionsAudioVideo::OnClick` (`0x5e0d40`, `g_m_func.cpp:731`).
    pub fn on_click(&mut self, id: u32, env: &mut MenuEnv) -> i32 {
        match id {
            OPTIONSA_GAMMA => {
                env.load_save.settings.gamma = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_GAMMA);
            }
            OPTIONSA_SOUNDS => {
                env.load_save.settings.sound_volume = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_SOUND);
            }
            OPTIONSA_MUSIC => {
                env.load_save.settings.music_volume = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_MUSIC);
            }
            OPTIONSA_CARS => {
                env.load_save.settings.car_volume = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_CARS);
            }
            OPTIONSA_SPEECH => {
                env.load_save.settings.speech_volume = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_SPEECH);
            }
            OPTIONSA_RESET => {
                env.load_save.default_settings(DEFAULTS_AUDIO_VIDEO);
                self.menu
                    .set_float(OPTIONSA_SOUNDS, env.load_save.settings.sound_volume);
                self.menu
                    .set_float(OPTIONSA_MUSIC, env.load_save.settings.music_volume);
                self.menu
                    .set_float(OPTIONSA_CARS, env.load_save.settings.car_volume);
                self.menu
                    .set_float(OPTIONSA_SPEECH, env.load_save.settings.speech_volume);
                self.menu
                    .set_float(OPTIONSA_GAMMA, env.load_save.settings.gamma);
                self.menu
                    .set_float(OPTIONSA_BLOOD, env.load_save.settings.blood_level);
                self.apply_video_preset(env, OPTION_HIGH, SHADOWS_HIGHEST, 1.0);
                env.load_save.refresh(REFRESH_ALL);
                env.update_settings();
                env.update_controls();
            }
            OPTIONSA_BACK => self.menu.menu_close(u32::MAX),
            OPTIONSA_LOW => {
                self.apply_video_preset(env, OPTION_LOW, SHADOWS_VERY_LOW, 0.0);
                env.update_settings();
            }
            OPTIONSA_MEDIUM => {
                self.apply_video_preset(env, OPTION_MEDIUM, SHADOWS_MEDIUM, 0.5);
                env.update_settings();
            }
            OPTIONSA_HIGH => {
                self.apply_video_preset(env, OPTION_HIGH, SHADOWS_HIGHEST, 1.0);
                env.update_settings();
            }
            OPTIONSA_LEVEL_OF_DETAIL => {
                env.mission_options
                    .set_level_of_detail(self.menu.get_float(id) * LOD_RANGE + LOD_MIN);
                env.update_settings();
            }
            OPTIONSA_DRAW_DISTANCE => {
                env.mission_options.set_draw_distance(
                    self.menu.get_float(id) * DRAW_DISTANCE_RANGE + DRAW_DISTANCE_MIN,
                );
                env.update_settings();
            }
            OPTIONSA_BLOOD => {
                env.load_save.settings.blood_level = self.menu.get_float(id);
            }
            OPTIONSA_GAME_EFFECTS => {
                let val = self.menu.get_text_id(id).wrapping_sub(TEXT_QUALITY_LOW) as i32;
                env.mission_options.set_game_effects(val);
                env.update_settings();
            }
            OPTIONSA_GAME_SOUNDS => {
                let val = self.menu.get_text_id(id).wrapping_sub(TEXT_QUALITY_LOW) as i32;
                env.mission_options.set_game_sounds(val);
                env.update_settings();
            }
            OPTIONSA_SHADOWS => {
                let val = self
                    .menu
                    .get_text_id(id)
                    .wrapping_sub(TEXT_SHADOWS_VERY_LOW) as i32;
                env.mission_options.set_shadows(val);
                env.update_settings();
            }
            OPTIONSA_PARTICLES => {
                let val = self.menu.get_text_id(id).wrapping_sub(TEXT_QUALITY_LOW) as i32;
                env.mission_options.set_particles(val);
                env.update_settings();
            }
            _ => {}
        }
        0
    }
}

/// Controls options menu (`GM_OptionsControls`, `"optionsc1"`..`"optionsc3"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmOptionsControls {
    pub menu: MenuState,
    pub page: i32,
}

impl Default for GmOptionsControls {
    fn default() -> Self {
        Self::new()
    }
}

impl GmOptionsControls {
    pub fn new() -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self {
            menu,
            page: OPTIONSC_PAGE_PLAYER,
        }
    }

    /// `GM_OptionsControls::OnCreate` (`0x5e14a0`, `g_m_func.cpp:875`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        let s = &env.load_save.settings;
        self.menu.flags &= !MENUF_DRAW_PARENT;
        self.menu
            .set_float(OPTIONSC_STEERING_LINEARITY, s.steering_linearity);
        self.menu
            .set_float(OPTIONSC_AIMING_SENSITIVITY_X, s.aiming_sensitivity_x);
        self.menu
            .set_float(OPTIONSC_AIMING_SENSITIVITY_Y, s.aiming_sensitivity_y);
        self.menu
            .set_float(OPTIONSC_AIMING_SPEED_X, s.aiming_speed_x);
        self.menu.set_range_dword(
            OPTIONSC_CURSOR,
            TEXT_CURSOR + CURSOR_CROSSHAIR,
            TEXT_CURSOR + CURSOR_BOTH,
        );
        self.menu.set_text_id(OPTIONSC_CURSOR, TEXT_CURSOR + s.cursor);
        self.menu.set_float(OPTIONSC_FF_VOLUME, s.ff_volume);
        self.menu.set_float(OPTIONSC_FF_SUSPENSION, s.ff_suspension);
        self.menu.set_float(OPTIONSC_FF_COLLISIONS, s.ff_collisions);
        self.menu.set_float(OPTIONSC_FF_REVS, s.ff_revs);
        self.menu.set_float(OPTIONSC_FF_TIRE_GRIP, s.ff_tire_grip);
        self.menu
            .set_float(OPTIONSC_FF_PLAYER_MOVEMENT, s.ff_player_movement);
        self.menu
            .set_range_dword(OPTIONSC_SIDE_ROLL, TEXT_NO, TEXT_YES);
        self.menu.set_bool(OPTIONSC_SIDE_ROLL, s.side_roll);
        self.menu
            .set_range_dword(OPTIONSC_MOUSE_INVERTED, TEXT_NORMAL, TEXT_INVERTED);
        self.menu.set_bool(OPTIONSC_MOUSE_INVERTED, s.mouse_inverted);
        self.menu.set_range_dword(
            OPTIONSC_SPEEDOMETER,
            TEXT_KILOMETERS_PER_HOUR,
            TEXT_MILES_PER_HOUR,
        );
        self.menu.set_bool(OPTIONSC_SPEEDOMETER, s.speedometer_mph);
        self.menu
            .set_range_dword(OPTIONSC_SUBTITLES, TEXT_DISABLED, TEXT_ENABLED);
        self.menu.set_bool(OPTIONSC_SUBTITLES, s.subtitles);
        self.menu.activate_by_id(OPTIONSC_BACK);
        0
    }

    /// `GM_OptionsControls::OnClick` (`0x5e1650`, `g_m_func.cpp:916`).
    pub fn on_click(&mut self, id: u32, env: &mut MenuEnv) -> i32 {
        match id {
            OPTIONSC_PLAYER => {
                self.page = OPTIONSC_PAGE_PLAYER;
                self.menu.menu_exchange();
                self.menu.activate_by_id(id);
            }
            OPTIONSC_CAR => {
                self.page = OPTIONSC_PAGE_CAR;
                self.menu.menu_exchange();
                self.menu.activate_by_id(id);
            }
            OPTIONSC_OTHER => {
                self.page = OPTIONSC_PAGE_OTHER;
                self.menu.menu_exchange();
                self.menu.activate_by_id(id);
            }
            OPTIONSC_RESET => {
                match self.page {
                    OPTIONSC_PAGE_PLAYER => {
                        env.load_save.default_controls(DEFAULTS_PLAYER);
                        env.load_save.default_settings(DEFAULTS_PLAYER);
                    }
                    OPTIONSC_PAGE_CAR => {
                        env.load_save.default_controls(DEFAULTS_CAR);
                        env.load_save.default_settings(DEFAULTS_CAR);
                    }
                    _ => {
                        env.load_save.default_controls(DEFAULTS_OTHER);
                        env.load_save.default_settings(DEFAULTS_OTHER);
                    }
                }
                self.on_create(env);
                env.load_save.apply_controls();
                env.load_save.refresh(REFRESH_ALL);
                env.update_controls();
                self.menu.force_update();
                self.menu.activate_by_id(id);
            }
            OPTIONSC_BACK => self.menu.menu_close(u32::MAX),
            OPTIONSC_STEERING_LINEARITY => {
                env.load_save.settings.steering_linearity = self.menu.get_float(id);
            }
            OPTIONSC_AIMING_SENSITIVITY_X => {
                env.load_save.settings.aiming_sensitivity_x = self.menu.get_float(id);
            }
            OPTIONSC_AIMING_SENSITIVITY_Y => {
                env.load_save.settings.aiming_sensitivity_y = self.menu.get_float(id);
            }
            OPTIONSC_AIMING_SPEED_X => {
                env.load_save.settings.aiming_speed_x = self.menu.get_float(id);
            }
            OPTIONSC_CURSOR => {
                env.load_save.settings.cursor = self.menu.get_text_id(id).wrapping_sub(TEXT_CURSOR);
            }
            OPTIONSC_FF_VOLUME
            | OPTIONSC_FF_SUSPENSION
            | OPTIONSC_FF_COLLISIONS
            | OPTIONSC_FF_REVS
            | OPTIONSC_FF_TIRE_GRIP => {
                env.load_save.settings.ff_volume = self.menu.get_float(OPTIONSC_FF_VOLUME);
                env.load_save.settings.ff_suspension = self.menu.get_float(OPTIONSC_FF_SUSPENSION);
                env.load_save.settings.ff_collisions = self.menu.get_float(OPTIONSC_FF_COLLISIONS);
                env.load_save.settings.ff_revs = self.menu.get_float(OPTIONSC_FF_REVS);
                env.load_save.settings.ff_tire_grip = self.menu.get_float(OPTIONSC_FF_TIRE_GRIP);
                env.load_save.refresh(REFRESH_FORCE_FEEDBACK);
            }
            OPTIONSC_FF_PLAYER_MOVEMENT => {
                env.load_save.settings.ff_player_movement = self.menu.get_float(id);
                env.load_save.refresh(REFRESH_FF_PLAYER);
            }
            OPTIONSC_SIDE_ROLL => {
                env.load_save.settings.side_roll = self.menu.get_bool(id);
            }
            OPTIONSC_MOUSE_INVERTED => {
                env.load_save.settings.mouse_inverted = self.menu.get_bool(id);
            }
            OPTIONSC_SPEEDOMETER => {
                env.load_save.settings.speedometer_mph = self.menu.get_bool(id);
            }
            OPTIONSC_SUBTITLES => {
                env.load_save.settings.subtitles = self.menu.get_bool(id);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// 3. GM_FreeRide, GM_FreeRideTrack & GM_FreeRideStart (`g_m_func.cpp`)
// ============================================================================

/// Free Ride configuration menu (`GM_FreeRide`, `"freeride"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmFreeRide {
    pub menu: MenuState,
    pub track: u32,
    pub car: u32,
}

impl Default for GmFreeRide {
    fn default() -> Self {
        Self::new()
    }
}

impl GmFreeRide {
    pub fn new() -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self {
            menu,
            track: MAINMENU_FREEITALY,
            car: 0x17,
        }
    }

    /// `GM_FreeRide::OnCloseChild` (`0x5e1a20`, `g_m_func.cpp:1047`).
    pub fn on_close_child(&mut self, id: u32, code: u32, car_db: &CarDatabase) -> i32 {
        match id {
            FREERIDE_TRACK if code != u32::MAX => {
                self.track = code;
                match code {
                    MAINMENU_FREEITALY => {
                        self.menu.set_text_id(FREERIDE_TRACK, TEXT_CITY_SMALL);
                        self.menu.set_string(FREERIDE_PICTURE, "freeride0.bmp");
                    }
                    MAINMENU_FREERIDE => {
                        self.menu.set_text_id(FREERIDE_TRACK, TEXT_CITY_DAYTIME);
                        self.menu.set_string(FREERIDE_PICTURE, "freeride1.bmp");
                    }
                    MAINMENU_FREERIDENOC => {
                        self.menu.set_text_id(FREERIDE_TRACK, TEXT_CITY_NIGHT);
                        self.menu.set_string(FREERIDE_PICTURE, "freeride2.bmp");
                    }
                    MAINMENU_FREEKRAJINA => {
                        self.menu
                            .set_text_id(FREERIDE_TRACK, TEXT_COUNTRYSIDE_DAYTIME);
                        self.menu.set_string(FREERIDE_PICTURE, "freeride3.bmp");
                    }
                    MAINMENU_FREEKRAJINANOC => {
                        self.menu
                            .set_text_id(FREERIDE_TRACK, TEXT_COUNTRYSIDE_NIGHT);
                        self.menu.set_string(FREERIDE_PICTURE, "freeride4.bmp");
                    }
                    _ => {}
                }
                self.menu.set_disabled(FREERIDE_BACK, true);
            }
            FREERIDE_CAR if code != u32::MAX => {
                let car_idx = self.car & CAR_INDEX_MASK;
                if car_idx > 0 && car_idx < car_db.num_cars() {
                    self.menu
                        .set_text(FREERIDE_CAR, car_db.get_car_name(self.car));
                } else {
                    self.menu.set_text_id(FREERIDE_CAR, TEXT_NOT_SELECTED);
                }
            }
            _ => {}
        }
        0
    }
}

/// Free Ride track selection menu (`GM_FreeRideTrack`, `"freeridetrack"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmFreeRideTrack {
    pub menu: MenuState,
}

impl Default for GmFreeRideTrack {
    fn default() -> Self {
        Self::new()
    }
}

impl GmFreeRideTrack {
    pub fn new() -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self { menu }
    }

    /// `GM_FreeRideTrack::OnBeforeCreate` (`0x5e1d90`, `g_m_func.cpp:1138`).
    pub fn on_before_create(&self) -> &'static str {
        "freeridetrack"
    }

    /// `GM_FreeRideTrack::OnCreate` (`0x5e1dd0`, `g_m_func.cpp:1154`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        self.menu
            .set_string(FREERIDETRACK_PICTURE, "freeride0.bmp");
        match env.load_save.freeride_enabled {
            FREERIDE_SMALL_CITY => {
                self.menu.set_disabled(FREERIDETRACK_CITY_NIGHT, false);
                self.menu
                    .set_disabled(FREERIDETRACK_COUNTRYSIDE_NIGHT, false);
                self.menu.set_disabled(FREERIDETRACK_CITY_DAYTIME, false);
                self.menu
                    .set_disabled(FREERIDETRACK_COUNTRYSIDE_DAYTIME, false);
            }
            FREERIDE_CITY => {
                self.menu.set_disabled(FREERIDETRACK_CITY_DAYTIME, false);
                self.menu
                    .set_disabled(FREERIDETRACK_COUNTRYSIDE_DAYTIME, false);
            }
            _ => {}
        }
        0
    }

    /// `GM_FreeRideTrack::OnChange` (`0x5e1e30`, `g_m_func.cpp:1171`).
    pub fn on_change(&mut self, active_id: Option<u32>) -> i32 {
        if let Some(id) = active_id {
            if id > FREERIDETRACK_BACK {
                match id {
                    FREERIDETRACK_CITY_SMALL => {
                        self.menu.set_string(FREERIDETRACK_PICTURE, "freeride0.bmp");
                    }
                    FREERIDETRACK_CITY_NIGHT => {
                        self.menu.set_string(FREERIDETRACK_PICTURE, "freeride2.bmp");
                    }
                    FREERIDETRACK_COUNTRYSIDE_NIGHT => {
                        self.menu.set_string(FREERIDETRACK_PICTURE, "freeride4.bmp");
                    }
                    FREERIDETRACK_CITY_DAYTIME => {
                        self.menu.set_string(FREERIDETRACK_PICTURE, "freeride1.bmp");
                    }
                    FREERIDETRACK_COUNTRYSIDE_DAYTIME => {
                        self.menu.set_string(FREERIDETRACK_PICTURE, "freeride3.bmp");
                    }
                    _ => {}
                }
            }
        }
        0
    }

    /// `GM_FreeRideTrack::OnClick` (`0x5e1ec0`, `g_m_func.cpp:1198`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            FREERIDETRACK_BACK => self.menu.menu_close(u32::MAX),
            FREERIDETRACK_CITY_SMALL => self.menu.menu_close(MAINMENU_FREEITALY),
            FREERIDETRACK_CITY_NIGHT => self.menu.menu_close(MAINMENU_FREERIDENOC),
            FREERIDETRACK_COUNTRYSIDE_NIGHT => self.menu.menu_close(MAINMENU_FREEKRAJINANOC),
            FREERIDETRACK_CITY_DAYTIME => self.menu.menu_close(MAINMENU_FREERIDE),
            FREERIDETRACK_COUNTRYSIDE_DAYTIME => self.menu.menu_close(MAINMENU_FREEKRAJINA),
            _ => {}
        }
        0
    }
}

/// Free Ride start location selection menu (`GM_FreeRideStart`, `"freeridestart"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmFreeRideStart {
    pub menu: MenuState,
    pub track: u32,
}

impl GmFreeRideStart {
    pub fn new(track: u32) -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self { menu, track }
    }

    /// `GM_FreeRideStart::OnBeforeCreate` (`0x5e1da0`, `g_m_func.cpp:1145`).
    pub fn on_before_create(&self) -> &'static str {
        "freeridestart"
    }

    /// `GM_FreeRideStart::OnClick` (`0x5e1f90`, `g_m_func.cpp:1241`).
    pub fn on_click(&mut self, id: u32, env: &mut MenuEnv) -> i32 {
        if id == FREERIDESTART_BACK {
            self.menu.menu_close(u32::MAX);
        } else if ((FREERIDESTART_LOCATIONS + 1)..=(FREERIDESTART_LOCATIONS + 7)).contains(&id) {
            env.load_save.freeride_store_b(id - FREERIDESTART_LOCATIONS);
            self.menu.menu_close_all(u32::MAX, self.track);
        }
        0
    }
}

// ============================================================================
// 4. GM_SimpleMessage & GM_MessageBox (`g_m_func.cpp`, `g_m_func.h`)
// ============================================================================

/// Two-line simple message without buttons (`GM_SimpleMessage`, `"simplemessage"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmSimpleMessage {
    pub menu: MenuState,
    pub text: String,
    pub text2: Option<String>,
}

impl GmSimpleMessage {
    pub fn new(text: impl Into<String>, text2: Option<String>) -> Self {
        Self {
            menu: MenuState::new(),
            text: text.into(),
            text2,
        }
    }

    /// `GM_SimpleMessage::OnBeforeCreate` (`0x5e2010`, `g_m_func.cpp:1270`).
    pub fn on_before_create(&self) -> &'static str {
        "simplemessage"
    }

    /// `GM_SimpleMessage::OnCreate` (`0x5e2090`, `g_m_func.cpp:1286`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        self.menu.set_text(SIMPLEMESSAGE_TEXT, &self.text);
        if let Some(ref t2) = self.text2 {
            self.menu.set_text(SIMPLEMESSAGE_TEXT2, t2);
        }
        let grow = self.menu.component(SIMPLEMESSAGE_TEXT).map(|msg| {
            env.text_size(&msg.text, msg.sy, msg.flags & COMPF_FONT) - msg.sx
        });
        if let Some(grow) = grow {
            if grow > 0.0 {
                if let Some(win) = self.menu.component_mut(SIMPLEMESSAGE_WINDOW) {
                    win.sx += grow;
                    win.x -= grow * 0.5;
                }
                if let Some(msg) = self.menu.component_mut(SIMPLEMESSAGE_TEXT) {
                    msg.sx += grow;
                }
                if let Some(t2) = self.menu.component_mut(SIMPLEMESSAGE_TEXT2) {
                    t2.x += grow * 0.5;
                }
            }
        }
        0
    }
}

/// Message box with OK button (`GM_MessageBox`, `"messagebox"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmMessageBox {
    pub menu: MenuState,
    pub text: String,
    pub title: Option<String>,
}

impl GmMessageBox {
    pub fn from_ids(text_id: u32, title_id: u32, text_db: &TextDatabase) -> Self {
        Self {
            menu: MenuState::new(),
            text: text_db.get_text(text_id).to_owned(),
            title: text_db.get_text_or_none(title_id).map(str::to_owned),
        }
    }

    /// `GM_MessageBox::OnCreate` (`0x5e21f0`, `g_m_func.cpp:1349`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        self.menu.set_text(MESSAGEBOX_TEXT, &self.text);
        if let Some(ref title) = self.title {
            self.menu.set_text(MESSAGEBOX_WINDOW, title);
        }
        let grow = self.menu.component(MESSAGEBOX_TEXT).map(|msg| {
            env.text_size(&msg.text, msg.sy, msg.flags & COMPF_FONT) - msg.sx
        });
        if let Some(grow) = grow {
            if grow > 0.0 {
                if let Some(win) = self.menu.component_mut(MESSAGEBOX_WINDOW) {
                    win.sx += grow;
                    win.x -= grow * 0.5;
                }
                if let Some(msg) = self.menu.component_mut(MESSAGEBOX_TEXT) {
                    msg.sx += grow;
                }
                if let Some(ok) = self.menu.component_mut(MESSAGEBOX_OK) {
                    ok.x += grow * 0.5;
                }
            }
        }
        0
    }

    /// `GM_MessageBox::OnKey` (`0x5e22d0`, `g_m_func.h:359`, folded with `GM_SimpleMessage::OnKey`).
    pub fn on_key(&mut self, key: u8, _shift: u32) -> i32 {
        if key == DIK_ESCAPE || key == DIK_RETURN {
            self.menu.menu_close_all(u32::MAX, u32::MAX);
        }
        0
    }

    /// `GM_MessageBox::OnClick` (`0x5e22f0`, `g_m_func.h:362`, folded with `GM_SimpleMessage::OnClick`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        if id != 0 {
            self.menu.menu_close_all(u32::MAX, u32::MAX);
        }
        0
    }
}

// ============================================================================
// 5. GM_LoadGame (`g_m_func.cpp`)
// ============================================================================

/// Saved games selection menu (`GM_LoadGame`, `"loadgame"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmLoadGame {
    pub menu: MenuState,
    pub total_text: String,
    pub head: SaveGameFileHead,
    pub info: SaveGameInfo,
    pub head_delay: i32,
    pub count: u32,
    pub info_text: String,
}

impl Default for GmLoadGame {
    fn default() -> Self {
        Self::new()
    }
}

impl GmLoadGame {
    pub fn new() -> Self {
        let mut menu = MenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self {
            menu,
            total_text: String::new(),
            head: SaveGameFileHead::default(),
            info: SaveGameInfo::default(),
            head_delay: 0,
            count: 0,
            info_text: String::new(),
        }
    }

    /// `GM_LoadGame::OnCreate` (`0x5e2400`, `g_m_func.cpp:1456`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        let mut id = LOADGAME_ITEM;
        let saves = &env.load_save.savegames;
        let total_fmt = env.text_db.get_text(TEXT_TOTAL_SAVED_GAMES);
        self.total_text = if total_fmt.contains("%d") {
            total_fmt.replacen("%d", &saves.len().to_string(), 1)
        } else {
            format!("Total Saved Games: {}", saves.len())
        };
        self.menu.set_text(LOADGAME_TOTAL, &self.total_text);
        self.count = saves.len() as u32;
        if !saves.is_empty() {
            let mut rev = saves.iter().rev();
            if let Some((first_head, _)) = rev.next() {
                self.menu.set_text_id(id, first_head.mission_name_id);
            }
            for (head, _) in rev {
                self.menu
                    .pridej_component_pod(id, id + 1, LayoutAdjust::none());
                id += 1;
                self.menu.set_text_id(id, head.mission_name_id);
            }
            if let (Some(last), Some(list)) = (
                self.menu.component(id).cloned(),
                self.menu.component(LOADGAME_LIST).cloned(),
            ) {
                let max_scroll = last.rel_y + last.sy - list.sy + 4.0;
                self.menu.set_range_float(LOADGAME_LIST, 0.0, max_scroll);
            }
        } else {
            self.menu.set_hidden(LOADGAME_ITEM, false);
        }
        self.head_delay = 1;
        self.menu.set_string(LOADGAME_PICTURE, "shot999.bmp");
        self.menu.activate_by_id(LOADGAME_ITEM);
        0
    }

    /// `GM_LoadGame::OnTick` (`0x5e2570`, `g_m_func.cpp:1490`).
    pub fn on_tick(&mut self, _time: u32, env: &MenuEnv) -> i32 {
        if self.head_delay != 0 {
            self.head_delay -= 1;
            if self.head_delay == 0 {
                if let Some(active_id) = self.menu.active_id {
                    if (LOADGAME_ITEM..LOADGAME_ITEM_HEAD_END).contains(&active_id) {
                        let save_idx = self
                            .count
                            .wrapping_sub(active_id - LOADGAME_ITEM)
                            .wrapping_sub(1);
                        env.load_save
                            .savegame_load_header(save_idx, &mut self.head, &mut self.info);
                        let shot_idx = env.load_save.get_screenshot_idx(self.info.number);
                        let picture = format!("shot{shot_idx:03}.bmp");
                        self.menu.set_string(LOADGAME_PICTURE, &picture);
                        let day = self.info.date & 0xff;
                        let month = (self.info.date >> 8) & 0xff;
                        let year = self.info.date >> 16;
                        let hour = (self.info.time >> 16) & 0xff;
                        let minute = (self.info.time >> 8) & 0xff;
                        let play_h = self.info.play_time / 1000 / 60 / 60;
                        let play_m = self.info.play_time / 1000 / 60 % 60;
                        let play_s = self.info.play_time / 1000 % 60;
                        let tmpl = env.text_db.get_text(TEXT_SAVED_GAME_INFO);
                        self.info_text = if tmpl.is_empty() {
                            format!(
                                "Health: {}%, Save Time: {}.{}.{}, {:02}:{:02}, Play Time: {}h {}min {}s",
                                self.info.health,
                                day,
                                month,
                                year,
                                hour,
                                minute,
                                play_h,
                                play_m,
                                play_s
                            )
                        } else {
                            format_savegame_info(
                                tmpl,
                                &[
                                    self.info.health.to_string(),
                                    day.to_string(),
                                    month.to_string(),
                                    year.to_string(),
                                    format!("{hour:02}"),
                                    format!("{minute:02}"),
                                    play_h.to_string(),
                                    play_m.to_string(),
                                    play_s.to_string(),
                                ],
                            )
                        };
                        self.menu.set_text(LOADGAME_INFO, &self.info_text);
                    }
                }
            }
        }
        0
    }

    /// `GM_LoadGame::OnKey` (`0x5e26b0`, `g_m_func.cpp:1511`).
    pub fn on_key(&mut self, key: u8, _shift: u32, env: &mut MenuEnv) -> i32 {
        match key {
            DIK_ESCAPE => self.menu.menu_close(u32::MAX),
            DIK_NEXT => {
                if let Some(active_id) = self.menu.active_id {
                    if (LOADGAME_ITEM..LOADGAME_ITEM_END).contains(&active_id) {
                        self.menu.activate_by_id_or_prev(active_id + LOADGAME_PAGE);
                        env.mouse_in_use = false;
                    }
                }
            }
            DIK_PRIOR => {
                if let Some(active_id) = self.menu.active_id {
                    if (LOADGAME_ITEM..LOADGAME_ITEM_END).contains(&active_id) {
                        if active_id > LOADGAME_ITEM + LOADGAME_PAGE {
                            self.menu.activate_by_id(active_id - LOADGAME_PAGE);
                        } else {
                            self.menu.activate_by_id(LOADGAME_ITEM);
                        }
                        env.mouse_in_use = false;
                    }
                }
            }
            _ => {}
        }
        0
    }

    /// `GM_LoadGame::OnMouse` (`0x5e2750`, `g_m_func.cpp:1541`).
    pub fn on_mouse(&mut self, event: MouseEvent, env: &MenuEnv) -> i32 {
        if event.z != 0 {
            if let Some(list) = self.menu.component_mut(LOADGAME_LIST) {
                if list.is_over_client_area(event.x as f32, event.y as f32) {
                    let min = list.float_min;
                    let max = list.float_max;
                    let pos = list.float_value - (event.z as f32) * env.menu_screen_scale_y;
                    list.float_value = if min <= max {
                        pos.clamp(min, max)
                    } else {
                        max
                    };
                }
            }
        }
        0
    }

    /// `GM_LoadGame::OnChange` (`0x5e2810`, `g_m_func.cpp:1566`).
    pub fn on_change(&mut self, active_id: Option<u32>) -> i32 {
        if let Some(id) = active_id {
            if (LOADGAME_ITEM..LOADGAME_ITEM_HEAD_END).contains(&id) {
                self.head_delay = 4;
            }
        }
        0
    }

    /// `GM_LoadGame::OnClick` (`0x5e2840`, `g_m_func.cpp:1575`).
    pub fn on_click(&mut self, id: u32, env: &mut MenuEnv) -> i32 {
        if (LOADGAME_ITEM..LOADGAME_ITEM_END).contains(&id) {
            let save_idx = self.count.wrapping_sub(id - LOADGAME_ITEM).wrapping_sub(1);
            env.load_save.savegame_select(save_idx);
            self.menu.menu_close_all(u32::MAX, MAINMENU_LOAD_GAME);
        }
        0
    }
}

fn format_savegame_info(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let mut chars = template.chars().peekable();
    let mut arg_idx = 0usize;
    while let Some(ch) = chars.next() {
        if ch == '%' {
            if chars.peek() == Some(&'%') {
                chars.next();
                out.push('%');
                continue;
            }
            // Skip optional width/zero-pad digits (e.g. `%02d`)
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            if chars.peek() == Some(&'d') {
                chars.next();
                if let Some(val) = args.get(arg_idx) {
                    out.push_str(val);
                    arg_idx += 1;
                }
            } else {
                out.push('%');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

// ============================================================================
// 6. GM_GameFailed (`g_m_func.cpp`)
// ============================================================================

/// Mission failure menu (`GM_GameFailed`, `"gamefailed"`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmGameFailed {
    pub menu: MenuState,
    pub text_id: u32,
}

impl GmGameFailed {
    pub fn new(text_id: u32) -> Self {
        Self {
            menu: MenuState::new(),
            text_id,
        }
    }

    /// `GM_GameFailed::OnCreate` (`0x5e2880`, `g_m_func.cpp:1588`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        let text = env.text_db.get_text_or_none(self.text_id).unwrap_or("");
        self.menu.set_text(GAMEFAILED_TEXT, text);
        let height = self
            .menu
            .component(GAMEFAILED_TEXT)
            .map_or(0.0, |c| c.float_value);
        if let Some(retry) = self.menu.component_mut(GAMEFAILED_RETRY) {
            retry.rel_y += height;
        }
        if let Some(exit) = self.menu.component_mut(GAMEFAILED_EXIT) {
            exit.rel_y += height;
        }
        if let Some(win) = self.menu.component_mut(GAMEFAILED_WINDOW) {
            win.sy += height;
            win.y -= height * 0.5;
        }
        if env.load_save.freeride_get_state() != 0 {
            self.menu.set_disabled(GAMEFAILED_RETRY, false);
            self.menu.activate_by_id(GAMEFAILED_EXIT);
        }
        0
    }
}

// ============================================================================
// 7. GM_Inventory (`g_m_func.cpp`)
// ============================================================================

/// Player inventory menu (`GM_Inventory`, `"inventory"` / `"inventorycar"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmInventory {
    pub menu: MenuState,
}

impl GmInventory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Helper matching `GM_Inventory::SetItem` (`0x5e2990`, `g_m_func.cpp:1666`).
    pub fn set_item(&mut self, id: u32, _slot_num: u32, item: &GameItem, env: &MenuEnv) {
        let text = if item.id != GAMEITEM_NONE && usize::from(item.id) < env.item_table.len() {
            let name = env
                .text_db
                .get_text(u32::from(item.id) + TEXT_ITEM_NAMES);
            self.menu.set_disabled(id, true);
            if is_no_merge(item, &env.item_table) || is_not_weapon(item, &env.item_table) {
                name.to_owned()
            } else {
                format!("{name} ({}/{})", item.ammo_loaded, item.ammo_spare)
            }
        } else {
            self.menu.set_disabled(id, false);
            env.text_db.get_text(TEXT_EMPTY).to_owned()
        };
        self.menu.set_text(id, &text);
    }

    /// `GM_Inventory::OnBeforeCreate` (`0x5e2ac0`, `g_m_func.cpp:1692`).
    pub fn on_before_create(&self, inventory: &Inventory) -> &'static str {
        if inventory.in_car != 0 {
            "inventorycar"
        } else {
            "inventory"
        }
    }

    /// `GM_Inventory::OnCreate` (`0x5e2ae0`, `g_m_func.cpp:1705`).
    pub fn on_create(&mut self, inventory: &Inventory, env: &MenuEnv) -> i32 {
        self.menu.flags |= MENUF_INVENTORY_CLOSES;
        self.set_item(INVENTORYMENU_HAND, 1, &inventory.right_hand, env);
        for i in 0..INVENTORY_POCKETS {
            self.set_item(
                INVENTORYMENU_POCKET + i as u32,
                i as u32 + 3,
                &inventory.pockets[i],
                env,
            );
        }
        self.set_item(INVENTORYMENU_COAT, 8, &inventory.big_weapon, env);
        self.set_item(INVENTORYMENU_CAR, 9, &inventory.car_item, env);
        let num_items = inventory.num_items.min(INVENTORY_ITEMS);
        if num_items > 0 {
            let mut id = INVENTORYMENU_ITEM;
            let first = &inventory.items[0];
            self.menu.set_text(
                id,
                env.text_db.get_text(u32::from(first.id) + TEXT_ITEM_NAMES),
            );
            let enabled = get_item_flags(first, ITEMF_NOT_IN_HAND, &env.item_table) == 0;
            self.menu.set_disabled(id, enabled);
            for j in 1..num_items {
                self.menu.pridej_component_pod(
                    id,
                    id + 1,
                    LayoutAdjust::new(INVENTORYMENU_WINDOW, INVENTORYMENU_HELP, 0, 0),
                );
                id += 1;
                let item = &inventory.items[j];
                self.menu.set_text(
                    id,
                    env.text_db.get_text(u32::from(item.id) + TEXT_ITEM_NAMES),
                );
                let item_enabled = get_item_flags(item, ITEMF_NOT_IN_HAND, &env.item_table) == 0;
                self.menu.set_disabled(id, item_enabled);
            }
        } else {
            self.menu.set_disabled(INVENTORYMENU_ITEM, false);
        }
        self.menu.activate_by_id_or_next(INVENTORYMENU_WINDOW);
        0
    }

    /// `GM_Inventory::OnCloseChild` (`0x5e2cc0`, `g_m_func.cpp:1742`).
    pub fn on_close_child(
        &mut self,
        _id: u32,
        code: u32,
        inventory: &mut Inventory,
        env: &MenuEnv,
    ) -> i32 {
        if code >= GAMEITEM_FIRST {
            let def = env.item_table.get(code as usize).copied().unwrap_or_default();
            let item = GameItem {
                id: code as u16,
                clip_out: 0,
                ammo_loaded: def.ammo_max as i32,
                ammo_spare: def.spare_max.wrapping_sub(def.ammo_max) as i32,
            };
            inventory.insert(&item, false, &env.item_table);
            self.menu.menu_close(u32::MAX);
        }
        0
    }

    /// `GM_Inventory::OnKey` (`0x5e2d30`, `g_m_func.cpp:1760`).
    pub fn on_key(
        &mut self,
        key: u8,
        _shift: u32,
        inventory: &mut Inventory,
        dropped: &mut Vec<GameItem>,
    ) -> i32 {
        match key {
            DIK_A | DIK_S => {
                if let Some(active_id) = self.menu.active_id {
                    if (INVENTORYMENU_HAND..INVENTORYMENU_ITEMS_END).contains(&active_id) {
                        self.on_click(active_id, inventory, dropped);
                    }
                }
            }
            DIK_BACK | DIK_X => {
                if let Some(active_id) = self.menu.active_id {
                    if (INVENTORYMENU_HAND..INVENTORYMENU_PLACES_END).contains(&active_id) {
                        let offset = active_id - INVENTORYMENU_HAND;
                        if offset == 0 {
                            inventory.remove_slot(InventorySlot::Hand, dropped);
                            self.menu.menu_close_all(u32::MAX, u32::MAX);
                        } else if offset == INVENTORYMENU_COAT - INVENTORYMENU_HAND {
                            inventory.remove_slot(InventorySlot::Coat, dropped);
                            self.menu.menu_close_all(u32::MAX, u32::MAX);
                        } else {
                            let pocket = active_id.wrapping_sub(INVENTORYMENU_POCKET) as usize;
                            inventory.remove_slot(InventorySlot::Pocket(pocket), dropped);
                            self.menu.menu_close_all(u32::MAX, u32::MAX);
                        }
                    }
                    if (INVENTORYMENU_ITEM..INVENTORYMENU_ITEMS_END).contains(&active_id) {
                        let idx = (active_id - INVENTORYMENU_ITEM) as usize;
                        inventory.remove_slot(InventorySlot::Item(idx), dropped);
                        self.menu.menu_close_all(u32::MAX, u32::MAX);
                    }
                }
            }
            DIK_ESCAPE | DIK_I => {
                self.menu.menu_close_all(u32::MAX, u32::MAX);
            }
            _ => {}
        }
        0
    }

    /// `GM_Inventory::OnClick` (`0x5e2e70`, `g_m_func.cpp:1807`).
    pub fn on_click(
        &mut self,
        id: u32,
        inventory: &mut Inventory,
        dropped: &mut Vec<GameItem>,
    ) -> i32 {
        if (id & INVENTORYMENU_ITEMS_MASK) != 0 {
            if (INVENTORYMENU_HAND..INVENTORYMENU_PLACES_END).contains(&id) {
                let offset = id - INVENTORYMENU_HAND;
                if offset == 0 {
                    inventory.select(0, INVENTORY_HAND, dropped);
                } else if offset == INVENTORYMENU_COAT - INVENTORYMENU_HAND {
                    inventory.select(0, INVENTORY_BIG_WEAPON, dropped);
                } else if offset == INVENTORYMENU_CAR - INVENTORYMENU_HAND {
                    inventory.select(0, INVENTORY_CAR, dropped);
                } else {
                    inventory.select(id.wrapping_sub(INVENTORYMENU_POCKET), INVENTORY_POCKET, dropped);
                }
                self.menu.menu_close_all(u32::MAX, u32::MAX);
            }
            if (INVENTORYMENU_ITEM..INVENTORYMENU_ITEMS_END).contains(&id) {
                inventory.select(id - INVENTORYMENU_ITEM, INVENTORY_ITEM, dropped);
                self.menu.menu_close_all(u32::MAX, u32::MAX);
            }
        }
        0
    }
}

// ============================================================================
// 8. GM_ItemPickUp (`g_m_func.h`, `g_m_func.cpp`)
// ============================================================================

/// Origin of an entry listed in `GM_ItemPickUp::menu_items`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupSource {
    WorldItem(usize),
    EnemyInventory { inv_idx: usize, slot: InventorySlot },
}

/// Entry in `GM_ItemPickUp::menu_items`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupEntry {
    pub source: PickupSource,
    pub item: GameItem,
}

/// Mutable state passed to `GM_ItemPickUp` operations.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PickupContext {
    pub player_inventory: Inventory,
    pub enemy_inventories: Vec<Inventory>,
    pub items: Vec<GameItem>,
    pub dropped: Vec<GameItem>,
    pub picked: Vec<GameItem>,
}

/// Item pick-up menu (`GM_ItemPickUp`, `"itempickup"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmItemPickUp {
    pub menu: MenuState,
    pub menu_items: Vec<PickupEntry>,
}

impl GmItemPickUp {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_ItemPickUp::OnBeforeCreate` (`0x594f90`, `g_m_func.h:234`).
    pub fn on_before_create(&self) -> &'static str {
        "itempickup"
    }

    /// Helper matching `GM_ItemPickUp::PickUp` (`0x5e3560`, `g_m_func.cpp:2022`).
    pub fn pick_up(&self, idx: usize, drop: bool, ctx: &mut PickupContext) {
        let Some(entry) = self.menu_items.get(idx).copied() else {
            return;
        };
        match entry.source {
            PickupSource::WorldItem(item_idx) => {
                if let Some(&world_item) = ctx.items.get(item_idx) {
                    ctx.picked.push(world_item);
                    if drop {
                        ctx.dropped.push(world_item);
                    }
                }
            }
            PickupSource::EnemyInventory { inv_idx, slot } => {
                if let Some(inv) = ctx.enemy_inventories.get_mut(inv_idx) {
                    inv.clear_slot(slot);
                }
            }
        }
    }

    /// `GM_ItemPickUp::OnCreate` (`0x5e2f20`, `g_m_func.cpp:1845`).
    pub fn on_create(&mut self, ctx: &mut PickupContext, env: &mut MenuEnv) -> i32 {
        self.menu_items.clear();
        for (idx, &item) in ctx.items.iter().enumerate() {
            self.menu_items.push(PickupEntry {
                source: PickupSource::WorldItem(idx),
                item,
            });
        }
        for (inv_idx, inv) in ctx.enemy_inventories.iter().enumerate() {
            for (slot, item) in inv.enemy_to_list() {
                self.menu_items.push(PickupEntry {
                    source: PickupSource::EnemyInventory { inv_idx, slot },
                    item,
                });
            }
        }
        if self.menu_items.len() == 1 && (env.cheats & GAMEF_NO_AUTO_PICKUP) == 0 {
            let first = self.menu_items[0].item;
            if first.id == PICKUP_TEXT {
                self.menu.menu_close_all(u32::MAX, PICKUP_ITEM_FIRST);
            } else {
                let inserted = ctx.player_inventory.insert_new(
                    &first,
                    &mut ctx.dropped,
                    &env.item_table,
                );
                env.console_add_text_by_id(TEXT_ITEM_COLLECTED + u32::from(first.id), 0xff_ffff);
                self.pick_up(0, !inserted, ctx);
                self.menu.menu_close_all(u32::MAX, PICKUP_TAKE);
            }
        }
        if !self.menu_items.is_empty() {
            let mut id = ITEMPICKUP_LIST;
            let first = self.menu_items[0].item;
            let first_label = if first.id == PICKUP_TEXT {
                env.text_db.get_text(first.ammo_loaded as u32)
            } else {
                env.text_db.get_text(TEXT_ITEM_NAMES + u32::from(first.id))
            };
            self.menu.set_text(ITEMPICKUP_LIST, &format!("1. {first_label}"));
            let mut count = 1usize;
            for entry in &self.menu_items[1..] {
                self.menu.pridej_component_pod(
                    id,
                    id + 1,
                    LayoutAdjust::new(ITEMPICKUP_WINDOW, 0, 0, 0),
                );
                id += 1;
                let item = entry.item;
                let label = if item.id == PICKUP_TEXT {
                    env.text_db.get_text(item.ammo_loaded as u32)
                } else {
                    env.text_db.get_text(TEXT_ITEM_NAMES + u32::from(item.id))
                };
                let text = if count < ITEMPICKUP_KEYS {
                    format!("{}. {label}", (count + 1) % 10)
                } else {
                    format!("  {label}")
                };
                self.menu.set_text(id, &text);
                count += 1;
                if count > ITEMPICKUP_MAX_ITEMS - 1 {
                    break;
                }
            }
            self.menu.pridej_component_pod(
                id,
                ITEMPICKUP_EXIT,
                LayoutAdjust::new(ITEMPICKUP_WINDOW, 0, 0, 0),
            );
            let exit_label = env.text_db.get_text(TEXT_EXIT);
            self.menu
                .set_text(ITEMPICKUP_EXIT, &format!("0. {exit_label}"));
        } else {
            self.menu.set_disabled(ITEMPICKUP_LIST, false);
            self.menu.menu_close_all(u32::MAX, PICKUP_EXIT);
        }
        self.menu.util_center_v(ITEMPICKUP_WINDOW);
        0
    }

    /// `GM_ItemPickUp::OnKey` (`0x5e32c0`, `g_m_func.cpp:1933`).
    pub fn on_key(&mut self, key: u8, _shift: u32) -> i32 {
        match key {
            DIK_1..=DIK_9 => {
                let offset = u32::from(key - DIK_1);
                if self.menu.component(ITEMPICKUP_LIST + offset).is_some() {
                    self.menu
                        .menu_close_all(u32::MAX, PICKUP_ITEM_FIRST + offset);
                }
            }
            DIK_ESCAPE | DIK_0 => {
                self.menu.menu_close_all(u32::MAX, PICKUP_EXIT);
            }
            _ => {}
        }
        0
    }

    /// `GM_ItemPickUp::OnClick` (`0x5e3480`, `g_m_func.cpp:1985`).
    pub fn on_click(&mut self, id: u32, ctx: &mut PickupContext, env: &mut MenuEnv) -> i32 {
        if id == ITEMPICKUP_EXIT {
            self.menu.menu_close_all(u32::MAX, PICKUP_EXIT);
            return 1;
        }
        if (ITEMPICKUP_LIST..ITEMPICKUP_LIST_END).contains(&id) {
            let idx = (id - ITEMPICKUP_LIST) as usize;
            if let Some(entry) = self.menu_items.get(idx).copied() {
                if entry.item.id == PICKUP_TEXT {
                    self.menu
                        .menu_close_all(u32::MAX, id - ITEMPICKUP_LIST + PICKUP_ITEM_FIRST);
                } else {
                    let inserted = ctx.player_inventory.insert_new(
                        &entry.item,
                        &mut ctx.dropped,
                        &env.item_table,
                    );
                    env.console_add_text_by_id(
                        TEXT_ITEM_COLLECTED + u32::from(entry.item.id),
                        0xff_ffff,
                    );
                    self.pick_up(idx, !inserted, ctx);
                    self.menu.menu_close_all(u32::MAX, PICKUP_TAKE);
                }
            }
        }
        0
    }
}

// ============================================================================
// 9. GM_GunShop (`g_m_func.cpp`)
// ============================================================================

/// Gun shop weapon selection / drop menu (`GM_GunShop`, `"gunshop"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGunShop {
    pub menu: MenuState,
    pub weapons: Vec<u32>,
}

impl GmGunShop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Helper matching `GM_GunShop::SetItem` (`0x5e38e0`, `g_m_func.cpp:2125`).
    pub fn set_item(&mut self, id: u32, _slot_num: u32, item: &GameItem, env: &MenuEnv) {
        let item_id = u32::from(item.id);
        let text = if item_id != 0 && (item_id as usize) < env.item_table.len() {
            let name = env.text_db.get_text(item_id + TEXT_ITEM_NAMES);
            self.menu.set_disabled(id, true);
            if get_item_flags(item, ITEMF_NO_MERGE, &env.item_table) != 0 {
                format!(" {name}")
            } else {
                format!(" {name} ({}/{})", item.ammo_loaded, item.ammo_spare)
            }
        } else {
            self.menu.set_disabled(id, false);
            format!(" {}", env.text_db.get_text(TEXT_EMPTY))
        };
        self.menu.set_text(id, &text);
    }

    /// Helper matching `GM_GunShop::RefreshInventory` (`0x5e39c0`, `g_m_func.cpp:2148`).
    pub fn refresh_inventory(&mut self, inventory: &Inventory, env: &MenuEnv) {
        self.set_item(GUNSHOP_HAND, 1, &inventory.right_hand, env);
        for i in 0..INVENTORY_POCKETS {
            self.set_item(
                GUNSHOP_POCKET + i as u32,
                i as u32 + 2,
                &inventory.pockets[i],
                env,
            );
        }
        self.set_item(GUNSHOP_COAT, 8, &inventory.big_weapon, env);
        for i in 0..INVENTORY_ITEMS {
            self.menu.set_text_id(GUNSHOP_ITEM + i as u32, TEXT_EMPTY);
            self.menu.set_disabled(GUNSHOP_ITEM + i as u32, false);
        }
        let num_items = inventory.num_items.min(INVENTORY_ITEMS);
        for j in 0..num_items {
            self.menu.set_text_id(
                GUNSHOP_ITEM + j as u32,
                u32::from(inventory.items[j].id) + TEXT_ITEM_NAMES,
            );
            self.menu.set_disabled(GUNSHOP_ITEM + j as u32, true);
        }
    }

    /// `GM_GunShop::OnClick` (`0x5e3700`, `g_m_func.cpp:2071`).
    pub fn on_click(&mut self, id: u32, inventory: &mut Inventory, env: &MenuEnv) -> i32 {
        match id {
            0 => {}
            GUNSHOP_EXIT => self.menu.menu_close_all(u32::MAX, u32::MAX),
            _ => {
                if (GUNSHOP_HAND..GUNSHOP_PLACES_END).contains(&id) {
                    let offset = id - GUNSHOP_HAND;
                    if offset == 0 {
                        inventory.remove_by_idx(0, INVENTORY_HAND);
                    } else if offset == GUNSHOP_COAT - GUNSHOP_HAND {
                        inventory.remove_by_idx(0, INVENTORY_BIG_WEAPON);
                    } else {
                        inventory.remove_by_idx(id.wrapping_sub(GUNSHOP_POCKET), INVENTORY_POCKET);
                    }
                }
                if (GUNSHOP_ITEM..GUNSHOP_ITEMS_END).contains(&id) {
                    inventory.remove_by_idx(id - GUNSHOP_ITEM, INVENTORY_ITEM);
                }
                if (GUNSHOP_WEAPON..GUNSHOP_EXIT).contains(&id) {
                    let slot = (id - GUNSHOP_WEAPON) as usize;
                    let weapon_id = self.weapons.get(slot).copied().unwrap_or(0);
                    let def = env
                        .item_table
                        .get(weapon_id as usize)
                        .copied()
                        .unwrap_or_default();
                    let item = GameItem {
                        id: weapon_id as u16,
                        clip_out: 0,
                        ammo_loaded: def.ammo_max as i32,
                        ammo_spare: def.spare_max as i32,
                    };
                    if !inventory.insert(&item, false, &env.item_table) {
                        if inventory.is_in(weapon_id, false) {
                            let msg = env.text_db.get_text(TEXT_ALREADY_HAVE_WEAPON).to_owned();
                            self.menu.menu_open(
                                OpenedMenu::SimpleMessage {
                                    text: String::new(),
                                    text2: Some(msg),
                                },
                                id,
                            );
                        } else {
                            self.menu.menu_open(
                                OpenedMenu::SimpleMessageById {
                                    text_id: TEXT_NOT_ENOUGH_ROOM,
                                    text2_id: TEXT_MUST_DROP_ITEM,
                                },
                                id,
                            );
                        }
                    }
                }
                self.refresh_inventory(inventory, env);
            }
        }
        0
    }
}

// ============================================================================
// 10. GM_LoadProgress (`g_m_func.cpp`)
// ============================================================================

/// Loading screen (`GM_LoadProgress`, `"loadprogress"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmLoadProgress {
    pub menu: MenuState,
}

impl GmLoadProgress {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_LoadProgress::OnKey` (`0x5e3cd0`, `g_m_func.cpp:2248`).
    pub fn on_key(&mut self, key: u8, _shift: u32) -> i32 {
        if key == DIK_ESCAPE {
            self.menu.menu_close_all(u32::MAX, LOADPROGRESS_RESULT_ABORT);
        }
        0
    }
}

// ============================================================================
// 11. GM_GarageEndOfMission, GM_GarageManager & GM_GarageSummary (`g_m_func.cpp`)
// ============================================================================

/// Garage overflow menu at mission end (`GM_GarageEndOfMission`, `"garageendofmission"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGarageEndOfMission {
    pub menu: MenuState,
}

impl GmGarageEndOfMission {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_GarageEndOfMission::OnCreate` (`0x5e3da0`, `g_m_func.cpp:2286`).
    pub fn on_create(
        &mut self,
        items: Option<&[GarageItem]>,
        discard: &[u32],
        mission_cars: Option<&[u32]>,
        env: &mut MenuEnv,
    ) -> i32 {
        let Some(items) = items else {
            return 0;
        };
        env.car_db.load_details();
        let count = items.len().saturating_sub(discard.len());
        for id in GARAGEENDOFMISSION_ITEM
            ..GARAGEENDOFMISSION_ITEM + count.saturating_sub(1) as u32
        {
            self.menu.pridej_component_pod(
                id,
                id + 1,
                LayoutAdjust::new(GARAGEENDOFMISSION_WINDOW, 0, 0, 0),
            );
        }
        let mut shown = 0u32;
        for (j, item) in items.iter().enumerate() {
            let j_u32 = j as u32;
            if discard.contains(&j_u32) {
                continue;
            }
            self.menu
                .rename_component(GARAGEENDOFMISSION_ITEM + shown, GARAGEENDOFMISSION_CAR + j_u32);
            let mut car = item.car;
            if car == 0 {
                if let Some(actor_id) = item.actor_id {
                    let model = env.car_db.get_actor_model(actor_id).to_owned();
                    car = env.car_db.get_idx_by_model(&model);
                }
            }
            let second_id = env.car_db.get_car_second_name(car, 0);
            let text = format!(
                "{} {}",
                env.car_db.get_car_name(car),
                env.text_db.get_text(second_id)
            );
            self.menu.set_text(GARAGEENDOFMISSION_CAR + j_u32, &text);
            self.menu.set_disabled(GARAGEENDOFMISSION_CAR + j_u32, true);
            shown += 1;
            if let (Some(cars), Some(actor_id)) = (mission_cars, item.actor_id) {
                if cars.contains(&actor_id) {
                    self.menu
                        .set_disabled(GARAGEENDOFMISSION_CAR + j_u32, false);
                }
            }
        }
        self.menu.util_center_v(GARAGEENDOFMISSION_WINDOW);
        env.car_db.unload_details();
        0
    }

    /// `GM_GarageEndOfMission::OnKey` (`0x5e3fd0`, `g_m_func.cpp:2339`, folded empty handler).
    pub fn on_key(&mut self, _key: u8, _shift: u32) -> i32 {
        0
    }

    /// `GM_GarageEndOfMission::OnClick` (`0x5e3fe0`, `g_m_func.cpp:2346`).
    pub fn on_click(&mut self, id: u32, discard: &mut Vec<u32>) -> i32 {
        if (GARAGEENDOFMISSION_CAR..GARAGEENDOFMISSION_CAR_END).contains(&id) {
            discard.push(id - GARAGEENDOFMISSION_CAR);
            self.menu.menu_close_all(u32::MAX, GARAGEENDOFMISSION_DONE);
        }
        0
    }
}

/// Garage car manager menu (`GM_GarageManager`, `"garagemanager"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGarageManager {
    pub menu: MenuState,
    pub cant_get_out: Option<u32>,
}

impl GmGarageManager {
    pub fn new(cant_get_out: Option<u32>) -> Self {
        Self {
            menu: MenuState::new(),
            cant_get_out,
        }
    }

    /// `GM_GarageManager::OnCreate` (`0x5e41b0`, `g_m_func.cpp:2361`).
    pub fn on_create(
        &mut self,
        items: Option<&[GarageItem]>,
        destroy: &[u32],
        last_active: Option<u32>,
        env: &mut MenuEnv,
    ) -> i32 {
        let Some(items) = items else {
            return 0;
        };
        env.car_db.load_details();
        if !items.is_empty() {
            for i in 1..items.len() {
                let id = GARAGEMANAGER_CAR + i as u32;
                self.menu.pridej_component_pod(
                    id - 1,
                    id,
                    LayoutAdjust::new(GARAGEMANAGER_WINDOW, GARAGEMANAGER_CLOSE, 0, 0),
                );
            }
        } else {
            let no_car = env.text_db.get_text(TEXT_GARAGE_NO_CAR);
            self.menu.set_text(GARAGEMANAGER_CAR, no_car);
            self.menu.set_disabled(GARAGEMANAGER_CAR, false);
        }
        for (i, item) in items.iter().enumerate() {
            let i_u32 = i as u32;
            let mut text = String::new();
            if destroy.contains(&i_u32) {
                text.push_str(env.text_db.get_text(TEXT_GARAGE_DESTROY));
            }
            let mut car = item.car;
            if car == 0 {
                if let Some(actor_id) = item.actor_id {
                    car = env.car_db.get_id_by_actor(actor_id);
                }
            }
            let _ = env.car_db.get_car_params(car);
            text.push_str(env.car_db.get_car_name(car));
            text.push(' ');
            let second_id = env.car_db.get_car_second_name(car, 0);
            text.push_str(env.text_db.get_text(second_id));
            self.menu.set_text(GARAGEMANAGER_CAR + i_u32, &text);
            if item.actor_id == self.cant_get_out {
                self.menu.set_disabled(GARAGEMANAGER_CAR + i_u32, false);
            }
        }
        env.car_db.unload_details();
        self.menu.util_center_v(GARAGEMANAGER_WINDOW);
        self.menu.activate_by_id(GARAGEMANAGER_CLOSE);
        if let Some(act) = last_active {
            if act != 0 && self.menu.get_disabled(act) {
                self.menu.activate_by_id(act);
            }
        }
        0
    }

    /// `GM_GarageManager::OnKey` (`0x5e4450`, `g_m_func.cpp:2415`).
    pub fn on_key(&mut self, key: u8, _shift: u32) -> i32 {
        if key == DIK_ESCAPE {
            self.menu.menu_close_all(u32::MAX, GARAGEMANAGER_DONE);
        }
        0
    }

    /// `GM_GarageManager::OnClick` (`0x5e4470`, `g_m_func.cpp:2429`).
    pub fn on_click(
        &mut self,
        id: u32,
        destroy: &mut Vec<u32>,
        last_active: Option<&mut u32>,
    ) -> i32 {
        match id {
            0 => {}
            GARAGEMANAGER_CLOSE => self.menu.menu_close_all(u32::MAX, GARAGEMANAGER_DONE),
            _ => {
                if (GARAGEMANAGER_CAR..GARAGEMANAGER_CAR_END).contains(&id) {
                    let target = id - GARAGEMANAGER_CAR;
                    if let Some(pos) = destroy.iter().position(|&d| d == target) {
                        destroy.remove(pos);
                    } else {
                        destroy.push(target);
                    }
                    if let Some(act) = last_active {
                        *act = id;
                    }
                    self.menu.menu_close_all(u32::MAX, GARAGEMANAGER_AGAIN);
                }
            }
        }
        0
    }
}

/// Garage mission summary menu (`GM_GarageSummary`, `"garagesummary"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmGarageSummary {
    pub menu: MenuState,
}

impl GmGarageSummary {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_GarageSummary::OnCreate` (`0x5e4690`, `g_m_func.cpp:2463`).
    pub fn on_create(
        &mut self,
        added: Option<&[u32]>,
        removed: Option<&[u32]>,
        env: &mut MenuEnv,
    ) -> i32 {
        let (Some(added), Some(removed)) = (added, removed) else {
            return 0;
        };
        env.car_db.load_details();
        if !added.is_empty() {
            let mut id = GARAGESUMMARY_ADDED;
            self.menu
                .set_text(id, env.text_db.get_text(TEXT_GARAGE_ADDED));
            for (i, &car) in added.iter().enumerate() {
                self.menu.pridej_component_pod(
                    id,
                    GARAGESUMMARY_ADDED + 1 + i as u32,
                    LayoutAdjust::new(
                        GARAGESUMMARY_WINDOW,
                        GARAGESUMMARY_REMOVED,
                        GARAGESUMMARY_UNKNOWN_3,
                        GARAGESUMMARY_CLOSE,
                    ),
                );
                id += 1;
                let second_id = env.car_db.get_car_second_name(car, 0);
                let text = format!(
                    "{} {}",
                    env.car_db.get_car_name(car),
                    env.text_db.get_text(second_id)
                );
                self.menu.set_text(id, &text);
            }
        }
        if !removed.is_empty() {
            let mut id = GARAGESUMMARY_REMOVED;
            self.menu
                .set_text(id, env.text_db.get_text(TEXT_GARAGE_REMOVED));
            for (i, &car) in removed.iter().enumerate() {
                self.menu.pridej_component_pod(
                    id,
                    GARAGESUMMARY_REMOVED + 1 + i as u32,
                    LayoutAdjust::new(GARAGESUMMARY_WINDOW, GARAGESUMMARY_CLOSE, 0, 0),
                );
                id += 1;
                let second_id = env.car_db.get_car_second_name(car, 0);
                let text = format!(
                    "{} {}",
                    env.car_db.get_car_name(car),
                    env.text_db.get_text(second_id)
                );
                self.menu.set_text(id, &text);
            }
        }
        let sy = self
            .menu
            .component(GARAGESUMMARY_WINDOW)
            .map_or(0.0, |c| c.sy);
        if let Some(comp) = self.menu.component_mut(GARAGESUMMARY_UNKNOWN_2) {
            comp.sy = sy;
        }
        env.car_db.unload_details();
        0
    }

    /// `GM_GarageSummary::OnKey` (`0x5e48b0`, `g_m_func.cpp:2510`).
    pub fn on_key(&mut self, _key: u8, _shift: u32) -> i32 {
        self.menu.menu_close(u32::MAX);
        0
    }
}

// ============================================================================
// 12. GM_ProfileSelect, GM_ProfileCreate & GM_ProfileDelete (`g_m_start.h/.cpp`)
// ============================================================================

/// Player profile selection menu (`GM_ProfileSelect`, `"profileselect"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmProfileSelect {
    pub menu: MenuState,
    pub dialog: i32,
    pub new_name: String,
}

impl GmProfileSelect {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_ProfileSelect::OnBeforeCreate` (`0x605010`, `g_m_start.h:70`).
    pub fn on_before_create(&self) -> &'static str {
        "profileselect"
    }

    /// `GM_ProfileSelect::OnCreate` (`0x5e84c0`, `g_m_start.cpp:16`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        let profiles = &env.load_save.profiles;
        let mut height = 0.0f32;
        self.new_name = truncate_name(env.text_db.get_text(TEXT_DEFAULT), PROFILESELECT_NAME_SIZE);
        if !profiles.is_empty() {
            let mut id = PROFILESELECT_PROFILE;
            self.menu.set_text(id, &profiles[0].name);
            for prof in &profiles[1..] {
                self.menu.pridej_component_pod(
                    id,
                    id + 1,
                    LayoutAdjust::new(
                        PROFILESELECT_LIST,
                        PROFILESELECT_CREATE,
                        PROFILESELECT_DELETE,
                        PROFILESELECT_QUIT_GAME,
                    ),
                );
                id += 1;
                if let Some(comp) = self.menu.component(id) {
                    height += comp.sy;
                }
                self.menu.set_text(id, &prof.name);
            }
            if let Some(window) = self.menu.component_mut(PROFILESELECT_WINDOW) {
                window.sy += height;
                window.rel_y -= height * 0.5;
            }
            if profiles.len() <= 1 {
                self.menu.set_disabled(PROFILESELECT_DELETE, false);
            }
            if profiles.len() >= PROFILESELECT_MAX_PROFILES {
                self.menu.set_disabled(PROFILESELECT_CREATE, false);
            }
        } else {
            self.menu.set_disabled(PROFILESELECT_PROFILE, false);
            self.menu.set_disabled(PROFILESELECT_DELETE, false);
        }
        self.dialog = if !profiles.is_empty() {
            PROFILEDIALOG_NONE
        } else {
            PROFILEDIALOG_CREATE
        };
        self.menu.set_camera_target_id(MENUCAM_START);
        0
    }

    /// `GM_ProfileSelect::OnCloseChild` (`0x5e86a0`, `g_m_start.cpp:65`).
    pub fn on_close_child(&mut self, id: u32, code: u32, env: &mut MenuEnv) -> i32 {
        if id == PROFILESELECT_CREATE {
            if code == 0 {
                self.dialog = if !env.load_save.profiles.is_empty() {
                    PROFILEDIALOG_NONE
                } else {
                    PROFILEDIALOG_CREATE
                };
            } else if env.load_save.profile_create(&self.new_name) {
                self.dialog = PROFILEDIALOG_NONE;
            } else {
                self.dialog = PROFILEDIALOG_EXISTS;
            }
        }
        self.menu.menu_exchange();
        self.menu
            .set_disabled(PROFILESELECT_DELETE, env.load_save.profiles.len() > 1);
        0
    }

    /// `GM_ProfileSelect::OnClick` (`0x5e88d0`, `g_m_start.cpp:111`).
    pub fn on_click(&mut self, id: u32, env: &mut MenuEnv) -> i32 {
        match id {
            PROFILESELECT_CREATE => {
                self.menu.menu_open(
                    OpenedMenu::ProfileCreate {
                        initial_name: self.new_name.clone(),
                    },
                    PROFILESELECT_CREATE,
                );
            }
            PROFILESELECT_DELETE => {
                if env.load_save.profiles.len() > 1 {
                    self.menu
                        .menu_open(OpenedMenu::ProfileDelete, PROFILESELECT_DELETE);
                }
            }
            PROFILESELECT_QUIT_GAME => {
                self.menu.menu_close_all(u32::MAX, PROFILESELECT_QUIT);
            }
            _ => {
                if (PROFILESELECT_PROFILE..PROFILESELECT_PROFILE_END).contains(&id) {
                    let idx = (id - PROFILESELECT_PROFILE) as usize;
                    if idx < env.load_save.profiles.len() {
                        env.load_save.profile_select(idx as u32);
                    }
                    self.menu.menu_close_all(u32::MAX, PROFILESELECT_CHOSEN);
                }
            }
        }
        0
    }
}

/// New profile name dialog (`GM_ProfileCreate`, `"profilecreate"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmProfileCreate {
    pub menu: MenuState,
    pub name: String,
}

impl GmProfileCreate {
    pub fn new(initial_name: impl Into<String>) -> Self {
        Self {
            menu: MenuState::new(),
            name: initial_name.into(),
        }
    }

    /// `GM_ProfileCreate::OnBeforeCreate` (`0x5e88b0`, `g_m_start.h:104`).
    pub fn on_before_create(&self) -> &'static str {
        "profilecreate"
    }

    /// `GM_ProfileCreate::OnCreate` (`0x5e8a40`, `g_m_start.cpp:139`).
    pub fn on_create(&mut self, env: &mut MenuEnv) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        self.menu
            .set_dword(PROFILECREATE_NAME, PROFILECREATE_NAME_LENGTH);
        self.menu.set_text(PROFILECREATE_NAME, &self.name);
        env.keyboard_init(KBINIT_WINMESSAGES);
        0
    }

    /// `GM_ProfileCreate::OnClose` (`0x5e8a80`, `g_m_start.cpp:150`).
    pub fn on_close(&mut self, env: &mut MenuEnv) -> i32 {
        env.keyboard_init(KBINIT_EXCLUSIVE);
        0
    }

    /// `GM_ProfileCreate::OnClick` (`0x5e8aa0`, `g_m_start.cpp:159`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        match id {
            PROFILECREATE_OK => {
                let entered = self.menu.get_text(PROFILECREATE_NAME);
                self.name = truncate_name(entered, PROFILESELECT_NAME_SIZE);
                if self.menu.open_id == 0 {
                    self.menu
                        .menu_close_all(PROFILECREATE_CODE_OK, PROFILECREATE_CREATED);
                } else {
                    self.menu.menu_close(PROFILECREATE_CODE_OK);
                }
            }
            PROFILECREATE_CANCEL => {
                if self.menu.open_id == 0 {
                    self.menu
                        .menu_close_all(PROFILECREATE_CODE_CANCEL, PROFILECREATE_CANCELLED);
                } else {
                    self.menu.menu_close(PROFILECREATE_CODE_CANCEL);
                }
            }
            _ => {}
        }
        0
    }
}

/// Profile deletion dialog (`GM_ProfileDelete`, `"profiledelete"`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmProfileDelete {
    pub menu: MenuState,
}

impl GmProfileDelete {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GM_ProfileDelete::OnBeforeCreate` (`0x5e88c0`, `g_m_start.h:127`).
    pub fn on_before_create(&self) -> &'static str {
        "profiledelete"
    }

    /// `GM_ProfileDelete::OnCreate` (`0x5e8b10`, `g_m_start.cpp:182`).
    pub fn on_create(&mut self, env: &MenuEnv) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        let profiles = &env.load_save.profiles;
        let mut height = 0.0f32;
        if !profiles.is_empty() {
            let mut id = PROFILEDELETE_PROFILE;
            self.menu.set_text(id, &profiles[0].name);
            for prof in &profiles[1..] {
                self.menu.pridej_component_pod(
                    id,
                    id + 1,
                    LayoutAdjust::new(PROFILEDELETE_LIST, PROFILEDELETE_CANCEL, 0, 0),
                );
                id += 1;
                if let Some(comp) = self.menu.component(id) {
                    height += comp.sy;
                }
                self.menu.set_text(id, &prof.name);
            }
            if let Some(window) = self.menu.component_mut(PROFILEDELETE_WINDOW) {
                window.sy += height;
                window.rel_y -= height * 0.5;
            }
        }
        0
    }

    /// `GM_ProfileDelete::OnCloseChild` (`0x5e8c00`, `g_m_start.cpp:213`).
    pub fn on_close_child(&mut self, id: u32, code: u32, env: &mut MenuEnv) -> i32 {
        if (PROFILEDELETE_PROFILE..PROFILEDELETE_PROFILE_END).contains(&id) && code != 0 {
            env.load_save.profile_delete(id - PROFILEDELETE_PROFILE);
            self.menu.menu_close(PROFILEDELETE_CODE_DELETED);
        }
        0
    }

    /// `GM_ProfileDelete::OnClick` (`0x5e8c40`, `g_m_start.cpp:225`).
    pub fn on_click(&mut self, id: u32, env: &MenuEnv) -> i32 {
        if id == PROFILEDELETE_CANCEL {
            self.menu.menu_close(u32::MAX);
        } else if (PROFILEDELETE_PROFILE..PROFILEDELETE_PROFILE_END).contains(&id) {
            let title = env.text_db.get_text(TEXT_DELETE).to_owned();
            let question = self.menu.get_text(id).to_owned();
            self.menu.menu_open(
                OpenedMenu::QuestionBox {
                    title,
                    text: question,
                },
                id,
            );
        }
        0
    }
}

// ============================================================================
// Unit Tests — covering all 58 VC6-matched functions
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_approx(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    fn make_item_table() -> Vec<ItemDef> {
        let mut table = vec![ItemDef::default(); 20];
        // 2: Knuckleduster (melee, no merge)
        table[2] = ItemDef {
            flags: ITEMF_MELEE | ITEMF_NO_MERGE,
            ammo_max: 0,
            spare_max: 0,
        };
        // 6: Colt Detective Special (weapon)
        table[6] = ItemDef {
            flags: ITEMF_WEAPON,
            ammo_max: 6,
            spare_max: 30,
        };
        // 9: Colt 1911 (weapon)
        table[9] = ItemDef {
            flags: ITEMF_WEAPON,
            ammo_max: 7,
            spare_max: 35,
        };
        // 10: Thompson 1928 (big weapon)
        table[10] = ItemDef {
            flags: ITEMF_WEAPON | ITEMF_BIG,
            ammo_max: 50,
            spare_max: 150,
        };
        // 16: Key (not in hand)
        table[16] = ItemDef {
            flags: ITEMF_NOT_IN_HAND,
            ammo_max: 0,
            spare_max: 0,
        };
        // 17: Bucket (regular item, usable in hand)
        table[17] = ItemDef {
            flags: 0,
            ammo_max: 0,
            spare_max: 0,
        };
        table
    }

    fn make_env() -> MenuEnv {
        let mut env = MenuEnv {
            item_table: make_item_table(),
            ..MenuEnv::default()
        };
        env.text_db.insert(TEXT_EMPTY, "< empty >");
        env.text_db.insert(TEXT_EXIT, "Exit");
        env.text_db
            .insert(TEXT_TOTAL_SAVED_GAMES, "Total Saved Games: %d");
        env.text_db.insert(
            TEXT_SAVED_GAME_INFO,
            "Health: %d%%, Save Time: %d.%d.%d, %02d:%02d, Play Time: %dh %dmin %ds",
        );
        env.text_db.insert(TEXT_ITEM_NAMES + 2, "Knuckleduster");
        env.text_db
            .insert(TEXT_ITEM_NAMES + 6, "Colt Detective Special");
        env.text_db.insert(TEXT_ITEM_NAMES + 9, "Colt 1911");
        env.text_db.insert(TEXT_ITEM_NAMES + 10, "Thompson 1928");
        env.text_db.insert(TEXT_ITEM_NAMES + 16, "Car Key");
        env.text_db.insert(TEXT_ITEM_NAMES + 17, "Bucket");
        env.text_db
            .insert(TEXT_ALREADY_HAVE_WEAPON, "Already have this weapon");
        env.text_db.insert(TEXT_GARAGE_ADDED, "New cars added:");
        env.text_db.insert(TEXT_GARAGE_REMOVED, "Cars destroyed:");
        env.text_db.insert(TEXT_GARAGE_DESTROY, "(removed) ");
        env.text_db
            .insert(TEXT_GARAGE_NO_CAR, "You don't have any car.");
        env.text_db.insert(TEXT_DEFAULT, "Default");
        env.text_db.insert(TEXT_DELETE, "Delete");
        env.text_db.insert(700, "Tudor");
        env.text_db.insert(701, "Coupe");
        env.text_db.insert(900, "Refuel car");

        env.car_db.cars = vec![
            CarEntry::default(),
            CarEntry {
                model_id: "fordttud".to_owned(),
                name: "Bolt Ace".to_owned(),
                second_name_id: 700,
                level: 0,
            },
            CarEntry {
                model_id: "taxi".to_owned(),
                name: "Falconer Yellowcar".to_owned(),
                second_name_id: 701,
                level: 1,
            },
        ];
        env.car_db.actor_models.insert(42, "fordttud".to_owned());
        env.car_db.actor_descriptors.insert(42, 1);
        env
    }

    #[test]
    fn game_menu_and_exit_lifecycle() {
        let mut gm = GmGameMenu::new();
        assert_eq!(gm.on_before_create(), "gamemenu");

        // Escape resumes game
        assert_eq!(gm.on_key(DIK_RETURN, 0), 0);
        assert_eq!(gm.menu.closed_all, None);
        assert_eq!(gm.on_key(DIK_ESCAPE, 0), 0);
        assert_eq!(gm.menu.closed_all, Some((u32::MAX, GAMEMENU_RESULT_RESUME)));

        // Clicks open submenus or resume
        gm.menu.actions.clear();
        gm.on_click(GAMEMENU_EXIT);
        gm.on_click(GAMEMENU_LOAD_GAME);
        gm.on_click(GAMEMENU_OPTIONS);
        gm.on_click(GAMEMENU_RESUME);
        assert_eq!(
            gm.menu.actions,
            vec![
                MenuAction::Open {
                    menu: OpenedMenu::GameMenuExit,
                    open_id: GAMEMENU_EXIT,
                },
                MenuAction::Open {
                    menu: OpenedMenu::LoadGame,
                    open_id: GAMEMENU_LOAD_GAME,
                },
                MenuAction::Open {
                    menu: OpenedMenu::Options,
                    open_id: GAMEMENU_OPTIONS,
                },
                MenuAction::CloseAll {
                    code: u32::MAX,
                    result: GAMEMENU_RESULT_RESUME,
                },
            ]
        );

        let mut exit = GmGameMenuExit::new();
        assert_eq!(exit.on_create(), 0);
        assert_eq!(exit.menu.get_text_id(EXITYESNO_WINDOW), TEXT_EXIT_GAME);
        assert_eq!(exit.on_click(EXITYESNO_NO), 0);
        assert_eq!(exit.menu.closed_code, Some(u32::MAX));
        assert_eq!(exit.on_click(EXITYESNO_YES), 0);
        assert_eq!(exit.menu.closed_all, Some((u32::MAX, GAMEMENU_RESULT_EXIT)));
    }

    #[test]
    fn options_audio_video_on_click_all_branches() {
        let mut env = make_env();
        let mut av = GmOptionsAudioVideo::new();

        av.menu.set_float(OPTIONSA_GAMMA, 0.75);
        av.menu.set_float(OPTIONSA_SOUNDS, 0.6);
        av.menu.set_float(OPTIONSA_MUSIC, 0.4);
        av.menu.set_float(OPTIONSA_CARS, 0.5);
        av.menu.set_float(OPTIONSA_SPEECH, 0.85);
        av.menu.set_float(OPTIONSA_BLOOD, 0.25);

        av.on_click(OPTIONSA_GAMMA, &mut env);
        av.on_click(OPTIONSA_SOUNDS, &mut env);
        av.on_click(OPTIONSA_MUSIC, &mut env);
        av.on_click(OPTIONSA_CARS, &mut env);
        av.on_click(OPTIONSA_SPEECH, &mut env);
        av.on_click(OPTIONSA_BLOOD, &mut env);

        assert_approx(env.load_save.settings.gamma, 0.75);
        assert_approx(env.load_save.settings.sound_volume, 0.6);
        assert_approx(env.load_save.settings.music_volume, 0.4);
        assert_approx(env.load_save.settings.car_volume, 0.5);
        assert_approx(env.load_save.settings.speech_volume, 0.85);
        assert_approx(env.load_save.settings.blood_level, 0.25);
        assert_eq!(
            env.load_save.refresh_log,
            vec![
                REFRESH_GAMMA,
                REFRESH_SOUND,
                REFRESH_MUSIC,
                REFRESH_CARS,
                REFRESH_SPEECH,
            ]
        );

        // Low / Medium / High presets
        av.on_click(OPTIONSA_LOW, &mut env);
        assert_eq!(env.mission_options.game_effects, OPTION_LOW);
        assert_eq!(env.mission_options.shadows_index, SHADOWS_VERY_LOW);
        assert_approx(env.mission_options.level_of_detail, LOD_MIN);
        assert_approx(env.mission_options.draw_distance, DRAW_DISTANCE_MIN);

        av.on_click(OPTIONSA_MEDIUM, &mut env);
        assert_eq!(env.mission_options.game_effects, OPTION_MEDIUM);
        assert_eq!(env.mission_options.shadows_index, SHADOWS_MEDIUM);
        assert_approx(env.mission_options.level_of_detail, 0.5 * LOD_RANGE + LOD_MIN);
        assert_approx(
            env.mission_options.draw_distance,
            0.5 * DRAW_DISTANCE_RANGE + DRAW_DISTANCE_MIN,
        );

        av.on_click(OPTIONSA_HIGH, &mut env);
        assert_eq!(env.mission_options.game_effects, OPTION_HIGH);
        assert_eq!(env.mission_options.shadows_index, SHADOWS_HIGHEST);
        assert_approx(env.mission_options.level_of_detail, LOD_MAX);
        assert_approx(env.mission_options.draw_distance, DRAW_DISTANCE_MAX);

        // Individual video controls
        av.menu.set_float(OPTIONSA_LEVEL_OF_DETAIL, 0.25);
        av.on_click(OPTIONSA_LEVEL_OF_DETAIL, &mut env);
        assert_approx(
            env.mission_options.level_of_detail,
            0.25 * LOD_RANGE + LOD_MIN,
        );
        av.menu.set_float(OPTIONSA_DRAW_DISTANCE, 0.5);
        av.on_click(OPTIONSA_DRAW_DISTANCE, &mut env);
        assert_approx(
            env.mission_options.draw_distance,
            0.5 * DRAW_DISTANCE_RANGE + DRAW_DISTANCE_MIN,
        );
        av.menu
            .set_text_id(OPTIONSA_GAME_EFFECTS, TEXT_QUALITY_LOW + 1);
        av.on_click(OPTIONSA_GAME_EFFECTS, &mut env);
        assert_eq!(env.mission_options.game_effects, OPTION_MEDIUM);
        av.menu
            .set_text_id(OPTIONSA_GAME_SOUNDS, TEXT_QUALITY_LOW);
        av.on_click(OPTIONSA_GAME_SOUNDS, &mut env);
        assert_eq!(env.mission_options.game_sounds, OPTION_LOW);
        av.menu
            .set_text_id(OPTIONSA_SHADOWS, TEXT_SHADOWS_VERY_LOW + 3);
        av.on_click(OPTIONSA_SHADOWS, &mut env);
        assert_eq!(env.mission_options.shadows_index, SHADOWS_HIGH);
        av.menu
            .set_text_id(OPTIONSA_PARTICLES, TEXT_QUALITY_LOW + 1);
        av.on_click(OPTIONSA_PARTICLES, &mut env);
        assert_eq!(env.mission_options.particles, OPTION_MEDIUM);

        // Reset restores defaults and calls refresh/update
        av.on_click(OPTIONSA_RESET, &mut env);
        assert_eq!(env.load_save.default_settings_log, vec![DEFAULTS_AUDIO_VIDEO]);
        assert_eq!(env.load_save.refresh_log.last(), Some(&REFRESH_ALL));
        assert_eq!(env.update_controls_calls, 1);
        assert_eq!(env.mission_options.shadows_index, SHADOWS_HIGHEST);

        // Back closes menu
        av.on_click(OPTIONSA_BACK, &mut env);
        assert_eq!(av.menu.closed_code, Some(u32::MAX));
    }

    #[test]
    fn options_controls_on_create_and_on_click() {
        let mut env = make_env();
        env.load_save.settings.cursor = CURSOR_BOTH;
        env.load_save.settings.mouse_inverted = true;
        env.load_save.settings.speedometer_mph = true;

        let mut ctrl = GmOptionsControls::new();
        ctrl.menu.insert_component(MenuComponent::new(OPTIONSC_BACK));
        ctrl.menu.insert_component(MenuComponent::new(OPTIONSC_CAR));
        ctrl.menu
            .insert_component(MenuComponent::new(OPTIONSC_OTHER));
        ctrl.menu
            .insert_component(MenuComponent::new(OPTIONSC_PLAYER));
        ctrl.menu
            .insert_component(MenuComponent::new(OPTIONSC_RESET));

        assert_eq!(ctrl.on_create(&env), 0);
        assert_eq!(ctrl.menu.flags & MENUF_DRAW_PARENT, 0);
        assert_eq!(ctrl.menu.get_text_id(OPTIONSC_CURSOR), TEXT_CURSOR + CURSOR_BOTH);
        assert!(ctrl.menu.get_bool(OPTIONSC_MOUSE_INVERTED));
        assert!(ctrl.menu.get_bool(OPTIONSC_SPEEDOMETER));
        assert_eq!(ctrl.menu.active_id, Some(OPTIONSC_BACK));

        // Page switching
        ctrl.on_click(OPTIONSC_CAR, &mut env);
        assert_eq!(ctrl.page, OPTIONSC_PAGE_CAR);
        assert_eq!(ctrl.menu.exchange_count, 1);
        ctrl.on_click(OPTIONSC_OTHER, &mut env);
        assert_eq!(ctrl.page, OPTIONSC_PAGE_OTHER);
        assert_eq!(ctrl.menu.exchange_count, 2);

        // Slider / toggle updates
        ctrl.menu.set_float(OPTIONSC_STEERING_LINEARITY, 0.9);
        ctrl.on_click(OPTIONSC_STEERING_LINEARITY, &mut env);
        assert_approx(env.load_save.settings.steering_linearity, 0.9);

        ctrl.menu.set_float(OPTIONSC_AIMING_SENSITIVITY_X, 0.8);
        ctrl.on_click(OPTIONSC_AIMING_SENSITIVITY_X, &mut env);
        ctrl.menu.set_float(OPTIONSC_AIMING_SENSITIVITY_Y, 0.7);
        ctrl.on_click(OPTIONSC_AIMING_SENSITIVITY_Y, &mut env);
        ctrl.menu.set_float(OPTIONSC_AIMING_SPEED_X, 0.6);
        ctrl.on_click(OPTIONSC_AIMING_SPEED_X, &mut env);
        assert_approx(env.load_save.settings.aiming_sensitivity_x, 0.8);
        assert_approx(env.load_save.settings.aiming_sensitivity_y, 0.7);
        assert_approx(env.load_save.settings.aiming_speed_x, 0.6);

        ctrl.menu
            .set_text_id(OPTIONSC_CURSOR, TEXT_CURSOR + CURSOR_CENTER_POINT);
        ctrl.on_click(OPTIONSC_CURSOR, &mut env);
        assert_eq!(env.load_save.settings.cursor, CURSOR_CENTER_POINT);

        ctrl.menu.set_float(OPTIONSC_FF_VOLUME, 0.3);
        ctrl.menu.set_float(OPTIONSC_FF_SUSPENSION, 0.4);
        ctrl.menu.set_float(OPTIONSC_FF_COLLISIONS, 0.5);
        ctrl.menu.set_float(OPTIONSC_FF_REVS, 0.6);
        ctrl.menu.set_float(OPTIONSC_FF_TIRE_GRIP, 0.7);
        ctrl.on_click(OPTIONSC_FF_COLLISIONS, &mut env);
        assert_approx(env.load_save.settings.ff_volume, 0.3);
        assert_approx(env.load_save.settings.ff_tire_grip, 0.7);
        assert_eq!(env.load_save.refresh_log, vec![REFRESH_FORCE_FEEDBACK]);

        ctrl.menu.set_float(OPTIONSC_FF_PLAYER_MOVEMENT, 0.2);
        ctrl.on_click(OPTIONSC_FF_PLAYER_MOVEMENT, &mut env);
        assert_approx(env.load_save.settings.ff_player_movement, 0.2);
        assert_eq!(
            env.load_save.refresh_log,
            vec![REFRESH_FORCE_FEEDBACK, REFRESH_FF_PLAYER]
        );

        ctrl.menu.set_bool(OPTIONSC_SIDE_ROLL, false);
        ctrl.on_click(OPTIONSC_SIDE_ROLL, &mut env);
        ctrl.menu.set_bool(OPTIONSC_MOUSE_INVERTED, false);
        ctrl.on_click(OPTIONSC_MOUSE_INVERTED, &mut env);
        ctrl.menu.set_bool(OPTIONSC_SPEEDOMETER, false);
        ctrl.on_click(OPTIONSC_SPEEDOMETER, &mut env);
        ctrl.menu.set_bool(OPTIONSC_SUBTITLES, false);
        ctrl.on_click(OPTIONSC_SUBTITLES, &mut env);
        assert!(!env.load_save.settings.side_roll);
        assert!(!env.load_save.settings.mouse_inverted);
        assert!(!env.load_save.settings.speedometer_mph);
        assert!(!env.load_save.settings.subtitles);

        // Reset on OTHER page, then PLAYER page, then BACK
        ctrl.on_click(OPTIONSC_RESET, &mut env);
        assert_eq!(env.load_save.default_controls_log, vec![DEFAULTS_OTHER]);
        assert_eq!(env.load_save.default_settings_log, vec![DEFAULTS_OTHER]);
        assert_eq!(env.load_save.apply_controls_calls, 1);
        assert_eq!(ctrl.menu.force_update_count, 1);
        assert_eq!(ctrl.menu.active_id, Some(OPTIONSC_RESET));

        ctrl.on_click(OPTIONSC_PLAYER, &mut env);
        ctrl.on_click(OPTIONSC_RESET, &mut env);
        assert_eq!(
            env.load_save.default_controls_log,
            vec![DEFAULTS_OTHER, DEFAULTS_PLAYER]
        );

        ctrl.on_click(OPTIONSC_BACK, &mut env);
        assert_eq!(ctrl.menu.closed_code, Some(u32::MAX));
    }

    #[test]
    fn freeride_close_child_track_and_start() {
        let mut env = make_env();
        let mut fr = GmFreeRide::new();

        // Track selected
        fr.on_close_child(FREERIDE_TRACK, MAINMENU_FREEKRAJINANOC, &env.car_db);
        assert_eq!(fr.track, MAINMENU_FREEKRAJINANOC);
        assert_eq!(
            fr.menu.get_text_id(FREERIDE_TRACK),
            TEXT_COUNTRYSIDE_NIGHT
        );
        assert_eq!(
            fr.menu
                .component(FREERIDE_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("freeride4.bmp")
        );
        assert!(fr.menu.get_disabled(FREERIDE_BACK));

        // Car valid vs out-of-range
        fr.car = 2;
        fr.on_close_child(FREERIDE_CAR, 0, &env.car_db);
        assert_eq!(fr.menu.get_text(FREERIDE_CAR), "Falconer Yellowcar");
        fr.car = 99;
        fr.on_close_child(FREERIDE_CAR, 0, &env.car_db);
        assert_eq!(fr.menu.get_text_id(FREERIDE_CAR), TEXT_NOT_SELECTED);

        // GM_FreeRideTrack
        let mut track_menu = GmFreeRideTrack::new();
        assert_eq!(track_menu.on_before_create(), "freeridetrack");
        env.load_save.freeride_enabled = FREERIDE_SMALL_CITY;
        track_menu.on_create(&env);
        assert!(!track_menu.menu.get_disabled(FREERIDETRACK_CITY_NIGHT));
        assert!(!track_menu.menu.get_disabled(FREERIDETRACK_COUNTRYSIDE_NIGHT));
        assert!(!track_menu.menu.get_disabled(FREERIDETRACK_CITY_DAYTIME));
        assert!(!track_menu.menu.get_disabled(FREERIDETRACK_COUNTRYSIDE_DAYTIME));

        // OnChange updates preview bitmap
        track_menu.on_change(Some(FREERIDETRACK_CITY_DAYTIME));
        assert_eq!(
            track_menu
                .menu
                .component(FREERIDETRACK_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("freeride1.bmp")
        );
        track_menu.on_change(Some(FREERIDETRACK_COUNTRYSIDE_DAYTIME));
        assert_eq!(
            track_menu
                .menu
                .component(FREERIDETRACK_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("freeride3.bmp")
        );

        // OnClick returns track code or -1
        track_menu.on_click(FREERIDETRACK_CITY_NIGHT);
        assert_eq!(track_menu.menu.closed_code, Some(MAINMENU_FREERIDENOC));
        track_menu.on_click(FREERIDETRACK_BACK);
        assert_eq!(track_menu.menu.closed_code, Some(u32::MAX));

        // GM_FreeRideStart
        let mut start = GmFreeRideStart::new(MAINMENU_FREERIDE);
        assert_eq!(start.on_before_create(), "freeridestart");
        start.on_click(FREERIDESTART_BACK, &mut env);
        assert_eq!(start.menu.closed_code, Some(u32::MAX));
        start.on_click(FREERIDESTART_LOCATIONS + 3, &mut env);
        assert_eq!(env.load_save.freeride_get_state(), 3);
        assert_eq!(start.menu.closed_all, Some((u32::MAX, MAINMENU_FREERIDE)));
    }

    #[test]
    fn simple_message_and_message_box() {
        let env = make_env();

        let mut sm = GmSimpleMessage::new("Very long warning text here", Some("Line 2".to_owned()));
        assert_eq!(sm.on_before_create(), "simplemessage");
        sm.menu
            .insert_component(MenuComponent::new_window(SIMPLEMESSAGE_WINDOW, 100.0, 50.0, 100.0, 80.0));
        sm.menu
            .insert_component(MenuComponent::with_rect(SIMPLEMESSAGE_TEXT, 110.0, 60.0, 80.0, 20.0));
        sm.menu
            .insert_component(MenuComponent::with_rect(SIMPLEMESSAGE_TEXT2, 120.0, 90.0, 60.0, 20.0));
        sm.on_create(&env);
        let expected_grow = env.text_size("Very long warning text here", 20.0, 0) - 80.0;
        assert!(expected_grow > 0.0);
        if let Some(win) = sm.menu.component(SIMPLEMESSAGE_WINDOW) {
            assert_approx(win.sx, 100.0 + expected_grow);
            assert_approx(win.x, 100.0 - expected_grow * 0.5);
        } else {
            panic!("missing SIMPLEMESSAGE_WINDOW");
        }
        if let Some(t2) = sm.menu.component(SIMPLEMESSAGE_TEXT2) {
            assert_approx(t2.x, 120.0 + expected_grow * 0.5);
            assert_eq!(t2.text, "Line 2");
        } else {
            panic!("missing SIMPLEMESSAGE_TEXT2");
        }

        let mut mb = GmMessageBox::from_ids(TEXT_ALREADY_HAVE_WEAPON, TEXT_DELETE, &env.text_db);
        mb.menu
            .insert_component(MenuComponent::new_window(MESSAGEBOX_WINDOW, 200.0, 100.0, 100.0, 90.0));
        mb.menu
            .insert_component(MenuComponent::with_rect(MESSAGEBOX_TEXT, 210.0, 120.0, 50.0, 20.0));
        mb.menu
            .insert_component(MenuComponent::with_rect(MESSAGEBOX_OK, 230.0, 150.0, 40.0, 20.0));
        mb.on_create(&env);
        assert_eq!(mb.menu.get_text(MESSAGEBOX_WINDOW), "Delete");
        assert_eq!(mb.menu.get_text(MESSAGEBOX_TEXT), "Already have this weapon");
        if let Some(ok) = mb.menu.component(MESSAGEBOX_OK) {
            assert!(ok.x > 230.0);
        } else {
            panic!("missing MESSAGEBOX_OK");
        }

        // Folded OnKey and OnClick
        mb.on_key(DIK_A, 0);
        assert_eq!(mb.menu.closed_all, None);
        mb.on_key(DIK_RETURN, 0);
        assert_eq!(mb.menu.closed_all, Some((u32::MAX, u32::MAX)));

        mb.menu.closed_all = None;
        mb.on_click(0);
        assert_eq!(mb.menu.closed_all, None);
        mb.on_click(MESSAGEBOX_OK);
        assert_eq!(mb.menu.closed_all, Some((u32::MAX, u32::MAX)));
    }

    #[test]
    fn load_game_full_lifecycle() {
        let mut env = make_env();
        env.load_save.savegames = vec![
            (
                SaveGameFileHead {
                    number: 1,
                    mission_name_id: 5001,
                },
                SaveGameInfo {
                    number: 1,
                    time: (9 << 16) | (5 << 8),
                    date: (2002 << 16) | (8 << 8) | 28,
                    health: 80,
                    play_time: (3600 + 12 * 60 + 34) * 1000,
                },
            ),
            (
                SaveGameFileHead {
                    number: 7,
                    mission_name_id: 5007,
                },
                SaveGameInfo {
                    number: 7,
                    time: (14 << 16) | (30 << 8),
                    date: (2002 << 16) | (9 << 8) | 1,
                    health: 100,
                    play_time: (2 * 3600 + 3 * 60 + 4) * 1000,
                },
            ),
        ];

        let mut lg = GmLoadGame::new();
        lg.menu
            .insert_component(MenuComponent::with_rect(LOADGAME_LIST, 10.0, 20.0, 200.0, 100.0));
        lg.menu
            .insert_component(MenuComponent::with_rect(LOADGAME_ITEM, 10.0, 20.0, 180.0, 60.0));

        assert_eq!(lg.on_create(&env), 0);
        assert_eq!(lg.count, 2);
        assert_eq!(lg.total_text, "Total Saved Games: 2");
        // Newest save (5007) comes first!
        assert_eq!(lg.menu.get_text_id(LOADGAME_ITEM), 5007);
        assert_eq!(lg.menu.get_text_id(LOADGAME_ITEM + 1), 5001);
        assert_eq!(lg.head_delay, 1);
        assert_eq!(lg.menu.active_id, Some(LOADGAME_ITEM));

        // OnTick loads newest save header on delay reaching 0
        lg.on_tick(16, &env);
        assert_eq!(lg.head_delay, 0);
        assert_eq!(
            lg.menu
                .component(LOADGAME_PICTURE)
                .map(|c| c.string_value.as_str()),
            Some("shot007.bmp")
        );
        assert_eq!(
            lg.info_text,
            "Health: 100%, Save Time: 1.9.2002, 14:30, Play Time: 2h 3min 4s"
        );

        // OnChange sets delay to 4
        lg.on_change(Some(LOADGAME_ITEM + 1));
        assert_eq!(lg.head_delay, 4);

        // OnMouse scrolls list within range
        if let Some(list) = lg.menu.component(LOADGAME_LIST) {
            assert_approx(list.float_max, 80.0 + 60.0 - 100.0 + 4.0);
        }
        lg.on_mouse(
            MouseEvent {
                x: 50,
                y: 50,
                z: -10,
                buttons: 0,
                time: 0,
            },
            &env,
        );
        assert_approx(lg.menu.get_float(LOADGAME_LIST), 10.0);

        // OnKey Page Down / Page Up / Escape
        lg.on_key(DIK_NEXT, 0, &mut env);
        assert!(!env.mouse_in_use);
        assert_eq!(lg.menu.active_id, Some(LOADGAME_ITEM + 1));
        lg.on_key(DIK_PRIOR, 0, &mut env);
        assert_eq!(lg.menu.active_id, Some(LOADGAME_ITEM));
        lg.on_key(DIK_ESCAPE, 0, &mut env);
        assert_eq!(lg.menu.closed_code, Some(u32::MAX));

        // OnClick selects save index in reverse order (item 0 -> index 1)
        lg.on_click(LOADGAME_ITEM, &mut env);
        assert_eq!(env.load_save.selected_savegame, Some(1));
        assert_eq!(lg.menu.closed_all, Some((u32::MAX, MAINMENU_LOAD_GAME)));
    }

    #[test]
    fn game_failed_on_create() {
        let mut env = make_env();
        env.text_db.insert(400, "Tommy died");
        env.load_save.freeride_store_b(2);

        let mut gf = GmGameFailed::new(400);
        let mut txt = MenuComponent::with_rect(GAMEFAILED_TEXT, 10.0, 20.0, 200.0, 30.0);
        txt.float_value = 40.0;
        gf.menu.insert_component(txt);
        gf.menu
            .insert_component(MenuComponent::with_rect(GAMEFAILED_RETRY, 10.0, 60.0, 100.0, 20.0));
        gf.menu
            .insert_component(MenuComponent::with_rect(GAMEFAILED_EXIT, 10.0, 90.0, 100.0, 20.0));
        gf.menu
            .insert_component(MenuComponent::new_window(GAMEFAILED_WINDOW, 0.0, 100.0, 240.0, 120.0));

        assert_eq!(gf.on_create(&env), 0);
        assert_eq!(gf.menu.get_text(GAMEFAILED_TEXT), "Tommy died");
        if let Some(retry) = gf.menu.component(GAMEFAILED_RETRY) {
            assert_approx(retry.rel_y, 100.0);
            assert!(!retry.is_enabled());
        }
        if let Some(win) = gf.menu.component(GAMEFAILED_WINDOW) {
            assert_approx(win.sy, 160.0);
            assert_approx(win.y, 80.0);
        }
        assert_eq!(gf.menu.active_id, Some(GAMEFAILED_EXIT));
    }

    #[test]
    fn inventory_all_five_methods() {
        let env = make_env();
        let mut inv = Inventory {
            in_car: 1,
            right_hand: GameItem::new(6, 6, 18),
            pockets: [
                GameItem::new(2, 0, 0),
                GameItem::default(),
                GameItem::default(),
                GameItem::default(),
                GameItem::default(),
            ],
            big_weapon: GameItem::new(10, 50, 100),
            items: [
                GameItem::new(16, 0, 0),
                GameItem::new(17, 0, 0),
                GameItem::default(),
                GameItem::default(),
            ],
            num_items: 2,
            ..Inventory::default()
        };

        let mut gm = GmInventory::new();
        assert_eq!(gm.on_before_create(&inv), "inventorycar");
        inv.in_car = 0;
        assert_eq!(gm.on_before_create(&inv), "inventory");

        gm.menu
            .insert_component(MenuComponent::new_window(INVENTORYMENU_WINDOW, 0.0, 0.0, 300.0, 200.0));
        gm.menu
            .insert_component(MenuComponent::with_rect(INVENTORYMENU_ITEM, 10.0, 100.0, 100.0, 20.0));

        assert_eq!(gm.on_create(&inv, &env), 0);
        assert_ne!(gm.menu.flags & MENUF_INVENTORY_CLOSES, 0);
        assert_eq!(
            gm.menu.get_text(INVENTORYMENU_HAND),
            "Colt Detective Special (6/18)"
        );
        assert_eq!(gm.menu.get_text(INVENTORYMENU_POCKET), "Knuckleduster");
        assert!(!gm.menu.get_disabled(INVENTORYMENU_ITEM)); // key has ITEMF_NOT_IN_HAND
        assert!(gm.menu.get_disabled(INVENTORYMENU_ITEM + 1)); // bucket enabled

        // OnCloseChild inserts full item (ammo_spare = spare_max - ammo_max)
        gm.on_close_child(0, 9, &mut inv, &env);
        assert_eq!(inv.pockets[1], GameItem::new(9, 7, 28));
        assert_eq!(gm.menu.closed_code, Some(u32::MAX));

        // OnClick selects pocket 0
        let mut dropped = Vec::new();
        gm.on_click(INVENTORYMENU_POCKET, &mut inv, &mut dropped);
        assert_eq!(inv.selected_log, vec![(0, INVENTORY_POCKET)]);
        assert_eq!(gm.menu.closed_all, Some((u32::MAX, u32::MAX)));

        // OnKey: A triggers click, X drops hand, I closes
        gm.menu.active_id = Some(INVENTORYMENU_COAT);
        gm.on_key(DIK_A, 0, &mut inv, &mut dropped);
        assert_eq!(inv.selected_log.last(), Some(&(0, INVENTORY_BIG_WEAPON)));

        gm.menu.active_id = Some(INVENTORYMENU_HAND);
        gm.on_key(DIK_X, 0, &mut inv, &mut dropped);
        assert_eq!(dropped.len(), 1);
        assert_eq!(inv.right_hand.id, GAMEITEM_NONE);

        gm.menu.closed_all = None;
        gm.on_key(DIK_I, 0, &mut inv, &mut dropped);
        assert_eq!(gm.menu.closed_all, Some((u32::MAX, u32::MAX)));
    }

    #[test]
    fn item_pickup_all_four_methods() {
        let mut env = make_env();
        let mut pickup = GmItemPickUp::new();
        assert_eq!(pickup.on_before_create(), "itempickup");

        // Single item auto-pickup when GAMEF_NO_AUTO_PICKUP is clear
        let mut ctx = PickupContext {
            items: vec![GameItem::new(6, 6, 12)],
            ..PickupContext::default()
        };
        pickup.menu
            .insert_component(MenuComponent::with_rect(ITEMPICKUP_LIST, 0.0, 0.0, 200.0, 20.0));
        pickup.on_create(&mut ctx, &mut env);
        assert_eq!(pickup.menu.closed_all, Some((u32::MAX, PICKUP_TAKE)));
        assert_eq!(ctx.picked.len(), 1);
        assert_eq!(env.console_messages, vec![(TEXT_ITEM_COLLECTED + 6, 0xff_ffff)]);

        // Multiple items including PICKUP_TEXT + enemy loot
        let mut pickup2 = GmItemPickUp::new();
        pickup2.menu
            .insert_component(MenuComponent::with_rect(ITEMPICKUP_LIST, 0.0, 0.0, 200.0, 20.0));
        let enemy = Inventory {
            right_hand: GameItem::new(9, 7, 14),
            ..Inventory::default()
        };
        let mut ctx2 = PickupContext {
            items: vec![GameItem::new(PICKUP_TEXT, 900, 0), GameItem::new(17, 0, 0)],
            enemy_inventories: vec![enemy],
            ..PickupContext::default()
        };
        pickup2.on_create(&mut ctx2, &mut env);
        assert_eq!(pickup2.menu.get_text(ITEMPICKUP_LIST), "1. Refuel car");
        assert_eq!(pickup2.menu.get_text(ITEMPICKUP_LIST + 1), "2. Bucket");
        assert_eq!(pickup2.menu.get_text(ITEMPICKUP_LIST + 2), "3. Colt 1911");
        assert_eq!(pickup2.menu.get_text(ITEMPICKUP_EXIT), "0. Exit");

        // OnKey 2 selects second item, 0 exits
        pickup2.on_key(DIK_2, 0);
        assert_eq!(pickup2.menu.closed_all, Some((u32::MAX, PICKUP_ITEM_FIRST + 1)));
        pickup2.on_key(DIK_0, 0);
        assert_eq!(pickup2.menu.closed_all, Some((u32::MAX, PICKUP_EXIT)));

        // OnClick on PICKUP_TEXT, enemy weapon, and EXIT
        assert_eq!(pickup2.on_click(ITEMPICKUP_LIST, &mut ctx2, &mut env), 0);
        assert_eq!(pickup2.menu.closed_all, Some((u32::MAX, PICKUP_ITEM_FIRST)));
        assert_eq!(pickup2.on_click(ITEMPICKUP_LIST + 2, &mut ctx2, &mut env), 0);
        assert_eq!(pickup2.menu.closed_all, Some((u32::MAX, PICKUP_TAKE)));
        assert_eq!(ctx2.enemy_inventories[0].right_hand.id, GAMEITEM_NONE);
        assert_eq!(pickup2.on_click(ITEMPICKUP_EXIT, &mut ctx2, &mut env), 1);
        assert_eq!(pickup2.menu.closed_all, Some((u32::MAX, PICKUP_EXIT)));
    }

    #[test]
    fn gun_shop_on_click_and_load_progress_on_key() {
        let env = make_env();
        let mut inv = Inventory {
            right_hand: GameItem::new(2, 0, 0),
            ..Inventory::default()
        };
        let mut shop = GmGunShop {
            weapons: vec![6, 10],
            ..GmGunShop::new()
        };

        // Drop right hand
        shop.on_click(GUNSHOP_HAND, &mut inv, &env);
        assert_eq!(inv.right_hand.id, GAMEITEM_NONE);
        assert_eq!(shop.menu.get_text(GUNSHOP_HAND), " < empty >");

        // Buy Colt Detective Special (weapon index 0 -> id 6)
        shop.on_click(GUNSHOP_WEAPON, &mut inv, &env);
        assert_eq!(inv.pockets[0], GameItem::new(6, 6, 30));
        assert_eq!(
            shop.menu.get_text(GUNSHOP_POCKET),
            " Colt Detective Special (6/30)"
        );

        // Buying same weapon again fails -> SimpleMessage "Already have this weapon"
        shop.on_click(GUNSHOP_WEAPON, &mut inv, &env);
        assert!(shop.menu.actions.iter().any(|a| matches!(
            a,
            MenuAction::Open {
                menu: OpenedMenu::SimpleMessage { text2: Some(msg), .. },
                ..
            } if msg == "Already have this weapon"
        )));

        // No room for another weapon -> SimpleMessageById
        inv.reject_inserts = true;
        shop.on_click(GUNSHOP_WEAPON + 1, &mut inv, &env);
        assert!(shop.menu.actions.iter().any(|a| matches!(
            a,
            MenuAction::Open {
                menu: OpenedMenu::SimpleMessageById {
                    text_id: TEXT_NOT_ENOUGH_ROOM,
                    text2_id: TEXT_MUST_DROP_ITEM,
                },
                ..
            }
        )));

        // Exit
        shop.on_click(GUNSHOP_EXIT, &mut inv, &env);
        assert_eq!(shop.menu.closed_all, Some((u32::MAX, u32::MAX)));

        // LoadProgress::OnKey
        let mut lp = GmLoadProgress::new();
        assert_eq!(lp.on_key(DIK_RETURN, 0), 0);
        assert_eq!(lp.menu.closed_all, None);
        assert_eq!(lp.on_key(DIK_ESCAPE, 0), 0);
        assert_eq!(
            lp.menu.closed_all,
            Some((u32::MAX, LOADPROGRESS_RESULT_ABORT))
        );
    }

    #[test]
    fn garage_end_of_mission_manager_and_summary() {
        let mut env = make_env();
        let items = vec![
            GarageItem {
                car: 0,
                actor_id: Some(42),
                slot: 0,
            },
            GarageItem {
                car: 2,
                actor_id: Some(99),
                slot: 1,
            },
        ];

        // GM_GarageEndOfMission
        let mut eom = GmGarageEndOfMission::new();
        eom.menu
            .insert_component(MenuComponent::with_rect(GARAGEENDOFMISSION_ITEM, 0.0, 0.0, 200.0, 20.0));
        let mut discard = Vec::new();
        assert_eq!(eom.on_create(Some(&items), &discard, Some(&[42]), &mut env), 0);
        assert_eq!(eom.menu.get_text(GARAGEENDOFMISSION_CAR), "Bolt Ace Tudor");
        assert!(!eom.menu.get_disabled(GARAGEENDOFMISSION_CAR)); // mission car disabled
        assert_eq!(
            eom.menu.get_text(GARAGEENDOFMISSION_CAR + 1),
            "Falconer Yellowcar Coupe"
        );
        assert!(eom.menu.get_disabled(GARAGEENDOFMISSION_CAR + 1));
        assert_eq!(eom.on_key(DIK_ESCAPE, 0), 0);
        assert_eq!(eom.on_click(GARAGEENDOFMISSION_CAR + 1, &mut discard), 0);
        assert_eq!(discard, vec![1]);
        assert_eq!(
            eom.menu.closed_all,
            Some((u32::MAX, GARAGEENDOFMISSION_DONE))
        );

        // GM_GarageManager
        let mut mgr = GmGarageManager::new(Some(42));
        mgr.menu
            .insert_component(MenuComponent::with_rect(GARAGEMANAGER_CAR, 0.0, 0.0, 200.0, 20.0));
        mgr.menu
            .insert_component(MenuComponent::new(GARAGEMANAGER_CLOSE));
        let mut destroy = vec![1];
        assert_eq!(
            mgr.on_create(Some(&items), &destroy, Some(GARAGEMANAGER_CAR + 1), &mut env),
            0
        );
        assert!(!mgr.menu.get_disabled(GARAGEMANAGER_CAR)); // cant_get_out disabled
        assert_eq!(
            mgr.menu.get_text(GARAGEMANAGER_CAR + 1),
            "(removed) Falconer Yellowcar Coupe"
        );
        assert_eq!(mgr.menu.active_id, Some(GARAGEMANAGER_CAR + 1));

        // Clicking an already-marked car toggles it off; clicking again marks it
        let mut last_act = 0;
        mgr.on_click(GARAGEMANAGER_CAR + 1, &mut destroy, Some(&mut last_act));
        assert!(destroy.is_empty());
        assert_eq!(last_act, GARAGEMANAGER_CAR + 1);
        assert_eq!(mgr.menu.closed_all, Some((u32::MAX, GARAGEMANAGER_AGAIN)));

        mgr.on_click(GARAGEMANAGER_CAR + 1, &mut destroy, Some(&mut last_act));
        assert_eq!(destroy, vec![1]);

        mgr.on_key(DIK_ESCAPE, 0);
        assert_eq!(mgr.menu.closed_all, Some((u32::MAX, GARAGEMANAGER_DONE)));

        // GM_GarageSummary
        let mut sum = GmGarageSummary::new();
        sum.menu
            .insert_component(MenuComponent::new_window(GARAGESUMMARY_WINDOW, 0.0, 0.0, 300.0, 120.0));
        sum.menu
            .insert_component(MenuComponent::with_rect(GARAGESUMMARY_UNKNOWN_2, 0.0, 0.0, 10.0, 10.0));
        sum.menu
            .insert_component(MenuComponent::with_rect(GARAGESUMMARY_ADDED, 0.0, 10.0, 200.0, 20.0));
        sum.menu
            .insert_component(MenuComponent::with_rect(GARAGESUMMARY_REMOVED, 0.0, 50.0, 200.0, 20.0));
        assert_eq!(sum.on_create(Some(&[1]), Some(&[2]), &mut env), 0);
        assert_eq!(sum.menu.get_text(GARAGESUMMARY_ADDED + 1), "Bolt Ace Tudor");
        assert_eq!(
            sum.menu.get_text(GARAGESUMMARY_REMOVED + 1),
            "Falconer Yellowcar Coupe"
        );
        if let (Some(win), Some(u2)) = (
            sum.menu.component(GARAGESUMMARY_WINDOW),
            sum.menu.component(GARAGESUMMARY_UNKNOWN_2),
        ) {
            assert_approx(u2.sy, win.sy);
        }
        assert_eq!(sum.on_key(DIK_A, 0), 0);
        assert_eq!(sum.menu.closed_code, Some(u32::MAX));
    }

    #[test]
    fn profile_select_create_and_delete_all_twelve_methods() {
        let mut env = make_env();

        // GM_ProfileSelect with 0 profiles -> dialog = CREATE, profile & delete disabled
        let mut ps = GmProfileSelect::new();
        assert_eq!(ps.on_before_create(), "profileselect");
        assert_eq!(ps.on_create(&env), 0);
        assert_eq!(ps.new_name, "Default");
        assert_eq!(ps.dialog, PROFILEDIALOG_CREATE);
        assert!(!ps.menu.get_disabled(PROFILESELECT_PROFILE));
        assert!(!ps.menu.get_disabled(PROFILESELECT_DELETE));

        // OnCloseChild creates profile, then duplicate triggers PROFILEDIALOG_EXISTS
        ps.new_name = "Tommy".to_owned();
        ps.on_close_child(PROFILESELECT_CREATE, PROFILECREATE_CODE_OK, &mut env);
        assert_eq!(ps.dialog, PROFILEDIALOG_NONE);
        assert_eq!(env.load_save.profiles.len(), 1);
        assert!(!ps.menu.get_disabled(PROFILESELECT_DELETE));

        ps.on_close_child(PROFILESELECT_CREATE, PROFILECREATE_CODE_OK, &mut env);
        assert_eq!(ps.dialog, PROFILEDIALOG_EXISTS);

        // Create second profile and re-run OnCreate to verify layout growth
        env.load_save.profile_create("Paulie");
        let mut ps2 = GmProfileSelect::new();
        ps2.menu
            .insert_component(MenuComponent::new_window(PROFILESELECT_WINDOW, 0.0, 100.0, 250.0, 140.0));
        ps2.menu
            .insert_component(MenuComponent::with_rect(PROFILESELECT_PROFILE, 10.0, 20.0, 200.0, 24.0));
        ps2.on_create(&env);
        assert_eq!(ps2.menu.get_text(PROFILESELECT_PROFILE), "Tommy");
        assert_eq!(ps2.menu.get_text(PROFILESELECT_PROFILE + 1), "Paulie");
        if let Some(win) = ps2.menu.component(PROFILESELECT_WINDOW) {
            assert_approx(win.sy, 164.0);
            assert_approx(win.rel_y, 88.0);
        }

        // OnClick: create, delete, select profile, quit
        ps2.on_click(PROFILESELECT_CREATE, &mut env);
        ps2.on_click(PROFILESELECT_DELETE, &mut env);
        ps2.on_click(PROFILESELECT_PROFILE + 1, &mut env);
        assert_eq!(env.load_save.selected_profile, Some(1));
        assert_eq!(ps2.menu.closed_all, Some((u32::MAX, PROFILESELECT_CHOSEN)));
        ps2.on_click(PROFILESELECT_QUIT_GAME, &mut env);
        assert_eq!(ps2.menu.closed_all, Some((u32::MAX, PROFILESELECT_QUIT)));

        // GM_ProfileCreate
        let mut pc = GmProfileCreate::new("Default");
        assert_eq!(pc.on_before_create(), "profilecreate");
        pc.on_create(&mut env);
        assert_eq!(env.keyboard_init_log, vec![KBINIT_WINMESSAGES]);
        assert_eq!(
            pc.menu
                .component(PROFILECREATE_NAME)
                .map(|c| c.dword_value),
            Some(PROFILECREATE_NAME_LENGTH)
        );
        pc.menu.set_text(PROFILECREATE_NAME, "Sam");
        pc.menu.open_id = PROFILESELECT_CREATE;
        pc.on_click(PROFILECREATE_OK);
        assert_eq!(pc.name, "Sam");
        assert_eq!(pc.menu.closed_code, Some(PROFILECREATE_CODE_OK));
        pc.menu.open_id = 0;
        pc.on_click(PROFILECREATE_CANCEL);
        assert_eq!(
            pc.menu.closed_all,
            Some((PROFILECREATE_CODE_CANCEL, PROFILECREATE_CANCELLED))
        );
        pc.on_close(&mut env);
        assert_eq!(
            env.keyboard_init_log,
            vec![KBINIT_WINMESSAGES, KBINIT_EXCLUSIVE]
        );

        // GM_ProfileDelete
        let mut pd = GmProfileDelete::new();
        assert_eq!(pd.on_before_create(), "profiledelete");
        pd.menu
            .insert_component(MenuComponent::new_window(PROFILEDELETE_WINDOW, 0.0, 100.0, 250.0, 120.0));
        pd.menu
            .insert_component(MenuComponent::with_rect(PROFILEDELETE_PROFILE, 10.0, 20.0, 200.0, 20.0));
        pd.on_create(&env);
        assert_eq!(pd.menu.get_text(PROFILEDELETE_PROFILE), "Tommy");
        assert_eq!(pd.menu.get_text(PROFILEDELETE_PROFILE + 1), "Paulie");

        pd.on_click(PROFILEDELETE_PROFILE + 1, &env);
        assert!(pd.menu.actions.iter().any(|a| matches!(
            a,
            MenuAction::Open {
                menu: OpenedMenu::QuestionBox { title, text },
                open_id,
            } if title == "Delete" && text == "Paulie" && *open_id == PROFILEDELETE_PROFILE + 1
        )));
        pd.on_click(PROFILEDELETE_CANCEL, &env);
        assert_eq!(pd.menu.closed_code, Some(u32::MAX));

        pd.on_close_child(PROFILEDELETE_PROFILE + 1, 1, &mut env);
        assert_eq!(env.load_save.profiles.len(), 1);
        assert_eq!(env.load_save.profiles[0].name, "Tommy");
        assert_eq!(pd.menu.closed_code, Some(PROFILEDELETE_CODE_DELETED));
    }
}
