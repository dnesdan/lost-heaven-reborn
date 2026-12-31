#![forbid(unsafe_code)]
//! Day 5 VC6 Parity Port — Menu Components Part 2 (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 47 missing VC6-matched functions across:
//! - `game/ui/g_m_comps2.h` (40 functions):
//!   - `GM_Vidc::{GetType, ForceUpdate, Mouse, Key}`
//!   - `GM_WaitForVid::{OnBeforeCreate, OnCloseChild, OnClose}`
//!   - `GM_SetControlToVid::{OnBeforeCreate, OnKey, OnClick}`
//!   - `GM_ComboBox::{GetType, SetPointer, SetDword, GetDword, GetText, Draw, Mouse, Key}`
//!   - `GM_ComboMenu::{OnBeforeCreate, OnCreate, OnClose, OnClick}`
//!   - `GM_ComboWindow::GetType`
//!   - `GM_ListBox::{GetType, SetPointer, GetPointer, Draw, Key}`
//!   - `GM_ListCars::{GetType, SetDword, Tick, Draw}`
//!   - `GM_ViewScroll::{GetType, GetRangeFloat, Mouse}`
//!   - `GM_TextInput::GetType`
//!   - `GM_StaticTextBig::{GetType, SetText, SetTextID, Draw}`
//! - `game/ui/g_m_compsm.cpp` (1 function):
//!   - `GM_Grid::Draw`
//! - `game/ui/g_m_compsm.h` (6 functions):
//!   - `GM_Grid::{GetType, GetClientOrigin, IsOverActive, SetFloat, Mouse, Key}`

use std::collections::BTreeMap;

// ============================================================================
// Exact VC6 Constants (`g_m_comps.h`, `g_m_comps2.h`, `g_m_compsm.h`,
// `g_menu.h`, `g_indicators.h`, `g_loadsave.h`, `controls.h`, `dinput.h`)
// ============================================================================

/// FourCC component type tags (VC6 big-endian multi-character literals).
pub const TYPE_VIDC: u32 = u32::from_be_bytes(*b"vidc");
pub const TYPE_COMBO_BOX: u32 = u32::from_be_bytes(*b"comb");
pub const TYPE_COMBO_WINDOW: u32 = u32::from_be_bytes(*b"cmbw");
pub const TYPE_LIST_BOX: u32 = u32::from_be_bytes(*b"list");
pub const TYPE_LIST_CARS: u32 = u32::from_be_bytes(*b"lstc");
pub const TYPE_VIEW_SCROLL: u32 = u32::from_be_bytes(*b"vscr");
pub const TYPE_TEXT_INPUT: u32 = u32::from_be_bytes(*b"tinp");
pub const TYPE_STATIC_TEXT_BIG: u32 = u32::from_be_bytes(*b"stxb");
pub const TYPE_GRID: u32 = u32::from_be_bytes(*b"grid");

/// `GM_Component::flags` (`g_m_comps.h`).
pub const COMPF_FONT: u32 = 0x0000_000f;
pub const COMPF_VISIBLE: u32 = 0x0000_0010;
pub const COMPF_ENABLED: u32 = 0x0000_0020;
pub const COMPF_TEXT_RIGHT: u32 = 0x0000_0040;
pub const COMPF_TEXT_CENTER: u32 = 0x0000_0080;
pub const COMPF_ALTERNATE_COLOR: u32 = 0x0000_0100;
pub const COMPF_ALTERNATE_STYLE: u32 = 0x0000_0200;
pub const COMPF_MOUSE_CAPTURE: u32 = 0x0000_4000;
pub const COMPF_ACTIVATABLE: u32 = 0x0000_8000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

/// `GM_Menu::Draw` flags (`g_menu.h`).
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

/// `GM_Menu::Tick` mouse button bits (`g_menu.h`).
pub const MENUMOUSE_LEFT: u32 = 0x0001;
pub const MENUMOUSE_LEFT_PRESSED: u32 = 0x0010;
pub const MENUMOUSE_LEFT_RELEASED: u32 = 0x0100;

/// `Triangle` direction constants (`g_menu.h`).
pub const TRIANGLE_UP: u32 = 0;
pub const TRIANGLE_DOWN: u32 = 1;
pub const TRIANGLE_RIGHT: u32 = 2;
pub const TRIANGLE_LEFT: u32 = 3;

/// `G_IndicatorsClass::OutText` flags (`g_indicators.h`).
pub const OUTTEXT_UNDERLINE: u32 = 0x01;
pub const OUTTEXT_CENTER: u32 = 0x02;
pub const OUTTEXT_RIGHT: u32 = 0x04;
pub const OUTTEXT_INDENT: u32 = 0x08;
pub const OUTTEXT_FIT: u32 = 0x10;

/// DirectInput keyboard scan codes (`dinput.h`).
pub const DIK_ESCAPE: u8 = 0x01;
pub const DIK_BACK: u32 = 0x0e;
pub const DIK_RETURN: u32 = 0x1c;
pub const DIK_SPACE: u32 = 0x39;
pub const DIK_NUMPADENTER: u32 = 0x9c;
pub const DIK_UP: u32 = 0xc8;
pub const DIK_DOWN: u32 = 0xd0;

/// Control binding device tags (`input/controls.h`).
pub const CONTROL_NONE: u16 = 0;
pub const CONTROL_KEY: u16 = 1;
pub const CONTROL_MOUSE: u16 = 2;
pub const CONTROL_JOY: u16 = 3;

/// Control binding axis half modes (`input/controls.h`).
pub const CONTROL_AXIS_FULL: i32 = 0;
pub const CONTROL_AXIS_POSITIVE: i32 = 1;
pub const CONTROL_AXIS_NEGATIVE: i32 = 2;
pub const CONTROL_AXIS_PEDAL: i32 = 3;

/// Control indices (`ui/g_loadsave.h`).
pub const NUM_CONTROLS: usize = 60;
pub const CTRL_SECONDARY: i32 = 1;
pub const CTRL_LEFT: i32 = 0x04;
pub const CTRL_RIGHT: i32 = 0x06;
pub const CTRL_AIM: i32 = 0x12;
pub const CTRL_STEER_LEFT: i32 = 0x25;
pub const CTRL_STEER_RIGHT: i32 = 0x27;
pub const CTRL_CLUTCH: i32 = 0x37;

/// Control rebinding dialog item IDs (`ui/g_m_comps2.h`).
pub const WAITFORVID_CONTROL: u32 = 0x0c;
pub const SETCONTROLTOVID_CONTROL: u32 = 0x0c;
pub const SETCONTROLTOVID_YES: u32 = 0x64;
pub const SETCONTROLTOVID_NO: u32 = 0x65;

/// Combo menu item IDs (`ui/g_m_comps2.h`).
pub const COMBOMENU_WINDOW: u32 = 1;
pub const COMBOMENU_BACKGROUND: u32 = 2;
pub const COMBOMENU_ITEM: u32 = 1000;
pub const COMBOMENU_ITEM_END: u32 = 2000;

/// Menu close code `(uint)-1` (`ui/g_m_comps2.h`).
pub const MENU_CLOSE_CANCEL: u32 = u32::MAX;

/// Layout and buffer limits (`ui/g_m_comps.h`, `ui/g_m_comps2.h`, `ui/g_m_compsm.h`).
pub const SCROLL_BAR_WIDTH: f32 = 20.0;
pub const LISTBOX_ROW_HEIGHT: i32 = 15;
pub const LISTCARS_ROW_HEIGHT: f32 = 20.0;
pub const VIDC_BUFFER_SIZE: usize = 0x80;
pub const STATICTEXTBIG_SIZE: usize = 0x1000;
pub const STATICTEXTBIG_LIMIT: usize = 3000;
pub const GRID_CELL_TEXT_SIZE: usize = 0x40;

/// Exact ARGB colors emitted by VC6 menu components.
pub const COLOR_BLACK: u32 = 0xff00_0000;
pub const COLOR_WHITE: u32 = 0xffff_ffff;
pub const COLOR_RED_ACCENT: u32 = 0xffbe_002c;
pub const COLOR_RED_THUMB: u32 = 0xffff_0000;
pub const COLOR_GREY_THUMB: u32 = 0xff7f_7f7f;
pub const COLOR_GREY_BG: u32 = 0x7f7f_7f7f;
pub const COLOR_BLUE_SELECTED: u32 = 0x7f00_00ff;
pub const COLOR_GRID_DEFAULT_TEXT: u32 = 0xff7f_ff7f;

/// Exact menu names returned by `OnBeforeCreate`.
pub const MENU_NAME_SETCONTROLTOVID: &str = "setcontroltovid";
pub const MENU_NAME_WAITFORVID: &str = "waitforvid";
pub const MENU_NAME_COMBOMENU: &str = "combomenu";

// ============================================================================
// Helper Functions
// ============================================================================

/// Clamps `val` identically to VC6's sequential `if (scroll < 0.0f) scroll = 0.0f;
/// if (scroll > scroll_max) scroll = scroll_max;`, including when `scroll_max <= 0.0`.
#[inline]
fn clamp_scroll_vc6(val: f32, scroll_max: f32) -> f32 {
    if val.is_nan() {
        return val;
    }
    if scroll_max <= 0.0 {
        scroll_max
    } else {
        val.clamp(0.0, scroll_max)
    }
}

/// Truncates a string to at most `max_bytes` bytes on a UTF-8 boundary.
#[inline]
fn truncate_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

// ============================================================================
// Shared Behavioral Primitives, Traits, and Draw Surface
// ============================================================================

/// Mirrors `S_control` (`input/controls.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ControlBinding {
    pub half: i32,
    pub device: u16,
    pub code: u16,
    pub joy: i32,
}

impl ControlBinding {
    pub const UNBOUND: Self = Self {
        half: CONTROL_AXIS_FULL,
        device: CONTROL_NONE,
        code: 0,
        joy: 0,
    };
}

/// Mirrors `GM_Component` shared layout and identity fields (`ui/g_m_comps.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComponentBase {
    pub id: u32,
    pub flags: u32,
    pub text_id: u32,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
}

impl ComponentBase {
    /// Mirrors `GM_Component::IsOverActive` (`ui/g_m_comps.h:90`).
    #[inline]
    pub fn is_over_active(&self, px: f32, py: f32) -> bool {
        let dx = px - self.x;
        let dy = py - self.y;
        !(dx < 0.0 || dx > self.sx || dy < 0.0 || dy > self.sy)
    }
}

/// Mouse event payload passed to `GM_Component::Mouse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseInput {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub buttons: u32,
    pub time: u32,
}

/// Recorded 2D drawing primitive emitted by component `Draw` methods.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    Line {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
    },
    Rectangle {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
    },
    RectangleFilled {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        texture: Option<u32>,
    },
    Triangle {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        direction: u32,
        color: u32,
    },
    OutText {
        text: String,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
    },
    OutTextMultiLine {
        text: String,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
    },
    SetViewport {
        x: i32,
        y: i32,
        sx: i32,
        sy: i32,
    },
}

/// Pure-std draw recorder and viewport/menu state for component `Draw` parity.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawSurface {
    pub scrn_sx: i32,
    pub scrn_sy: i32,
    pub active_menu_open_id: u32,
    pub commands: Vec<DrawCmd>,
}

impl Default for DrawSurface {
    fn default() -> Self {
        Self::new(800, 600)
    }
}

impl DrawSurface {
    pub fn new(scrn_sx: i32, scrn_sy: i32) -> Self {
        Self {
            scrn_sx,
            scrn_sy,
            active_menu_open_id: 0,
            commands: Vec::new(),
        }
    }

    pub fn line(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.commands.push(DrawCmd::Line {
            x,
            y,
            sx,
            sy,
            color,
        });
    }

    pub fn rectangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.commands.push(DrawCmd::Rectangle {
            x,
            y,
            sx,
            sy,
            color,
        });
    }

    pub fn rectangle_filled(
        &mut self,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        texture: Option<u32>,
    ) {
        self.commands.push(DrawCmd::RectangleFilled {
            x,
            y,
            sx,
            sy,
            color,
            texture,
        });
    }

    pub fn triangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, direction: u32, color: u32) {
        self.commands.push(DrawCmd::Triangle {
            x,
            y,
            sx,
            sy,
            direction,
            color,
        });
    }

    pub fn out_text(&mut self, text: &str, rect: [f32; 4], color: u32, flags: u32, font: u32) {
        self.commands.push(DrawCmd::OutText {
            text: text.to_owned(),
            x: rect[0],
            y: rect[1],
            sx: rect[2],
            sy: rect[3],
            color,
            flags,
            font,
        });
    }

    pub fn out_text_multi_line(
        &mut self,
        text: &str,
        rect: [f32; 4],
        color: u32,
        flags: u32,
        font: u32,
    ) {
        self.commands.push(DrawCmd::OutTextMultiLine {
            text: text.to_owned(),
            x: rect[0],
            y: rect[1],
            sx: rect[2],
            sy: rect[3],
            color,
            flags,
            font,
        });
    }

    pub fn set_viewport(&mut self, x: i32, y: i32, sx: i32, sy: i32) {
        self.commands.push(DrawCmd::SetViewport { x, y, sx, sy });
    }
}

/// Host abstraction over `G_LoadSaveClass` control binding operations used by
/// `GM_SetControlToVid` and `GM_Vidc`.
pub trait ControlBindingStore {
    fn get_binding(&self, control: i32) -> ControlBinding;
    fn set_binding(&mut self, control: i32, binding: ControlBinding);
    fn remove_binding(&mut self, control: i32, binding: &ControlBinding, whole_axis: bool);
    fn set_opposite_binding(&mut self, opposite_control: i32, binding: &ControlBinding);
}

/// Host abstraction over `C_controls::GetControlName`.
pub trait ControlNameLookup {
    fn get_control_name(&self, binding: &ControlBinding) -> Option<&str>;
}

/// Host abstraction over `GM_Menu::activeMenuWindow->MenuOpen(...)`.
pub trait MenuWindowHost {
    fn open_wait_for_vid(&mut self, control: i32, open_id: u32);
    fn open_combo_menu(&mut self, open_id: u32);
}

/// Host abstraction over parent `GM_Menu` notifications (`ForceUpdate` and `OnClick`).
pub trait ParentMenuHost {
    fn force_update(&mut self);
    fn on_click(&mut self, id: u32);
}

/// Host abstraction over `textDatabase.GetTextOrNULL(id)`.
pub trait TextDatabase {
    fn get_text_or_null(&self, id: u32) -> Option<&str>;
}

/// Host abstraction over `mafiaIndicators.HledejZlom(text, sx, sy, font, NULL)`.
pub trait LineBreaker {
    /// Returns the byte offset into `text` where the next line ends, or `None` if `NULL`.
    fn hledej_zlom(&self, text: &str, sx: f32, sy: f32, font: u32) -> Option<usize>;
}

/// Reference in-memory `ControlBindingStore` recording every call for deterministic tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InMemoryBindingStore {
    pub bindings: [ControlBinding; NUM_CONTROLS],
    pub removed_calls: Vec<(i32, ControlBinding, bool)>,
    pub opposite_calls: Vec<(i32, ControlBinding)>,
}

impl Default for InMemoryBindingStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryBindingStore {
    pub fn new() -> Self {
        Self {
            bindings: [ControlBinding::UNBOUND; NUM_CONTROLS],
            removed_calls: Vec::new(),
            opposite_calls: Vec::new(),
        }
    }
}

impl ControlBindingStore for InMemoryBindingStore {
    fn get_binding(&self, control: i32) -> ControlBinding {
        if control >= 0 && (control as usize) < self.bindings.len() {
            self.bindings[control as usize]
        } else {
            ControlBinding::UNBOUND
        }
    }

    fn set_binding(&mut self, control: i32, binding: ControlBinding) {
        if control >= 0 && (control as usize) < self.bindings.len() {
            self.bindings[control as usize] = binding;
        }
    }

    fn remove_binding(&mut self, control: i32, binding: &ControlBinding, whole_axis: bool) {
        self.removed_calls.push((control, *binding, whole_axis));
        for (idx, slot) in self.bindings.iter_mut().enumerate() {
            if idx as i32 == control {
                continue;
            }
            let same_input = slot.device == binding.device
                && slot.code == binding.code
                && slot.joy == binding.joy
                && (whole_axis || slot.half == binding.half);
            if same_input && binding.device != CONTROL_NONE {
                *slot = ControlBinding::UNBOUND;
            }
        }
    }

    fn set_opposite_binding(&mut self, opposite_control: i32, binding: &ControlBinding) {
        self.opposite_calls.push((opposite_control, *binding));
        if opposite_control >= 0 && (opposite_control as usize) < self.bindings.len() {
            let mut opp = *binding;
            opp.half = match binding.half {
                CONTROL_AXIS_POSITIVE => CONTROL_AXIS_NEGATIVE,
                CONTROL_AXIS_NEGATIVE => CONTROL_AXIS_POSITIVE,
                other => other,
            };
            self.bindings[opposite_control as usize] = opp;
        }
    }
}

/// Reference in-memory control name lookup keyed by `(device, code, joy)`.
#[derive(Debug, Clone, Default)]
pub struct InMemoryControlNames {
    pub names: BTreeMap<(u16, u16, i32), String>,
}

impl ControlNameLookup for InMemoryControlNames {
    fn get_control_name(&self, binding: &ControlBinding) -> Option<&str> {
        self.names
            .get(&(binding.device, binding.code, binding.joy))
            .map(String::as_str)
    }
}

/// Reference in-memory menu host recording `MenuOpen` calls.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordingMenuHost {
    pub opened_wait_for_vid: Vec<(i32, u32)>,
    pub opened_combo_menus: Vec<u32>,
}

impl MenuWindowHost for RecordingMenuHost {
    fn open_wait_for_vid(&mut self, control: i32, open_id: u32) {
        self.opened_wait_for_vid.push((control, open_id));
    }

    fn open_combo_menu(&mut self, open_id: u32) {
        self.opened_combo_menus.push(open_id);
    }
}

/// Reference parent menu recorder for `ForceUpdate` and `OnClick`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordingParentMenu {
    pub force_update_count: u32,
    pub clicked_ids: Vec<u32>,
}

impl ParentMenuHost for RecordingParentMenu {
    fn force_update(&mut self) {
        self.force_update_count = self.force_update_count.saturating_add(1);
    }

    fn on_click(&mut self, id: u32) {
        self.clicked_ids.push(id);
    }
}

/// Reference in-memory text database.
#[derive(Debug, Clone, Default)]
pub struct InMemoryTextDb {
    pub entries: BTreeMap<u32, String>,
}

impl TextDatabase for InMemoryTextDb {
    fn get_text_or_null(&self, id: u32) -> Option<&str> {
        self.entries.get(&id).map(String::as_str)
    }
}

/// Fixed-width character `HledejZlom` implementation matching `G_IndicatorsClass::HledejZlom`
/// (`game/ui/g_indicators.cpp:4621`) with configurable character advance `char_advance`.
#[derive(Debug, Clone, Copy)]
pub struct FixedWidthLineBreaker {
    pub char_advance: f32,
}

impl LineBreaker for FixedWidthLineBreaker {
    fn hledej_zlom(&self, text: &str, sx: f32, _sy: f32, _font: u32) -> Option<usize> {
        let mut space: Option<usize> = None;
        let mut width = 0.0_f32;
        for (idx, ch) in text.char_indices() {
            if ch == ' ' {
                space = Some(idx);
            } else if ch == '~' {
                return Some(idx);
            }
            width += self.char_advance;
            if width > sx {
                return Some(space.unwrap_or(idx));
            }
        }
        Some(text.len())
    }
}

// ============================================================================
// Section 1: GM_SetControlToVid (`game/ui/g_m_comps2.h`, 3 functions)
// ============================================================================

/// Control-rebind conflict confirmation dialog (`"setcontroltovid"`, PC only).
///
/// Mirrors `GM_SetControlToVid` (`game/ui/g_m_comps2.h:26-97`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmSetControlToVid {
    pub control: i32,
    pub other: i32,
    pub binding: ControlBinding,
    pub closed_code: Option<u32>,
}

impl GmSetControlToVid {
    pub fn new(control: i32, other: i32, binding: ControlBinding) -> Self {
        Self {
            control,
            other,
            binding,
            closed_code: None,
        }
    }

    /// `GM_SetControlToVid::OnBeforeCreate` (`0x005de090`, RVA `0x1de090`, `g_m_comps2.h:980`).
    pub fn on_before_create(&self) -> &'static str {
        MENU_NAME_SETCONTROLTOVID
    }

    /// `GM_SetControlToVid::OnKey` (`0x005de0d0`, RVA `0x1de0d0`, `g_m_comps2.h:986`).
    ///
    /// Escape maps to clicking `SETCONTROLTOVID_NO`; any other key returns `0`.
    pub fn on_key(&self, key: u8, _shift_keys: u32) -> i32 {
        if key == DIK_ESCAPE {
            SETCONTROLTOVID_NO as i32
        } else {
            0
        }
    }

    /// `GM_SetControlToVid::OnClick` (`0x005de0f0`, RVA `0x1de0f0`, `g_m_comps2.h:989`).
    ///
    /// On `SETCONTROLTOVID_YES`, applies control-specific axis rules, removes conflicting
    /// bindings, stores the new binding, and closes with `-1`. On `SETCONTROLTOVID_NO`,
    /// closes with `-1` without modifying bindings.
    pub fn on_click(&mut self, id: u32, bindings: &mut impl ControlBindingStore) -> i32 {
        const CTRL_AIM_SEC: i32 = CTRL_AIM + CTRL_SECONDARY;
        const CTRL_CLUTCH_SEC: i32 = CTRL_CLUTCH + CTRL_SECONDARY;
        const CTRL_LEFT_SEC: i32 = CTRL_LEFT + CTRL_SECONDARY;
        const CTRL_RIGHT_SEC: i32 = CTRL_RIGHT + CTRL_SECONDARY;
        const CTRL_STEER_LEFT_SEC: i32 = CTRL_STEER_LEFT + CTRL_SECONDARY;
        const CTRL_STEER_RIGHT_SEC: i32 = CTRL_STEER_RIGHT + CTRL_SECONDARY;

        match id {
            SETCONTROLTOVID_YES => {
                match self.control {
                    CTRL_AIM | CTRL_AIM_SEC => {
                        self.binding.half = CONTROL_AXIS_FULL;
                    }
                    CTRL_CLUTCH_SEC => {
                        bindings.remove_binding(self.control, &self.binding, true);
                        self.binding.half = CONTROL_AXIS_PEDAL;
                    }
                    CTRL_LEFT_SEC => {
                        bindings.set_opposite_binding(CTRL_RIGHT_SEC, &self.binding);
                    }
                    CTRL_RIGHT_SEC => {
                        bindings.set_opposite_binding(CTRL_LEFT_SEC, &self.binding);
                    }
                    CTRL_STEER_LEFT_SEC => {
                        bindings.set_opposite_binding(CTRL_STEER_RIGHT_SEC, &self.binding);
                    }
                    CTRL_STEER_RIGHT_SEC => {
                        bindings.set_opposite_binding(CTRL_STEER_LEFT_SEC, &self.binding);
                    }
                    _ => {}
                }
                bindings.remove_binding(self.control, &self.binding, false);
                bindings.set_binding(self.control, self.binding);
                self.closed_code = Some(MENU_CLOSE_CANCEL);
            }
            SETCONTROLTOVID_NO => {
                self.closed_code = Some(MENU_CLOSE_CANCEL);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// Section 2: GM_WaitForVid (`game/ui/g_m_comps2.h`, 3 functions)
// ============================================================================

/// Control-rebind input capture menu (`"waitforvid"`, PC only).
///
/// Mirrors `GM_WaitForVid` (`game/ui/g_m_comps2.h:103-239`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmWaitForVid {
    pub control: i32,
    pub axes_only: bool,
    pub closed_code: Option<u32>,
}

impl GmWaitForVid {
    pub fn new(control: i32) -> Self {
        Self {
            control,
            axes_only: false,
            closed_code: None,
        }
    }

    /// `GM_WaitForVid::OnBeforeCreate` (`0x005ddd40`, RVA `0x1ddd40`, `g_m_comps2.h:964`).
    pub fn on_before_create(&self) -> &'static str {
        MENU_NAME_WAITFORVID
    }

    /// `GM_WaitForVid::OnCloseChild` (`0x005ddd50`, RVA `0x1ddd50`, `g_m_comps2.h:967`).
    ///
    /// Propagates the child dialog's close `code` to close this menu as well.
    pub fn on_close_child(&mut self, _child_name: Option<&str>, _open_id: u32, code: u32) -> i32 {
        self.closed_code = Some(code);
        0
    }

    /// `GM_WaitForVid::OnClose` (`0x005ddd90`, RVA `0x1ddd90`, `g_m_comps2.h:973`).
    ///
    /// Triggers `parent->ForceUpdate()` when a parent menu exists so control labels refresh.
    pub fn on_close(&mut self, parent: Option<&mut impl ParentMenuHost>) -> i32 {
        if let Some(p) = parent {
            p.force_update();
        }
        0
    }
}

// ============================================================================
// Section 3: GM_Vidc (`game/ui/g_m_comps2.h`, 4 functions)
// ============================================================================

/// Control binding display/editor component (`'vidc'`, PC only).
///
/// Mirrors `GM_Vidc` (`game/ui/g_m_comps2.h:246-352`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmVidc {
    pub base: ComponentBase,
    pub buffer: String,
}

impl GmVidc {
    pub fn new(mut base: ComponentBase) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            buffer: String::new(),
        }
    }

    /// `GM_Vidc::GetType` (`0x005dda80`, RVA `0x1dda80`, `g_m_comps2.h:952`).
    pub fn get_type(&self) -> u32 {
        TYPE_VIDC
    }

    /// `GM_Vidc::ForceUpdate` (`0x005dda90`, RVA `0x1dda90`, `g_m_comps2.h:955`).
    ///
    /// Formats the bound control's human-readable name into `buffer` and updates `base.text`.
    /// Joystick bindings format as `"Joy<N> / <name|Unknown>"` plus optional `" / +"` or `" / -"`.
    pub fn force_update(
        &mut self,
        bindings: &impl ControlBindingStore,
        names: &impl ControlNameLookup,
    ) {
        let binding = bindings.get_binding(self.base.text_id as i32);
        let out = if binding.device == CONTROL_JOY {
            let mut s = format!("Joy{} / ", binding.joy);
            match names.get_control_name(&binding) {
                Some(name) => s.push_str(name),
                None => s.push_str("Unknown"),
            }
            match binding.half {
                CONTROL_AXIS_POSITIVE => s.push_str(" / +"),
                CONTROL_AXIS_NEGATIVE => s.push_str(" / -"),
                _ => {}
            }
            s
        } else if let Some(name) = names.get_control_name(&binding) {
            name.to_owned()
        } else {
            String::new()
        };
        self.buffer = truncate_bytes(&out, VIDC_BUFFER_SIZE);
        self.base.text = self.buffer.clone();
    }

    /// `GM_Vidc::Mouse` (`0x005ddcb0`, RVA `0x1ddcb0`, `g_m_comps2.h:961`).
    ///
    /// Left button release opens `GM_WaitForVid(text_id)` with this component's `id`.
    /// Never emits a click return code.
    pub fn mouse(&mut self, mouse: MouseInput, menu_host: &mut impl MenuWindowHost) -> u32 {
        if (mouse.buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            menu_host.open_wait_for_vid(self.base.text_id as i32, self.base.id);
        }
        0
    }

    /// `GM_Vidc::Key` (`0x005de210`, RVA `0x1de210`, `g_m_comps2.h:992`).
    ///
    /// `DIK_BACK` clears the control binding to unbound and calls `ForceUpdate`;
    /// `DIK_SPACE`, `DIK_RETURN`, and `DIK_NUMPADENTER` open `GM_WaitForVid(text_id)`.
    pub fn key(
        &mut self,
        _shift_keys: u32,
        key: u32,
        bindings: &mut impl ControlBindingStore,
        names: &impl ControlNameLookup,
        menu_host: &mut impl MenuWindowHost,
    ) -> u32 {
        match key {
            DIK_BACK => {
                let none = ControlBinding {
                    device: CONTROL_NONE,
                    code: 0,
                    joy: 0,
                    half: CONTROL_AXIS_FULL,
                };
                bindings.set_binding(self.base.text_id as i32, none);
                self.force_update(bindings, names);
            }
            DIK_SPACE | DIK_RETURN | DIK_NUMPADENTER => {
                menu_host.open_wait_for_vid(self.base.text_id as i32, self.base.id);
            }
            _ => {}
        }
        0
    }
}

// ============================================================================
// Section 4: GM_ComboMenu & GM_ComboBox (`game/ui/g_m_comps2.h`, 12 functions)
// ============================================================================

/// Mirrors `GM_ComboBoxStruct` (`game/ui/g_m_comps2.h:355-359`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmComboBoxItem {
    pub text: String,
    pub value: u32,
}

impl GmComboBoxItem {
    pub fn new(text: impl Into<String>, value: u32) -> Self {
        Self {
            text: text.into(),
            value,
        }
    }
}

/// Host container representing `GM_ComboMenu`'s child components during `OnCreate`.
#[derive(Debug, Clone, PartialEq)]
pub struct ComboMenuHost {
    pub scrn_sx: i32,
    pub scrn_sy: i32,
    pub components: BTreeMap<u32, ComponentBase>,
}

impl Default for ComboMenuHost {
    fn default() -> Self {
        Self::new(800, 600)
    }
}

impl ComboMenuHost {
    pub fn new(scrn_sx: i32, scrn_sy: i32) -> Self {
        Self {
            scrn_sx,
            scrn_sy,
            components: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, comp: ComponentBase) {
        self.components.insert(comp.id, comp);
    }

    pub fn find_mut(&mut self, id: u32) -> Option<&mut ComponentBase> {
        self.components.get_mut(&id)
    }

    /// Mirrors `GM_Menu::SetHidden(id, visible)` (`game/ui/g_menu.cpp:1076`).
    pub fn set_hidden(&mut self, id: u32, visible: bool) {
        if let Some(c) = self.components.get_mut(&id) {
            if visible {
                c.flags |= COMPF_VISIBLE;
            } else {
                c.flags &= !COMPF_VISIBLE;
            }
        }
    }

    /// Mirrors `GM_Menu::SetText(id, text)` (`game/ui/g_menu.cpp`).
    pub fn set_text(&mut self, id: u32, text: &str) {
        if let Some(c) = self.components.get_mut(&id) {
            c.text = text.to_owned();
        }
    }

    /// Mirrors `GM_Menu::PridejComponent` (`game/ui/g_menu.cpp:1402`) for combo menu items.
    pub fn pridej_component(&mut self, y: f32, src_id: u32, new_id: u32, grow_id: u32) -> f32 {
        let Some(src) = self.components.get(&src_id).cloned() else {
            return y;
        };
        let mut dup = src;
        dup.id = new_id;
        dup.rel_y = y;
        dup.y = y;
        let dup_sy = dup.sy;
        let next_y = dup.rel_y + dup_sy;
        self.components.insert(new_id, dup);
        if grow_id != 0 {
            if let Some(win) = self.components.get_mut(&grow_id) {
                win.sy += dup_sy;
            }
        }
        next_y
    }
}

/// Drop-down list menu for a `GM_ComboBox` (`"combomenu"`).
///
/// Mirrors `GM_ComboMenu` (`game/ui/g_m_comps2.h:372-439`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmComboMenu {
    pub open_id: u32,
    pub closed_code: Option<u32>,
}

impl GmComboMenu {
    pub fn new(open_id: u32) -> Self {
        Self {
            open_id,
            closed_code: None,
        }
    }

    /// `GM_ComboMenu::OnBeforeCreate` (`0x005de930`, RVA `0x1de930`, `g_m_comps2.h:1017`).
    pub fn on_before_create(&self) -> &'static str {
        MENU_NAME_COMBOMENU
    }

    /// `GM_ComboMenu::OnCreate` (`0x005de940`, RVA `0x1de940`, `g_m_comps2.h:1020`).
    ///
    /// Sizes the full-screen background, positions the drop-down window beneath `combo`,
    /// duplicates and populates one item per combo entry, or hides `COMBOMENU_ITEM` when empty.
    pub fn on_create(&mut self, combo: Option<&GmComboBox>, host: &mut ComboMenuHost) -> i32 {
        if let Some(combo_box) = combo {
            let (scrn_sx, scrn_sy) = (host.scrn_sx as f32, host.scrn_sy as f32);
            if let Some(bg) = host.find_mut(COMBOMENU_BACKGROUND) {
                bg.rel_x = 0.0;
                bg.rel_y = 0.0;
                bg.sx = scrn_sx;
                bg.sy = scrn_sy;
            }
            if let Some(win) = host.find_mut(COMBOMENU_WINDOW) {
                win.rel_x = combo_box.base.x;
                win.rel_y = combo_box.base.y + combo_box.base.sy;
                win.sx = combo_box.base.sx;
            }
        }
        let items = combo.and_then(GmComboBox::get_pointer);
        let has_first_item = host.components.contains_key(&COMBOMENU_ITEM);
        if let (Some(combo_box), Some(list)) = (combo, items) {
            if !list.is_empty() && has_first_item {
                let mut y = 0.0_f32;
                if let Some(first) = host.find_mut(COMBOMENU_ITEM) {
                    first.sx = combo_box.base.sx - first.x * 2.0;
                    y = first.y + first.sy;
                }
                for i in 1..list.len() {
                    let prev_id = COMBOMENU_ITEM + (i as u32) - 1;
                    let new_id = COMBOMENU_ITEM + (i as u32);
                    y = host.pridej_component(y, prev_id, new_id, COMBOMENU_WINDOW);
                }
                for (i, item) in list.iter().enumerate() {
                    host.set_text(COMBOMENU_ITEM + i as u32, &item.text);
                }
                return 0;
            }
        }
        host.set_hidden(COMBOMENU_ITEM, false);
        0
    }

    /// `GM_ComboMenu::OnClose` (`0x005deaa0`, RVA `0x1deaa0`, `g_m_comps2.h:1023`).
    ///
    /// Clicks the owning combo box's `open_id` in the parent menu.
    pub fn on_close(&mut self, parent: Option<&mut impl ParentMenuHost>) -> i32 {
        if let Some(p) = parent {
            p.on_click(self.open_id);
        }
        0
    }

    /// `GM_ComboMenu::OnClick` (`0x005deac0`, RVA `0x1deac0`, `g_m_comps2.h:1026`).
    ///
    /// Clicking `COMBOMENU_BACKGROUND` closes the menu; clicking an item ID in
    /// `[COMBOMENU_ITEM, COMBOMENU_ITEM_END)` selects that item's value on `combo` and closes.
    pub fn on_click(&mut self, id: u32, combo: Option<&mut GmComboBox>) -> i32 {
        if id == COMBOMENU_BACKGROUND {
            self.closed_code = Some(MENU_CLOSE_CANCEL);
        }
        if let Some(combo_box) = combo {
            if (COMBOMENU_ITEM..COMBOMENU_ITEM_END).contains(&id) {
                let idx = (id - COMBOMENU_ITEM) as usize;
                let selected_val = combo_box
                    .get_pointer()
                    .and_then(|list| list.get(idx))
                    .map(|item| item.value);
                if let Some(val) = selected_val {
                    combo_box.set_dword(val);
                    self.closed_code = Some(MENU_CLOSE_CANCEL);
                }
            }
        }
        0
    }
}

/// Combo box component (`'comb'`).
///
/// Mirrors `GM_ComboBox` (`game/ui/g_m_comps2.h:447-536`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComboBox {
    pub base: ComponentBase,
    items: Option<Vec<GmComboBoxItem>>,
    selected: Option<usize>,
}

impl GmComboBox {
    pub fn new(mut base: ComponentBase) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            items: None,
            selected: None,
        }
    }

    /// `GM_ComboBox::GetType` (`0x005de610`, RVA `0x1de610`, `g_m_comps2.h:996`).
    pub fn get_type(&self) -> u32 {
        TYPE_COMBO_BOX
    }

    /// `GM_ComboBox::SetPointer` (`0x005de620`, RVA `0x1de620`, `g_m_comps2.h:999`).
    ///
    /// Sets the backing item list and selects the first element when non-empty.
    pub fn set_pointer(&mut self, value: Option<Vec<GmComboBoxItem>>) {
        self.items = value;
        self.selected = match &self.items {
            Some(list) if !list.is_empty() => Some(0),
            _ => None,
        };
    }

    /// Mirrors `GM_ComboBox::GetPointer` (folded with `GM_ListBox::GetPointer` at `0x005deeb0`).
    pub fn get_pointer(&self) -> Option<&[GmComboBoxItem]> {
        self.items.as_deref()
    }

    /// `GM_ComboBox::SetDword` (`0x005de650`, RVA `0x1de650`, `g_m_comps2.h:1002`).
    ///
    /// Selects the first item whose `value` matches, or clears selection if none matches.
    pub fn set_dword(&mut self, value: u32) {
        self.selected = self
            .items
            .as_ref()
            .and_then(|list| list.iter().position(|item| item.value == value));
    }

    /// `GM_ComboBox::GetDword` (`0x005de690`, RVA `0x1de690`, `g_m_comps2.h:1005`).
    ///
    /// Returns the selected item's value, or `u32::MAX` (`(uint)-1`) when nothing is selected.
    pub fn get_dword(&self) -> u32 {
        self.selected_item()
            .map_or(u32::MAX, |item| item.value)
    }

    /// `GM_ComboBox::GetText` (`0x005de6a0`, RVA `0x1de6a0`, `g_m_comps2.h:1008`).
    ///
    /// Returns the selected item's text, or `None` when nothing is selected.
    pub fn get_text(&self) -> Option<&str> {
        self.selected_item().map(|item| item.text.as_str())
    }

    #[inline]
    fn selected_item(&self) -> Option<&GmComboBoxItem> {
        let idx = self.selected?;
        self.items.as_ref()?.get(idx)
    }

    /// `GM_ComboBox::Draw` (`0x005de6b0`, RVA `0x1de6b0`, `g_m_comps2.h:1011`).
    ///
    /// Draws the grey box, black frame, right-hand square button with down/up triangle
    /// (up when this combo's menu is currently open above an inactive parent menu, red while
    /// active), and the selected item's text.
    pub fn draw(&self, draw_flags: u32, surface: &mut DrawSurface) {
        let direction = if (draw_flags & MENUDRAW_ACTIVE_MENU) == 0
            && surface.active_menu_open_id == self.base.id
        {
            TRIANGLE_UP
        } else {
            TRIANGLE_DOWN
        };
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        surface.rectangle_filled(x, y, sx, sy, COLOR_GREY_BG, None);
        let arrow_color = if (self.base.flags & COMPF_ACTIVE) != 0 {
            COLOR_RED_ACCENT
        } else {
            COLOR_BLACK
        };
        surface.rectangle(x, y, sx, sy, COLOR_BLACK);
        surface.rectangle(x + sx - sy, y, sy, sy, COLOR_BLACK);
        let size = sy * 0.5 + 1.0;
        surface.triangle(
            x + sx - sy + sy * 0.25,
            y + sy * 0.25,
            size,
            size,
            direction,
            arrow_color,
        );
        if let Some(item) = self.selected_item() {
            surface.out_text(
                &item.text,
                [x, y, sx, sy],
                COLOR_BLACK,
                OUTTEXT_INDENT | OUTTEXT_FIT,
                0,
            );
        }
    }

    /// `GM_ComboBox::Mouse` (`0x005de880`, RVA `0x1de880`, `g_m_comps2.h:1014`).
    ///
    /// Left button release while the cursor is over the component opens `GM_ComboMenu`.
    pub fn mouse(&mut self, mouse: MouseInput, menu_host: &mut impl MenuWindowHost) -> u32 {
        if (mouse.buttons & MENUMOUSE_LEFT_RELEASED) != 0
            && self.base.is_over_active(mouse.x as f32, mouse.y as f32)
        {
            menu_host.open_combo_menu(self.base.id);
        }
        0
    }

    /// `GM_ComboBox::Key` (`0x005deb30`, RVA `0x1deb30`, `g_m_comps2.h:1029`).
    ///
    /// `DIK_SPACE`, `DIK_RETURN`, and `DIK_NUMPADENTER` open `GM_ComboMenu`.
    pub fn key(
        &mut self,
        _shift_keys: u32,
        key: u32,
        menu_host: &mut impl MenuWindowHost,
    ) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            menu_host.open_combo_menu(self.base.id);
        }
        0
    }
}

// ============================================================================
// Section 5: GM_ComboWindow (`game/ui/g_m_comps2.h`, 1 function)
// ============================================================================

/// Combo box drop-down window container (`'cmbw'`).
///
/// Mirrors `GM_ComboWindow` (`game/ui/g_m_comps2.h:541-556`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComboWindow {
    pub base: ComponentBase,
}

impl GmComboWindow {
    pub fn new(base: ComponentBase) -> Self {
        Self { base }
    }

    /// `GM_ComboWindow::GetType` (`0x005decb0`, RVA `0x1decb0`, `g_m_comps2.h:1032`).
    pub fn get_type(&self) -> u32 {
        TYPE_COMBO_WINDOW
    }

    /// Mirrors `GM_ComboWindow::CanBeParent`.
    pub fn can_be_parent(&self) -> bool {
        true
    }
}

// ============================================================================
// Section 6: GM_ListBox (`game/ui/g_m_comps2.h`, 5 functions)
// ============================================================================

/// Mirrors `GM_ListBoxStruct` (`game/ui/g_m_comps2.h:559-564`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmListBoxItem {
    pub text: String,
    pub unknown_4: u32,
    pub selected: bool,
}

impl GmListBoxItem {
    pub fn new(text: impl Into<String>, selected: bool) -> Self {
        Self {
            text: text.into(),
            unknown_4: 0,
            selected,
        }
    }
}

/// Multi-select scrolled list box component (`'list'`).
///
/// Mirrors `GM_ListBox` (`game/ui/g_m_comps2.h:575-699`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmListBox {
    pub base: ComponentBase,
    items: Option<Vec<GmListBoxItem>>,
    pub scroll_max: f32,
    pub scroll: f32,
}

impl GmListBox {
    pub fn new(mut base: ComponentBase) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            items: None,
            scroll_max: 100.0,
            scroll: 0.0,
        }
    }

    /// `GM_ListBox::GetType` (`0x005dee10`, RVA `0x1dee10`, `g_m_comps2.h:1038`).
    pub fn get_type(&self) -> u32 {
        TYPE_LIST_BOX
    }

    /// `GM_ListBox::SetPointer` (`0x005dee20`, RVA `0x1dee20`, `g_m_comps2.h:1041`).
    ///
    /// Recomputes `scroll_max = max(0, items.len() * LISTBOX_ROW_HEIGHT - sy)` and clamps `scroll`.
    pub fn set_pointer(&mut self, value: Option<Vec<GmListBoxItem>>) {
        self.items = value;
        self.scroll_max = match &self.items {
            Some(list) => {
                let total_height =
                    list.len().saturating_mul(LISTBOX_ROW_HEIGHT as usize) as f32;
                total_height - self.base.sy
            }
            None => 0.0,
        };
        if self.scroll_max < 0.0 {
            self.scroll_max = 0.0;
        }
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
        }
    }

    /// `GM_ListBox::GetPointer` (`0x005deeb0`, RVA `0x1deeb0`, `g_m_comps2.h:1045`).
    pub fn get_pointer(&self) -> Option<&[GmListBoxItem]> {
        self.items.as_deref()
    }

    /// `GM_ListBox::Draw` (`0x005deec0`, RVA `0x1deec0`, `g_m_comps2.h:1048`).
    ///
    /// Draws the right-hand unscaled scrollbar, outlines, clipped item rows (selected rows on
    /// translucent blue), and restores the full-screen viewport.
    pub fn draw(&self, _draw_flags: u32, surface: &mut DrawSurface) {
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        let thumb_y = if self.scroll_max > 0.0 {
            self.scroll / self.scroll_max * (sy - SCROLL_BAR_WIDTH * 3.0)
        } else {
            0.0
        };
        let thumb_color = if (self.base.flags & COMPF_ACTIVE) != 0 {
            COLOR_RED_THUMB
        } else {
            COLOR_GREY_THUMB
        };
        surface.rectangle_filled(
            x + sx - SCROLL_BAR_WIDTH,
            y + thumb_y + SCROLL_BAR_WIDTH,
            SCROLL_BAR_WIDTH,
            SCROLL_BAR_WIDTH,
            thumb_color,
            None,
        );
        surface.rectangle(x, y, sx, sy, COLOR_BLACK);
        surface.rectangle(x + sx - SCROLL_BAR_WIDTH, y, SCROLL_BAR_WIDTH, sy, COLOR_BLACK);
        surface.rectangle(
            x + sx - SCROLL_BAR_WIDTH,
            y + SCROLL_BAR_WIDTH,
            SCROLL_BAR_WIDTH,
            sy - SCROLL_BAR_WIDTH * 2.0,
            COLOR_BLACK,
        );
        surface.set_viewport(
            (x + 1.0) as i32,
            (y + 1.0) as i32,
            (sx - (SCROLL_BAR_WIDTH + 1.0)) as i32,
            (sy - 1.0) as i32,
        );
        if let Some(list) = &self.items {
            let mut row_y = y - self.scroll;
            let row_h = LISTBOX_ROW_HEIGHT as f32;
            for item in list {
                if item.selected {
                    surface.rectangle_filled(x, row_y, sx, row_h, COLOR_BLUE_SELECTED, None);
                }
                surface.out_text(&item.text, [x, row_y, 10.0, row_h], COLOR_BLACK, 0, 0);
                row_y += row_h;
            }
        }
        surface.set_viewport(0, 0, surface.scrn_sx, surface.scrn_sy);
    }

    /// `GM_ListBox::Key` (`0x005df1c0`, RVA `0x1df1c0`, `g_m_comps2.h:1054`).
    ///
    /// `DIK_UP` scrolls up by `10.0`, `DIK_DOWN` scrolls down by `10.0`, clamped to
    /// `[0.0, scroll_max]`. Always returns `0`.
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_UP {
            self.scroll -= 10.0;
        } else if key == DIK_DOWN {
            self.scroll += 10.0;
        }
        self.scroll = clamp_scroll_vc6(self.scroll, self.scroll_max);
        0
    }
}

// ============================================================================
// Section 7: GM_ListCars (`game/ui/g_m_comps2.h`, 4 functions)
// ============================================================================

/// Smooth-scrolling car list component (`'lstc'`).
///
/// Mirrors `GM_ListCars` (`game/ui/g_m_comps2.h:712-803`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmListCars {
    pub base: ComponentBase,
    pub items: Option<Vec<String>>,
    pub target: i32,
    pub selected: u32,
    pub scroll: f32,
    pub row_height: f32,
}

impl GmListCars {
    pub fn new(mut base: ComponentBase, screen_scale_y: f32) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            items: None,
            target: 0,
            selected: 0,
            scroll: 0.0,
            row_height: screen_scale_y * LISTCARS_ROW_HEIGHT,
        }
    }

    /// `GM_ListCars::GetType` (`0x005df340`, RVA `0x1df340`, `g_m_comps2.h:1057`).
    pub fn get_type(&self) -> u32 {
        TYPE_LIST_CARS
    }

    /// `GM_ListCars::SetDword` (`0x005df360`, RVA `0x1df360`, `g_m_comps2.h:1060`).
    ///
    /// Sets both `target` and `selected` to `value`.
    pub fn set_dword(&mut self, value: u32) {
        self.target = value as i32;
        self.selected = value;
    }

    /// `GM_ListCars::Tick` (`0x005df380`, RVA `0x1df380`, `g_m_comps2.h:1063`).
    ///
    /// Advances `scroll` toward `target * row_height` at 10 rows per second, committing
    /// `selected = target` once `scroll` reaches or crosses `target_scroll`.
    pub fn tick(&mut self, time: u32) {
        let target_scroll = (self.target as f32) * self.row_height;
        let seconds = (time as f32) * 0.001;
        if self.scroll > target_scroll {
            self.scroll -= seconds * self.row_height * 10.0;
            if self.scroll < target_scroll {
                self.scroll = target_scroll;
                self.selected = self.target as u32;
            }
        } else {
            self.scroll += seconds * self.row_height * 10.0;
            if self.scroll > target_scroll {
                self.scroll = target_scroll;
                self.selected = self.target as u32;
            }
        }
    }

    /// `GM_ListCars::Draw` (`0x005df410`, RVA `0x1df410`, `g_m_comps2.h:1066`).
    ///
    /// Draws the selection arrow beside the third row and all visible items clipped to the
    /// component viewport (selected row red while active, all other rows white). Does nothing
    /// when `items` is `None`.
    pub fn draw(&self, _draw_flags: u32, surface: &mut DrawSurface) {
        let Some(list) = &self.items else {
            return;
        };
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        let rh = self.row_height;
        surface.triangle(
            x - rh,
            y + rh * 2.0,
            rh * 0.6,
            rh,
            TRIANGLE_RIGHT,
            COLOR_RED_ACCENT,
        );
        surface.set_viewport(x as i32, y as i32, sx as i32, sy as i32);
        let is_active = (self.base.flags & COMPF_ACTIVE) != 0;
        for (i, label) in list.iter().enumerate() {
            let color = if i as u32 == self.selected && is_active {
                COLOR_RED_ACCENT
            } else {
                COLOR_WHITE
            };
            let row_y = ((i + 2) as f32) * rh + y - self.scroll;
            surface.out_text(label, [x, row_y, sx, rh], color, 0, 0);
        }
        surface.set_viewport(0, 0, surface.scrn_sx, surface.scrn_sy);
    }
}

// ============================================================================
// Section 8: GM_ViewScroll (`game/ui/g_m_comps2.h`, 3 functions)
// ============================================================================

/// Drag-speed view scroll component (`'vscr'`).
///
/// Mirrors `GM_ViewScroll` (`game/ui/g_m_comps2.h:809-849`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmViewScroll {
    pub base: ComponentBase,
    pub press_x: i32,
    pub press_y: i32,
    pub speed_x: f32,
    pub speed_y: f32,
}

impl GmViewScroll {
    pub fn new(base: ComponentBase) -> Self {
        Self {
            base,
            press_x: 0,
            press_y: 0,
            speed_x: 0.0,
            speed_y: 0.0,
        }
    }

    /// `GM_ViewScroll::GetType` (`0x005df760`, RVA `0x1df760`, `g_m_comps2.h:1072`).
    pub fn get_type(&self) -> u32 {
        TYPE_VIEW_SCROLL
    }

    /// `GM_ViewScroll::GetRangeFloat` (`0x005df770`, RVA `0x1df770`, `g_m_comps2.h:1075`).
    ///
    /// Writes `speed_x` into `min` and `speed_y` into `max`.
    pub fn get_range_float(&self, min: &mut f32, max: &mut f32) {
        *min = self.speed_x;
        *max = self.speed_y;
    }

    /// `GM_ViewScroll::Mouse` (`0x005df790`, RVA `0x1df790`, `g_m_comps2.h:1078`).
    ///
    /// Captures press origin on `MENUMOUSE_LEFT_PRESSED`; while `MENUMOUSE_LEFT` is held,
    /// computes `(x - press_x) / time` and `(y - press_y) / time` and returns `base.id`.
    pub fn mouse(&mut self, x: i32, y: i32, _z: i32, buttons: u32, time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT_PRESSED) != 0 {
            self.press_x = x;
            self.press_y = y;
        }
        if (buttons & MENUMOUSE_LEFT) != 0 {
            let dt = time as f32;
            self.speed_x = (x - self.press_x) as f32 / dt;
            self.speed_y = (y - self.press_y) as f32 / dt;
            return self.base.id;
        }
        0
    }
}

// ============================================================================
// Section 9: GM_TextInput (`game/ui/g_m_comps2.h`, 1 function)
// ============================================================================

/// Placeholder text input component (`'tinp'`).
///
/// Mirrors `GM_TextInput` (`game/ui/g_m_comps2.h:853-868`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmTextInput {
    pub base: ComponentBase,
}

impl GmTextInput {
    pub fn new(base: ComponentBase) -> Self {
        Self { base }
    }

    /// `GM_TextInput::GetType` (`0x005df8e0`, RVA `0x1df8e0`, `g_m_comps2.h:1081`).
    pub fn get_type(&self) -> u32 {
        TYPE_TEXT_INPUT
    }
}

// ============================================================================
// Section 10: GM_StaticTextBig (`game/ui/g_m_comps2.h`, 4 functions)
// ============================================================================

/// Multi-line wrapped static text component (`'stxb'`).
///
/// Mirrors `GM_StaticTextBig` (`game/ui/g_m_comps2.h:878-947`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextBig {
    pub base: ComponentBase,
    pub lines: u32,
    pub buffer: String,
}

impl GmStaticTextBig {
    pub fn new(base: ComponentBase) -> Self {
        Self {
            base,
            lines: 0,
            buffer: String::new(),
        }
    }

    /// Mirrors `GM_StaticTextBig::Clear` (`game/ui/g_m_comps2.h:892`).
    pub fn clear(&mut self) {
        self.lines = 0;
        self.buffer.clear();
    }

    /// Mirrors `GM_StaticTextBig::AddText` (`game/ui/g_m_comps2.h:899`).
    ///
    /// Wraps `text` using `HledejZlom` in font `1`, appending each line terminated by `'~'`
    /// while staying within `STATICTEXTBIG_LIMIT` (3000 bytes). Drops a space or `'~'` at the
    /// break point.
    pub fn add_text(&mut self, text: Option<&str>, breaker: &impl LineBreaker) {
        let Some(mut rem) = text else {
            return;
        };
        self.lines = self.lines.saturating_add(1);
        loop {
            let brk = breaker.hledej_zlom(rem, self.base.sx, self.base.sy, 1);
            if let Some(pos) = brk {
                let len = pos.min(rem.len());
                if self.buffer.len().saturating_add(len) > STATICTEXTBIG_LIMIT {
                    return;
                }
                self.buffer.push_str(&rem[..len]);
                self.buffer.push('~');
                let rest = &rem[len..];
                if rest.is_empty() {
                    return;
                }
                rem = rest.strip_prefix([' ', '~']).unwrap_or(rest);
            }
            self.lines = self.lines.saturating_add(1);
            if brk.is_none() {
                break;
            }
        }
    }

    /// `GM_StaticTextBig::GetType` (`0x005dfab0`, RVA `0x1dfab0`, `g_m_comps2.h:1084`).
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_BIG
    }

    /// `GM_StaticTextBig::SetText` (`0x005dfac0`, RVA `0x1dfac0`, `g_m_comps2.h:1087`).
    pub fn set_text(&mut self, text: Option<&str>, breaker: &impl LineBreaker) {
        self.clear();
        self.add_text(text, breaker);
    }

    /// `GM_StaticTextBig::SetTextID` (`0x005dfb60`, RVA `0x1dfb60`, `g_m_comps2.h:1090`).
    ///
    /// Clears and wraps the text database entry for `id` without overwriting `base.text_id`.
    pub fn set_text_id(
        &mut self,
        id: u32,
        text_db: &impl TextDatabase,
        breaker: &impl LineBreaker,
    ) {
        self.clear();
        self.add_text(text_db.get_text_or_null(id), breaker);
    }

    /// Mirrors `GM_StaticTextBig::GetFloat` (`game/ui/g_m_comps2.h:933`).
    pub fn get_float(&self) -> f32 {
        (self.lines as f32) * self.base.sy
    }

    /// `GM_StaticTextBig::Draw` (`0x005dfc30`, RVA `0x1dfc30`, `g_m_comps2.h:1096`).
    ///
    /// In `COMPF_ALTERNATE_STYLE`, draws centered red text in font `1`; otherwise draws
    /// left-aligned white text in font `0`.
    pub fn draw(&self, _draw_flags: u32, surface: &mut DrawSurface) {
        let rect = [self.base.x, self.base.y, self.base.sx, self.base.sy];
        if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
            surface.out_text_multi_line(
                &self.buffer,
                rect,
                COLOR_RED_ACCENT,
                OUTTEXT_CENTER,
                1,
            );
        } else {
            surface.out_text_multi_line(&self.buffer, rect, COLOR_WHITE, 0, 0);
        }
    }
}

// ============================================================================
// Section 11: GM_Grid (`game/ui/g_m_compsm.cpp` + `g_m_compsm.h`, 7 functions)
// ============================================================================

/// Mirrors `GM_GridCell` (`game/ui/g_m_compsm.h:11-17`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmGridCell {
    pub text: String,
    pub color: u32,
    pub size: f32,
    pub flags: u32,
}

impl GmGridCell {
    pub fn new(text: &str, color: u32, size: f32, flags: u32) -> Self {
        Self {
            text: truncate_bytes(text, GRID_CELL_TEXT_SIZE),
            color,
            size,
            flags,
        }
    }
}

/// Scrolled grid/table component (`'grid'`, PC only).
///
/// Mirrors `GM_Grid` (`game/ui/g_m_compsm.h:26-108` and `game/ui/g_m_compsm.cpp:17-147`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmGrid {
    pub base: ComponentBase,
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
    pub fn new(mut base: ComponentBase, screen_scale_x: f32, screen_scale_y: f32) -> Self {
        base.flags |= COMPF_ACTIVATABLE | COMPF_MOUSE_CAPTURE;
        let mut grid = Self {
            base,
            rows: 0,
            cols: 0,
            cells: Vec::new(),
            row_heights: Vec::new(),
            col_widths: Vec::new(),
            scroll_max: 100.0,
            scroll: 0.0,
            bar_width: screen_scale_x * SCROLL_BAR_WIDTH,
        };
        grid.create(5, 5, 20.0, COLOR_GRID_DEFAULT_TEXT, screen_scale_y);
        grid
    }

    /// Mirrors `GM_Grid::Create` (`0x005dfe00`, `game/ui/g_m_compsm.cpp:17`).
    pub fn create(&mut self, rows: u32, cols: u32, size: f32, color: u32, screen_scale_y: f32) {
        let scaled_size = size * screen_scale_y;
        self.cols = cols;
        self.rows = rows;
        let cols_usize = cols as usize;
        let rows_usize = rows as usize;
        let col_w = if cols > 0 {
            self.base.sx / (cols as f32)
        } else {
            0.0
        };
        self.col_widths = vec![col_w; cols_usize];
        self.row_heights = vec![scaled_size; rows_usize];
        let cell_flags = self.base.flags & (COMPF_FONT | COMPF_TEXT_RIGHT | COMPF_TEXT_CENTER);
        let template = GmGridCell::new(&self.base.text, color, scaled_size, cell_flags);
        self.cells = vec![template; rows_usize.saturating_mul(cols_usize)];
        self.update_scroll_max();
    }

    /// Mirrors `GM_Grid::UpdateScrollMax` (`0x005e0340`, `game/ui/g_m_compsm.cpp:142`).
    pub fn update_scroll_max(&mut self) {
        let mut height = 0.0_f32;
        for &h in self.row_heights.iter().take(self.rows as usize) {
            height += h;
        }
        self.scroll_max = height - self.base.sy;
    }

    /// Mirrors `GM_Grid::CanBeParent`.
    pub fn can_be_parent(&self) -> bool {
        true
    }

    /// `GM_Grid::GetType` (`0x005e0420`, RVA `0x1e0420`, `g_m_compsm.h:111`).
    pub fn get_type(&self) -> u32 {
        TYPE_GRID
    }

    /// `GM_Grid::GetClientOrigin` (`0x005e0430`, RVA `0x1e0430`, `g_m_compsm.h:114`).
    ///
    /// Sets `x = this->x` and `y = this->y - scroll`.
    pub fn get_client_origin(&self, x: &mut f32, y: &mut f32) {
        *x = self.base.x;
        *y = self.base.y - self.scroll;
    }

    /// `GM_Grid::IsOverActive` (`0x005e0450`, RVA `0x1e0450`, `g_m_compsm.h:117`).
    ///
    /// Hit-tests the right-hand scrollbar strip `[x + sx - bar_width, x + sx] x [y, y + sy]`.
    pub fn is_over_active(&self, x: f32, y: f32) -> bool {
        let lx = x - (self.base.x + self.base.sx - self.bar_width);
        let ly = y - self.base.y;
        !(lx < 0.0 || lx > self.bar_width || ly < 0.0 || ly > self.base.sy)
    }

    /// `GM_Grid::SetFloat` (`0x005e04b0`, RVA `0x1e04b0`, `g_m_compsm.h:120`).
    ///
    /// Assigns `scroll` directly without clamping.
    pub fn set_float(&mut self, value: f32) {
        self.scroll = value;
    }

    /// `GM_Grid::Draw` (`0x005dff60`, RVA `0x1dff60`, `g_m_compsm.cpp:48`).
    ///
    /// Draws the scrollbar (when `scroll_max > 0.0`), alternating row stripes
    /// (`COMPF_ALTERNATE_COLOR`), grid outlines (`COMPF_ALTERNATE_STYLE`), and column-clipped
    /// visible cells with per-cell alignment and font, then restores the screen viewport.
    pub fn draw(&self, _draw_flags: u32, surface: &mut DrawSurface) {
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        let bar_w = self.bar_width;

        let width = if self.scroll_max <= 0.0 {
            surface.set_viewport(x as i32, y as i32, (sx + 1.0) as i32, (sy + 1.0) as i32);
            sx
        } else {
            let thumb_y = self.scroll / self.scroll_max * (sy - bar_w * 3.0);
            let thumb_color = if (self.base.flags & COMPF_ACTIVE) != 0 {
                COLOR_RED_THUMB
            } else {
                COLOR_GREY_THUMB
            };
            surface.rectangle_filled(
                x + sx - bar_w,
                y + bar_w + thumb_y,
                bar_w,
                bar_w,
                thumb_color,
                None,
            );
            surface.rectangle(x + sx - bar_w, y, bar_w, sy, COLOR_BLACK);
            surface.rectangle(
                x + sx - bar_w,
                y + bar_w,
                bar_w,
                sy - bar_w * 2.0,
                COLOR_BLACK,
            );
            surface.set_viewport(
                x as i32,
                y as i32,
                (sx - bar_w) as i32,
                (sy + 1.0) as i32,
            );
            sx - bar_w
        };

        let rows = (self.rows as usize).min(self.row_heights.len());
        let cols = (self.cols as usize).min(self.col_widths.len());

        if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            let mut cy = y - self.scroll;
            let mut i = 1;
            while i < rows {
                cy += self.row_heights[i - 1];
                surface.rectangle_filled(x, cy, width, self.row_heights[i], COLOR_GREY_BG, None);
                cy += self.row_heights[i];
                i += 2;
            }
        }

        if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
            surface.rectangle(x, y, sx, sy, COLOR_BLACK);
            let mut cy = y - self.scroll;
            for &h in self.row_heights.iter().take(rows.saturating_sub(1)) {
                cy += h;
                surface.line(x, cy, width, 0.0, COLOR_BLACK);
            }
            let mut cx = x;
            for &w in self.col_widths.iter().take(cols.saturating_sub(1)) {
                cx += w;
                surface.line(cx, y, 0.0, sy, COLOR_BLACK);
            }
        }

        let mut cx = x;
        let stride = self.cols as usize;
        for (col, &col_w) in self.col_widths.iter().take(cols).enumerate() {
            let mut cy = y - self.scroll;
            if cx > x + width {
                break;
            }
            if cx + col_w < x + width {
                surface.set_viewport(cx as i32, y as i32, col_w as i32, sy as i32);
            } else {
                let rest = x + width - cx;
                if rest < 2.0 {
                    break;
                }
                surface.set_viewport(cx as i32, y as i32, rest as i32, sy as i32);
            }
            for (row, &row_h) in self.row_heights.iter().take(rows).enumerate() {
                if cy + row_h >= y {
                    if let Some(cell) = self
                        .cells
                        .get(row.saturating_mul(stride).saturating_add(col))
                    {
                        let font = cell.flags & COMPF_FONT;
                        if (cell.flags & COMPF_TEXT_CENTER) != 0 {
                            surface.out_text(
                                &cell.text,
                                [cx, cy, col_w, cell.size],
                                cell.color,
                                OUTTEXT_CENTER,
                                font,
                            );
                        } else if (cell.flags & COMPF_TEXT_RIGHT) != 0 {
                            surface.out_text(
                                &cell.text,
                                [cx, cy, col_w, cell.size],
                                cell.color,
                                OUTTEXT_RIGHT,
                                font,
                            );
                        } else {
                            surface.out_text(
                                &cell.text,
                                [cx, cy, 0.0, cell.size],
                                cell.color,
                                0,
                                font,
                            );
                        }
                    }
                }
                cy += row_h;
                if cy > y + sy {
                    break;
                }
            }
            cx += col_w;
        }
        surface.set_viewport(0, 0, surface.scrn_sx, surface.scrn_sy);
    }

    /// `GM_Grid::Mouse` (`0x005e04c0`, RVA `0x1e04c0`, `g_m_compsm.h:123`).
    ///
    /// While `MENUMOUSE_LEFT` is held, maps the mouse's Y position onto the scrollbar track
    /// and clamps `scroll` into `[0.0, scroll_max]`. Always returns `0`.
    pub fn mouse(&mut self, _x: i32, y: i32, _z: i32, buttons: u32, _time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT) != 0 {
            let raw = ((y as f32) - self.base.y - self.bar_width * 1.5)
                / (self.base.sy - self.bar_width * 3.0)
                * self.scroll_max;
            self.scroll = clamp_scroll_vc6(raw, self.scroll_max);
        }
        0
    }

    /// `GM_Grid::Key` (`0x005e0520`, RVA `0x1e0520`, `g_m_compsm.h:126`).
    ///
    /// `DIK_UP` decrements `scroll` by `10.0`, `DIK_DOWN` increments by `10.0`, clamped to
    /// `[0.0, scroll_max]`. Always returns `0`.
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_UP {
            self.scroll -= 10.0;
        } else if key == DIK_DOWN {
            self.scroll += 10.0;
        }
        self.scroll = clamp_scroll_vc6(self.scroll, self.scroll_max);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(a: f32, b: f32) {
        assert!(
            (a - b).abs() < 1e-4,
            "expected {a} to be within 1e-4 of {b}"
        );
    }

    fn base_rect(id: u32, x: f32, y: f32, sx: f32, sy: f32) -> ComponentBase {
        ComponentBase {
            id,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
            text_id: 0,
            text: String::new(),
            x,
            y,
            sx,
            sy,
            rel_x: x,
            rel_y: y,
        }
    }

    #[test]
    fn set_control_to_vid_lifecycle_and_all_control_rules() {
        let joy_pos = ControlBinding {
            half: CONTROL_AXIS_POSITIVE,
            device: CONTROL_JOY,
            code: 2,
            joy: 0,
        };

        let mut dlg = GmSetControlToVid::new(CTRL_AIM, 0, joy_pos);
        assert_eq!(dlg.on_before_create(), "setcontroltovid");
        assert_eq!(dlg.on_key(DIK_ESCAPE, 0), SETCONTROLTOVID_NO as i32);
        assert_eq!(dlg.on_key(0x1c, 0), 0);

        let mut store = InMemoryBindingStore::new();
        store.set_binding(0, joy_pos);
        // Unrelated ID does nothing.
        assert_eq!(dlg.on_click(999, &mut store), 0);
        assert_eq!(dlg.closed_code, None);

        // NO closes without changing bindings.
        assert_eq!(dlg.on_click(SETCONTROLTOVID_NO, &mut store), 0);
        assert_eq!(dlg.closed_code, Some(MENU_CLOSE_CANCEL));
        assert_eq!(store.get_binding(CTRL_AIM), ControlBinding::UNBOUND);

        // YES on CTRL_AIM forces CONTROL_AXIS_FULL.
        let mut aim_dlg = GmSetControlToVid::new(CTRL_AIM, 0, joy_pos);
        assert_eq!(aim_dlg.on_click(SETCONTROLTOVID_YES, &mut store), 0);
        assert_eq!(aim_dlg.closed_code, Some(MENU_CLOSE_CANCEL));
        assert_eq!(store.get_binding(CTRL_AIM).half, CONTROL_AXIS_FULL);

        // YES on CTRL_AIM + CTRL_SECONDARY also forces CONTROL_AXIS_FULL.
        let mut aim2_dlg = GmSetControlToVid::new(CTRL_AIM + CTRL_SECONDARY, 0, joy_pos);
        assert_eq!(aim2_dlg.on_click(SETCONTROLTOVID_YES, &mut store), 0);
        assert_eq!(
            store.get_binding(CTRL_AIM + CTRL_SECONDARY).half,
            CONTROL_AXIS_FULL
        );

        // YES on CTRL_CLUTCH + CTRL_SECONDARY calls remove_binding(..., true) BEFORE setting pedal,
        // then remove_binding(..., false) AFTER setting pedal.
        let mut clutch_store = InMemoryBindingStore::new();
        let mut clutch_dlg = GmSetControlToVid::new(CTRL_CLUTCH + CTRL_SECONDARY, 0, joy_pos);
        assert_eq!(clutch_dlg.on_click(SETCONTROLTOVID_YES, &mut clutch_store), 0);
        assert_eq!(clutch_store.removed_calls.len(), 2);
        assert!(clutch_store.removed_calls[0].2);
        assert_eq!(clutch_store.removed_calls[0].1.half, CONTROL_AXIS_POSITIVE);
        assert!(!clutch_store.removed_calls[1].2);
        assert_eq!(clutch_store.removed_calls[1].1.half, CONTROL_AXIS_PEDAL);
        assert_eq!(
            clutch_store.get_binding(CTRL_CLUTCH + CTRL_SECONDARY).half,
            CONTROL_AXIS_PEDAL
        );

        // Opposite-binding controls.
        let pairs = [
            (CTRL_LEFT + CTRL_SECONDARY, CTRL_RIGHT + CTRL_SECONDARY),
            (CTRL_RIGHT + CTRL_SECONDARY, CTRL_LEFT + CTRL_SECONDARY),
            (CTRL_STEER_LEFT + CTRL_SECONDARY, CTRL_STEER_RIGHT + CTRL_SECONDARY),
            (CTRL_STEER_RIGHT + CTRL_SECONDARY, CTRL_STEER_LEFT + CTRL_SECONDARY),
        ];
        for (ctrl, expected_opp) in pairs {
            let mut s = InMemoryBindingStore::new();
            let mut d = GmSetControlToVid::new(ctrl, 1, joy_pos);
            assert_eq!(d.on_click(SETCONTROLTOVID_YES, &mut s), 0);
            assert_eq!(s.opposite_calls.len(), 1);
            assert_eq!(s.opposite_calls[0].0, expected_opp);
            assert_eq!(s.get_binding(expected_opp).half, CONTROL_AXIS_NEGATIVE);
            assert_eq!(s.get_binding(ctrl), joy_pos);
        }
    }

    #[test]
    fn wait_for_vid_before_create_close_child_and_close() {
        let mut wait = GmWaitForVid::new(CTRL_LEFT);
        assert_eq!(wait.on_before_create(), "waitforvid");
        assert_eq!(wait.on_close_child(Some("setcontroltovid"), 42, 7), 0);
        assert_eq!(wait.closed_code, Some(7));

        let mut parent = RecordingParentMenu::default();
        assert_eq!(wait.on_close(Some(&mut parent)), 0);
        assert_eq!(parent.force_update_count, 1);

        let no_parent: Option<&mut RecordingParentMenu> = None;
        assert_eq!(wait.on_close(no_parent), 0);
    }

    #[test]
    fn vidc_type_force_update_mouse_and_key() {
        let mut base = base_rect(10, 0.0, 0.0, 120.0, 20.0);
        base.text_id = CTRL_LEFT as u32;
        let mut vidc = GmVidc::new(base);
        assert_eq!(vidc.get_type(), TYPE_VIDC);
        assert_ne!(vidc.base.flags & COMPF_ACTIVATABLE, 0);

        let mut store = InMemoryBindingStore::new();
        let mut names = InMemoryControlNames::default();
        let key_w = ControlBinding {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_KEY,
            code: 0x11,
            joy: 0,
        };
        store.set_binding(CTRL_LEFT, key_w);
        names.names.insert((CONTROL_KEY, 0x11, 0), "W".to_owned());

        vidc.force_update(&store, &names);
        assert_eq!(vidc.buffer, "W");
        assert_eq!(vidc.base.text, "W");

        // Joystick positive, negative, and unknown name.
        let joy_pos = ControlBinding {
            half: CONTROL_AXIS_POSITIVE,
            device: CONTROL_JOY,
            code: 1,
            joy: 2,
        };
        store.set_binding(CTRL_LEFT, joy_pos);
        names
            .names
            .insert((CONTROL_JOY, 1, 2), "X Axis".to_owned());
        vidc.force_update(&store, &names);
        assert_eq!(vidc.buffer, "Joy2 / X Axis / +");

        let joy_neg = ControlBinding {
            half: CONTROL_AXIS_NEGATIVE,
            ..joy_pos
        };
        store.set_binding(CTRL_LEFT, joy_neg);
        vidc.force_update(&store, &names);
        assert_eq!(vidc.buffer, "Joy2 / X Axis / -");

        let joy_unk = ControlBinding {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_JOY,
            code: 99,
            joy: 0,
        };
        store.set_binding(CTRL_LEFT, joy_unk);
        vidc.force_update(&store, &names);
        assert_eq!(vidc.buffer, "Joy0 / Unknown");

        // Mouse release opens WaitForVid; press alone does not.
        let mut host = RecordingMenuHost::default();
        let press = MouseInput {
            x: 10,
            y: 10,
            z: 0,
            buttons: MENUMOUSE_LEFT_PRESSED,
            time: 16,
        };
        assert_eq!(vidc.mouse(press, &mut host), 0);
        assert!(host.opened_wait_for_vid.is_empty());

        let release = MouseInput {
            buttons: MENUMOUSE_LEFT_RELEASED,
            ..press
        };
        assert_eq!(vidc.mouse(release, &mut host), 0);
        assert_eq!(host.opened_wait_for_vid, vec![(CTRL_LEFT, 10)]);

        // Key: DIK_SPACE / DIK_RETURN / DIK_NUMPADENTER open WaitForVid; DIK_BACK unbinds.
        assert_eq!(vidc.key(0, DIK_SPACE, &mut store, &names, &mut host), 0);
        assert_eq!(vidc.key(0, DIK_RETURN, &mut store, &names, &mut host), 0);
        assert_eq!(
            vidc.key(0, DIK_NUMPADENTER, &mut store, &names, &mut host),
            0
        );
        assert_eq!(host.opened_wait_for_vid.len(), 4);

        assert_eq!(vidc.key(0, DIK_BACK, &mut store, &names, &mut host), 0);
        assert_eq!(store.get_binding(CTRL_LEFT), ControlBinding::UNBOUND);
        assert_eq!(vidc.buffer, "");
        assert_eq!(vidc.base.text, "");
    }

    #[test]
    fn combo_box_and_combo_menu_full_behavior() {
        let mut combo = GmComboBox::new(base_rect(50, 100.0, 200.0, 160.0, 24.0));
        assert_eq!(combo.get_type(), TYPE_COMBO_BOX);
        assert_eq!(combo.get_dword(), u32::MAX);
        assert_eq!(combo.get_text(), None);

        combo.set_pointer(Some(vec![
            GmComboBoxItem::new("Low", 10),
            GmComboBoxItem::new("Medium", 20),
            GmComboBoxItem::new("High", 30),
        ]));
        assert_eq!(combo.get_dword(), 10);
        assert_eq!(combo.get_text(), Some("Low"));

        combo.set_dword(30);
        assert_eq!(combo.get_dword(), 30);
        assert_eq!(combo.get_text(), Some("High"));

        // Unmatched dword clears selection.
        combo.set_dword(999);
        assert_eq!(combo.get_dword(), u32::MAX);
        assert_eq!(combo.get_text(), None);

        combo.set_dword(20);
        combo.base.flags |= COMPF_ACTIVE;

        // Draw when open above inactive parent menu -> TRIANGLE_UP + red arrow.
        let mut surface = DrawSurface::new(800, 600);
        surface.active_menu_open_id = 50;
        combo.draw(0, &mut surface);
        assert_eq!(surface.commands.len(), 5);
        assert_eq!(
            surface.commands[3],
            DrawCmd::Triangle {
                x: 100.0 + 160.0 - 24.0 + 6.0,
                y: 200.0 + 6.0,
                sx: 13.0,
                sy: 13.0,
                direction: TRIANGLE_UP,
                color: COLOR_RED_ACCENT,
            }
        );
        assert_eq!(
            surface.commands[4],
            DrawCmd::OutText {
                text: "Medium".to_owned(),
                x: 100.0,
                y: 200.0,
                sx: 160.0,
                sy: 24.0,
                color: COLOR_BLACK,
                flags: OUTTEXT_INDENT | OUTTEXT_FIT,
                font: 0,
            }
        );

        // Draw when menu is active and component inactive -> TRIANGLE_DOWN + black arrow.
        combo.base.flags &= !COMPF_ACTIVE;
        let mut surface2 = DrawSurface::new(800, 600);
        surface2.active_menu_open_id = 50;
        combo.draw(MENUDRAW_ACTIVE_MENU, &mut surface2);
        assert_eq!(
            surface2.commands[3],
            DrawCmd::Triangle {
                x: 100.0 + 160.0 - 24.0 + 6.0,
                y: 200.0 + 6.0,
                sx: 13.0,
                sy: 13.0,
                direction: TRIANGLE_DOWN,
                color: COLOR_BLACK,
            }
        );

        // Mouse inside opens menu; outside does not.
        let mut menu_host = RecordingMenuHost::default();
        assert_eq!(
            combo.mouse(
                MouseInput {
                    x: 10,
                    y: 10,
                    z: 0,
                    buttons: MENUMOUSE_LEFT_RELEASED,
                    time: 16,
                },
                &mut menu_host,
            ),
            0
        );
        assert!(menu_host.opened_combo_menus.is_empty());

        assert_eq!(
            combo.mouse(
                MouseInput {
                    x: 150,
                    y: 210,
                    z: 0,
                    buttons: MENUMOUSE_LEFT_RELEASED,
                    time: 16,
                },
                &mut menu_host,
            ),
            0
        );
        assert_eq!(menu_host.opened_combo_menus, vec![50]);

        // Keys open combo menu.
        assert_eq!(combo.key(0, DIK_SPACE, &mut menu_host), 0);
        assert_eq!(combo.key(0, DIK_RETURN, &mut menu_host), 0);
        assert_eq!(combo.key(0, DIK_NUMPADENTER, &mut menu_host), 0);
        assert_eq!(combo.key(0, DIK_UP, &mut menu_host), 0);
        assert_eq!(menu_host.opened_combo_menus.len(), 4);

        // ComboMenu lifecycle.
        let mut cmenu = GmComboMenu::new(50);
        assert_eq!(cmenu.on_before_create(), "combomenu");
        let mut chost = ComboMenuHost::new(1024, 768);
        chost.insert(base_rect(COMBOMENU_BACKGROUND, 0.0, 0.0, 10.0, 10.0));
        chost.insert(base_rect(COMBOMENU_WINDOW, 0.0, 0.0, 50.0, 30.0));
        chost.insert(base_rect(COMBOMENU_ITEM, 5.0, 4.0, 40.0, 20.0));

        assert_eq!(cmenu.on_create(Some(&combo), &mut chost), 0);
        if let Some(bg) = chost.components.get(&COMBOMENU_BACKGROUND) {
            assert_close(bg.sx, 1024.0);
            assert_close(bg.sy, 768.0);
        } else {
            panic!("background missing");
        }
        if let Some(win) = chost.components.get(&COMBOMENU_WINDOW) {
            assert_close(win.rel_x, 100.0);
            assert_close(win.rel_y, 224.0);
            assert_close(win.sx, 160.0);
            assert_close(win.sy, 70.0); // 30 + 20 + 20
        } else {
            panic!("window missing");
        }
        assert_eq!(
            chost.components.get(&COMBOMENU_ITEM).map(|c| c.text.as_str()),
            Some("Low")
        );
        assert_eq!(
            chost
                .components
                .get(&(COMBOMENU_ITEM + 1))
                .map(|c| c.text.as_str()),
            Some("Medium")
        );
        assert_eq!(
            chost
                .components
                .get(&(COMBOMENU_ITEM + 2))
                .map(|c| c.text.as_str()),
            Some("High")
        );

        // Clicking item 2 selects High (30) and closes.
        assert_eq!(cmenu.on_click(COMBOMENU_ITEM + 2, Some(&mut combo)), 0);
        assert_eq!(combo.get_dword(), 30);
        assert_eq!(cmenu.closed_code, Some(MENU_CLOSE_CANCEL));

        // Clicking background also closes.
        let mut cmenu_bg = GmComboMenu::new(50);
        assert_eq!(cmenu_bg.on_click(COMBOMENU_BACKGROUND, Some(&mut combo)), 0);
        assert_eq!(cmenu_bg.closed_code, Some(MENU_CLOSE_CANCEL));

        // OnClose clicks parent with open_id.
        let mut parent = RecordingParentMenu::default();
        assert_eq!(cmenu.on_close(Some(&mut parent)), 0);
        assert_eq!(parent.clicked_ids, vec![50]);

        // Empty combo hides COMBOMENU_ITEM.
        combo.set_pointer(Some(Vec::new()));
        assert_eq!(combo.get_dword(), u32::MAX);
        let mut empty_host = ComboMenuHost::new(800, 600);
        empty_host.insert(base_rect(COMBOMENU_ITEM, 5.0, 4.0, 40.0, 20.0));
        assert_eq!(cmenu.on_create(Some(&combo), &mut empty_host), 0);
        assert_eq!(
            empty_host
                .components
                .get(&COMBOMENU_ITEM)
                .map(|c| c.flags & COMPF_VISIBLE),
            Some(0)
        );
    }

    #[test]
    fn combo_window_and_text_input_types() {
        let win = GmComboWindow::new(base_rect(1, 0.0, 0.0, 100.0, 100.0));
        assert_eq!(win.get_type(), TYPE_COMBO_WINDOW);
        assert!(win.can_be_parent());

        let inp = GmTextInput::new(base_rect(2, 0.0, 0.0, 100.0, 20.0));
        assert_eq!(inp.get_type(), TYPE_TEXT_INPUT);
    }

    #[test]
    fn list_box_pointer_draw_and_key() {
        let mut lb = GmListBox::new(base_rect(20, 10.0, 20.0, 200.0, 100.0));
        assert_eq!(lb.get_type(), TYPE_LIST_BOX);
        assert_eq!(lb.get_pointer(), None);

        // 10 items * 15 = 150px; sy = 100 -> scroll_max = 50.
        let items: Vec<GmListBoxItem> = (0..10)
            .map(|i| GmListBoxItem::new(format!("Item {i}"), i == 1))
            .collect();
        lb.set_pointer(Some(items));
        assert_close(lb.scroll_max, 50.0);
        assert_eq!(lb.get_pointer().map(<[GmListBoxItem]>::len), Some(10));

        // Key scrolling and clamping.
        assert_eq!(lb.key(0, DIK_DOWN), 0);
        assert_close(lb.scroll, 10.0);
        for _ in 0..10 {
            assert_eq!(lb.key(0, DIK_DOWN), 0);
        }
        assert_close(lb.scroll, 50.0);
        for _ in 0..10 {
            assert_eq!(lb.key(0, DIK_UP), 0);
        }
        assert_close(lb.scroll, 0.0);

        // Draw active listbox.
        lb.base.flags |= COMPF_ACTIVE;
        lb.scroll = 25.0;
        let mut surface = DrawSurface::new(800, 600);
        lb.draw(0, &mut surface);
        // Thumb at scroll/scroll_max * (100 - 60) = 0.5 * 40 = 20, y = 20 + 20 + 20 = 60.
        assert_eq!(
            surface.commands[0],
            DrawCmd::RectangleFilled {
                x: 190.0,
                y: 60.0,
                sx: 20.0,
                sy: 20.0,
                color: COLOR_RED_THUMB,
                texture: None,
            }
        );
        assert_eq!(
            surface.commands[4],
            DrawCmd::SetViewport {
                x: 11,
                y: 21,
                sx: 179,
                sy: 99,
            }
        );
        // Selected item 1 has a blue highlight rectangle.
        assert!(surface.commands.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::RectangleFilled {
                color,
                ..
            } if *color == COLOR_BLUE_SELECTED
        )));
        assert_eq!(
            surface.commands.last(),
            Some(&DrawCmd::SetViewport {
                x: 0,
                y: 0,
                sx: 800,
                sy: 600,
            })
        );

        // Setting None clears scroll_max to 0 and clamps scroll to 0.
        lb.set_pointer(None);
        assert_close(lb.scroll_max, 0.0);
        assert_close(lb.scroll, 0.0);
    }

    #[test]
    fn list_cars_type_set_dword_tick_and_draw() {
        let mut lc = GmListCars::new(base_rect(30, 50.0, 60.0, 180.0, 120.0), 1.5);
        assert_eq!(lc.get_type(), TYPE_LIST_CARS);
        assert_close(lc.row_height, 30.0);

        // Draw with None items emits nothing.
        let mut empty_surface = DrawSurface::new(800, 600);
        lc.draw(0, &mut empty_surface);
        assert!(empty_surface.commands.is_empty());

        lc.items = Some(vec![
            "Bolt Ace".to_owned(),
            "Schubert Six".to_owned(),
            "Lassiter V16".to_owned(),
        ]);
        lc.set_dword(2);
        assert_eq!(lc.target, 2);
        assert_eq!(lc.selected, 2);

        // Tick scrolling down from 0 toward target=2 (target_scroll = 60.0) at 300 px/s.
        lc.selected = 0;
        lc.tick(100); // +30 px -> 30.0 (not yet at 60.0)
        assert_close(lc.scroll, 30.0);
        assert_eq!(lc.selected, 0);
        lc.tick(200); // +60 px -> crosses 60.0, snaps and commits selected=2
        assert_close(lc.scroll, 60.0);
        assert_eq!(lc.selected, 2);

        // Tick scrolling back up toward target=0.
        lc.target = 0;
        lc.tick(100); // -30 px -> 30.0
        assert_close(lc.scroll, 30.0);
        assert_eq!(lc.selected, 2);
        lc.tick(150); // -45 px -> crosses 0.0, snaps and commits selected=0
        assert_close(lc.scroll, 0.0);
        assert_eq!(lc.selected, 0);

        // Draw active highlights row 0 in red, others in white.
        lc.base.flags |= COMPF_ACTIVE;
        let mut surface = DrawSurface::new(800, 600);
        lc.draw(0, &mut surface);
        assert_eq!(
            surface.commands[0],
            DrawCmd::Triangle {
                x: 20.0,
                y: 120.0,
                sx: 18.0,
                sy: 30.0,
                direction: TRIANGLE_RIGHT,
                color: COLOR_RED_ACCENT,
            }
        );
        assert_eq!(
            surface.commands[2],
            DrawCmd::OutText {
                text: "Bolt Ace".to_owned(),
                x: 50.0,
                y: 120.0,
                sx: 180.0,
                sy: 30.0,
                color: COLOR_RED_ACCENT,
                flags: 0,
                font: 0,
            }
        );
        assert_eq!(
            surface.commands[3],
            DrawCmd::OutText {
                text: "Schubert Six".to_owned(),
                x: 50.0,
                y: 150.0,
                sx: 180.0,
                sy: 30.0,
                color: COLOR_WHITE,
                flags: 0,
                font: 0,
            }
        );
    }

    #[test]
    fn view_scroll_type_range_and_mouse() {
        let mut vs = GmViewScroll::new(base_rect(77, 0.0, 0.0, 300.0, 300.0));
        assert_eq!(vs.get_type(), TYPE_VIEW_SCROLL);

        // Press sets origin; drag computes speed and returns id.
        assert_eq!(vs.mouse(100, 200, 0, MENUMOUSE_LEFT_PRESSED, 10), 0);
        assert_eq!(vs.mouse(140, 180, 0, MENUMOUSE_LEFT, 20), 77);
        let mut min = 0.0;
        let mut max = 0.0;
        vs.get_range_float(&mut min, &mut max);
        assert_close(min, 2.0);
        assert_close(max, -1.0);

        // Released returns 0 without overwriting speed.
        assert_eq!(vs.mouse(200, 200, 0, MENUMOUSE_LEFT_RELEASED, 20), 0);
        vs.get_range_float(&mut min, &mut max);
        assert_close(min, 2.0);
        assert_close(max, -1.0);
    }

    #[test]
    fn static_text_big_type_set_text_set_text_id_and_draw() {
        let mut base = base_rect(88, 20.0, 30.0, 50.0, 16.0);
        base.text_id = 777;
        let mut st = GmStaticTextBig::new(base);
        assert_eq!(st.get_type(), TYPE_STATIC_TEXT_BIG);

        let breaker = FixedWidthLineBreaker { char_advance: 10.0 };
        // "hello world" (110px > 50px) breaks at space -> "hello~world~", 2 lines.
        st.set_text(Some("hello world"), &breaker);
        assert_eq!(st.buffer, "hello~world~");
        assert_eq!(st.lines, 2);
        assert_close(st.get_float(), 32.0);

        // Explicit '~' break drops the '~' and appends one per line.
        st.set_text(Some("ab~cd"), &breaker);
        assert_eq!(st.buffer, "ab~cd~");
        assert_eq!(st.lines, 2);

        // SetTextID reads from text database and does NOT overwrite base.text_id.
        let mut db = InMemoryTextDb::default();
        db.entries.insert(101, "one two".to_owned());
        st.set_text_id(101, &db, &breaker);
        assert_eq!(st.buffer, "one~two~");
        assert_eq!(st.base.text_id, 777);

        // Missing ID clears buffer and lines.
        st.set_text_id(999, &db, &breaker);
        assert_eq!(st.buffer, "");
        assert_eq!(st.lines, 0);

        // Draw default style vs COMPF_ALTERNATE_STYLE.
        st.set_text(Some("hi"), &breaker);
        let mut surface = DrawSurface::new(800, 600);
        st.draw(0, &mut surface);
        assert_eq!(
            surface.commands[0],
            DrawCmd::OutTextMultiLine {
                text: "hi~".to_owned(),
                x: 20.0,
                y: 30.0,
                sx: 50.0,
                sy: 16.0,
                color: COLOR_WHITE,
                flags: 0,
                font: 0,
            }
        );

        st.base.flags |= COMPF_ALTERNATE_STYLE;
        st.draw(0, &mut surface);
        assert_eq!(
            surface.commands[1],
            DrawCmd::OutTextMultiLine {
                text: "hi~".to_owned(),
                x: 20.0,
                y: 30.0,
                sx: 50.0,
                sy: 16.0,
                color: COLOR_RED_ACCENT,
                flags: OUTTEXT_CENTER,
                font: 1,
            }
        );
    }

    #[test]
    fn grid_all_seven_methods_and_draw_paths() {
        let mut base = base_rect(90, 10.0, 20.0, 200.0, 80.0);
        base.text = "cell".to_owned();
        base.flags |= COMPF_ALTERNATE_COLOR | COMPF_ALTERNATE_STYLE | COMPF_ACTIVE | 2;
        let mut grid = GmGrid::new(base, 1.0, 1.0);

        assert_eq!(grid.get_type(), TYPE_GRID);
        assert!(grid.can_be_parent());
        // Default 5 rows * 20 = 100, sy = 80 -> scroll_max = 20.
        assert_close(grid.scroll_max, 20.0);
        assert_close(grid.bar_width, 20.0);

        // SetFloat sets directly without clamping; GetClientOrigin subtracts scroll.
        grid.set_float(12.5);
        assert_close(grid.scroll, 12.5);
        let mut ox = 0.0;
        let mut oy = 0.0;
        grid.get_client_origin(&mut ox, &mut oy);
        assert_close(ox, 10.0);
        assert_close(oy, 7.5);

        // IsOverActive checks [x + sx - bar_width, x + sx] x [y, y + sy] = [190, 210] x [20, 100].
        assert!(grid.is_over_active(190.0, 20.0));
        assert!(grid.is_over_active(210.0, 100.0));
        assert!(!grid.is_over_active(189.9, 50.0));
        assert!(!grid.is_over_active(200.0, 19.9));
        assert!(!grid.is_over_active(200.0, 100.1));

        // Key adjusts by 10 and clamps.
        grid.set_float(0.0);
        assert_eq!(grid.key(0, DIK_DOWN), 0);
        assert_close(grid.scroll, 10.0);
        assert_eq!(grid.key(0, DIK_DOWN), 0);
        assert_eq!(grid.key(0, DIK_DOWN), 0);
        assert_close(grid.scroll, 20.0);
        assert_eq!(grid.key(0, DIK_UP), 0);
        assert_close(grid.scroll, 10.0);

        // Mouse drags thumb along track: y = 20 + 30 (mid-track = 60 -> raw = (60-20-30)/(80-60)*20 = 10).
        assert_eq!(grid.mouse(200, 60, 0, MENUMOUSE_LEFT, 16), 0);
        assert_close(grid.scroll, 10.0);
        // Without MENUMOUSE_LEFT, scroll is unchanged.
        assert_eq!(grid.mouse(200, 100, 0, 0, 16), 0);
        assert_close(grid.scroll, 10.0);

        // Configure cells with center, right, and left alignment to verify all Draw branches.
        grid.cells[0].flags = COMPF_TEXT_CENTER | 1;
        grid.cells[1].flags = COMPF_TEXT_RIGHT | 2;
        grid.cells[2].flags = 3;

        let mut surface = DrawSurface::new(800, 600);
        grid.draw(0, &mut surface);
        // Active scrollbar thumb is drawn first in red.
        assert_eq!(
            surface.commands[0],
            DrawCmd::RectangleFilled {
                x: 190.0,
                y: 50.0, // y(20) + bar(20) + thumb_y(10/20 * 20 = 10)
                sx: 20.0,
                sy: 20.0,
                color: COLOR_RED_THUMB,
                texture: None,
            }
        );
        // Alternate row stripes present.
        assert!(surface.commands.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::RectangleFilled {
                color,
                sx,
                ..
            } if *color == COLOR_GREY_BG && (*sx - 180.0).abs() < 1e-4
        )));
        // Grid lines present (4 horizontal + 4 vertical).
        let line_count = surface
            .commands
            .iter()
            .filter(|cmd| matches!(cmd, DrawCmd::Line { .. }))
            .count();
        assert_eq!(line_count, 8);
        // Alignment flags verified across cells.
        assert!(surface.commands.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::OutText {
                flags,
                font: 1,
                ..
            } if *flags == OUTTEXT_CENTER
        )));
        assert!(surface.commands.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::OutText {
                flags,
                font: 2,
                ..
            } if *flags == OUTTEXT_RIGHT
        )));
        assert!(surface.commands.iter().any(|cmd| matches!(
            cmd,
            DrawCmd::OutText {
                flags: 0,
                font: 3,
                sx,
                ..
            } if sx.abs() < 1e-4
        )));
        // Final viewport restore.
        assert_eq!(
            surface.commands.last(),
            Some(&DrawCmd::SetViewport {
                x: 0,
                y: 0,
                sx: 800,
                sy: 600,
            })
        );

        // Also test scroll_max <= 0.0 draw path (no scrollbar).
        grid.create(2, 2, 15.0, COLOR_GRID_DEFAULT_TEXT, 1.0);
        assert_close(grid.scroll_max, -50.0);
        grid.set_float(0.0);
        let mut surface_nobar = DrawSurface::new(800, 600);
        grid.draw(0, &mut surface_nobar);
        assert_eq!(
            surface_nobar.commands[0],
            DrawCmd::SetViewport {
                x: 10,
                y: 20,
                sx: 201,
                sy: 81,
            }
        );
    }
}
