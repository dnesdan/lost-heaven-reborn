#![forbid(unsafe_code)]
//! Remaining Game.exe UI component factories, menu screens, and base draw
//! traversal (Game.exe) -- ported from mafia-re (`game/ui/g_m_comps2.h`,
//! `g_m_compsm.{h,cpp}`, `g_m_func.{h,cpp}`, `g_m_race.cpp`, `g_m_start.cpp`,
//! and `g_menu.cpp`).

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Component & menu constants (mafia-re game/ui/g_menu.h, g_m_comps.h, etc.)
// ---------------------------------------------------------------------------

/// Component flag bits (`GM_Component::flags`).
pub const COMPF_FONT: u32 = 0x0000_000f;
pub const COMPF_VISIBLE: u32 = 0x0000_0010;
pub const COMPF_ENABLED: u32 = 0x0000_0020;
pub const COMPF_TEXT_RIGHT: u32 = 0x0000_0040;
pub const COMPF_TEXT_CENTER: u32 = 0x0000_0080;
pub const COMPF_ALTERNATE_COLOR: u32 = 0x0000_0100;
pub const COMPF_ALTERNATE_STYLE: u32 = 0x0000_0200;
pub const COMPF_TEXT_RED: u32 = 0x0000_0400;
pub const COMPF_MOUSE_CAPTURE: u32 = 0x0000_4000;
pub const COMPF_ACTIVATABLE: u32 = 0x0000_8000;
pub const COMPF_PRESSED: u32 = 0x1000_0000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

/// Menu flag bits (`GM_Menu::flags`).
pub const MENUF_DRAW_PARENT: u32 = 0x0001_0000;
pub const MENUF_UNKNOWN_80000: u32 = 0x0008_0000;
pub const MENUF_INVENTORY_CLOSES: u32 = 0x0010_0000;

/// Menu draw flags (`GM_Menu::Draw` / `GM_Component::BaseDraw`).
pub const MENUDRAW_ALL: u32 = 0xffff_ffff;
pub const MENUDRAW_PASSED: u32 = 0xff00_0000;
pub const MENUDRAW_CURSOR: u32 = 0x1000_0000;
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

/// Component FourCC identifiers.
pub const COMP_TYPE_COMP: u32 = u32::from_be_bytes(*b"comp");
pub const COMP_TYPE_LIST_CARS: u32 = u32::from_be_bytes(*b"lstc");
pub const COMP_TYPE_VIEW_SCROLL: u32 = u32::from_be_bytes(*b"vscr");
pub const COMP_TYPE_TEXT_INPUT: u32 = u32::from_be_bytes(*b"tinp");
pub const COMP_TYPE_STATIC_TEXT_BIG: u32 = u32::from_be_bytes(*b"stxb");
pub const COMP_TYPE_GRID: u32 = u32::from_be_bytes(*b"grid");

/// Component geometry & buffer limits.
pub const SCROLL_BAR_WIDTH: f32 = 20.0;
pub const LISTCARS_ROW_HEIGHT: f32 = 20.0;
pub const STATICTEXTBIG_SIZE: usize = 0x1000;
pub const STATICTEXTBIG_LIMIT: usize = 3000;
pub const GRID_CELL_TEXT_SIZE: usize = 0x40;
pub const GRID_DEFAULT_ROWS: u32 = 5;
pub const GRID_DEFAULT_COLS: u32 = 5;
pub const GRID_DEFAULT_ROW_SIZE: f32 = 20.0;
pub const GRID_DEFAULT_COLOR: u32 = 0xff7f_ff7f;

/// Defensive bounds against malformed inputs / pathological recursion.
pub const MAX_GRID_ROWS: u32 = 4096;
pub const MAX_GRID_COLS: u32 = 256;
pub const MAX_GRID_CELLS: usize = 65_536;
pub const MAX_COMPONENT_TREE_DEPTH: usize = 64;
pub const MAX_WRAP_ITERATIONS: usize = 4096;

/// Audio & Video options item IDs (`tables\menu\optionsa.mnu`).
pub const OPTIONSA_GAMMA: u32 = 0x50;
pub const OPTIONSA_SOUNDS: u32 = 0x51;
pub const OPTIONSA_MUSIC: u32 = 0x52;
pub const OPTIONSA_CARS: u32 = 0x53;
pub const OPTIONSA_SPEECH: u32 = 0x54;
pub const OPTIONSA_BACK: u32 = 0x5b;
pub const OPTIONSA_LEVEL_OF_DETAIL: u32 = 0x6e;
pub const OPTIONSA_DRAW_DISTANCE: u32 = 0x6f;
pub const OPTIONSA_BLOOD: u32 = 0x70;
pub const OPTIONSA_GAME_EFFECTS: u32 = 0x71;
pub const OPTIONSA_GAME_SOUNDS: u32 = 0x72;
pub const OPTIONSA_SHADOWS: u32 = 0x73;
pub const OPTIONSA_PARTICLES: u32 = 0x74;

/// Mission option slider ranges (`Mission.h`).
pub const LOD_MIN: f32 = 0.4;
pub const LOD_RANGE: f32 = 1.6;
pub const DRAW_DISTANCE_MIN: f32 = 0.3;
pub const DRAW_DISTANCE_RANGE: f32 = 0.7;

/// Quality / shadow text database IDs.
pub const TEXT_QUALITY_LOW: u32 = 0x105;
pub const TEXT_QUALITY_HIGH: u32 = 0x107;
pub const TEXT_SHADOWS_VERY_LOW: u32 = 0x119;
pub const TEXT_SHADOWS_HIGHEST: u32 = 0x11e;

/// Main menu / Free Ride result & track codes.
pub const MAINMENU_FREEITALY: u32 = 0x1c;
pub const MAINMENU_FREERIDE: u32 = 0x1d;
pub const MAINMENU_FREERIDENOC: u32 = 0x1e;
pub const MAINMENU_FREEKRAJINA: u32 = 0x1f;
pub const MAINMENU_FREEKRAJINANOC: u32 = 0x20;

/// Free Ride menu items & flags.
pub const FREERIDE_PICTURE: u32 = 0x0a;
pub const FREERIDE_TRAFFIC: u32 = 0x15;
pub const FREERIDE_PEDESTRIANS: u32 = 0x16;
pub const FREERIDE_POLICE: u32 = 0x17;
pub const FREERIDE_PAULIE: u32 = 0x19;
pub const FREERIDE_SAM: u32 = 0x1a;
pub const FREERIDE_ROOF: u32 = 0x1b;
pub const FREERIDE_TRACK: u32 = 0x64;
pub const FREERIDE_CAR: u32 = 0x65;
pub const FREERIDE_BACK: u32 = 0xc8;
pub const FREERIDE_OK: u32 = 0xc9;

pub const FREERIDE_SMALL_CITY: u32 = 0;
pub const FREERIDE_CITY: u32 = 1;
pub const FREERIDE_COUNTRYSIDE: u32 = 2;
pub const FREERIDE_EXTREME: u32 = 3;

pub const FREERIDE_WINGMAN_PAULIE: u32 = 0x0001;
pub const FREERIDE_WINGMAN_SAM: u32 = 0x0002;
pub const FREERIDE_ROOF_OFF: u32 = 0x0100;
pub const FREERIDE_DEFAULT_CAR: u32 = 0x17;
pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const CAR_VARIANT_SHIFT: u32 = 24;
pub const TEXT_NOT_SELECTED: u32 = 0x2bf;

/// Free Ride Start location items & countryside text IDs.
pub const FREERIDESTART_LITTLE_ITALY: u32 = 0x65;
pub const FREERIDESTART_CENTRAL_ISLAND: u32 = 0x66;
pub const FREERIDESTART_DOWN_TOWN: u32 = 0x67;
pub const FREERIDESTART_HOBOKEN: u32 = 0x68;
pub const TEXT_CHINA_TOWN_EXIT: u32 = 0xfaa;
pub const TEXT_DAM: u32 = 0xfab;
pub const TEXT_LAY_BY: u32 = 0xfac;
pub const TEXT_MOTEL: u32 = 0xfad;

/// Question box items.
pub const QUESTIONBOX_WINDOW: u32 = 0x82;
pub const QUESTIONBOX_TEXT: u32 = 0x83;

/// Inventory & Gun Shop constants.
pub const INVENTORY_POCKETS: usize = 5;
pub const INVENTORY_ITEMS: usize = 4;
pub const GAMEITEM_FIRST: usize = 2;
pub const ITEMF_WEAPON: u32 = 0x0000_0020;
pub const ITEMF_NO_MERGE: u32 = 0x0000_2000;
pub const ITEMF_NOT_SOLD: u32 = 0x0080_0000;
pub const TEXT_EMPTY: u32 = 0x99;
pub const TEXT_ITEM_NAMES: u32 = 0xdac;
pub const GUNSHOP_WINDOW: u32 = 1;
pub const GUNSHOP_HAND: u32 = 0x100;
pub const GUNSHOP_POCKET: u32 = 0x102;
pub const GUNSHOP_COAT: u32 = 0x107;
pub const GUNSHOP_ITEM: u32 = 0x200;
pub const GUNSHOP_WEAPON: u32 = 0x3e8;
pub const GUNSHOP_EXIT: u32 = 0x44c;
pub const GUNSHOP_MAX_WEAPONS: usize = 0x100;

/// Load progress / Parhelia / IGraph render constants.
pub const PARHELIA_NONE: u32 = 0;
pub const PARHELIA_DUAL: u32 = 1;
pub const PARHELIA_TRIPLE: u32 = 2;
pub const D3DCLEAR_TARGET: u32 = 0x1;
pub const D3DCLEAR_ZBUFFER: u32 = 0x2;
pub const DXS_ALPHA: u32 = 0;
pub const ALPHASTATE_BLEND: u32 = 1;

/// Racing / car selection / championship constants.
pub const MENUCAM_START: u32 = 0xffff_ffff;
pub const RACE_TYPE_CHAMPIONSHIP: u32 = 1;
pub const RACE_TYPE_SINGLE: u32 = 2;
pub const CHAMPIONSHIP_ROUND: u32 = 0x1b8;
pub const CHAMPRESULTS_WINDOW: u32 = 1;
pub const CHAMPIONSHIP_EXCHANGE_INTERVAL_MS: u32 = 500;
pub const MANUFACTURERS: u32 = 20;
pub const FREERIDE_CARS_Z: u32 = 1 << 25;
pub const SELECTCARMANUFACTURER_ITEM: u32 = 0x64;
pub const SELECTCARMODEL_PICTURE: u32 = 8;
pub const SELECTCARMODEL_ITEM: u32 = 0x64;
pub const SELECTCARMODEL_BACK: u32 = 0x1f4;
pub const SELECTCARMODEL_LINE: u32 = 0x1f5;
pub const SELECTCARMODIFICATION_ITEM: u32 = 0x64;
pub const SELECTCARMODIFICATION_ITEM_END: u32 = 0x96;
pub const SELECTCARMODIFICATION_OK: u32 = 0x1f4;
pub const SELECTCARMODIFICATION_BACK: u32 = 0x1f5;
pub const SELECTCHAMPCAR_WINDOW: u32 = 1;
pub const SELECTCHAMPCAR_FIRST: u32 = 0x64;
pub const SELECTCHAMPCAR_END: u32 = 0x96;
pub const SELECTCHAMPCAR_BACK: u32 = 0x1f4;
pub const SELECTCHAMPCAR_LINE: u32 = 0x1f5;
pub const TEXT_MANUFACTURER: u32 = 0x244;

/// CP1250 fallback text used by `GM_SelectCarModel::OnCreate` when a
/// manufacturer has zero cars in the database (`STRING: GAME 0x638438`).
pub const MISSING_CAR_GROUP_TEXT_CP1250: &[u8] =
    b"\xd8ekn\xecte n\xeckomu a\x9d dod\xecl\xe1 skupiny aut.";
/// UTF-8 equivalent of `MISSING_CAR_GROUP_TEXT_CP1250`.
pub const MISSING_CAR_GROUP_TEXT_UTF8: &str =
    "\u{0158}ekn\u{011b}te n\u{011b}komu a\u{0165} dod\u{011b}l\u{00e1} skupiny aut.";

/// Profile select dialog state & item constants (`g_m_start.h`).
pub const PROFILEDIALOG_NONE: i32 = 0;
pub const PROFILEDIALOG_CREATE: i32 = 1;
pub const PROFILEDIALOG_DELETE: i32 = 2;
pub const PROFILEDIALOG_EXISTS: i32 = 3;
pub const PROFILESELECT_CREATE: u32 = 0xc9;
pub const PROFILESELECT_DELETE: u32 = 0xca;
pub const TEXT_PROFILE_EXISTS: u32 = 0x83;
pub const PROFILESELECT_NAME_SIZE: usize = 0x20;

// ---------------------------------------------------------------------------
// Utility helpers
// ---------------------------------------------------------------------------

/// Replaces NaN / +/-inf with `fallback`.
#[inline]
pub fn sanitize_finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

/// Truncates `s` to at most `max_bytes` bytes without splitting a UTF-8 codepoint.
#[inline]
pub fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// 2D floating-point vector (`S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Default for Vec2 {
    fn default() -> Self {
        Self { x: 1.0, y: 1.0 }
    }
}

impl Vec2 {
    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_finite(self.x, 1.0),
            y: sanitize_finite(self.y, 1.0),
        }
    }
}

/// Minimal text database (`textDatabase`).
#[derive(Debug, Clone, Default)]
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

    /// Mirrors `textDatabase.GetText(id)` (empty string if missing).
    pub fn get_text(&self, id: u32) -> &str {
        self.entries.get(&id).map(String::as_str).unwrap_or("")
    }

    /// Mirrors `textDatabase.GetTextOrNULL(id)` (`None` for 0 or missing).
    pub fn get_text_or_none(&self, id: u32) -> Option<&str> {
        if id == 0 {
            return None;
        }
        self.entries.get(&id).map(String::as_str)
    }
}

/// Font metrics used by `find_line_break` (`G_IndicatorsClass::HledejZlom`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub width: f32,
    pub spacing: f32,
    pub default_glyph_width: f32,
}

impl Default for FontMetrics {
    fn default() -> Self {
        Self {
            width: 0.6,
            spacing: 0.05,
            default_glyph_width: 0.55,
        }
    }
}

/// Computes the byte offset of the next line break in `text` for a box of width
/// `sx` and character height `size`, faithfully modeling `HledejZlom`.
pub fn find_line_break(text: &str, sx: f32, size: f32, metrics: FontMetrics) -> Option<usize> {
    if text.is_empty() {
        return Some(0);
    }
    let sx = sanitize_finite(sx, 0.0);
    let size = sanitize_finite(size, 0.0).max(0.0);
    let spacing = size * sanitize_finite(metrics.spacing, 0.0);
    let char_size = size * sanitize_finite(metrics.width, 0.6);
    let glyph_w = sanitize_finite(metrics.default_glyph_width, 0.55);
    let limit_x = sx - spacing;
    let advance = if !spacing.is_finite() || !char_size.is_finite() {
        f32::NAN
    } else if glyph_w < 0.001 {
        char_size * 0.3
    } else {
        char_size * glyph_w - spacing
    };
    let finite_metrics =
        spacing.is_finite() && char_size.is_finite() && limit_x.is_finite() && advance.is_finite();
    let mut width = 0.0_f32;
    let mut last_space: Option<usize> = None;

    for (idx, ch) in text.char_indices() {
        if ch == ' ' {
            last_space = Some(idx);
        } else if ch == '~' {
            return Some(idx);
        }
        if !finite_metrics {
            return Some(if idx == 0 { ch.len_utf8() } else { idx });
        }
        width += advance;
        if !width.is_finite() || width > limit_x {
            if let Some(sp) = last_space {
                return Some(sp);
            }
            // Guarantee forward progress if even the first glyph overflows `limit_x`.
            return Some(if idx == 0 { ch.len_utf8() } else { idx });
        }
    }
    Some(text.len())
}

// ---------------------------------------------------------------------------
// GM_DesignStruct, GM_Component & BaseDraw (game/ui/g_menu.cpp 0x1e9d60)
// ---------------------------------------------------------------------------

/// Definition record loaded from `tables\menu\<name>.mnu` (`GM_DesignStruct`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GmDesignStruct {
    pub id: u32,
    pub comp_type: u32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub text_id: u32,
    pub flags: u32,
}

impl Default for GmDesignStruct {
    fn default() -> Self {
        Self {
            id: 0,
            comp_type: COMP_TYPE_COMP,
            x: 0.0,
            y: 0.0,
            sx: 100.0,
            sy: 20.0,
            text_id: 0,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
        }
    }
}

/// Recorded draw dispatch produced by `GmComponent::base_draw`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawCall {
    pub component_id: u32,
    pub draw_flags: u32,
}

/// Base UI component (`GM_Component`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComponent {
    pub id: u32,
    pub comp_type: u32,
    pub flags: u32,
    pub text_id: u32,
    pub text: Option<String>,
    pub string_val: Option<String>,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
    pub float_val: f32,
    pub dword_val: u32,
    pub bool_val: bool,
    pub range_dword: (u32, u32),
    pub parent_id: Option<u32>,
    pub children: Vec<GmComponent>,
}

impl GmComponent {
    /// Constructs a `GmComponent` from a menu definition (`GM_Component::GM_Component(design, parent)`).
    pub fn from_design(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
    ) -> Self {
        let scale = screen_scale.sanitized();
        let x = sanitize_finite(design.x, 0.0) * scale.x;
        let y = sanitize_finite(design.y, 0.0) * scale.y;
        let sx = sanitize_finite(design.sx, 0.0) * scale.x;
        let sy = sanitize_finite(design.sy, 0.0) * scale.y;
        let text = if design.text_id != 0 {
            Some(text_db.get_text(design.text_id).to_string())
        } else {
            None
        };
        Self {
            id: design.id,
            comp_type: design.comp_type,
            flags: design.flags,
            text_id: design.text_id,
            text,
            string_val: None,
            x,
            y,
            sx,
            sy,
            rel_x: x,
            rel_y: y,
            float_val: 0.0,
            dword_val: 0,
            bool_val: false,
            range_dword: (0, 0),
            parent_id,
            children: Vec::new(),
        }
    }

    /// Duplicates a component with `id + 1` and `COMPF_ACTIVE` cleared
    /// (`GM_Component::GM_Component(component)`).
    pub fn duplicate_from(source: &GmComponent) -> Self {
        Self {
            id: source.id.wrapping_add(1),
            comp_type: source.comp_type,
            flags: source.flags & !COMPF_ACTIVE,
            text_id: source.text_id,
            text: source.text.clone(),
            string_val: source.string_val.clone(),
            x: source.x,
            y: source.y,
            sx: source.sx,
            sy: source.sy,
            rel_x: source.rel_x,
            rel_y: source.rel_y,
            float_val: source.float_val,
            dword_val: source.dword_val,
            bool_val: source.bool_val,
            range_dword: source.range_dword,
            parent_id: source.parent_id,
            children: Vec::new(),
        }
    }

    /// Port of `GM_Component::BaseDraw` (`Game.exe` RVA `0x1e9d60`, `game/ui/g_menu.cpp`).
    ///
    /// Draws the component and all of its visible children recursively when
    /// `COMPF_VISIBLE` is set. Masks `draw_flags` with `self.flags | MENUDRAW_PASSED`
    /// before dispatching `Draw` and recursing into `children`.
    pub fn base_draw(&self, draw_flags: u32, log: &mut Vec<DrawCall>) {
        self.base_draw_bounded(draw_flags, 0, log);
    }

    fn base_draw_bounded(&self, draw_flags: u32, depth: usize, log: &mut Vec<DrawCall>) {
        if depth >= MAX_COMPONENT_TREE_DEPTH {
            return;
        }
        if (self.flags & COMPF_VISIBLE) != 0 {
            let masked_flags = draw_flags & (self.flags | MENUDRAW_PASSED);
            log.push(DrawCall {
                component_id: self.id,
                draw_flags: masked_flags,
            });
            for child in &self.children {
                child.base_draw_bounded(masked_flags, depth + 1, log);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Component classes & factories (g_m_comps2.h, g_m_compsm.h, g_m_compsm.cpp)
// ---------------------------------------------------------------------------

/// `GM_ListCars` ('lstc').
#[derive(Debug, Clone, PartialEq)]
pub struct GmListCars {
    pub base: GmComponent,
    pub items: Option<Vec<String>>,
    pub target: i32,
    pub selected: u32,
    pub scroll: f32,
    pub row_height: f32,
}

impl GmListCars {
    pub fn from_design(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
    ) -> Self {
        let scale = screen_scale.sanitized();
        let mut base = GmComponent::from_design(design, parent_id, scale, text_db);
        base.comp_type = COMP_TYPE_LIST_CARS;
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            items: None,
            target: 0,
            selected: 0,
            scroll: 0.0,
            row_height: scale.y * LISTCARS_ROW_HEIGHT,
        }
    }
}

/// Factory for `GM_ListCars` (`G_Factory<GM_ListCars>`).
pub struct GmListCarsFactory;

impl GmListCarsFactory {
    /// Port of `G_Factory<GM_ListCars>::MakeDup` (`Game.exe` RVA `0x1df650`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make_dup(component: &GmComponent, screen_scale: Vec2) -> GmListCars {
        let scale = screen_scale.sanitized();
        let mut base = GmComponent::duplicate_from(component);
        base.comp_type = COMP_TYPE_LIST_CARS;
        GmListCars {
            base,
            items: None,
            target: 0,
            selected: 0,
            scroll: 0.0,
            row_height: scale.y * LISTCARS_ROW_HEIGHT,
        }
    }
}

/// `GM_ViewScroll` ('vscr').
#[derive(Debug, Clone, PartialEq)]
pub struct GmViewScroll {
    pub base: GmComponent,
    pub press_x: i32,
    pub press_y: i32,
    pub speed_x: f32,
    pub speed_y: f32,
}

/// Factory for `GM_ViewScroll` (`G_Factory<GM_ViewScroll>`).
pub struct GmViewScrollFactory;

impl GmViewScrollFactory {
    /// Port of `G_Factory<GM_ViewScroll>::Make` (`Game.exe` RVA `0x1df6e0`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
    ) -> GmViewScroll {
        let mut base = GmComponent::from_design(design, parent_id, screen_scale, text_db);
        base.comp_type = COMP_TYPE_VIEW_SCROLL;
        GmViewScroll {
            base,
            press_x: 0,
            press_y: 0,
            speed_x: 0.0,
            speed_y: 0.0,
        }
    }

    /// Port of `G_Factory<GM_ViewScroll>::MakeDup` (`Game.exe` RVA `0x1df800`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make_dup(component: &GmComponent) -> GmViewScroll {
        let mut base = GmComponent::duplicate_from(component);
        base.comp_type = COMP_TYPE_VIEW_SCROLL;
        GmViewScroll {
            base,
            press_x: 0,
            press_y: 0,
            speed_x: 0.0,
            speed_y: 0.0,
        }
    }
}

/// `GM_TextInput` ('tinp').
#[derive(Debug, Clone, PartialEq)]
pub struct GmTextInput {
    pub base: GmComponent,
}

/// Factory for `GM_TextInput` (`G_Factory<GM_TextInput>`).
pub struct GmTextInputFactory;

impl GmTextInputFactory {
    /// Port of `G_Factory<GM_TextInput>::Make` (`Game.exe` RVA `0x1df880`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
    ) -> GmTextInput {
        let mut base = GmComponent::from_design(design, parent_id, screen_scale, text_db);
        base.comp_type = COMP_TYPE_TEXT_INPUT;
        GmTextInput { base }
    }

    /// Port of `G_Factory<GM_TextInput>::MakeDup` (`Game.exe` RVA `0x1df940`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make_dup(component: &GmComponent) -> GmTextInput {
        let mut base = GmComponent::duplicate_from(component);
        base.comp_type = COMP_TYPE_TEXT_INPUT;
        GmTextInput { base }
    }
}

/// `GM_StaticTextBig` ('stxb'): multi-line wrapped text buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextBig {
    pub base: GmComponent,
    pub lines: u32,
    pub buffer: String,
}

impl GmStaticTextBig {
    pub fn clear(&mut self) {
        self.lines = 0;
        self.buffer.clear();
    }

    /// Mirrors `GM_StaticTextBig::AddText`: appends wrapped lines ending in `'~'`
    /// without exceeding `STATICTEXTBIG_LIMIT` bytes, incrementing `lines` once on
    /// entry and once per line break (dropping `' '` or `'~'` at the break).
    pub fn add_text(&mut self, text: Option<&str>, metrics: FontMetrics) {
        let Some(mut rest) = text else {
            return;
        };
        self.lines = self.lines.saturating_add(1);
        for _ in 0..MAX_WRAP_ITERATIONS {
            let Some(brk) = find_line_break(rest, self.base.sx, self.base.sy, metrics) else {
                break;
            };
            let segment = &rest[..brk];
            if self.buffer.len().saturating_add(segment.len()) > STATICTEXTBIG_LIMIT {
                return;
            }
            self.buffer.push_str(segment);
            self.buffer.push('~');
            let tail = &rest[brk..];
            if tail.is_empty() {
                return;
            }
            if let Some(stripped) = tail.strip_prefix(' ').or_else(|| tail.strip_prefix('~')) {
                rest = stripped;
            } else {
                rest = tail;
            }
            self.lines = self.lines.saturating_add(1);
        }
    }

    pub fn set_text(&mut self, text: Option<&str>, metrics: FontMetrics) {
        self.clear();
        self.add_text(text, metrics);
    }

    /// Port of `GM_StaticTextBig::GetFloat` (`Game.exe` RVA `0x1dfc10`,
    /// `game/ui/g_m_comps2.h`).
    ///
    /// Returns the total rendered height `lines * sy`.
    pub fn get_float(&self) -> f32 {
        sanitize_finite(
            (self.lines as f32) * sanitize_finite(self.base.sy, 0.0),
            0.0,
        )
    }
}

/// Factory for `GM_StaticTextBig` (`G_Factory<GM_StaticTextBig>`).
pub struct GmStaticTextBigFactory;

impl GmStaticTextBigFactory {
    /// Port of `G_Factory<GM_StaticTextBig>::Make` (`Game.exe` RVA `0x1df9a0`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
        metrics: FontMetrics,
    ) -> GmStaticTextBig {
        let mut base = GmComponent::from_design(design, parent_id, screen_scale, text_db);
        base.comp_type = COMP_TYPE_STATIC_TEXT_BIG;
        let initial_text = base.text.clone();
        let mut comp = GmStaticTextBig {
            base,
            lines: 0,
            buffer: String::new(),
        };
        comp.set_text(initial_text.as_deref(), metrics);
        comp
    }

    /// Port of `G_Factory<GM_StaticTextBig>::MakeDup` (`Game.exe` RVA `0x1dfc70`,
    /// `game/ui/g_m_comps2.h`).
    pub fn make_dup(component: &GmComponent, metrics: FontMetrics) -> GmStaticTextBig {
        let mut base = GmComponent::duplicate_from(component);
        base.comp_type = COMP_TYPE_STATIC_TEXT_BIG;
        let initial_text = base.text.clone();
        let mut comp = GmStaticTextBig {
            base,
            lines: 0,
            buffer: String::new(),
        };
        comp.set_text(initial_text.as_deref(), metrics);
        comp
    }
}

/// Cell within `GM_Grid` (`GM_GridCell`, 0x4c bytes in `Game.exe`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmGridCell {
    pub text: String,
    pub color: u32,
    pub size: f32,
    pub flags: u32,
}

/// Error returned when `GmGrid::create` rejects oversized/invalid grid dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridCreateError {
    TooManyRows,
    TooManyCols,
    TooManyCells,
    AllocationFailed,
}

/// `GM_Grid` ('grid'): scrollable tabular grid component (`game/ui/g_m_compsm.{h,cpp}`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmGrid {
    pub base: GmComponent,
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<GmGridCell>,
    pub row_heights: Vec<f32>,
    pub col_widths: Vec<f32>,
    pub scroll_max: f32,
    pub scroll: f32,
    pub bar_width: f32,
}

impl GmGrid {
    /// Port of `GM_Grid::Create` (`Game.exe` RVA `0x1dfe00`, `game/ui/g_m_compsm.cpp`).
    ///
    /// Allocates `rows` x `cols` cells (with defensive caps and atomic staging),
    /// splits the grid width across `cols`, scales row height by `screen_scale_y`,
    /// populates every cell with the grid's text/font/alignment, and updates
    /// `scroll_max`.
    pub fn create(
        &mut self,
        rows: u32,
        cols: u32,
        size: f32,
        color: u32,
        screen_scale_y: f32,
    ) -> Result<(), GridCreateError> {
        if rows > MAX_GRID_ROWS {
            return Err(GridCreateError::TooManyRows);
        }
        if cols > MAX_GRID_COLS {
            return Err(GridCreateError::TooManyCols);
        }
        let rows_usize = rows as usize;
        let cols_usize = cols as usize;
        let total_cells = rows_usize
            .checked_mul(cols_usize)
            .ok_or(GridCreateError::TooManyCells)?;
        if total_cells > MAX_GRID_CELLS {
            return Err(GridCreateError::TooManyCells);
        }

        let scaled_size = sanitize_finite(size, 0.0) * sanitize_finite(screen_scale_y, 1.0);
        let grid_sx = sanitize_finite(self.base.sx, 0.0);
        let col_w = if cols > 0 {
            sanitize_finite(grid_sx / (cols as f32), 0.0)
        } else {
            0.0
        };

        let mut new_col_widths = Vec::new();
        new_col_widths
            .try_reserve_exact(cols_usize)
            .map_err(|_| GridCreateError::AllocationFailed)?;
        new_col_widths.resize(cols_usize, col_w);

        let mut new_row_heights = Vec::new();
        new_row_heights
            .try_reserve_exact(rows_usize)
            .map_err(|_| GridCreateError::AllocationFailed)?;
        new_row_heights.resize(rows_usize, scaled_size);

        let cell_text = self
            .base
            .text
            .as_deref()
            .map(|t| truncate_utf8_bytes(t, GRID_CELL_TEXT_SIZE.saturating_sub(1)).to_string())
            .unwrap_or_default();
        let cell_flags = self.base.flags & (COMPF_FONT | COMPF_TEXT_RIGHT | COMPF_TEXT_CENTER);

        let mut new_cells = Vec::new();
        new_cells
            .try_reserve_exact(total_cells)
            .map_err(|_| GridCreateError::AllocationFailed)?;
        for _ in 0..total_cells {
            new_cells.push(GmGridCell {
                text: cell_text.clone(),
                color,
                size: scaled_size,
                flags: cell_flags,
            });
        }

        // Atomic commit after all staging allocations succeed.
        self.rows = rows;
        self.cols = cols;
        self.col_widths = new_col_widths;
        self.row_heights = new_row_heights;
        self.cells = new_cells;
        self.update_scroll_max();
        Ok(())
    }

    /// Port of `GM_Grid::UpdateScrollMax` (`Game.exe` RVA `0x1e0340`,
    /// `game/ui/g_m_compsm.cpp`).
    ///
    /// Computes `scroll_max = sum(row_heights[0..rows]) - sy`.
    pub fn update_scroll_max(&mut self) {
        let count = (self.rows as usize).min(self.row_heights.len());
        let mut height = 0.0_f32;
        for &h in &self.row_heights[..count] {
            height += sanitize_finite(h, 0.0);
        }
        self.scroll_max = sanitize_finite(height - sanitize_finite(self.base.sy, 0.0), 0.0);
    }
}

/// Factory for `GM_Grid` (`G_Factory<GM_Grid>`).
pub struct GmGridFactory;

impl GmGridFactory {
    /// Port of `G_Factory<GM_Grid>::Make` (`Game.exe` RVA `0x1e0360`,
    /// `game/ui/g_m_compsm.h`).
    pub fn make(
        design: &GmDesignStruct,
        parent_id: Option<u32>,
        screen_scale: Vec2,
        text_db: &TextDatabase,
    ) -> GmGrid {
        let scale = screen_scale.sanitized();
        let mut base = GmComponent::from_design(design, parent_id, scale, text_db);
        base.comp_type = COMP_TYPE_GRID;
        base.flags |= COMPF_ACTIVATABLE | COMPF_MOUSE_CAPTURE;
        let mut grid = GmGrid {
            base,
            rows: 0,
            cols: 0,
            cells: Vec::new(),
            row_heights: Vec::new(),
            col_widths: Vec::new(),
            scroll_max: 100.0,
            scroll: 0.0,
            bar_width: scale.x * SCROLL_BAR_WIDTH,
        };
        // 5x5 default grid matches `GM_Grid::GM_Grid(design, parent)`.
        let _ = grid.create(
            GRID_DEFAULT_ROWS,
            GRID_DEFAULT_COLS,
            GRID_DEFAULT_ROW_SIZE,
            GRID_DEFAULT_COLOR,
            scale.y,
        );
        grid.bar_width = scale.x * SCROLL_BAR_WIDTH;
        grid
    }

    /// Port of `G_Factory<GM_Grid>::MakeDup` (`Game.exe` RVA `0x1e05a0`,
    /// `game/ui/g_m_compsm.h`).
    ///
    /// Mirrors `GM_Grid::GM_Grid(GM_Component *)`: copies base fields and sets
    /// `bar_width`, leaving the copy with no cells.
    pub fn make_dup(component: &GmComponent, screen_scale: Vec2) -> GmGrid {
        let scale = screen_scale.sanitized();
        let mut base = GmComponent::duplicate_from(component);
        base.comp_type = COMP_TYPE_GRID;
        GmGrid {
            base,
            rows: 0,
            cols: 0,
            cells: Vec::new(),
            row_heights: Vec::new(),
            col_widths: Vec::new(),
            scroll_max: 0.0,
            scroll: 0.0,
            bar_width: scale.x * SCROLL_BAR_WIDTH,
        }
    }
}

// ---------------------------------------------------------------------------
// Shared menu state & menu-manager runtime context
// ---------------------------------------------------------------------------

/// Shared menu resource pool & lifetime counter (`GM_Menu::menuCount` and
/// `LoadResources` / `UnloadResources`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuResourcePool {
    pub menu_count: i32,
    pub resources_loaded: bool,
    pub load_calls: u32,
    pub unload_calls: u32,
}

impl MenuResourcePool {
    pub fn on_menu_constructed(&mut self) {
        if self.menu_count == 0 {
            self.resources_loaded = true;
            self.load_calls = self.load_calls.saturating_add(1);
        }
        self.menu_count = self.menu_count.saturating_add(1);
    }

    pub fn on_menu_destroyed(&mut self) {
        self.menu_count = self.menu_count.saturating_sub(1);
        if self.menu_count <= 0 {
            self.resources_loaded = false;
            self.unload_calls = self.unload_calls.saturating_add(1);
            self.menu_count = 0;
        }
    }
}

/// Description of a child menu opened via `GM_Menu::MenuOpen`.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenedChildMenu {
    FreeRideTrack {
        open_id: u32,
    },
    SelectCarManufacturer {
        open_id: u32,
        race_cars: u32,
    },
    FreeRideStart {
        open_id: u32,
        track: u32,
    },
    SelectCarModel {
        open_id: u32,
        manufacturer: u32,
    },
    ProfileCreate {
        open_id: u32,
        initial_name: String,
    },
    ProfileDelete {
        open_id: u32,
    },
    MessageBox {
        open_id: u32,
        text_id: u32,
        title_id: u32,
    },
    SingleRace {
        open_id: u32,
    },
    SingleRaceSecond {
        open_id: u32,
    },
    Championship {
        open_id: u32,
    },
    SelectInRound {
        open_id: u32,
        champ_index: u32,
        text_id: u32,
    },
    ChampionshipRace {
        open_id: u32,
    },
}

/// Core `GM_Menu` state embedded inside every ported menu screen.
#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuState {
    pub flags: u32,
    pub closing: bool,
    pub close_code: i32,
    pub open_id: u32,
    pub active_id: Option<u32>,
    pub components: Vec<GmComponent>,
    pub opened_children: Vec<OpenedChildMenu>,
    pub closed_all: Option<(i32, u32)>,
    pub exchange_count: u32,
}

impl Default for GmMenuState {
    fn default() -> Self {
        Self::new()
    }
}

impl GmMenuState {
    pub fn new() -> Self {
        Self {
            flags: MENUF_DRAW_PARENT,
            closing: false,
            close_code: 0,
            open_id: 0,
            active_id: None,
            components: Vec::new(),
            opened_children: Vec::new(),
            closed_all: None,
            exchange_count: 0,
        }
    }

    pub fn add_component(&mut self, comp: GmComponent) {
        self.components.push(comp);
    }

    pub fn find_component(&self, id: u32) -> Option<&GmComponent> {
        self.components.iter().find(|c| c.id == id)
    }

    pub fn find_component_mut(&mut self, id: u32) -> Option<&mut GmComponent> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    /// Mirrors `GM_Menu::SetDisabled(id, enabled)`: `true` sets `COMPF_ENABLED`,
    /// `false` clears it.
    pub fn set_disabled(&mut self, id: u32, enabled: bool) {
        if let Some(c) = self.find_component_mut(id) {
            if enabled {
                c.flags |= COMPF_ENABLED;
            } else {
                c.flags &= !COMPF_ENABLED;
            }
        }
    }

    /// Mirrors `GM_Menu::SetHidden(id, visible)`: `true` sets `COMPF_VISIBLE`,
    /// `false` clears it.
    pub fn set_hidden(&mut self, id: u32, visible: bool) {
        if let Some(c) = self.find_component_mut(id) {
            if visible {
                c.flags |= COMPF_VISIBLE;
            } else {
                c.flags &= !COMPF_VISIBLE;
            }
        }
    }

    pub fn delete_component(&mut self, id: u32) {
        self.components.retain(|c| c.id != id);
        if self.active_id == Some(id) {
            self.active_id = None;
        }
    }

    pub fn set_text_id(&mut self, id: u32, text_id: u32, text_db: &TextDatabase) {
        if let Some(c) = self.find_component_mut(id) {
            c.text_id = text_id;
            c.text = if text_id != 0 {
                Some(text_db.get_text(text_id).to_string())
            } else {
                None
            };
        }
    }

    pub fn get_text_id(&self, id: u32) -> u32 {
        self.find_component(id).map(|c| c.text_id).unwrap_or(0)
    }

    pub fn set_text(&mut self, id: u32, text: impl Into<String>) {
        if let Some(c) = self.find_component_mut(id) {
            c.text = Some(text.into());
        }
    }

    pub fn set_string(&mut self, id: u32, value: impl Into<String>) {
        if let Some(c) = self.find_component_mut(id) {
            c.string_val = Some(value.into());
        }
    }

    pub fn set_float(&mut self, id: u32, value: f32) {
        if let Some(c) = self.find_component_mut(id) {
            c.float_val = sanitize_finite(value, 0.0);
        }
    }

    pub fn get_float(&self, id: u32) -> f32 {
        self.find_component(id).map(|c| c.float_val).unwrap_or(0.0)
    }

    pub fn get_bool(&self, id: u32) -> bool {
        self.find_component(id).map(|c| c.bool_val).unwrap_or(false)
    }

    pub fn set_range_dword(&mut self, id: u32, min: u32, max: u32) {
        if let Some(c) = self.find_component_mut(id) {
            c.range_dword = (min, max);
        }
    }

    /// Mirrors `GM_Menu::ActivateByID`.
    pub fn activate_by_id(&mut self, id: u32) {
        if let Some(prev_id) = self.active_id {
            if let Some(prev) = self.find_component_mut(prev_id) {
                prev.flags &= !COMPF_ACTIVE;
            }
        }
        self.active_id = None;
        if let Some(target) = self.find_component_mut(id) {
            let can_activate = (target.flags & COMPF_ENABLED) != 0
                && (target.flags & COMPF_VISIBLE) != 0
                && (target.flags & COMPF_ACTIVATABLE) != 0;
            if can_activate {
                target.flags |= COMPF_ACTIVE;
                self.active_id = Some(id);
            }
        }
    }

    /// Mirrors `GM_Menu::PridejComponentPod`: duplicates `id` right below it
    /// with `new_id`, grows `grow_id`, and shifts `move_id1..=3` downward by `sy`.
    pub fn pridej_component_pod(
        &mut self,
        id: u32,
        new_id: u32,
        grow_id: u32,
        move_id1: u32,
        move_id2: u32,
        move_id3: u32,
    ) {
        let Some(src) = self.find_component(id).cloned() else {
            return;
        };
        let mut dup = GmComponent::duplicate_from(&src);
        let src_rel_y = sanitize_finite(src.rel_y, 0.0);
        let src_y = sanitize_finite(src.y, 0.0);
        let src_sy = sanitize_finite(src.sy, 0.0);
        dup.rel_y = sanitize_finite(src_rel_y + src_sy, src_rel_y);
        dup.y = sanitize_finite(src_y + src_sy, src_y);
        dup.sy = src_sy;
        dup.id = new_id;
        let delta_y = src_sy;
        self.components.push(dup);

        if grow_id != 0 {
            if let Some(win) = self.find_component_mut(grow_id) {
                let win_sy = sanitize_finite(win.sy, 0.0);
                win.sy = sanitize_finite(win_sy + delta_y, win_sy);
            }
        }
        for move_id in [move_id1, move_id2, move_id3] {
            if move_id != 0 {
                if let Some(c) = self.find_component_mut(move_id) {
                    let c_rel_y = sanitize_finite(c.rel_y, 0.0);
                    c.rel_y = sanitize_finite(c_rel_y + delta_y, c_rel_y);
                }
            }
        }
    }

    pub fn menu_open(&mut self, child: OpenedChildMenu) {
        self.opened_children.push(child);
    }

    pub fn menu_close(&mut self, code: i32) {
        self.closing = true;
        self.close_code = code;
    }

    pub fn menu_close_all(&mut self, code: i32, result: u32) {
        self.closing = true;
        self.close_code = code;
        self.closed_all = Some((code, result));
    }

    pub fn menu_exchange(&mut self) {
        self.exchange_count = self.exchange_count.saturating_add(1);
    }
}

// ---------------------------------------------------------------------------
// Game settings, car database, inventory & racing context structs
// ---------------------------------------------------------------------------

/// Audio/video & profile settings (`mafiaLoadSave.GetSettings()`).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioVideoSettings {
    pub sound_volume: f32,
    pub music_volume: f32,
    pub car_volume: f32,
    pub speech_volume: f32,
    pub gamma: f32,
    pub blood_level: f32,
}

impl Default for AudioVideoSettings {
    fn default() -> Self {
        Self {
            sound_volume: 1.0,
            music_volume: 0.8,
            car_volume: 1.0,
            speech_volume: 1.0,
            gamma: 0.5,
            blood_level: 1.0,
        }
    }
}

/// Active mission video options (`act_mission->GetOptions()`).
#[derive(Debug, Clone, PartialEq)]
pub struct MissionOptions {
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub game_effects: u32,
    pub game_sounds: u32,
    pub shadows: u32,
    pub particles: u32,
}

impl Default for MissionOptions {
    fn default() -> Self {
        Self {
            level_of_detail: 1.2,
            draw_distance: 0.65,
            game_effects: 2,
            game_sounds: 2,
            shadows: 3,
            particles: 2,
        }
    }
}

/// Free Ride choices stored by `G_LoadSaveClass::FreerideStoreA` / `FreerideStoreB`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeRideStoredState {
    pub car: u32,
    pub flags: u32,
    pub location: u32,
    pub traffic_density: f32,
    pub pedestrian_density: f32,
    pub police_density: f32,
}

/// Profile / load-save facade (`mafiaLoadSave`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoadSaveState {
    pub settings: AudioVideoSettings,
    pub freeride_enabled: u32,
    pub freeride_enabled_cars: u32,
    pub race_cars_enabled: u32,
    pub freeride_stored: FreeRideStoredState,
    pub profiles: Vec<String>,
}

impl LoadSaveState {
    pub fn freeride_store_a(
        &mut self,
        car: u32,
        flags: u32,
        traffic: f32,
        pedestrians: f32,
        police: f32,
    ) {
        self.freeride_stored.car = car;
        self.freeride_stored.flags = flags;
        self.freeride_stored.traffic_density = sanitize_finite(traffic, 1.0);
        self.freeride_stored.pedestrian_density = sanitize_finite(pedestrians, 1.0);
        self.freeride_stored.police_density = sanitize_finite(police, 1.0);
    }

    pub fn freeride_store_b(&mut self, location: u32) {
        self.freeride_stored.location = location;
    }
}

/// Car entry in `G_CarDatabase`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarDbEntry {
    pub name: String,
    pub manufacturer: u32,
    pub race_cars_mask: u32,
    pub car_class: u32,
    pub freeride_mask: u32,
}

/// Car database facade (`mafiaCarDatabase`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarDatabase {
    pub cars: Vec<CarDbEntry>,
    pub details_loaded: bool,
}

impl CarDatabase {
    pub fn num_cars(&self) -> u32 {
        self.cars.len().min(u32::MAX as usize) as u32
    }

    pub fn load_details(&mut self) {
        self.details_loaded = true;
    }

    pub fn get_car_name(&self, car_descriptor: u32) -> &str {
        let idx = (car_descriptor & CAR_INDEX_MASK) as usize;
        self.cars.get(idx).map(|c| c.name.as_str()).unwrap_or("")
    }

    pub fn get_car(&self, car_descriptor: u32) -> Option<&CarDbEntry> {
        let idx = (car_descriptor & CAR_INDEX_MASK) as usize;
        self.cars.get(idx)
    }

    pub fn get_cars_by_manufacturer(&self, manufacturer: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for (idx, car) in self.cars.iter().enumerate() {
            if idx > 0 && car.manufacturer == manufacturer {
                out.push(idx as u32);
            }
        }
        out
    }

    pub fn is_enabled_for_race(&self, car_descriptor: u32, mask: u32) -> bool {
        let idx = (car_descriptor & CAR_INDEX_MASK) as usize;
        self.cars
            .get(idx)
            .map(|c| (c.race_cars_mask & mask) != 0)
            .unwrap_or(false)
    }

    pub fn is_enabled_for_championship(&self, car_descriptor: u32, mask: u32) -> bool {
        let idx = (car_descriptor & CAR_INDEX_MASK) as usize;
        self.cars
            .get(idx)
            .map(|c| (c.car_class & mask) != 0)
            .unwrap_or(false)
    }

    pub fn is_enabled_for_freeride(&self, car_descriptor: u32, mask: u32) -> bool {
        let idx = (car_descriptor & CAR_INDEX_MASK) as usize;
        self.cars
            .get(idx)
            .map(|c| (c.freeride_mask & mask) != 0)
            .unwrap_or(false)
    }

    /// Mirrors `G_CarDatabase::GetCarParams`.
    pub fn get_car_params(&self, car_descriptor: u32) -> (bool, u32, u32, u32) {
        let index = car_descriptor & CAR_INDEX_MASK;
        if (index as usize) >= self.cars.len() {
            return (false, 0, 0, 0);
        }
        let variant = (car_descriptor >> CAR_VARIANT_SHIFT) & 0xff;
        // Original clears CAR_LEVEL_MASK before extracting level, so level is 0.
        (true, index, 0, variant)
    }

    /// Mirrors `G_CarDatabase::GetIDByParams(car, level, color)`.
    pub fn get_id_by_params(&self, car_descriptor: u32, _level: u32, color: u32) -> u32 {
        (car_descriptor & CAR_INDEX_MASK) | ((color & 0xff) << CAR_VARIANT_SHIFT)
    }
}

/// Item table entry (`S_item_def`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemDef {
    pub flags: u32,
    pub ammo_max: i32,
    pub spare_max: i32,
}

/// Carried/ground game item (`S_GameItem`), tagged with a safe instance `uid`
/// so pointer identity in `GM_ItemPickUp::PickUp` is preserved without raw pointers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameItem {
    pub uid: u64,
    pub id: u16,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
}

/// Actor inventory (`G_Inventory`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameInventory {
    pub right_hand: GameItem,
    pub pockets: [GameItem; INVENTORY_POCKETS],
    pub big_weapon: GameItem,
    pub car_item: GameItem,
    pub items: Vec<GameItem>,
    pub in_car: bool,
}

impl GameInventory {
    /// Removes the first slot matching `uid` (mirrors `G_Inventory::RemoveByPtr`).
    pub fn remove_by_uid(&mut self, uid: u64) -> bool {
        if self.right_hand.uid == uid && self.right_hand.id != 0 {
            self.right_hand = GameItem::default();
            return true;
        }
        for pocket in &mut self.pockets {
            if pocket.uid == uid && pocket.id != 0 {
                *pocket = GameItem::default();
                return true;
            }
        }
        if self.big_weapon.uid == uid && self.big_weapon.id != 0 {
            self.big_weapon = GameItem::default();
            return true;
        }
        if self.car_item.uid == uid && self.car_item.id != 0 {
            self.car_item = GameItem::default();
            return true;
        }
        if let Some(pos) = self.items.iter().position(|it| it.uid == uid) {
            self.items.remove(pos);
            return true;
        }
        false
    }
}

/// Championship entry (`C_championship`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChampionshipInfo {
    pub id: u32,
    pub car_classes: u32,
}

/// Racing subsystem facade (`CRacing`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RacingContext {
    pub race_type: u32,
    pub champs: Vec<ChampionshipInfo>,
    pub current_champ_id: Option<u32>,
    pub results_visible: bool,
}

impl RacingContext {
    pub fn current_champ(&self) -> Option<&ChampionshipInfo> {
        let target = self.current_champ_id?;
        self.champs.iter().find(|c| c.id == target)
    }

    pub fn current_champ_index(&self) -> u32 {
        let Some(target) = self.current_champ_id else {
            return self.champs.len().min(u32::MAX as usize) as u32;
        };
        let mut index = 0_u32;
        for champ in &self.champs {
            if champ.id == target {
                break;
            }
            index = index.saturating_add(1);
        }
        index
    }
}

/// Recorded `IGraph` commands produced by `GM_LoadProgress::Present`.
#[derive(Debug, Clone, PartialEq)]
pub enum RenderCommand {
    ResetRenderProps,
    Clear { color: u32, z: f32, flags: u32 },
    BeginScene,
    SetState { state: u32, value: u32 },
    DrawComponent(DrawCall),
    EndScene,
    Present,
}

/// Minimal `IGraph` command recorder for `GM_LoadProgress::Present`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderDevice {
    pub commands: Vec<RenderCommand>,
}

impl RenderDevice {
    pub fn reset_render_props(&mut self) {
        self.commands.push(RenderCommand::ResetRenderProps);
    }

    pub fn clear(&mut self, color: u32, z: f32, flags: u32) {
        self.commands.push(RenderCommand::Clear {
            color,
            z: sanitize_finite(z, 1.0),
            flags,
        });
    }

    pub fn begin_scene(&mut self) {
        self.commands.push(RenderCommand::BeginScene);
    }

    pub fn set_state(&mut self, state: u32, value: u32) {
        self.commands.push(RenderCommand::SetState { state, value });
    }

    pub fn end_scene(&mut self) {
        self.commands.push(RenderCommand::EndScene);
    }

    pub fn present(&mut self) {
        self.commands.push(RenderCommand::Present);
    }
}

// ---------------------------------------------------------------------------
// Menu screens from game/ui/g_m_func.{h,cpp}
// ---------------------------------------------------------------------------

/// `GM_OptionsAudioVideo` ("optionsa").
#[derive(Debug, Clone, PartialEq)]
pub struct GmOptionsAudioVideo {
    pub menu: GmMenuState,
}

impl Default for GmOptionsAudioVideo {
    fn default() -> Self {
        let mut menu = GmMenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self { menu }
    }
}

impl GmOptionsAudioVideo {
    /// Port of `GM_OptionsAudioVideo::OnCreate` (`Game.exe` RVA `0x1e0bc0`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_create(
        &mut self,
        settings: &AudioVideoSettings,
        mission_options: &MissionOptions,
        text_db: &TextDatabase,
    ) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        self.menu.set_float(OPTIONSA_SOUNDS, settings.sound_volume);
        self.menu.set_float(OPTIONSA_MUSIC, settings.music_volume);
        self.menu.set_float(OPTIONSA_CARS, settings.car_volume);
        self.menu.set_float(OPTIONSA_SPEECH, settings.speech_volume);
        self.menu.set_float(OPTIONSA_GAMMA, settings.gamma);
        self.menu.set_float(OPTIONSA_BLOOD, settings.blood_level);

        let lod_slider =
            (sanitize_finite(mission_options.level_of_detail, LOD_MIN) - LOD_MIN) / LOD_RANGE;
        let dist_slider = (sanitize_finite(mission_options.draw_distance, DRAW_DISTANCE_MIN)
            - DRAW_DISTANCE_MIN)
            / DRAW_DISTANCE_RANGE;
        self.menu.set_float(OPTIONSA_LEVEL_OF_DETAIL, lod_slider);
        self.menu.set_float(OPTIONSA_DRAW_DISTANCE, dist_slider);

        self.menu
            .set_range_dword(OPTIONSA_GAME_EFFECTS, TEXT_QUALITY_LOW, TEXT_QUALITY_HIGH);
        self.menu.set_text_id(
            OPTIONSA_GAME_EFFECTS,
            TEXT_QUALITY_LOW.saturating_add(mission_options.game_effects),
            text_db,
        );
        self.menu
            .set_range_dword(OPTIONSA_GAME_SOUNDS, TEXT_QUALITY_LOW, TEXT_QUALITY_HIGH);
        self.menu.set_text_id(
            OPTIONSA_GAME_SOUNDS,
            TEXT_QUALITY_LOW.saturating_add(mission_options.game_sounds),
            text_db,
        );
        self.menu.set_range_dword(
            OPTIONSA_SHADOWS,
            TEXT_SHADOWS_VERY_LOW,
            TEXT_SHADOWS_HIGHEST,
        );
        self.menu.set_text_id(
            OPTIONSA_SHADOWS,
            TEXT_SHADOWS_VERY_LOW.saturating_add(mission_options.shadows),
            text_db,
        );
        self.menu
            .set_range_dword(OPTIONSA_PARTICLES, TEXT_QUALITY_LOW, TEXT_QUALITY_HIGH);
        self.menu.set_text_id(
            OPTIONSA_PARTICLES,
            TEXT_QUALITY_LOW.saturating_add(mission_options.particles),
            text_db,
        );
        self.menu.activate_by_id(OPTIONSA_BACK);
        0
    }
}

/// `GM_FreeRide` ("freeride").
#[derive(Debug, Clone, PartialEq)]
pub struct GmFreeRide {
    pub menu: GmMenuState,
    pub track: u32,
    pub car: u32,
}

impl Default for GmFreeRide {
    fn default() -> Self {
        let mut menu = GmMenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self {
            menu,
            track: 0,
            car: 0,
        }
    }
}

impl GmFreeRide {
    /// Port of `GM_FreeRide::OnCreate` (`Game.exe` RVA `0x1e1920`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_create(
        &mut self,
        load_save: &LoadSaveState,
        car_db: &CarDatabase,
        text_db: &TextDatabase,
    ) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        match load_save.freeride_enabled {
            FREERIDE_SMALL_CITY => {
                self.menu.set_disabled(FREERIDE_ROOF, false);
                self.menu.set_disabled(FREERIDE_PAULIE, false);
                self.menu.set_disabled(FREERIDE_SAM, false);
                self.menu.set_disabled(FREERIDE_TRAFFIC, false);
                self.menu.set_disabled(FREERIDE_PEDESTRIANS, false);
                self.menu.set_disabled(FREERIDE_POLICE, false);
                self.menu.delete_component(FREERIDE_ROOF);
            }
            FREERIDE_CITY | FREERIDE_COUNTRYSIDE => {
                self.menu.set_disabled(FREERIDE_PAULIE, false);
                self.menu.set_disabled(FREERIDE_SAM, false);
                self.menu.set_disabled(FREERIDE_TRAFFIC, false);
                self.menu.set_disabled(FREERIDE_PEDESTRIANS, false);
                self.menu.set_disabled(FREERIDE_POLICE, false);
                self.menu.delete_component(FREERIDE_ROOF);
            }
            _ => {}
        }

        self.menu.set_float(FREERIDE_TRAFFIC, 1.0);
        self.menu.set_float(FREERIDE_PEDESTRIANS, 1.0);
        self.menu.set_float(FREERIDE_POLICE, 1.0);
        self.car = FREERIDE_DEFAULT_CAR;
        let car_idx = self.car & CAR_INDEX_MASK;
        if car_idx > 0 && car_idx < car_db.num_cars() {
            self.menu
                .set_text(FREERIDE_CAR, car_db.get_car_name(self.car));
        } else {
            self.menu
                .set_text_id(FREERIDE_CAR, TEXT_NOT_SELECTED, text_db);
        }
        self.track = MAINMENU_FREEITALY;
        self.menu.set_string(FREERIDE_PICTURE, "freeride0.bmp");
        self.menu.activate_by_id(FREERIDE_OK);
        0
    }

    /// Port of `GM_FreeRide::OnClick` (`Game.exe` RVA `0x1e1b40`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_click(&mut self, id: u32, load_save: &mut LoadSaveState) -> i32 {
        match id {
            FREERIDE_TRACK => {
                self.menu
                    .menu_open(OpenedChildMenu::FreeRideTrack { open_id: id });
            }
            FREERIDE_CAR => {
                self.menu.menu_open(OpenedChildMenu::SelectCarManufacturer {
                    open_id: id,
                    race_cars: load_save.race_cars_enabled,
                });
            }
            FREERIDE_BACK => {
                self.menu.menu_close(-1);
            }
            FREERIDE_OK => {
                let chosen = self.track;
                let mut freeride_flags = 0_u32;
                if self.menu.get_bool(FREERIDE_PAULIE) {
                    freeride_flags |= FREERIDE_WINGMAN_PAULIE;
                }
                if self.menu.get_bool(FREERIDE_SAM) {
                    freeride_flags |= FREERIDE_WINGMAN_SAM;
                }
                if self.menu.get_bool(FREERIDE_ROOF) {
                    freeride_flags |= FREERIDE_ROOF_OFF;
                }
                load_save.freeride_store_a(
                    self.car,
                    freeride_flags,
                    self.menu.get_float(FREERIDE_TRAFFIC),
                    self.menu.get_float(FREERIDE_PEDESTRIANS),
                    self.menu.get_float(FREERIDE_POLICE),
                );
                if chosen != MAINMENU_FREEITALY {
                    self.menu.menu_open(OpenedChildMenu::FreeRideStart {
                        open_id: id,
                        track: self.track,
                    });
                } else {
                    load_save.freeride_store_b(1);
                    self.menu.menu_close_all(-1, MAINMENU_FREEITALY);
                }
            }
            _ => {}
        }
        0
    }
}

/// `GM_FreeRideStart` ("freeridestart").
#[derive(Debug, Clone, PartialEq)]
pub struct GmFreeRideStart {
    pub menu: GmMenuState,
    pub track: u32,
}

impl GmFreeRideStart {
    pub fn new(track: u32) -> Self {
        let mut menu = GmMenuState::new();
        menu.flags |= MENUF_UNKNOWN_80000;
        Self { menu, track }
    }

    /// Port of `GM_FreeRideStart::OnCreate` (`Game.exe` RVA `0x1e1f30`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_create(&mut self, text_db: &TextDatabase) -> i32 {
        self.menu.flags &= !MENUF_DRAW_PARENT;
        if self.track >= MAINMENU_FREEKRAJINA && self.track <= MAINMENU_FREEKRAJINANOC {
            self.menu
                .set_text_id(FREERIDESTART_LITTLE_ITALY, TEXT_CHINA_TOWN_EXIT, text_db);
            self.menu
                .set_text_id(FREERIDESTART_CENTRAL_ISLAND, TEXT_DAM, text_db);
            self.menu
                .set_text_id(FREERIDESTART_DOWN_TOWN, TEXT_LAY_BY, text_db);
            self.menu
                .set_text_id(FREERIDESTART_HOBOKEN, TEXT_MOTEL, text_db);
        }
        0
    }
}

/// `GM_SimpleMessage` ("simplemessage").
#[derive(Debug, Clone, PartialEq)]
pub struct GmSimpleMessage {
    pub menu: GmMenuState,
    pub text: String,
    pub text2: Option<String>,
}

impl GmSimpleMessage {
    /// Port of `GM_SimpleMessage::GM_SimpleMessage(char *, char *)`
    /// (`Game.exe` RVA `0x1e1fe0`, `game/ui/g_m_func.cpp`).
    pub fn from_texts(text: &str, text2: Option<&str>) -> Self {
        Self {
            menu: GmMenuState::new(),
            text: text.to_string(),
            text2: text2.map(str::to_string),
        }
    }

    /// Port of `GM_SimpleMessage::GM_SimpleMessage(unsigned int, unsigned int)`
    /// (`Game.exe` RVA `0x1e2020`, `game/ui/g_m_func.cpp`).
    pub fn from_text_ids(text_id: u32, text2_id: u32, text_db: &TextDatabase) -> Self {
        Self {
            menu: GmMenuState::new(),
            text: text_db.get_text(text_id).to_string(),
            text2: text_db.get_text_or_none(text2_id).map(str::to_string),
        }
    }
}

/// `GM_MessageBox` ("messagebox").
#[derive(Debug, Clone, PartialEq)]
pub struct GmMessageBox {
    pub menu: GmMenuState,
    pub text: String,
    pub title: Option<String>,
}

impl GmMessageBox {
    /// Port of `GM_MessageBox::GM_MessageBox` (`Game.exe` RVA `0x1e2180`,
    /// `game/ui/g_m_func.cpp`).
    pub fn new(text_id: u32, title_id: u32, text_db: &TextDatabase) -> Self {
        Self {
            menu: GmMenuState::new(),
            text: text_db.get_text(text_id).to_string(),
            title: text_db.get_text_or_none(title_id).map(str::to_string),
        }
    }
}

/// `GM_QuestionBox` ("questionbox").
#[derive(Debug, Clone, PartialEq)]
pub struct GmQuestionBox {
    pub menu: GmMenuState,
    pub title: String,
    pub text: Option<String>,
}

impl GmQuestionBox {
    /// Port of `GM_QuestionBox::GM_QuestionBox` (`Game.exe` RVA `0x1e2310`,
    /// `game/ui/g_m_func.cpp`).
    pub fn new(title: &str, text: Option<&str>) -> Self {
        Self {
            menu: GmMenuState::new(),
            title: title.to_string(),
            text: text.map(str::to_string),
        }
    }

    /// Port of `GM_QuestionBox::OnCreate` (`Game.exe` RVA `0x1e2350`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_create(&mut self) -> i32 {
        self.menu.set_text(QUESTIONBOX_WINDOW, self.title.clone());
        if let Some(ref question) = self.text {
            self.menu.set_text(QUESTIONBOX_TEXT, question.clone());
        }
        0
    }
}

/// `GM_GameFailed` ("gamefailed").
#[derive(Debug, Clone, PartialEq)]
pub struct GmGameFailed {
    pub menu: GmMenuState,
    pub text_id: u32,
}

impl GmGameFailed {
    /// Port of `GM_GameFailed::GM_GameFailed` (`Game.exe` RVA `0x7a3e0`,
    /// `game/ui/g_m_func.h`).
    pub fn new(text_id: u32) -> Self {
        Self {
            menu: GmMenuState::new(),
            text_id,
        }
    }
}

/// `GM_Inventory` ("inventory" / "inventorycar").
#[derive(Debug, Clone, PartialEq)]
pub struct GmInventory {
    pub menu: GmMenuState,
    pub inventory: GameInventory,
    pub dropped: Vec<GameItem>,
}

impl GmInventory {
    /// Port of `GM_Inventory::GM_Inventory` (`Game.exe` RVA `0x1e2a90`,
    /// `game/ui/g_m_func.cpp`).
    pub fn new(inventory: GameInventory, dropped: Vec<GameItem>) -> Self {
        Self {
            menu: GmMenuState::new(),
            inventory,
            dropped,
        }
    }

    /// Port of `GM_Inventory::SetItem` (`Game.exe` RVA `0x1e2990`,
    /// `game/ui/g_m_func.cpp`).
    pub fn set_item(
        &mut self,
        id: u32,
        _place: u32,
        item: &GameItem,
        item_table: &[ItemDef],
        text_db: &TextDatabase,
    ) {
        let item_id = item.id as usize;
        let formatted = if item_id != 0 && item_id < item_table.len() {
            let flags = item_table[item_id].flags;
            let is_no_merge = (flags & ITEMF_NO_MERGE) != 0;
            let is_not_weapon = (flags & ITEMF_WEAPON) == 0;
            let name = text_db.get_text((item_id as u32).saturating_add(TEXT_ITEM_NAMES));
            self.menu.set_disabled(id, true);
            if is_no_merge || is_not_weapon {
                name.to_string()
            } else {
                format!("{name} ({}/{})", item.ammo_loaded, item.ammo_spare)
            }
        } else {
            self.menu.set_disabled(id, false);
            text_db.get_text(TEXT_EMPTY).to_string()
        };
        self.menu.set_text(id, formatted);
    }
}

/// `GM_ItemPickUp` ("itempickup").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GmItemPickUp {
    pub menu: GmMenuState,
    /// Ordered list of item UIDs displayed by the menu (ground items first,
    /// followed by enemy inventory items).
    pub menu_item_uids: Vec<u64>,
}

impl GmItemPickUp {
    /// Port of `GM_ItemPickUp::PickUp` (`Game.exe` RVA `0x1e3560`,
    /// `game/ui/g_m_func.cpp`).
    ///
    /// Resolves `menu_item_uids[idx]`: if it belongs to `items` (ground items),
    /// appends it to `picked` (and `dropped` when `drop` is true) and returns.
    /// Otherwise removes the item from each inventory in `inventories`.
    pub fn pick_up(
        &self,
        idx: usize,
        drop: bool,
        items: &[GameItem],
        inventories: &mut [GameInventory],
        picked: &mut Vec<GameItem>,
        dropped: &mut Vec<GameItem>,
    ) {
        let Some(&target_uid) = self.menu_item_uids.get(idx) else {
            return;
        };
        for item in items {
            if item.uid == target_uid {
                picked.push(*item);
                if drop {
                    dropped.push(*item);
                }
                return;
            }
        }
        for inv in inventories.iter_mut() {
            inv.remove_by_uid(target_uid);
        }
    }
}

/// `GM_GunShop` ("gunshop").
#[derive(Debug, Clone, PartialEq)]
pub struct GmGunShop {
    pub menu: GmMenuState,
    pub inventory: Option<GameInventory>,
    pub weapons: Vec<u32>,
    pub num_weapons: usize,
}

impl GmGunShop {
    /// Port of `GM_GunShop::GM_GunShop` (`Game.exe` RVA `0x7a480`,
    /// `game/ui/g_m_func.h`).
    pub fn new(inventory: Option<GameInventory>) -> Self {
        Self {
            menu: GmMenuState::new(),
            inventory,
            weapons: Vec::new(),
            num_weapons: 0,
        }
    }

    /// Port of `GM_GunShop::OnCreate` (`Game.exe` RVA `0x1e3610`,
    /// `game/ui/g_m_func.cpp`).
    pub fn on_create(&mut self, item_table: &[ItemDef], text_db: &TextDatabase) -> i32 {
        self.weapons.clear();
        self.num_weapons = 0;
        for (i, def) in item_table.iter().enumerate().skip(GAMEITEM_FIRST) {
            if self.num_weapons >= GUNSHOP_MAX_WEAPONS {
                break;
            }
            if (def.flags & ITEMF_NOT_SOLD) == 0 {
                self.weapons.push(i as u32);
                self.num_weapons += 1;
            }
        }
        if self.num_weapons > 0 {
            let mut id = GUNSHOP_WEAPON;
            self.menu
                .set_text_id(id, self.weapons[0].saturating_add(TEXT_ITEM_NAMES), text_db);
            for i in 1..self.num_weapons {
                self.menu.pridej_component_pod(
                    id,
                    id.saturating_add(1),
                    GUNSHOP_WINDOW,
                    GUNSHOP_EXIT,
                    0,
                    0,
                );
                id = id.saturating_add(1);
                self.menu
                    .set_text_id(id, self.weapons[i].saturating_add(TEXT_ITEM_NAMES), text_db);
            }
        } else {
            self.menu.set_disabled(GUNSHOP_WEAPON, false);
        }
        self.refresh_inventory(item_table, text_db);
        0
    }

    /// Port of `GM_GunShop::SetItem` (`Game.exe` RVA `0x1e38e0`,
    /// `game/ui/g_m_func.cpp`).
    ///
    /// Note the leading space in every formatted string and that only
    /// `ITEMF_NO_MERGE` suppresses the `(loaded/spare)` suffix.
    pub fn set_item(
        &mut self,
        id: u32,
        _place: u32,
        item: &GameItem,
        item_table: &[ItemDef],
        text_db: &TextDatabase,
    ) {
        let item_id = item.id as usize;
        let formatted = if item_id != 0 && item_id < item_table.len() {
            let is_no_merge = (item_table[item_id].flags & ITEMF_NO_MERGE) != 0;
            let name = text_db.get_text((item_id as u32).saturating_add(TEXT_ITEM_NAMES));
            self.menu.set_disabled(id, true);
            if is_no_merge {
                format!(" {name}")
            } else {
                format!(" {name} ({}/{})", item.ammo_loaded, item.ammo_spare)
            }
        } else {
            self.menu.set_disabled(id, false);
            format!(" {}", text_db.get_text(TEXT_EMPTY))
        };
        self.menu.set_text(id, formatted);
    }

    /// Port of `GM_GunShop::RefreshInventory` (`Game.exe` RVA `0x1e39c0`,
    /// `game/ui/g_m_func.cpp`).
    pub fn refresh_inventory(&mut self, item_table: &[ItemDef], text_db: &TextDatabase) {
        let Some(inv) = self.inventory.clone() else {
            return;
        };
        self.set_item(GUNSHOP_HAND, 1, &inv.right_hand, item_table, text_db);
        for (i, pocket) in inv.pockets.iter().enumerate() {
            self.set_item(
                GUNSHOP_POCKET.saturating_add(i as u32),
                (i as u32).saturating_add(2),
                pocket,
                item_table,
                text_db,
            );
        }
        self.set_item(GUNSHOP_COAT, 8, &inv.big_weapon, item_table, text_db);
        for i in 0..INVENTORY_ITEMS {
            let comp_id = GUNSHOP_ITEM.saturating_add(i as u32);
            self.menu.set_text_id(comp_id, TEXT_EMPTY, text_db);
            self.menu.set_disabled(comp_id, false);
        }
        for (j, item) in inv.items.iter().take(INVENTORY_ITEMS).enumerate() {
            let comp_id = GUNSHOP_ITEM.saturating_add(j as u32);
            self.menu.set_text_id(
                comp_id,
                (item.id as u32).saturating_add(TEXT_ITEM_NAMES),
                text_db,
            );
            self.menu.set_disabled(comp_id, true);
        }
    }
}

/// Display resolution & Matrox Parhelia mode for menu scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenConfig {
    pub scrn_sx: u32,
    pub scrn_sy: u32,
    pub parhelia_index: u32,
}

impl Default for ScreenConfig {
    fn default() -> Self {
        Self {
            scrn_sx: 800,
            scrn_sy: 600,
            parhelia_index: PARHELIA_NONE,
        }
    }
}

/// `GM_LoadProgress` ("loadprogress").
#[derive(Debug, Clone, PartialEq)]
pub struct GmLoadProgress {
    pub menu: GmMenuState,
    pub mission_part: f32,
    pub title: u32,
    pub mission_name: Option<String>,
    pub destroyed: bool,
}

impl GmLoadProgress {
    /// Port of `GM_LoadProgress::GM_LoadProgress` (`Game.exe` RVA `0x1e3aa0`,
    /// `game/ui/g_m_func.cpp`).
    ///
    /// Computes `menu_screen_scale` according to `screen.parhelia_index` and
    /// registers the menu with `resources`.
    pub fn new(
        title: u32,
        mission_part: f32,
        mission_name: Option<&str>,
        screen: ScreenConfig,
        menu_screen_scale: &mut Vec2,
        resources: &mut MenuResourcePool,
    ) -> Self {
        resources.on_menu_constructed();
        let sx = screen.scrn_sx as f32;
        let sy = screen.scrn_sy as f32;
        menu_screen_scale.x = match screen.parhelia_index {
            PARHELIA_DUAL => sx / 1600.0,
            PARHELIA_TRIPLE => sx / 2400.0,
            _ => sx / 800.0,
        };
        menu_screen_scale.y = sy / 600.0;
        *menu_screen_scale = menu_screen_scale.sanitized();
        Self {
            menu: GmMenuState::new(),
            mission_part: sanitize_finite(mission_part, 0.0),
            title,
            mission_name: mission_name.map(str::to_string),
            destroyed: false,
        }
    }

    /// Port of `GM_LoadProgress::Present` (`Game.exe` RVA `0x1e3d40`,
    /// `game/ui/g_m_func.cpp`).
    pub fn present(&self, device: &mut RenderDevice) {
        device.reset_render_props();
        device.clear(0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
        device.begin_scene();
        device.set_state(DXS_ALPHA, ALPHASTATE_BLEND);
        let mut draw_log = Vec::new();
        for comp in &self.menu.components {
            comp.base_draw(MENUDRAW_ALL, &mut draw_log);
        }
        for call in draw_log {
            device.commands.push(RenderCommand::DrawComponent(call));
        }
        device.end_scene();
        device.present();
    }

    /// Port of `GM_LoadProgress::~GM_LoadProgress` (`Game.exe` RVA `0x1a3c50`,
    /// `game/ui/g_m_func.h`).
    ///
    /// Runs base `GM_Menu::~GM_Menu()`, decrementing `menu_count` and unloading
    /// shared menu resources when the last menu exits.
    pub fn destroy(&mut self, resources: &mut MenuResourcePool) {
        if !self.destroyed {
            self.destroyed = true;
            resources.on_menu_destroyed();
        }
    }

    /// Port of `GM_LoadProgress::scalar deleting destructor` (`Game.exe` RVA
    /// `0x1a3c30`, `game/ui/g_m_func.h`).
    ///
    /// Invokes `destroy` and returns whether heap deallocation (`(flags & 1) != 0`)
    /// was requested.
    pub fn scalar_deleting_destructor(
        &mut self,
        delete_flags: u32,
        resources: &mut MenuResourcePool,
    ) -> bool {
        self.destroy(resources);
        (delete_flags & 1) != 0
    }
}

// ---------------------------------------------------------------------------
// Racing menus from game/ui/g_m_race.cpp
// ---------------------------------------------------------------------------

/// Menu node inside a `RacingMenuStack` built by `GM_Racing::OpenMenuFor*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RacingMenuKind {
    Racing,
    SingleRace,
    SingleRaceSecond,
    Championship,
    SelectInRound { champ_index: u32, text_id: u32 },
    ChampionshipRace,
}

/// Entry on the racing menu stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RacingMenuNode {
    pub kind: RacingMenuKind,
    pub parent: Option<usize>,
    pub open_id: u32,
    pub created: bool,
}

/// Stack returned by `GmRacing::open_menu_for_single_race` and
/// `GmRacing::open_menu_for_championship`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RacingMenuStack {
    pub camera_target_id: u32,
    pub nodes: Vec<RacingMenuNode>,
    pub active_index: usize,
    pub returned_index: usize,
}

/// `GM_Racing` ("racing").
pub struct GmRacing;

impl GmRacing {
    /// Port of `GM_Racing::OpenMenuForSingleRace` (`Game.exe` RVA `0x1e4a70`,
    /// `game/ui/g_m_race.cpp`).
    pub fn open_menu_for_single_race(second: bool) -> RacingMenuStack {
        let mut nodes = vec![
            RacingMenuNode {
                kind: RacingMenuKind::Racing,
                parent: None,
                open_id: 0,
                created: true,
            },
            RacingMenuNode {
                kind: RacingMenuKind::SingleRace,
                parent: Some(0),
                open_id: 0,
                created: true,
            },
        ];
        if second {
            nodes.push(RacingMenuNode {
                kind: RacingMenuKind::SingleRaceSecond,
                parent: Some(1),
                open_id: 0,
                created: true,
            });
            RacingMenuStack {
                camera_target_id: MENUCAM_START,
                nodes,
                active_index: 2,
                returned_index: 2,
            }
        } else {
            RacingMenuStack {
                camera_target_id: MENUCAM_START,
                nodes,
                active_index: 1,
                returned_index: 1,
            }
        }
    }

    /// Port of `GM_Racing::OpenMenuForChampionship` (`Game.exe` RVA `0x1e4ba0`,
    /// `game/ui/g_m_race.cpp`).
    ///
    /// Note: matching `Game.exe`, when `mode > 1`, `GM_ChampionshipRace` is
    /// opened on top of `GM_SelectInRound` (becoming active), while `returned_index`
    /// remains the `GM_SelectInRound` menu pointer (`menu` is not reassigned).
    pub fn open_menu_for_championship(mode: i32, racing: &RacingContext) -> RacingMenuStack {
        let mut nodes = vec![
            RacingMenuNode {
                kind: RacingMenuKind::Racing,
                parent: None,
                open_id: 0,
                created: true,
            },
            RacingMenuNode {
                kind: RacingMenuKind::Championship,
                parent: Some(0),
                open_id: 0,
                created: true,
            },
        ];
        let mut menu_index = 1_usize;
        let mut active_index = 1_usize;
        if mode != 0 {
            let champ_index = racing.current_champ_index();
            let text_id = champ_index.saturating_add(CHAMPIONSHIP_ROUND);
            let round_index = nodes.len();
            nodes.push(RacingMenuNode {
                kind: RacingMenuKind::SelectInRound {
                    champ_index,
                    text_id,
                },
                parent: Some(1),
                open_id: 0,
                created: true,
            });
            menu_index = round_index;
            active_index = round_index;
        }
        if mode > 1 {
            let race_index = nodes.len();
            nodes.push(RacingMenuNode {
                kind: RacingMenuKind::ChampionshipRace,
                parent: Some(menu_index),
                open_id: 0,
                created: true,
            });
            active_index = race_index;
        }
        RacingMenuStack {
            camera_target_id: MENUCAM_START,
            nodes,
            active_index,
            returned_index: menu_index,
        }
    }
}

/// `GM_SelectCarManufacturer` ("selectcarmanufacturer").
#[derive(Debug, Clone, PartialEq)]
pub struct GmSelectCarManufacturer {
    pub menu: GmMenuState,
    pub chosen: u32,
    pub race_cars: u32,
}

impl GmSelectCarManufacturer {
    pub fn new(race_cars: u32) -> Self {
        Self {
            menu: GmMenuState::new(),
            chosen: u32::MAX,
            race_cars,
        }
    }

    /// Port of `GM_SelectCarManufacturer::OnCreate` (`Game.exe` RVA `0x1e5300`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_create(
        &mut self,
        load_save: &LoadSaveState,
        car_db: &CarDatabase,
        racing: Option<&RacingContext>,
    ) -> i32 {
        self.chosen = u32::MAX;
        let freeride_cars = load_save.freeride_enabled_cars | FREERIDE_CARS_Z;
        let race_cars_enabled = if racing.is_some() {
            load_save.race_cars_enabled
        } else {
            self.race_cars
        };
        let champ_classes = match racing {
            Some(r) if r.race_type == RACE_TYPE_CHAMPIONSHIP => {
                r.current_champ().map(|c| c.car_classes).unwrap_or(0)
            }
            _ => u32::MAX,
        };

        for manufacturer in 0..MANUFACTURERS {
            let mut cars = car_db.get_cars_by_manufacturer(manufacturer);
            cars.retain(|&c| car_db.is_enabled_for_race(c, race_cars_enabled));
            cars.retain(|&c| car_db.is_enabled_for_championship(c, champ_classes));
            cars.retain(|&c| car_db.is_enabled_for_freeride(c, freeride_cars));
            let item_id = SELECTCARMANUFACTURER_ITEM.saturating_add(manufacturer);
            self.menu.set_disabled(item_id, !cars.is_empty());
        }
        0
    }
}

/// `GM_SelectCarModel` ("selectcarmodel").
#[derive(Debug, Clone, PartialEq)]
pub struct GmSelectCarModel {
    pub menu: GmMenuState,
    pub manufacturer: u32,
    pub cars: Vec<u32>,
    pub car: u32,
}

impl GmSelectCarModel {
    pub fn new(manufacturer: u32) -> Self {
        Self {
            menu: GmMenuState::new(),
            manufacturer,
            cars: Vec::new(),
            car: 0,
        }
    }

    /// Port of `GM_SelectCarModel::OnCreate` (`Game.exe` RVA `0x1e5630`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_create(
        &mut self,
        load_save: &LoadSaveState,
        car_db: &mut CarDatabase,
        racing: Option<&RacingContext>,
    ) -> i32 {
        car_db.load_details();
        self.cars = car_db.get_cars_by_manufacturer(self.manufacturer);
        let freeride_cars = load_save.freeride_enabled_cars | FREERIDE_CARS_Z;
        let race_cars_enabled = load_save.race_cars_enabled;
        let is_championship = racing
            .map(|r| r.race_type == RACE_TYPE_CHAMPIONSHIP)
            .unwrap_or(false);
        let champ_classes = if is_championship {
            racing
                .and_then(RacingContext::current_champ)
                .map(|c| c.car_classes)
                .unwrap_or(0)
        } else {
            u32::MAX
        };

        let mut id = SELECTCARMODEL_ITEM;
        if !self.cars.is_empty() {
            let mut idx = 0_usize;
            if is_championship {
                while idx < self.cars.len() {
                    let class_ok = car_db
                        .get_car(self.cars[idx])
                        .map(|c| (c.car_class & champ_classes) != 0)
                        .unwrap_or(false);
                    if class_ok {
                        break;
                    }
                    idx += 1;
                }
            }
            if idx < self.cars.len() {
                let first_car = self.cars[idx];
                self.menu
                    .set_text(SELECTCARMODEL_ITEM, car_db.get_car_name(first_car));
                if !car_db.is_enabled_for_race(first_car, race_cars_enabled) {
                    self.menu.set_disabled(SELECTCARMODEL_ITEM, false);
                }
                if !car_db.is_enabled_for_championship(first_car, champ_classes) {
                    self.menu.set_disabled(SELECTCARMODEL_ITEM, false);
                }
                if !car_db.is_enabled_for_freeride(first_car, freeride_cars) {
                    self.menu.set_disabled(SELECTCARMODEL_ITEM, false);
                }

                for &car_id in &self.cars[(idx + 1)..] {
                    if is_championship {
                        let class_ok = car_db
                            .get_car(car_id)
                            .map(|c| (c.car_class & champ_classes) != 0)
                            .unwrap_or(false);
                        if !class_ok {
                            continue;
                        }
                    }
                    self.menu.pridej_component_pod(
                        id,
                        id.saturating_add(1),
                        1,
                        SELECTCARMODEL_BACK,
                        SELECTCARMODEL_LINE,
                        0,
                    );
                    id = id.saturating_add(1);
                    self.menu.set_text(id, car_db.get_car_name(car_id));
                    self.menu.set_disabled(id, true);
                    if !car_db.is_enabled_for_race(car_id, race_cars_enabled) {
                        self.menu.set_disabled(id, false);
                    }
                    if !car_db.is_enabled_for_championship(car_id, champ_classes) {
                        self.menu.set_disabled(id, false);
                    }
                    if !car_db.is_enabled_for_freeride(car_id, freeride_cars) {
                        self.menu.set_disabled(id, false);
                    }
                }
            }
        } else {
            self.menu.set_disabled(SELECTCARMODEL_ITEM, false);
            self.menu
                .set_text(SELECTCARMODEL_ITEM, MISSING_CAR_GROUP_TEXT_UTF8);
        }

        let (_, index, _, _) = car_db.get_car_params(self.car);
        let picture = format!("car{index:02}");
        self.menu.set_string(SELECTCARMODEL_PICTURE, picture);
        0
    }
}

/// `GM_SelectCarModification` ("selectcarmodification").
#[derive(Debug, Clone, PartialEq)]
pub struct GmSelectCarModification {
    pub menu: GmMenuState,
    pub car: u32,
}

impl GmSelectCarModification {
    pub fn new(car: u32) -> Self {
        Self {
            menu: GmMenuState::new(),
            car,
        }
    }

    /// Port of `GM_SelectCarModification::OnClick` (`Game.exe` RVA `0x1e5be0`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_click(&mut self, id: u32, chosen: &mut u32, car_db: &CarDatabase) -> i32 {
        match id {
            SELECTCARMODIFICATION_OK => {
                *chosen = self.car;
                self.menu.menu_close(-1);
            }
            SELECTCARMODIFICATION_BACK => {
                self.menu.menu_close(-1);
            }
            _ => {
                if (SELECTCARMODIFICATION_ITEM..SELECTCARMODIFICATION_ITEM_END).contains(&id) {
                    let color = id - SELECTCARMODIFICATION_ITEM;
                    self.car = car_db.get_id_by_params(self.car, 0, color);
                    *chosen = self.car;
                    self.menu.menu_close(1);
                }
            }
        }
        0
    }
}

/// `GM_ChampionshipResults` ("championshipresults").
#[derive(Debug, Clone, PartialEq)]
pub struct GmChampionshipResults {
    pub menu: GmMenuState,
    pub exchange_timer: u32,
}

impl Default for GmChampionshipResults {
    fn default() -> Self {
        Self {
            menu: GmMenuState::new(),
            exchange_timer: CHAMPIONSHIP_EXCHANGE_INTERVAL_MS,
        }
    }
}

impl GmChampionshipResults {
    /// Port of `GM_ChampionshipResults::OnTick` (`Game.exe` RVA `0x1e7f20`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_tick(&mut self, time: u32, racing: &RacingContext) -> i32 {
        if self.exchange_timer > time {
            self.exchange_timer -= time;
            return 0;
        }
        self.exchange_timer = CHAMPIONSHIP_EXCHANGE_INTERVAL_MS;
        self.menu.menu_exchange();
        self.menu
            .set_hidden(CHAMPRESULTS_WINDOW, racing.results_visible);
        0
    }
}

/// `GM_SelectChampCarManufacturer` ("selectchampcarmanufacturer").
#[derive(Debug, Clone, PartialEq)]
pub struct GmSelectChampCarManufacturer {
    pub menu: GmMenuState,
    pub chosen: u32,
    pub race_cars: u32,
}

impl Default for GmSelectChampCarManufacturer {
    fn default() -> Self {
        Self {
            menu: GmMenuState::new(),
            chosen: u32::MAX,
            race_cars: u32::MAX,
        }
    }
}

impl GmSelectChampCarManufacturer {
    /// Port of `GM_SelectChampCarManufacturer::OnCreate` (`Game.exe` RVA `0x1e80b0`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_create(
        &mut self,
        load_save: &LoadSaveState,
        car_db: &CarDatabase,
        racing: Option<&RacingContext>,
        text_db: &TextDatabase,
    ) -> i32 {
        self.chosen = u32::MAX;
        let _ = load_save.freeride_enabled_cars;
        if racing.is_some() {
            let _ = load_save.race_cars_enabled;
        }
        let classes = match racing {
            Some(r) if r.race_type == RACE_TYPE_CHAMPIONSHIP => {
                r.current_champ().map(|c| c.car_classes).unwrap_or(0)
            }
            _ => u32::MAX,
        };

        let mut id = SELECTCHAMPCAR_FIRST;
        for manufacturer in 0..MANUFACTURERS {
            let mut cars = car_db.get_cars_by_manufacturer(manufacturer);
            cars.retain(|&c| {
                car_db
                    .get_car(c)
                    .map(|entry| (entry.car_class & classes) != 0)
                    .unwrap_or(false)
            });
            if !cars.is_empty() {
                let text_id = TEXT_MANUFACTURER.saturating_add(manufacturer);
                if id == SELECTCHAMPCAR_FIRST {
                    self.menu.set_text_id(id, text_id, text_db);
                    id = id.saturating_add(1);
                } else {
                    self.menu.pridej_component_pod(
                        id.saturating_sub(1),
                        id,
                        SELECTCHAMPCAR_WINDOW,
                        SELECTCHAMPCAR_BACK,
                        SELECTCHAMPCAR_LINE,
                        0,
                    );
                    self.menu.set_text_id(id, text_id, text_db);
                    id = id.saturating_add(1);
                }
            }
        }
        0
    }

    /// Port of `GM_SelectChampCarManufacturer::OnClick` (`Game.exe` RVA `0x1e8260`,
    /// `game/ui/g_m_race.cpp`).
    pub fn on_click(&mut self, id: u32) -> i32 {
        if id != SELECTCHAMPCAR_BACK {
            if (SELECTCHAMPCAR_FIRST..SELECTCHAMPCAR_END).contains(&id) {
                let text_id = self.menu.get_text_id(id);
                let manufacturer = text_id.wrapping_sub(TEXT_MANUFACTURER);
                self.menu.menu_open(OpenedChildMenu::SelectCarModel {
                    open_id: id,
                    manufacturer,
                });
            }
        } else {
            self.menu.menu_close(-1);
        }
        0
    }
}

// ---------------------------------------------------------------------------
// Profile menu from game/ui/g_m_start.cpp
// ---------------------------------------------------------------------------

/// `GM_ProfileSelect` ("profileselect").
#[derive(Debug, Clone, PartialEq)]
pub struct GmProfileSelect {
    pub menu: GmMenuState,
    pub dialog: i32,
    pub new_name: String,
}

impl Default for GmProfileSelect {
    fn default() -> Self {
        Self {
            menu: GmMenuState::new(),
            dialog: PROFILEDIALOG_NONE,
            new_name: String::from("Default"),
        }
    }
}

impl GmProfileSelect {
    /// Port of `GM_ProfileSelect::OnTick` (`Game.exe` RVA `0x1e8760`,
    /// `game/ui/g_m_start.cpp`).
    pub fn on_tick(&mut self, _time: u32, load_save: &LoadSaveState) -> i32 {
        match self.dialog {
            PROFILEDIALOG_CREATE => {
                let capped =
                    truncate_utf8_bytes(&self.new_name, PROFILESELECT_NAME_SIZE.saturating_sub(1))
                        .to_string();
                self.menu.menu_open(OpenedChildMenu::ProfileCreate {
                    open_id: PROFILESELECT_CREATE,
                    initial_name: capped,
                });
            }
            PROFILEDIALOG_DELETE => {
                if load_save.profiles.len() > 1 {
                    self.menu.menu_open(OpenedChildMenu::ProfileDelete {
                        open_id: PROFILESELECT_DELETE,
                    });
                }
            }
            PROFILEDIALOG_EXISTS => {
                self.menu.menu_open(OpenedChildMenu::MessageBox {
                    open_id: 0,
                    text_id: TEXT_PROFILE_EXISTS,
                    title_id: 0,
                });
                self.dialog = PROFILEDIALOG_CREATE;
            }
            _ => {}
        }
        0
    }
}

// ---------------------------------------------------------------------------
// Unit tests covering all 43 Game.exe ports and defensive edge cases
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_comp(id: u32, flags: u32) -> GmComponent {
        GmComponent {
            id,
            comp_type: COMP_TYPE_COMP,
            flags,
            text_id: 0,
            text: None,
            string_val: None,
            x: 10.0,
            y: 20.0,
            sx: 100.0,
            sy: 20.0,
            rel_x: 10.0,
            rel_y: 20.0,
            float_val: 0.0,
            dword_val: 0,
            bool_val: false,
            range_dword: (0, 0),
            parent_id: None,
            children: Vec::new(),
        }
    }

    fn sample_car_db() -> CarDatabase {
        CarDatabase {
            cars: vec![
                CarDbEntry {
                    name: String::from("None"),
                    manufacturer: 0,
                    race_cars_mask: 0,
                    car_class: 0,
                    freeride_mask: 0,
                },
                CarDbEntry {
                    name: String::from("Bolt Ace"),
                    manufacturer: 0,
                    race_cars_mask: 0x01,
                    car_class: 0x01,
                    freeride_mask: FREERIDE_CARS_Z,
                },
                CarDbEntry {
                    name: String::from("Bolt V8"),
                    manufacturer: 0,
                    race_cars_mask: 0x02,
                    car_class: 0x02,
                    freeride_mask: 0x01,
                },
                CarDbEntry {
                    name: String::from("Lassiter V16"),
                    manufacturer: 3,
                    race_cars_mask: 0x01,
                    car_class: 0x04,
                    freeride_mask: FREERIDE_CARS_Z,
                },
            ],
            details_loaded: false,
        }
    }

    #[test]
    fn test_list_cars_view_scroll_text_input_factories() {
        let mut db = TextDatabase::new();
        db.insert(42, "Car Label");
        let scale = Vec2 { x: 1.5, y: 2.0 };
        let design = GmDesignStruct {
            id: 10,
            comp_type: COMP_TYPE_VIEW_SCROLL,
            x: 10.0,
            y: 20.0,
            sx: 200.0,
            sy: 40.0,
            text_id: 42,
            flags: COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVE,
        };

        let vs = GmViewScrollFactory::make(&design, Some(1), scale, &db);
        assert_eq!(vs.base.comp_type, COMP_TYPE_VIEW_SCROLL);
        assert_eq!(vs.base.x, 15.0);
        assert_eq!(vs.base.y, 40.0);
        assert_eq!(vs.base.sx, 300.0);
        assert_eq!(vs.base.sy, 80.0);
        assert_eq!(vs.base.text.as_deref(), Some("Car Label"));
        assert_eq!(vs.speed_x, 0.0);
        assert_eq!(vs.speed_y, 0.0);

        let vs_dup = GmViewScrollFactory::make_dup(&vs.base);
        assert_eq!(vs_dup.base.id, 11);
        assert_eq!(vs_dup.base.flags & COMPF_ACTIVE, 0);
        assert_eq!(vs_dup.speed_x, 0.0);

        let ti = GmTextInputFactory::make(&design, None, scale, &db);
        assert_eq!(ti.base.comp_type, COMP_TYPE_TEXT_INPUT);
        let ti_dup = GmTextInputFactory::make_dup(&ti.base);
        assert_eq!(ti_dup.base.id, 11);
        assert_eq!(ti_dup.base.comp_type, COMP_TYPE_TEXT_INPUT);
        assert_eq!(ti_dup.base.flags & COMPF_ACTIVE, 0);

        let lc_dup = GmListCarsFactory::make_dup(&vs.base, scale);
        assert_eq!(lc_dup.base.id, 11);
        assert_eq!(lc_dup.base.comp_type, COMP_TYPE_LIST_CARS);
        assert_eq!(lc_dup.base.flags & COMPF_ACTIVE, 0);
        assert!(lc_dup.items.is_none());
        assert_eq!(lc_dup.target, 0);
        assert_eq!(lc_dup.selected, 0);
        assert_eq!(lc_dup.row_height, 40.0);
    }

    #[test]
    fn test_static_text_big_make_dup_and_get_float() {
        let mut db = TextDatabase::new();
        db.insert(7, "Alpha~Beta Gamma");
        let design = GmDesignStruct {
            id: 50,
            comp_type: COMP_TYPE_STATIC_TEXT_BIG,
            x: 0.0,
            y: 0.0,
            sx: 500.0,
            sy: 16.0,
            text_id: 7,
            flags: COMPF_VISIBLE,
        };
        let metrics = FontMetrics::default();
        let st = GmStaticTextBigFactory::make(&design, None, Vec2::default(), &db, metrics);
        assert_eq!(st.base.comp_type, COMP_TYPE_STATIC_TEXT_BIG);
        assert_eq!(st.buffer, "Alpha~Beta Gamma~");
        // AddText counts 1 initial + 1 after '~' break = 2 lines.
        assert_eq!(st.lines, 2);
        assert_eq!(st.get_float(), 32.0);

        let dup = GmStaticTextBigFactory::make_dup(&st.base, metrics);
        assert_eq!(dup.base.id, 51);
        assert_eq!(dup.buffer, "Alpha~Beta Gamma~");
        assert_eq!(dup.get_float(), 32.0);
    }

    #[test]
    fn test_grid_factory_create_update_scroll_and_guards() {
        let mut db = TextDatabase::new();
        db.insert(1, "CellText");
        let design = GmDesignStruct {
            id: 20,
            comp_type: COMP_TYPE_GRID,
            x: 0.0,
            y: 0.0,
            sx: 200.0,
            sy: 50.0,
            text_id: 1,
            flags: COMPF_VISIBLE | COMPF_ENABLED | COMPF_TEXT_CENTER | 2,
        };
        let scale = Vec2 { x: 1.25, y: 1.5 };
        let mut grid = GmGridFactory::make(&design, None, scale, &db);
        assert_eq!(grid.rows, 5);
        assert_eq!(grid.cols, 5);
        assert_eq!(grid.cells.len(), 25);
        assert!((grid.bar_width - 25.0).abs() < 1e-4);
        assert!((grid.row_heights[0] - 30.0).abs() < 1e-4);
        assert!((grid.col_widths[0] - 50.0).abs() < 1e-4);
        // 5 * 30.0 - (50.0 * 1.5) = 150.0 - 75.0 = 75.0
        assert!((grid.scroll_max - 75.0).abs() < 1e-4);
        assert_eq!(grid.cells[0].text, "CellText");
        assert_eq!(grid.cells[0].flags, COMPF_TEXT_CENTER | 2);

        // Recreate with 3x2 grid.
        assert!(grid.create(3, 2, 10.0, 0xffff_0000, 1.0).is_ok());
        assert_eq!(grid.cells.len(), 6);
        assert!((grid.scroll_max - (30.0 - 75.0)).abs() < 1e-4);

        // Defensive caps leave existing grid intact (atomic staging).
        assert_eq!(
            grid.create(MAX_GRID_ROWS + 1, 1, 10.0, 0, 1.0),
            Err(GridCreateError::TooManyRows)
        );
        assert_eq!(
            grid.create(1, MAX_GRID_COLS + 1, 10.0, 0, 1.0),
            Err(GridCreateError::TooManyCols)
        );
        assert_eq!(
            grid.create(1000, 100, 10.0, 0, 1.0),
            Err(GridCreateError::TooManyCells)
        );
        assert_eq!(grid.cells.len(), 6);

        // MakeDup produces a grid with no cells.
        let dup = GmGridFactory::make_dup(&grid.base, scale);
        assert_eq!(dup.base.id, 21);
        assert_eq!(dup.rows, 0);
        assert!(dup.cells.is_empty());
        assert!((dup.bar_width - 25.0).abs() < 1e-4);
    }

    #[test]
    fn test_options_audio_video_on_create() {
        let mut db = TextDatabase::new();
        db.insert(TEXT_QUALITY_LOW + 1, "Medium");
        db.insert(TEXT_QUALITY_LOW + 2, "High");
        db.insert(TEXT_SHADOWS_VERY_LOW + 4, "Very High");

        let mut menu = GmOptionsAudioVideo::default();
        for id in [
            OPTIONSA_GAMMA,
            OPTIONSA_SOUNDS,
            OPTIONSA_MUSIC,
            OPTIONSA_CARS,
            OPTIONSA_SPEECH,
            OPTIONSA_BLOOD,
            OPTIONSA_LEVEL_OF_DETAIL,
            OPTIONSA_DRAW_DISTANCE,
            OPTIONSA_GAME_EFFECTS,
            OPTIONSA_GAME_SOUNDS,
            OPTIONSA_SHADOWS,
            OPTIONSA_PARTICLES,
            OPTIONSA_BACK,
        ] {
            menu.menu.add_component(make_comp(
                id,
                COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            ));
        }

        let settings = AudioVideoSettings {
            sound_volume: 0.7,
            music_volume: 0.4,
            car_volume: 0.9,
            speech_volume: 0.6,
            gamma: 0.55,
            blood_level: 0.8,
        };
        let opts = MissionOptions {
            level_of_detail: 1.2,
            draw_distance: 0.65,
            game_effects: 1,
            game_sounds: 2,
            shadows: 4,
            particles: 1,
        };

        assert_eq!(menu.on_create(&settings, &opts, &db), 0);
        assert_eq!(menu.menu.flags & MENUF_DRAW_PARENT, 0);
        assert!((menu.menu.get_float(OPTIONSA_LEVEL_OF_DETAIL) - 0.5).abs() < 1e-5);
        assert!((menu.menu.get_float(OPTIONSA_DRAW_DISTANCE) - 0.5).abs() < 1e-5);
        assert_eq!(
            menu.menu.get_text_id(OPTIONSA_SHADOWS),
            TEXT_SHADOWS_VERY_LOW + 4
        );
        assert_eq!(
            menu.menu
                .find_component(OPTIONSA_GAME_EFFECTS)
                .unwrap()
                .range_dword,
            (TEXT_QUALITY_LOW, TEXT_QUALITY_HIGH)
        );
        assert_eq!(menu.menu.active_id, Some(OPTIONSA_BACK));
    }

    #[test]
    fn test_freeride_on_create_on_click_and_start() {
        let mut db = TextDatabase::new();
        db.insert(TEXT_NOT_SELECTED, "<not selected>");
        db.insert(TEXT_CHINA_TOWN_EXIT, "China Town Exit");
        db.insert(TEXT_DAM, "Dam");
        db.insert(TEXT_LAY_BY, "Lay-by");
        db.insert(TEXT_MOTEL, "Motel");

        let car_db = sample_car_db();
        let mut load_save = LoadSaveState {
            freeride_enabled: FREERIDE_SMALL_CITY,
            race_cars_enabled: 0x0f,
            ..Default::default()
        };

        let mut fr = GmFreeRide::default();
        for id in [
            FREERIDE_ROOF,
            FREERIDE_PAULIE,
            FREERIDE_SAM,
            FREERIDE_TRAFFIC,
            FREERIDE_PEDESTRIANS,
            FREERIDE_POLICE,
            FREERIDE_CAR,
            FREERIDE_PICTURE,
            FREERIDE_OK,
        ] {
            fr.menu.add_component(make_comp(
                id,
                COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            ));
        }

        assert_eq!(fr.on_create(&load_save, &car_db, &db), 0);
        assert!(fr.menu.find_component(FREERIDE_ROOF).is_none());
        assert_eq!(
            fr.menu.find_component(FREERIDE_TRAFFIC).unwrap().flags & COMPF_ENABLED,
            0
        );
        // Default car 0x17 is beyond sample_car_db.num_cars() (4), so falls back to TEXT_NOT_SELECTED.
        assert_eq!(fr.menu.get_text_id(FREERIDE_CAR), TEXT_NOT_SELECTED);
        assert_eq!(
            fr.menu
                .find_component(FREERIDE_PICTURE)
                .unwrap()
                .string_val
                .as_deref(),
            Some("freeride0.bmp")
        );
        assert_eq!(fr.menu.active_id, Some(FREERIDE_OK));

        // Clicking track / car / OK (small city) / OK (countryside) / back.
        fr.on_click(FREERIDE_TRACK, &mut load_save);
        fr.on_click(FREERIDE_CAR, &mut load_save);
        assert_eq!(fr.menu.opened_children.len(), 2);

        fr.menu
            .find_component_mut(FREERIDE_PAULIE)
            .unwrap()
            .bool_val = true;
        fr.on_click(FREERIDE_OK, &mut load_save);
        assert_eq!(load_save.freeride_stored.flags, FREERIDE_WINGMAN_PAULIE);
        assert_eq!(load_save.freeride_stored.location, 1);
        assert_eq!(fr.menu.closed_all, Some((-1, MAINMENU_FREEITALY)));

        fr.track = MAINMENU_FREEKRAJINA;
        fr.on_click(FREERIDE_OK, &mut load_save);
        assert!(matches!(
            fr.menu.opened_children.last(),
            Some(OpenedChildMenu::FreeRideStart {
                track: MAINMENU_FREEKRAJINA,
                ..
            })
        ));

        fr.on_click(FREERIDE_BACK, &mut load_save);
        assert!(fr.menu.closing);
        assert_eq!(fr.menu.close_code, -1);

        // GM_FreeRideStart::OnCreate updates countryside location labels.
        let mut start = GmFreeRideStart::new(MAINMENU_FREEKRAJINANOC);
        for id in [
            FREERIDESTART_LITTLE_ITALY,
            FREERIDESTART_CENTRAL_ISLAND,
            FREERIDESTART_DOWN_TOWN,
            FREERIDESTART_HOBOKEN,
        ] {
            start.menu.add_component(make_comp(id, COMPF_VISIBLE));
        }
        assert_eq!(start.on_create(&db), 0);
        assert_eq!(start.menu.flags & MENUF_DRAW_PARENT, 0);
        assert_eq!(
            start.menu.get_text_id(FREERIDESTART_LITTLE_ITALY),
            TEXT_CHINA_TOWN_EXIT
        );
        assert_eq!(start.menu.get_text_id(FREERIDESTART_HOBOKEN), TEXT_MOTEL);
    }

    #[test]
    fn test_defensive_nan_and_edge_branches() {
        let mut scale = Vec2::default();
        let mut pool = MenuResourcePool::default();
        let mut lp_dual = GmLoadProgress::new(
            0,
            f32::NAN,
            None,
            ScreenConfig {
                scrn_sx: 1600,
                scrn_sy: 600,
                parhelia_index: PARHELIA_DUAL,
            },
            &mut scale,
            &mut pool,
        );
        assert_eq!(lp_dual.mission_part, 0.0);
        assert!((scale.x - 1.0).abs() < 1e-5);
        assert!((scale.y - 1.0).abs() < 1e-5);
        lp_dual.destroy(&mut pool);
        lp_dual.destroy(&mut pool); // idempotent
        assert_eq!(pool.menu_count, 0);

        let mut db = sample_car_db();
        let ls = LoadSaveState::default();
        let mut empty_model = GmSelectCarModel::new(19);
        empty_model.menu.add_component(make_comp(
            SELECTCARMODEL_ITEM,
            COMPF_VISIBLE | COMPF_ENABLED,
        ));
        empty_model
            .menu
            .add_component(make_comp(SELECTCARMODEL_PICTURE, COMPF_VISIBLE));
        assert_eq!(empty_model.on_create(&ls, &mut db, None), 0);
        assert_eq!(
            empty_model
                .menu
                .find_component(SELECTCARMODEL_ITEM)
                .unwrap()
                .text
                .as_deref(),
            Some(MISSING_CAR_GROUP_TEXT_UTF8)
        );
        assert_eq!(
            empty_model
                .menu
                .find_component(SELECTCARMODEL_ITEM)
                .unwrap()
                .flags
                & COMPF_ENABLED,
            0
        );

        let mut mod_menu = GmSelectCarModification::new(2);
        let mut chosen = 0_u32;
        mod_menu.on_click(SELECTCARMODIFICATION_OK, &mut chosen, &db);
        assert_eq!(chosen, 2);
        assert_eq!(mod_menu.menu.close_code, -1);

        // Zero-column grid does not divide by zero.
        let mut g = GmGridFactory::make(
            &GmDesignStruct::default(),
            None,
            Vec2 {
                x: f32::NAN,
                y: f32::INFINITY,
            },
            &TextDatabase::new(),
        );
        assert!(g.create(2, 0, f32::NAN, 0, 1.0).is_ok());
        assert!(g.scroll_max.is_finite());
    }

    #[test]
    fn test_message_question_and_game_failed_menus() {
        let mut db = TextDatabase::new();
        db.insert(10, "Primary");
        db.insert(11, "Secondary");
        db.insert(12, "Title");

        let sm1 = GmSimpleMessage::from_texts("Line 1", Some("Line 2"));
        assert_eq!(sm1.text, "Line 1");
        assert_eq!(sm1.text2.as_deref(), Some("Line 2"));

        let sm2 = GmSimpleMessage::from_text_ids(10, 11, &db);
        assert_eq!(sm2.text, "Primary");
        assert_eq!(sm2.text2.as_deref(), Some("Secondary"));

        let mb = GmMessageBox::new(10, 12, &db);
        assert_eq!(mb.text, "Primary");
        assert_eq!(mb.title.as_deref(), Some("Title"));
        let mb_no_title = GmMessageBox::new(10, 0, &db);
        assert!(mb_no_title.title.is_none());

        let mut qb = GmQuestionBox::new("Delete?", Some("Profile A"));
        qb.menu
            .add_component(make_comp(QUESTIONBOX_WINDOW, COMPF_VISIBLE));
        qb.menu
            .add_component(make_comp(QUESTIONBOX_TEXT, COMPF_VISIBLE));
        assert_eq!(qb.on_create(), 0);
        assert_eq!(
            qb.menu
                .find_component(QUESTIONBOX_WINDOW)
                .unwrap()
                .text
                .as_deref(),
            Some("Delete?")
        );
        assert_eq!(
            qb.menu
                .find_component(QUESTIONBOX_TEXT)
                .unwrap()
                .text
                .as_deref(),
            Some("Profile A")
        );

        let gf = GmGameFailed::new(777);
        assert_eq!(gf.text_id, 777);
        assert_eq!(gf.menu.flags, MENUF_DRAW_PARENT);
    }

    #[test]
    fn test_inventory_pickup_and_gunshop() {
        let mut db = TextDatabase::new();
        db.insert(TEXT_EMPTY, "< empty >");
        db.insert(TEXT_ITEM_NAMES + 2, "Knife");
        db.insert(TEXT_ITEM_NAMES + 3, "Colt 1911");
        db.insert(TEXT_ITEM_NAMES + 4, "Key");

        let table = vec![
            ItemDef::default(),
            ItemDef::default(),
            ItemDef {
                flags: ITEMF_WEAPON | ITEMF_NO_MERGE,
                ammo_max: 0,
                spare_max: 0,
            },
            ItemDef {
                flags: ITEMF_WEAPON,
                ammo_max: 7,
                spare_max: 28,
            },
            ItemDef {
                flags: ITEMF_NOT_SOLD,
                ammo_max: 0,
                spare_max: 0,
            },
        ];

        // GM_Inventory::new + set_item
        let mut inv = GameInventory {
            right_hand: GameItem {
                uid: 100,
                id: 3,
                clip_out: 0,
                ammo_loaded: 7,
                ammo_spare: 14,
            },
            ..Default::default()
        };
        inv.pockets[0] = GameItem {
            uid: 101,
            id: 2,
            clip_out: 0,
            ammo_loaded: 0,
            ammo_spare: 0,
        };
        inv.items.push(GameItem {
            uid: 102,
            id: 4,
            clip_out: 0,
            ammo_loaded: 0,
            ammo_spare: 0,
        });

        let mut inv_menu = GmInventory::new(inv.clone(), Vec::new());
        inv_menu.menu.add_component(make_comp(0x100, COMPF_VISIBLE));
        inv_menu.menu.add_component(make_comp(0x102, COMPF_VISIBLE));
        inv_menu.menu.add_component(make_comp(0x107, COMPF_VISIBLE));
        inv_menu.set_item(0x100, 1, &inv.right_hand, &table, &db);
        inv_menu.set_item(0x102, 3, &inv.pockets[0], &table, &db);
        inv_menu.set_item(0x107, 8, &inv.big_weapon, &table, &db);

        assert_eq!(
            inv_menu.menu.find_component(0x100).unwrap().text.as_deref(),
            Some("Colt 1911 (7/14)")
        );
        assert_eq!(
            inv_menu.menu.find_component(0x102).unwrap().text.as_deref(),
            Some("Knife")
        );
        assert_eq!(
            inv_menu.menu.find_component(0x107).unwrap().text.as_deref(),
            Some("< empty >")
        );
        assert_eq!(
            inv_menu.menu.find_component(0x107).unwrap().flags & COMPF_ENABLED,
            0
        );

        // GM_ItemPickUp::PickUp (ground item vs enemy inventory item)
        let ground = vec![GameItem {
            uid: 500,
            id: 3,
            clip_out: 0,
            ammo_loaded: 7,
            ammo_spare: 7,
        }];
        let mut bodies = vec![inv.clone()];
        let pickup = GmItemPickUp {
            menu: GmMenuState::new(),
            menu_item_uids: vec![500, 100],
        };
        let mut picked = Vec::new();
        let mut dropped = Vec::new();
        pickup.pick_up(0, true, &ground, &mut bodies, &mut picked, &mut dropped);
        assert_eq!(picked.len(), 1);
        assert_eq!(dropped.len(), 1);
        assert_eq!(bodies[0].right_hand.id, 3);

        pickup.pick_up(1, false, &ground, &mut bodies, &mut picked, &mut dropped);
        assert_eq!(bodies[0].right_hand.id, 0);

        // GM_GunShop::new, on_create, set_item, refresh_inventory
        let mut shop = GmGunShop::new(Some(inv));
        shop.menu
            .add_component(make_comp(GUNSHOP_WINDOW, COMPF_VISIBLE));
        shop.menu
            .add_component(make_comp(GUNSHOP_WEAPON, COMPF_VISIBLE | COMPF_ENABLED));
        shop.menu
            .add_component(make_comp(GUNSHOP_EXIT, COMPF_VISIBLE | COMPF_ENABLED));
        shop.menu
            .add_component(make_comp(GUNSHOP_HAND, COMPF_VISIBLE));
        for i in 0..INVENTORY_POCKETS {
            shop.menu
                .add_component(make_comp(GUNSHOP_POCKET + i as u32, COMPF_VISIBLE));
        }
        shop.menu
            .add_component(make_comp(GUNSHOP_COAT, COMPF_VISIBLE));
        for i in 0..INVENTORY_ITEMS {
            shop.menu
                .add_component(make_comp(GUNSHOP_ITEM + i as u32, COMPF_VISIBLE));
        }

        assert_eq!(shop.on_create(&table, &db), 0);
        // Only items 2 and 3 are sold (item 4 has ITEMF_NOT_SOLD).
        assert_eq!(shop.num_weapons, 2);
        assert_eq!(shop.weapons, vec![2, 3]);
        assert_eq!(
            shop.menu
                .find_component(GUNSHOP_HAND)
                .unwrap()
                .text
                .as_deref(),
            Some(" Colt 1911 (7/14)")
        );
        assert_eq!(
            shop.menu
                .find_component(GUNSHOP_POCKET)
                .unwrap()
                .text
                .as_deref(),
            Some(" Knife")
        );
        assert_eq!(
            shop.menu
                .find_component(GUNSHOP_COAT)
                .unwrap()
                .text
                .as_deref(),
            Some(" < empty >")
        );
        assert_eq!(shop.menu.get_text_id(GUNSHOP_ITEM), TEXT_ITEM_NAMES + 4);
        assert_eq!(shop.menu.get_text_id(GUNSHOP_ITEM + 1), TEXT_EMPTY);
    }

    #[test]
    fn test_load_progress_lifecycle_and_present() {
        let mut scale = Vec2::default();
        let mut pool = MenuResourcePool::default();
        let mut lp = GmLoadProgress::new(
            100,
            0.4,
            Some("mise01"),
            ScreenConfig {
                scrn_sx: 2400,
                scrn_sy: 1200,
                parhelia_index: PARHELIA_TRIPLE,
            },
            &mut scale,
            &mut pool,
        );
        assert_eq!(pool.menu_count, 1);
        assert!(pool.resources_loaded);
        assert!((scale.x - 1.0).abs() < 1e-5);
        assert!((scale.y - 2.0).abs() < 1e-5);

        let mut root = make_comp(1, COMPF_VISIBLE | COMPF_ENABLED);
        root.children
            .push(make_comp(2, COMPF_VISIBLE | COMPF_ALTERNATE_COLOR));
        root.children.push(make_comp(3, COMPF_ENABLED)); // hidden
        lp.menu.add_component(root);

        let mut dev = RenderDevice::default();
        lp.present(&mut dev);
        assert_eq!(dev.commands[0], RenderCommand::ResetRenderProps);
        assert_eq!(
            dev.commands[1],
            RenderCommand::Clear {
                color: 0,
                z: 1.0,
                flags: D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER,
            }
        );
        assert_eq!(dev.commands[2], RenderCommand::BeginScene);
        assert_eq!(
            dev.commands[3],
            RenderCommand::SetState {
                state: DXS_ALPHA,
                value: ALPHASTATE_BLEND,
            }
        );
        // Only components 1 and 2 are visible; 3 is skipped.
        assert_eq!(
            dev.commands[4],
            RenderCommand::DrawComponent(DrawCall {
                component_id: 1,
                draw_flags: MENUDRAW_PASSED | COMPF_VISIBLE | COMPF_ENABLED,
            })
        );
        assert_eq!(
            dev.commands[5],
            RenderCommand::DrawComponent(DrawCall {
                component_id: 2,
                draw_flags: MENUDRAW_PASSED | COMPF_VISIBLE,
            })
        );
        assert_eq!(dev.commands[6], RenderCommand::EndScene);
        assert_eq!(dev.commands[7], RenderCommand::Present);

        assert!(lp.scalar_deleting_destructor(1, &mut pool));
        assert_eq!(pool.menu_count, 0);
        assert!(!pool.resources_loaded);
        assert_eq!(pool.unload_calls, 1);
    }

    #[test]
    fn test_racing_menus_car_selection_and_championship_results() {
        let stack_s1 = GmRacing::open_menu_for_single_race(false);
        assert_eq!(stack_s1.camera_target_id, MENUCAM_START);
        assert_eq!(stack_s1.returned_index, 1);
        assert_eq!(stack_s1.nodes.len(), 2);

        let stack_s2 = GmRacing::open_menu_for_single_race(true);
        assert_eq!(stack_s2.returned_index, 2);
        assert_eq!(stack_s2.nodes[2].kind, RacingMenuKind::SingleRaceSecond);

        let racing = RacingContext {
            race_type: RACE_TYPE_CHAMPIONSHIP,
            champs: vec![
                ChampionshipInfo {
                    id: 10,
                    car_classes: 0x01,
                },
                ChampionshipInfo {
                    id: 20,
                    car_classes: 0x05,
                },
            ],
            current_champ_id: Some(20),
            results_visible: true,
        };
        let stack_c2 = GmRacing::open_menu_for_championship(2, &racing);
        assert_eq!(stack_c2.nodes.len(), 4);
        assert_eq!(stack_c2.active_index, 3);
        assert_eq!(stack_c2.returned_index, 2);
        assert_eq!(
            stack_c2.nodes[2].kind,
            RacingMenuKind::SelectInRound {
                champ_index: 1,
                text_id: CHAMPIONSHIP_ROUND + 1,
            }
        );

        let mut car_db = sample_car_db();
        let load_save = LoadSaveState {
            race_cars_enabled: 0x01,
            freeride_enabled_cars: 0,
            ..Default::default()
        };

        // GM_SelectCarManufacturer::OnCreate
        let mut mfr_menu = GmSelectCarManufacturer::new(0x01);
        for m in 0..MANUFACTURERS {
            mfr_menu
                .menu
                .add_component(make_comp(SELECTCARMANUFACTURER_ITEM + m, COMPF_VISIBLE));
        }
        assert_eq!(mfr_menu.on_create(&load_save, &car_db, Some(&racing)), 0);
        assert_ne!(
            mfr_menu
                .menu
                .find_component(SELECTCARMANUFACTURER_ITEM)
                .unwrap()
                .flags
                & COMPF_ENABLED,
            0
        );
        assert_ne!(
            mfr_menu
                .menu
                .find_component(SELECTCARMANUFACTURER_ITEM + 3)
                .unwrap()
                .flags
                & COMPF_ENABLED,
            0
        );
        assert_eq!(
            mfr_menu
                .menu
                .find_component(SELECTCARMANUFACTURER_ITEM + 1)
                .unwrap()
                .flags
                & COMPF_ENABLED,
            0
        );

        // GM_SelectCarModel::OnCreate
        let mut model_menu = GmSelectCarModel::new(0);
        model_menu.car = 1;
        model_menu
            .menu
            .add_component(make_comp(1, COMPF_VISIBLE | COMPF_ENABLED));
        model_menu.menu.add_component(make_comp(
            SELECTCARMODEL_ITEM,
            COMPF_VISIBLE | COMPF_ENABLED,
        ));
        model_menu
            .menu
            .add_component(make_comp(SELECTCARMODEL_PICTURE, COMPF_VISIBLE));
        assert_eq!(
            model_menu.on_create(&load_save, &mut car_db, Some(&racing)),
            0
        );
        assert!(car_db.details_loaded);
        assert_eq!(
            model_menu
                .menu
                .find_component(SELECTCARMODEL_ITEM)
                .unwrap()
                .text
                .as_deref(),
            Some("Bolt Ace")
        );
        assert_eq!(
            model_menu
                .menu
                .find_component(SELECTCARMODEL_PICTURE)
                .unwrap()
                .string_val
                .as_deref(),
            Some("car01")
        );

        // GM_SelectCarModification::OnClick
        let mut mod_menu = GmSelectCarModification::new(3);
        let mut chosen = 0_u32;
        mod_menu.on_click(SELECTCARMODIFICATION_ITEM + 2, &mut chosen, &car_db);
        assert_eq!(chosen, 3 | (2 << CAR_VARIANT_SHIFT));
        assert_eq!(mod_menu.menu.close_code, 1);

        // GM_ChampionshipResults::OnTick
        let mut results = GmChampionshipResults::default();
        results
            .menu
            .add_component(make_comp(CHAMPRESULTS_WINDOW, 0));
        results.on_tick(200, &racing);
        assert_eq!(results.exchange_timer, 300);
        assert_eq!(results.menu.exchange_count, 0);
        results.on_tick(300, &racing);
        assert_eq!(results.exchange_timer, 500);
        assert_eq!(results.menu.exchange_count, 1);
        assert_ne!(
            results
                .menu
                .find_component(CHAMPRESULTS_WINDOW)
                .unwrap()
                .flags
                & COMPF_VISIBLE,
            0
        );

        // GM_SelectChampCarManufacturer::OnCreate & OnClick
        let mut db = TextDatabase::new();
        db.insert(TEXT_MANUFACTURER, "Bolt");
        db.insert(TEXT_MANUFACTURER + 3, "Lassiter");
        let mut champ_mfr = GmSelectChampCarManufacturer::default();
        champ_mfr
            .menu
            .add_component(make_comp(SELECTCHAMPCAR_WINDOW, COMPF_VISIBLE));
        champ_mfr.menu.add_component(make_comp(
            SELECTCHAMPCAR_FIRST,
            COMPF_VISIBLE | COMPF_ENABLED,
        ));
        champ_mfr.menu.add_component(make_comp(
            SELECTCHAMPCAR_BACK,
            COMPF_VISIBLE | COMPF_ENABLED,
        ));
        champ_mfr
            .menu
            .add_component(make_comp(SELECTCHAMPCAR_LINE, COMPF_VISIBLE));
        assert_eq!(
            champ_mfr.on_create(&load_save, &car_db, Some(&racing), &db),
            0
        );
        assert_eq!(
            champ_mfr.menu.get_text_id(SELECTCHAMPCAR_FIRST),
            TEXT_MANUFACTURER
        );
        assert_eq!(
            champ_mfr.menu.get_text_id(SELECTCHAMPCAR_FIRST + 1),
            TEXT_MANUFACTURER + 3
        );
        champ_mfr.on_click(SELECTCHAMPCAR_FIRST + 1);
        assert_eq!(
            champ_mfr.menu.opened_children.last(),
            Some(&OpenedChildMenu::SelectCarModel {
                open_id: SELECTCHAMPCAR_FIRST + 1,
                manufacturer: 3,
            })
        );
        champ_mfr.on_click(SELECTCHAMPCAR_BACK);
        assert!(champ_mfr.menu.closing);
    }

    #[test]
    fn test_profile_select_on_tick_and_base_draw_depth_guard() {
        let mut ls = LoadSaveState::default();
        ls.profiles.push(String::from("Tommy"));

        let mut ps = GmProfileSelect {
            menu: GmMenuState::new(),
            dialog: PROFILEDIALOG_DELETE,
            new_name: String::from("Paulie"),
        };
        // Only 1 profile -> DELETE does not open.
        ps.on_tick(16, &ls);
        assert!(ps.menu.opened_children.is_empty());

        ls.profiles.push(String::from("Sam"));
        ps.on_tick(16, &ls);
        assert_eq!(
            ps.menu.opened_children.last(),
            Some(&OpenedChildMenu::ProfileDelete {
                open_id: PROFILESELECT_DELETE,
            })
        );

        ps.dialog = PROFILEDIALOG_EXISTS;
        ps.on_tick(16, &ls);
        assert_eq!(ps.dialog, PROFILEDIALOG_CREATE);
        assert_eq!(
            ps.menu.opened_children.last(),
            Some(&OpenedChildMenu::MessageBox {
                open_id: 0,
                text_id: TEXT_PROFILE_EXISTS,
                title_id: 0,
            })
        );

        ps.on_tick(16, &ls);
        assert_eq!(
            ps.menu.opened_children.last(),
            Some(&OpenedChildMenu::ProfileCreate {
                open_id: PROFILESELECT_CREATE,
                initial_name: String::from("Paulie"),
            })
        );

        // Deep tree hits MAX_COMPONENT_TREE_DEPTH safely.
        let mut node = make_comp(99, COMPF_VISIBLE);
        for i in (0..80).rev() {
            let mut parent = make_comp(i, COMPF_VISIBLE);
            parent.children.push(node);
            node = parent;
        }
        let mut log = Vec::new();
        node.base_draw(MENUDRAW_ALL, &mut log);
        assert_eq!(log.len(), MAX_COMPONENT_TREE_DEPTH);
    }

    #[test]
    fn test_gunshop_refresh_inventory_caps_items_to_inventory_items() {
        let mut db = TextDatabase::new();
        db.insert(TEXT_EMPTY, "Empty");
        db.insert(TEXT_ITEM_NAMES + 7, "Colt");
        db.insert(999, "ExitLabel");
        db.insert(998, "WeaponLabel");

        let mut shop = GmGunShop::new(None);
        for i in 0..INVENTORY_ITEMS {
            shop.menu.add_component(make_comp(
                GUNSHOP_ITEM + i as u32,
                COMPF_VISIBLE | COMPF_ENABLED,
            ));
        }
        let mut weapon_comp = make_comp(GUNSHOP_WEAPON, COMPF_VISIBLE);
        weapon_comp.text_id = 998;
        weapon_comp.text = Some(String::from("WeaponLabel"));
        shop.menu.add_component(weapon_comp);

        let mut exit_comp = make_comp(GUNSHOP_EXIT, COMPF_VISIBLE);
        exit_comp.text_id = 999;
        exit_comp.text = Some(String::from("ExitLabel"));
        shop.menu.add_component(exit_comp);

        // Populate enough items that an uncapped loop would collide with
        // GUNSHOP_WEAPON (0x3e8) and GUNSHOP_EXIT (0x44c).
        let mut inv = GameInventory::default();
        let total_items = (GUNSHOP_EXIT - GUNSHOP_ITEM) as usize + 5;
        for idx in 0..total_items {
            inv.items.push(GameItem {
                uid: idx as u64 + 1,
                id: 7,
                ..GameItem::default()
            });
        }
        shop.inventory = Some(inv);
        shop.refresh_inventory(&[], &db);

        for i in 0..INVENTORY_ITEMS {
            let comp = shop.menu.find_component(GUNSHOP_ITEM + i as u32).unwrap();
            assert_eq!(comp.text_id, TEXT_ITEM_NAMES + 7);
            assert_ne!(comp.flags & COMPF_ENABLED, 0);
        }
        // GUNSHOP_WEAPON and GUNSHOP_EXIT must remain untouched.
        let weapon = shop.menu.find_component(GUNSHOP_WEAPON).unwrap();
        assert_eq!(weapon.text_id, 998);
        assert_eq!(weapon.flags & COMPF_ENABLED, 0);

        let exit = shop.menu.find_component(GUNSHOP_EXIT).unwrap();
        assert_eq!(exit.text_id, 999);
        assert_eq!(exit.flags & COMPF_ENABLED, 0);
    }

    #[test]
    fn test_pridej_component_pod_and_find_line_break_non_finite_guards() {
        // Non-finite pub fields in pridej_component_pod are sanitized to 0.0
        let mut menu = GmMenuState::new();
        let mut src = make_comp(10, COMPF_VISIBLE);
        src.rel_y = f32::NAN;
        src.y = f32::INFINITY;
        src.sy = 15.0;
        menu.add_component(src);

        let mut win = make_comp(20, COMPF_VISIBLE);
        win.sy = f32::NAN;
        menu.add_component(win);

        let mut mv = make_comp(30, COMPF_VISIBLE);
        mv.rel_y = f32::NEG_INFINITY;
        menu.add_component(mv);

        menu.pridej_component_pod(10, 11, 20, 30, 0, 0);
        let dup = menu.find_component(11).unwrap();
        assert!(dup.rel_y.is_finite() && (dup.rel_y - 15.0).abs() < 1e-6);
        assert!(dup.y.is_finite() && (dup.y - 15.0).abs() < 1e-6);
        assert!(dup.sy.is_finite() && (dup.sy - 15.0).abs() < 1e-6);
        let win_after = menu.find_component(20).unwrap();
        assert!(win_after.sy.is_finite() && (win_after.sy - 15.0).abs() < 1e-6);
        let mv_after = menu.find_component(30).unwrap();
        assert!(mv_after.rel_y.is_finite() && (mv_after.rel_y - 15.0).abs() < 1e-6);

        // Non-finite src.sy also stays finite
        let mut src2 = make_comp(40, COMPF_VISIBLE);
        src2.rel_y = f32::INFINITY;
        src2.y = f32::NAN;
        src2.sy = f32::INFINITY;
        menu.add_component(src2);
        menu.pridej_component_pod(40, 41, 0, 0, 0, 0);
        let dup2 = menu.find_component(41).unwrap();
        assert!(dup2.rel_y.is_finite() && dup2.y.is_finite() && dup2.sy.is_finite());

        // find_line_break must not produce Inf - Inf = NaN when size * metrics overflows
        let overflow_metrics = FontMetrics {
            width: 2.0,
            spacing: 2.0,
            default_glyph_width: 0.55,
        };
        assert_eq!(
            find_line_break("abcdef", 100.0, f32::MAX, overflow_metrics),
            Some(1)
        );
        assert_eq!(
            find_line_break("~abcdef", 100.0, f32::MAX, overflow_metrics),
            Some(0)
        );
        // Also guard char_size * glyph_w overflow when spacing & char_size are finite
        let glyph_overflow = FontMetrics {
            width: 1.0,
            spacing: 0.0,
            default_glyph_width: 10.0,
        };
        assert_eq!(
            find_line_break("hello", 100.0, f32::MAX / 2.0, glyph_overflow),
            Some(1)
        );
    }
}
